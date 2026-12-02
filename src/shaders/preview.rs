//! Offscreen WGSL rendering for a shader editor or thumbnail.
//!
//! You can use the renderer without a window. Draw a fragment shader into a
//! reusable [`PreviewTarget`], which can be sampled by another pass or
//! captured as a GPUI image. Use wgpu bind groups for uniforms, textures,
//! and samplers. A failed pipeline compilation returns an error, so an
//! editor can continue displaying its last valid pipeline.
#![cfg_attr(
    any(target_os = "linux", target_os = "freebsd"),
    doc = "On Linux and FreeBSD, [`WindowPreview`] displays the output on the window's GPU without a readback."
)]
//!
//! ```no_run
//! use gpui_de::shaders::{ShaderSource, preview::PreviewRenderer};
//! use gpui_de::gpui::{Img, img};
//!
//! async fn render_thumbnail(shader: &ShaderSource) -> gpui_de::gpui::Result<Img> {
//!     let renderer = PreviewRenderer::new().await?;
//!     let pipeline = renderer.compile(shader, "main").await?;
//!     let mut target = renderer.create_target(256, 144).await?;
//!     renderer.draw(&pipeline, &[], &target).await?;
//!     let image = renderer.snapshot(&mut target).await?;
//!     Ok(img(image))
//! }
//! ```

use super::ShaderSource;
use gpui_kit::RenderImage;
use image::{Frame, RgbaImage};
use std::{error::Error, fmt, sync::Arc, sync::mpsc};

/// Run a blocking operation away from the caller's async executor.
///
/// The worker owns `work`; the returned future is woken when it finishes, so a
/// GPU wait never stalls the thread polling the future. If the process cannot
/// start a worker thread, the operation runs on the caller and the future is
/// immediately ready.
fn spawn_blocking<T, F>(work: F) -> impl std::future::Future<Output = T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    struct State<T> {
        result: Option<T>,
        waker: Option<std::task::Waker>,
    }

    fn complete<T>(state: &std::sync::Mutex<State<T>>, result: T) {
        let waker = {
            let mut state = state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            state.result = Some(result);
            state.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }

    let state = Arc::new(std::sync::Mutex::new(State {
        result: None,
        waker: None,
    }));
    let work = Arc::new(std::sync::Mutex::new(Some(work)));
    let worker_state = Arc::clone(&state);
    let worker_work = Arc::clone(&work);
    let spawned = std::thread::Builder::new()
        .name("gpui-de-preview-readback".into())
        .spawn(move || {
            let work = worker_work
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .take()
                .expect("preview readback work runs once");
            complete(&worker_state, work());
        });
    if spawned.is_err() {
        let work = work
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .take()
            .expect("preview readback work runs once");
        complete(&state, work());
    }
    std::future::poll_fn(move |cx| {
        let mut state = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(result) = state.result.take() {
            std::task::Poll::Ready(result)
        } else {
            state.waker = Some(cx.waker().clone());
            std::task::Poll::Pending
        }
    })
}

pub use wgpu;

mod program;
pub use program::{PreviewProgram, PreviewProgramError};
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod window;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub use window::{WindowPreview, WindowPreviewError};

/// Color format of targets created by [`PreviewRenderer::create_target`].
pub const PREVIEW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8UnormSrgb;

pub(crate) const FULLSCREEN_VERTEX: &str = "
    struct VertexOutput {
        @builtin(position) position: vec4<f32>,
        @location(0) uv: vec2<f32>,
    }

    @vertex fn main(@builtin(vertex_index) vertex: u32) -> VertexOutput {
        let uv = vec2<f32>(f32((vertex << 1u) & 2u), f32(vertex & 2u));
        let clip = uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
        return VertexOutput(vec4<f32>(clip, 0.0, 1.0), uv);
    }
";

/// A native GPU context for offscreen shader previews.
///
/// Construct only when an application needs to render a preview. Reuse this
/// renderer, its pipelines, and its targets across renders or hot reloads.
#[derive(Debug)]
pub struct PreviewRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    vertex: wgpu::ShaderModule,
}

impl PreviewRenderer {
    /// Request a native adapter and device without creating a window.
    pub async fn new() -> Result<Self, PreviewError> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .map_err(PreviewError::Adapter)?;
        let descriptor = wgpu::DeviceDescriptor {
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        };
        let (device, queue) = adapter
            .request_device(&descriptor)
            .await
            .map_err(PreviewError::Device)?;
        Ok(Self::from_device(device, queue))
    }

    /// Reuse an existing native device and its queue.
    ///
    /// The queue must belong to the device and the device must support
    /// [`PREVIEW_FORMAT`] as a render attachment.
    pub fn from_device(device: wgpu::Device, queue: wgpu::Queue) -> Self {
        let vertex = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("GPUI-DE fullscreen preview vertex"),
            source: wgpu::ShaderSource::Wgsl(FULLSCREEN_VERTEX.into()),
        });
        Self {
            device,
            queue,
            vertex,
        }
    }

    /// The device used to create preview resources, uniforms, and textures.
    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// The render queue, also usable for updating buffers and textures.
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    /// Compile a fragment shader with an inferred bind group layout.
    ///
    /// The vertex stage supplies normalized UV at `@location(0)` if used.
    /// `(0, 0)` is the top left. Return one color at `@location(0)`.
    /// Build bind groups from `RenderPipeline::get_bind_group_layout`, or
    /// use [`Self::compile_with_layout`] to share layouts between pipelines.
    pub async fn compile(
        &self,
        source: &ShaderSource,
        fragment_entry: &str,
    ) -> Result<wgpu::RenderPipeline, PreviewError> {
        self.compile_with_layout(source, fragment_entry, None, Default::default())
            .await
    }

    /// Compile with an explicit layout or custom pipeline constants.
    ///
    /// Supply WGSL `override` values through `options.constants`.
    /// Returns GPU validation and compilation failures before
    /// the caller swaps to the new pipeline.
    pub async fn compile_with_layout(
        &self,
        source: &ShaderSource,
        fragment_entry: &str,
        layout: Option<&wgpu::PipelineLayout>,
        options: wgpu::PipelineCompilationOptions<'_>,
    ) -> Result<wgpu::RenderPipeline, PreviewError> {
        self.compile_for_format(source, fragment_entry, layout, options, PREVIEW_FORMAT)
            .await
    }

    async fn compile_for_format(
        &self,
        source: &ShaderSource,
        fragment_entry: &str,
        layout: Option<&wgpu::PipelineLayout>,
        options: wgpu::PipelineCompilationOptions<'_>,
        format: wgpu::TextureFormat,
    ) -> Result<wgpu::RenderPipeline, PreviewError> {
        self.checked(|| {
            let fragment = self
                .device
                .create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("GPUI-DE preview fragment"),
                    source: wgpu::ShaderSource::Wgsl(source.wgsl().into()),
                });
            self.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some("GPUI-DE shader preview"),
                    layout,
                    vertex: wgpu::VertexState {
                        module: &self.vertex,
                        entry_point: Some("main"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &fragment,
                        entry_point: Some(fragment_entry),
                        compilation_options: options,
                        targets: &[Some(wgpu::ColorTargetState {
                            format,
                            blend: None,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
        })
        .await
    }

    /// Allocate a reusable color target sized in device pixels.
    ///
    /// Readback memory is not allocated until the first [`Self::snapshot`].
    pub async fn create_target(
        &self,
        width: u32,
        height: u32,
    ) -> Result<PreviewTarget, PreviewError> {
        self.create_target_with_format(width, height, PREVIEW_FORMAT)
            .await
    }

    async fn create_target_with_format(
        &self,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> Result<PreviewTarget, PreviewError> {
        let limit = self.device.limits().max_texture_dimension_2d;
        if !(1..=limit).contains(&width) || !(1..=limit).contains(&height) {
            return Err(PreviewError::InvalidSize { width, height });
        }
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        self.checked(|| {
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("GPUI-DE shader preview target"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            PreviewTarget {
                size,
                #[cfg(any(target_os = "linux", target_os = "freebsd"))]
                texture: Arc::new(texture),
                #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
                texture,
                view,
                readback: None,
                #[cfg(any(target_os = "linux", target_os = "freebsd"))]
                device: self.device.clone(),
            }
        })
        .await
    }

    /// Clear and draw a fullscreen pass into the target.
    ///
    /// Bindings and the target must belong to this device. For composition,
    /// bind a previous pass's [`PreviewTarget::view`] as a texture and draw
    /// into a different target. Commands are submitted in queue order.
    pub async fn draw(
        &self,
        pipeline: &wgpu::RenderPipeline,
        bindings: &[PreviewBinding<'_>],
        target: &PreviewTarget,
    ) -> Result<(), PreviewError> {
        self.checked(|| {
            let mut encoder = self.device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target.view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                pass.set_pipeline(pipeline);
                for binding in bindings {
                    pass.set_bind_group(binding.index, binding.group, binding.dynamic_offsets);
                }
                pass.draw(0..3, 0..1);
            }
            self.queue.submit([encoder.finish()]);
        })
        .await
    }

    /// Capture the target as a still image usable by GPUI's `img` element.
    ///
    /// On native backends the GPU readback wait runs on a blocking worker
    /// thread, so it does not stall the caller's async executor. Intermediate
    /// passes can stay on the GPU by calling [`Self::draw`] without capturing.
    pub async fn snapshot(
        &self,
        target: &mut PreviewTarget,
    ) -> Result<Arc<RenderImage>, PreviewError> {
        let size = target.size;
        let invalid = || PreviewError::InvalidSize {
            width: size.width,
            height: size.height,
        };
        let row = size.width.checked_mul(4).ok_or_else(invalid)?;
        let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let pitch = row
            .div_ceil(alignment)
            .checked_mul(alignment)
            .ok_or_else(invalid)?;
        let bytes = u64::from(pitch) * u64::from(size.height);
        if bytes > self.device.limits().max_buffer_size || usize::try_from(bytes).is_err() {
            return Err(invalid());
        }
        if target.readback.is_none() {
            target.readback = Some(
                self.checked(|| {
                    self.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("GPUI-DE preview readback"),
                        size: bytes,
                        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                        mapped_at_creation: false,
                    })
                })
                .await?,
            );
        }
        let readback = target.readback.as_ref().expect("preview readback created");
        let submission = self
            .checked(|| {
                let mut encoder = self.device.create_command_encoder(&Default::default());
                encoder.copy_texture_to_buffer(
                    target.texture.as_image_copy(),
                    wgpu::TexelCopyBufferInfo {
                        buffer: readback,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(pitch),
                            rows_per_image: Some(size.height),
                        },
                    },
                    size,
                );
                self.queue.submit([encoder.finish()])
            })
            .await?;

        let slice = readback.slice(..);
        let (sender, receiver) = mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });

        let device = self.device.clone();
        let readback = readback.clone();
        let pixels = spawn_blocking(move || -> Result<RgbaImage, PreviewError> {
            device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(submission),
                    timeout: None,
                })
                .map_err(PreviewError::Poll)?;
            if let Err(error) = receiver
                .try_recv()
                .map_err(|_| PreviewError::ReadbackUnavailable)?
                .map_err(PreviewError::Map)
            {
                readback.unmap();
                return Err(error);
            }
            let slice = readback.slice(..);
            let mut pixels = RgbaImage::new(size.width, size.height);
            {
                let mapped = slice.get_mapped_range();
                let pixel_bytes: &mut [u8] = &mut pixels;
                for (input, output) in mapped
                    .chunks_exact(pitch as usize)
                    .zip(pixel_bytes.chunks_exact_mut(row as usize))
                {
                    output.copy_from_slice(&input[..row as usize]);
                }
            }
            readback.unmap();
            Ok(pixels)
        })
        .await?;
        Ok(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
    }

    pub(crate) async fn checked<T>(
        &self,
        operation: impl FnOnce() -> T,
    ) -> Result<T, PreviewError> {
        let memory = self.device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
        let internal = self.device.push_error_scope(wgpu::ErrorFilter::Internal);
        let validation = self.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let result = operation();
        // Pop every thread-local guard before a possible async thread switch.
        let validation = validation.pop();
        let internal = internal.pop();
        let memory = memory.pop();
        if let Some(error) = validation.await.or(internal.await).or(memory.await) {
            return Err(PreviewError::Gpu(error));
        }
        Ok(result)
    }
}

/// A binding for one group in an offscreen draw.
#[derive(Clone, Copy, Debug)]
pub struct PreviewBinding<'a> {
    /// WGSL bind group index.
    pub index: u32,
    /// The buffers, textures and samplers for this group.
    pub group: &'a wgpu::BindGroup,
    /// Dynamic buffer offsets, in layout order.
    pub dynamic_offsets: &'a [u32],
}

impl<'a> PreviewBinding<'a> {
    /// Bind a group without dynamic offsets.
    pub fn new(index: u32, group: &'a wgpu::BindGroup) -> Self {
        Self {
            index,
            group,
            dynamic_offsets: &[],
        }
    }
}

/// Reusable shader render target.
#[derive(Debug)]
pub struct PreviewTarget {
    size: wgpu::Extent3d,
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    texture: Arc<wgpu::Texture>,
    #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    readback: Option<wgpu::Buffer>,
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    device: wgpu::Device,
}

impl PreviewTarget {
    /// The width and height in device pixels.
    pub fn dimensions(&self) -> (u32, u32) {
        (self.size.width, self.size.height)
    }

    /// Texture view for a subsequent shader pass.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }
}

/// An offscreen rendering error.
#[derive(Debug)]
#[non_exhaustive]
pub enum PreviewError {
    /// No matching native GPU adapter.
    Adapter(wgpu::RequestAdapterError),
    /// The adapter could not create the requested device.
    Device(wgpu::RequestDeviceError),
    /// Validation, compilation, or another scoped GPU error.
    Gpu(wgpu::Error),
    /// The target or readback dimensions exceed device limits.
    InvalidSize {
        /// Requested width.
        width: u32,
        /// Requested height.
        height: u32,
    },
    /// The device failed while waiting for readback.
    Poll(wgpu::PollError),
    /// The preview buffer could not be mapped.
    Map(wgpu::BufferAsyncError),
    /// The map callback was not available after the GPU submission completed.
    ReadbackUnavailable,
}

impl fmt::Display for PreviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Adapter(error) => write!(f, "request preview GPU adapter: {error}"),
            Self::Device(error) => write!(f, "request preview GPU device: {error}"),
            Self::Gpu(error) => write!(f, "render shader preview: {error}"),
            Self::InvalidSize { width, height } => {
                write!(f, "unsupported preview dimensions: {width} by {height}")
            }
            Self::Poll(error) => write!(f, "wait for preview readback: {error}"),
            Self::Map(error) => write!(f, "map preview readback buffer: {error}"),
            Self::ReadbackUnavailable => f.write_str("preview readback did not complete"),
        }
    }
}

impl Error for PreviewError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Adapter(error) => Some(error),
            Self::Device(error) => Some(error),
            Self::Gpu(error) => Some(error),
            Self::Poll(error) => Some(error),
            Self::Map(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::util::DeviceExt;

    #[test]
    #[ignore = "requires a native GPU adapter; run explicitly without a window"]
    fn composes_uniform_and_texture_passes_into_a_gpui_image() {
        pollster::block_on(async {
            let renderer = PreviewRenderer::new().await.unwrap();
            let uniforms = ShaderSource::parse(
                "@group(0) @binding(0) var<uniform> tint: vec4<f32>;
                 @fragment fn main() -> @location(0) vec4<f32> { return tint; }",
            )
            .unwrap();
            assert!(renderer.compile(&uniforms, "missing").await.is_err());
            let tint_pipeline = renderer.compile(&uniforms, "main").await.unwrap();
            let device = renderer.device();
            let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: &[1.0_f32, 0., 0., 1.]
                    .into_iter()
                    .flat_map(f32::to_le_bytes)
                    .collect::<Vec<_>>(),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &tint_pipeline.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                }],
            });
            let first = renderer.create_target(3, 2).await.unwrap();
            renderer
                .draw(&tint_pipeline, &[PreviewBinding::new(0, &group)], &first)
                .await
                .unwrap();

            let post = ShaderSource::parse(
                "@group(0) @binding(0) var source: texture_2d<f32>;
                 @fragment fn main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
                     let color = textureLoad(source, vec2<i32>(position.xy), 0);
                     return color.bgra;
                 }",
            )
            .unwrap();
            let pipeline = renderer.compile(&post, "main").await.unwrap();
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(first.view()),
                }],
            });
            let mut output = renderer.create_target(3, 2).await.unwrap();
            renderer
                .draw(&pipeline, &[PreviewBinding::new(0, &group)], &output)
                .await
                .unwrap();
            for _ in 0..2 {
                let image = renderer.snapshot(&mut output).await.unwrap();
                assert_eq!(image.as_bytes(0).unwrap(), [255, 0, 0, 255].repeat(6));
            }
        });
    }
}
