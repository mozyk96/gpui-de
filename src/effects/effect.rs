//! Custom WGSL effects composited over the GPUI scene.
//!
//! An effect receives the pixels already painted behind its bounds and writes
//! over them. The shader contract is intentionally small:
//!
//! ```wgsl
//! struct EffectInput {
//!     resolution: vec4<f32>, // width, height, scale factor, time
//!     bounds: vec4<f32>,     // x, y, width, height in device pixels
//!     pointer: vec4<f32>,    // local x, y in device pixels, two reserved values
//!     params_a: vec4<f32>,   // first four user parameters
//!     params_b: vec4<f32>,   // remaining four user parameters
//! }
//!
//! @group(0) @binding(0) var backdrop: texture_2d<f32>;
//! @group(0) @binding(1) var backdrop_sampler: sampler;
//! @group(0) @binding(2) var<uniform> effect: EffectInput;
//!
//! @fragment fn main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
//!     return textureSample(backdrop, backdrop_sampler, uv);
//! }
//! ```
//!
//! [`EFFECT_PRELUDE`] contains the declarations above so an effect can keep
//! only the fragment function. Several effects can be composed by painting
//! them in order: each pass samples the result of the previous one.
//!
//! ```no_run
//! use glide_ui::effects::{EffectInput, SceneEffect};
//! use glide_ui::gpui::{Bounds, Pixels, Window, point, px, size};
//!
//! fn paint(window: &mut Window, effect: &SceneEffect) -> glide_ui::gpui::Result<()> {
//!     let bounds = Bounds::new(point(px(12.), px(12.)), size(px(200.), px(80.)));
//!     effect
//!         .paint(window, bounds, EffectInput::default())
//!         .map_err(|error| anyhow::anyhow!(error))
//! }
//! ```

use super::scene_backdrop::{SceneBackdropError, paint_scene_backdrop_with_queue};
use crate::shaders::{
    BindingKind, ShaderDiagnostic, ShaderSource, ShaderStage,
    preview::{FULLSCREEN_VERTEX, wgpu},
};
use gpui_kit::{Bounds, Pixels, Window};
use std::{
    error::Error,
    fmt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

/// The uniform and binding declarations expected by [`SceneEffect`].
pub const EFFECT_PRELUDE: &str = r#"struct EffectInput {
    resolution: vec4<f32>,
    bounds: vec4<f32>,
    pointer: vec4<f32>,
    params_a: vec4<f32>,
    params_b: vec4<f32>,
}

@group(0) @binding(0) var backdrop: texture_2d<f32>;
@group(0) @binding(1) var backdrop_sampler: sampler;
@group(0) @binding(2) var<uniform> effect: EffectInput;
"#;

/// Five `vec4<f32>` fields, matching `EffectInput`.
const UNIFORM_SIZE: u64 = 5 * 16;
type Parameters = [[u8; 4]; 20];

/// Per-frame values available to a custom effect.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EffectInput {
    /// Seconds since an epoch chosen by the caller. Use it for animation.
    pub time: f32,
    /// Pointer position relative to the effect, in logical pixels.
    pub pointer: [f32; 2],
    /// Up to eight user parameters.
    pub params: [f32; 8],
}

impl Default for EffectInput {
    fn default() -> Self {
        Self {
            time: 0.,
            pointer: [-1., -1.],
            params: [0.; 8],
        }
    }
}

impl EffectInput {
    fn parameters(self, bounds: [f32; 4], resolution: [f32; 2], scale: f32) -> Parameters {
        let [x, y, width, height] = bounds;
        let [pointer_x, pointer_y] = self.pointer;
        [
            resolution[0],
            resolution[1],
            scale,
            self.time,
            x,
            y,
            width,
            height,
            pointer_x,
            pointer_y,
            0.,
            0.,
            self.params[0],
            self.params[1],
            self.params[2],
            self.params[3],
            self.params[4],
            self.params[5],
            self.params[6],
            self.params[7],
        ]
        .map(f32::to_le_bytes)
    }
}

/// A validated WGSL effect that can be painted over the scene.
///
/// Cloning shares the validated source and is cheap. Pipeline state is cached
/// per device, target format, source, and entry point.
#[derive(Clone, Debug)]
pub struct SceneEffect {
    source: std::sync::Arc<ShaderSource>,
    entry: std::sync::Arc<str>,
    path: Option<PathBuf>,
    imports: Arc<[PathBuf]>,
    padding: u32,
    pipelines: Arc<Mutex<Vec<CachedPipeline>>>,
    resources: Option<Arc<EffectResources>>,
}

#[derive(Debug)]
struct EffectResources {
    device: wgpu::Device,
    layout: wgpu::BindGroupLayout,
    group: wgpu::BindGroup,
}

impl SceneEffect {
    /// Validate a complete effect module.
    ///
    /// The module must declare the bindings in [`EFFECT_PRELUDE`] and a
    /// fragment entry point. It may declare additional functions and helper
    /// structures.
    pub fn new(wgsl: &str) -> Result<Self, SceneEffectError> {
        let source = ShaderSource::parse(wgsl).map_err(SceneEffectError::Shader)?;
        Self::from_source(source, None)
    }

    /// Load a complete effect module from a WGSL file.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, SceneEffectError> {
        Self::open_with_imports(path, &[])
    }

    /// Load a WGSL module with shared source files prepended in the given order.
    ///
    /// Relative imports are resolved from the module's directory. Watch the
    /// main [`Self::path`] and [`Self::imports`] to reload on any source edit.
    pub fn open_with_imports(
        path: impl AsRef<Path>,
        imports: &[PathBuf],
    ) -> Result<Self, SceneEffectError> {
        let path = path.as_ref();
        let path = std::path::absolute(path).map_err(|error| SceneEffectError::File {
            path: path.to_owned(),
            message: error.to_string(),
        })?;
        let parent = path.parent().unwrap_or(Path::new("/"));
        let imports: Arc<[PathBuf]> = imports.iter().map(|import| parent.join(import)).collect();
        let text = read_module(&path, &imports)?;
        let source = ShaderSource::parse(&text).map_err(SceneEffectError::Shader)?;
        let mut effect = Self::from_source(source, Some(path))?;
        effect.imports = imports;
        Ok(effect)
    }

    fn from_source(source: ShaderSource, path: Option<PathBuf>) -> Result<Self, SceneEffectError> {
        let entry = source
            .entry_points()
            .iter()
            .find(|entry| entry.stage == ShaderStage::Fragment)
            .map(|entry| entry.name.clone())
            .ok_or_else(|| {
                SceneEffectError::Invalid("effect has no fragment entry point".into())
            })?;
        let declared = source.bindings();
        let contract = [
            (0, BindingKind::Texture),
            (1, BindingKind::Sampler { comparison: false }),
            (2, BindingKind::UniformBuffer),
        ];
        if declared.iter().filter(|binding| binding.group == 0).count() != contract.len()
            || declared.iter().any(|binding| binding.group > 1)
            || contract.iter().any(|(number, kind)| {
                !declared.iter().any(|binding| {
                    binding.group == 0 && binding.binding == *number && binding.kind == *kind
                })
            })
        {
            return Err(SceneEffectError::Invalid(
                "an effect must bind texture 0, sampler 1 and uniform buffer 2 in group 0; see EFFECT_PRELUDE"
                    .into(),
            ));
        }
        Ok(Self {
            source: std::sync::Arc::new(source),
            entry: entry.into(),
            path,
            imports: Arc::default(),
            padding: 16,
            pipelines: Arc::default(),
            resources: None,
        })
    }

    /// Select a different fragment entry point.
    pub fn with_entry(mut self, entry: impl Into<String>) -> Result<Self, SceneEffectError> {
        let entry = entry.into();
        if !self
            .source
            .entry_points()
            .iter()
            .any(|point| point.stage == ShaderStage::Fragment && point.name.as_ref() == entry)
        {
            return Err(SceneEffectError::Invalid(format!(
                "no fragment entry point named '{entry}'"
            )));
        }
        self.entry = entry.into();
        self.pipelines = Arc::default();
        Ok(self)
    }

    /// Set how many device pixels around the bounds are copied from the scene.
    ///
    /// Increase it when the shader samples far from its own bounds. The value
    /// is clipped to the render target.
    pub fn with_padding(mut self, padding: u32) -> Self {
        self.padding = padding;
        self
    }

    /// Bind optional application-owned WGSL resources in group 1.
    ///
    /// Use the window's device, for example from
    /// [`crate::shaders::preview::PreviewRenderer::from_window`]. The bind
    /// group retains its textures, samplers and buffers. Reattach resources
    /// made with the new device after device recovery.
    pub fn with_resources(
        mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        entries: &[wgpu::BindGroupEntry<'_>],
    ) -> Result<Self, SceneEffectError> {
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Glide custom effect resources"),
            layout,
            entries,
        });
        if let Some(error) = pollster::block_on(validation.pop()) {
            return Err(SceneEffectError::Pipeline(error.to_string().into()));
        }
        self.resources = Some(Arc::new(EffectResources {
            device: device.clone(),
            layout: layout.clone(),
            group,
        }));
        self.pipelines = Arc::default();
        Ok(self)
    }

    /// The file this effect was loaded from, if any.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Files prepended to the main module (in source order).
    pub fn imports(&self) -> &[PathBuf] {
        &self.imports
    }

    /// The validated source.
    pub fn source(&self) -> &ShaderSource {
        &self.source
    }

    /// Re-read the source file. Returns `true` when new contents were accepted.
    ///
    /// Validate the candidate on every device and format where this effect has
    /// a working pipeline before committing it. If the effect has never been
    /// prepared, use [`Self::reload_for_window`] to require GPU validation.
    pub fn reload(&mut self) -> Result<bool, SceneEffectError> {
        self.reload_with(|_| Ok(()))
    }

    /// Reload only if the candidate also compiles for the given window.
    pub fn reload_for_window(&mut self, window: &Window) -> Result<bool, SceneEffectError> {
        self.reload_with(|candidate| candidate.prepare(window))
    }

    fn reload_with(
        &mut self,
        validate: impl FnOnce(&Self) -> Result<(), SceneEffectError>,
    ) -> Result<bool, SceneEffectError> {
        let Some(path) = self.path.clone() else {
            return Ok(false);
        };
        let text = read_module(&path, &self.imports)?;
        if text == self.source.wgsl() {
            return Ok(false);
        }
        let source = ShaderSource::parse(&text).map_err(SceneEffectError::Shader)?;
        let mut candidate =
            Self::from_source(source, Some(path))?.with_entry(self.entry.as_ref())?;
        candidate.resources = self.resources.clone();
        // Hold the old cache while taking its set of working targets. Clones of
        // the old version keep using that cache, including already queued draws.
        {
            let previous = self
                .pipelines
                .lock()
                .expect("effect pipeline lock poisoned");
            for target in previous.iter() {
                let Ok(state) = &target.state else { continue };
                if state
                    .device_lost
                    .as_ref()
                    .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Relaxed))
                {
                    continue;
                }
                candidate.prepare_target(
                    &target.device,
                    target.format,
                    state.device_lost.clone(),
                )?;
            }
            validate(&candidate)?;
        }
        self.source = candidate.source;
        self.pipelines = candidate.pipelines;
        Ok(true)
    }

    /// Compile this effect for the window's GPU and target format.
    ///
    /// Validate a file edit before replacing the active effect to keep the
    /// previous pipeline when the new shader does not match the GPU contract.
    pub fn prepare(&self, window: &Window) -> Result<(), SceneEffectError> {
        use crate::native::renderer::WgpuContextHandle;

        let context = WgpuContextHandle::from_window(window).ok_or(SceneEffectError::Scene(
            SceneBackdropError::UnsupportedBackend,
        ))?;
        if context.device_lost() {
            return Err(SceneEffectError::Scene(SceneBackdropError::DeviceLost));
        }
        if self
            .resources
            .as_ref()
            .is_some_and(|resources| &resources.device != context.device())
        {
            return Err(SceneEffectError::Invalid(
                "the effect's group 1 resources belong to a different GPU device".into(),
            ));
        }
        self.prepare_target(
            context.device(),
            context.texture_format(),
            Some(context.lost_flag()),
        )
    }

    fn prepare_target(
        &self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        device_lost: Option<Arc<std::sync::atomic::AtomicBool>>,
    ) -> Result<(), SceneEffectError> {
        with_pipeline(
            &self.pipelines,
            device,
            format,
            &self.source,
            &self.entry,
            self.resources.as_deref(),
            |state| {
                if device_lost.is_some() {
                    state.device_lost = device_lost;
                }
            },
        )
    }

    /// Paint the effect over the scene within `bounds`.
    ///
    /// Bounds are in logical pixels. Call during paint, after the content that
    /// should be sampled and before content that should stay on top. The
    /// window must come from [`crate::application`] or [`crate::run`].
    pub fn paint(
        &self,
        window: &mut Window,
        bounds: Bounds<Pixels>,
        input: EffectInput,
    ) -> Result<(), SceneEffectError> {
        self.prepare(window)?;
        let source = self.source.clone();
        let entry = self.entry.clone();
        let pipelines = self.pipelines.clone();
        let resources = self.resources.clone();
        let padding = self.padding;
        let scale = window.scale_factor();
        let input = EffectInput {
            pointer: [input.pointer[0] * scale, input.pointer[1] * scale],
            ..input
        };
        paint_scene_backdrop_with_queue(
            window,
            bounds,
            padding,
            false,
            move |device, queue, frame, encoder, backdrop, target, surface, _inherited| {
                let texture = target.texture();
                let clip = surface.bounds.intersect(&surface.content_mask.bounds);
                let left = clip.origin.x.0.floor().max(0.) as u32;
                let top = clip.origin.y.0.floor().max(0.) as u32;
                let right =
                    ((clip.origin.x.0 + clip.size.width.0).ceil() as u32).min(texture.width());
                let bottom =
                    ((clip.origin.y.0 + clip.size.height.0).ceil() as u32).min(texture.height());
                if left >= right || top >= bottom {
                    return;
                }
                let parameters = input.parameters(
                    [
                        surface.bounds.origin.x.0,
                        surface.bounds.origin.y.0,
                        surface.bounds.size.width.0,
                        surface.bounds.size.height.0,
                    ],
                    [texture.width() as f32, texture.height() as f32],
                    scale,
                );
                let result = with_pipeline(
                    &pipelines,
                    device,
                    texture.format(),
                    &source,
                    &entry,
                    resources.as_deref(),
                    |state| {
                        let slot = state.bind(queue, frame, backdrop, parameters);
                        let group = &state.bindings[slot].group;
                        let mut render = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some("Glide scene effect"),
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view: target,
                                depth_slice: None,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Load,
                                    store: wgpu::StoreOp::Store,
                                },
                            })],
                            ..Default::default()
                        });
                        render.set_pipeline(&state.pipeline);
                        render.set_bind_group(0, group, &[]);
                        if let Some(resources) = &resources {
                            render.set_bind_group(1, &resources.group, &[]);
                        }
                        render.set_scissor_rect(left, top, right - left, bottom - top);
                        render.draw(0..3, 0..1);
                    },
                );
                if let Err(error) = result {
                    super::report_paint_error("encode scene effect", &error);
                }
            },
        )
        .map_err(SceneEffectError::Scene)
    }
}

fn read_module(path: &Path, imports: &[PathBuf]) -> Result<String, SceneEffectError> {
    let mut module = String::new();
    for path in imports
        .iter()
        .map(PathBuf::as_path)
        .chain(std::iter::once(path))
    {
        let text = std::fs::read_to_string(path).map_err(|error| SceneEffectError::File {
            path: path.to_owned(),
            message: error.to_string(),
        })?;
        if !module.is_empty() {
            module.push('\n');
        }
        module.push_str(&text);
    }
    Ok(module)
}

impl fmt::Display for SceneEffectError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shader(diagnostic) => diagnostic.fmt(formatter),
            Self::Scene(error) => error.fmt(formatter),
            Self::Invalid(message) => formatter.write_str(message),
            Self::Pipeline(message) => write!(formatter, "compile scene effect: {message}"),
            Self::File { path, message } => {
                write!(formatter, "read effect {}: {message}", path.display())
            }
        }
    }
}

impl Error for SceneEffectError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Shader(error) => Some(error),
            Self::Scene(error) => Some(error),
            Self::Invalid(_) | Self::Pipeline(_) => None,
            Self::File { .. } => None,
        }
    }
}

/// A failed effect load, validation, or paint.
#[derive(Debug)]
#[non_exhaustive]
pub enum SceneEffectError {
    /// The WGSL itself did not parse or validate.
    Shader(ShaderDiagnostic),
    /// The source does not follow the effect binding contract.
    Invalid(String),
    /// The GPU rejected the shader's pipeline.
    Pipeline(Arc<str>),
    /// The file could not be read.
    File {
        /// The requested path.
        path: PathBuf,
        /// The OS error.
        message: String,
    },
    /// The window cannot run a scene pass.
    Scene(SceneBackdropError),
}

#[derive(Debug)]
struct PipelineState {
    device: wgpu::Device,
    device_lost: Option<Arc<std::sync::atomic::AtomicBool>>,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    bindings: Vec<Binding>,
    frame: u64,
    cursor: usize,
}

#[derive(Debug)]
struct CachedPipeline {
    device: wgpu::Device,
    format: wgpu::TextureFormat,
    state: Result<PipelineState, Arc<str>>,
}

#[derive(Debug)]
struct Binding {
    backdrop: wgpu::TextureView,
    parameters: Parameters,
    uniform: wgpu::Buffer,
    group: wgpu::BindGroup,
}

fn with_pipeline(
    pipelines: &Mutex<Vec<CachedPipeline>>,
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    source: &ShaderSource,
    entry: &str,
    resources: Option<&EffectResources>,
    f: impl FnOnce(&mut PipelineState),
) -> Result<(), SceneEffectError> {
    let mut pipelines = pipelines.lock().expect("effect pipeline lock poisoned");
    let index = match pipelines
        .iter()
        .position(|item| &item.device == device && item.format == format)
    {
        Some(index) => index,
        None => {
            let memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
            let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
            let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let state = PipelineState::new(device, format, source, entry, resources);
            let errors = [
                pollster::block_on(validation.pop()),
                pollster::block_on(internal.pop()),
                pollster::block_on(memory.pop()),
            ];
            let state = match errors.into_iter().flatten().next() {
                None => Ok(state),
                Some(error) => Err(format!("'{entry}': {error}").into()),
            };
            pipelines.push(CachedPipeline {
                device: device.clone(),
                format,
                state,
            });
            pipelines.len() - 1
        }
    };
    pipelines[index]
        .state
        .as_mut()
        .map(f)
        .map_err(|error| SceneEffectError::Pipeline(error.clone()))
}

impl PipelineState {
    fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        source: &ShaderSource,
        entry: &str,
        resources: Option<&EffectResources>,
    ) -> Self {
        let vertex = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Glide effect fullscreen vertex"),
            source: wgpu::ShaderSource::Wgsl(FULLSCREEN_VERTEX.into()),
        });
        let effect = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Glide scene effect"),
            source: wgpu::ShaderSource::Wgsl(source.wgsl().into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Glide effect resources"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: std::num::NonZeroU64::new(UNIFORM_SIZE),
                    },
                    count: None,
                },
            ],
        });
        let mut layouts = vec![Some(&layout)];
        if let Some(resources) = resources {
            layouts.push(Some(&resources.layout));
        }
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Glide effect pipeline layout"),
            bind_group_layouts: &layouts,
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Glide scene effect"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &vertex,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &effect,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Glide effect backdrop sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            device: device.clone(),
            device_lost: None,
            layout,
            pipeline,
            sampler,
            bindings: Vec::new(),
            frame: u64::MAX,
            cursor: 0,
        }
    }

    fn bind(
        &mut self,
        queue: &wgpu::Queue,
        frame: u64,
        backdrop: &wgpu::TextureView,
        parameters: Parameters,
    ) -> usize {
        if self.frame != frame {
            self.frame = frame;
            self.cursor = 0;
        }
        if self.cursor < self.bindings.len() {
            let index = self.cursor;
            self.cursor += 1;
            if self.bindings[index].backdrop != *backdrop {
                self.bindings[index].backdrop = backdrop.clone();
                self.bindings[index].parameters = parameters;
                self.bindings[index].group =
                    self.create_group(backdrop, &self.bindings[index].uniform);
                queue.write_buffer(&self.bindings[index].uniform, 0, parameters.as_flattened());
            } else if self.bindings[index].parameters != parameters {
                self.bindings[index].parameters = parameters;
                queue.write_buffer(&self.bindings[index].uniform, 0, parameters.as_flattened());
            }
            return index;
        }
        let uniform = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Glide effect parameters"),
            size: UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&uniform, 0, parameters.as_flattened());
        let group = self.create_group(backdrop, &uniform);
        self.bindings.push(Binding {
            backdrop: backdrop.clone(),
            parameters,
            uniform,
            group,
        });
        self.cursor = self.bindings.len();
        self.bindings.len() - 1
    }

    fn create_group(
        &self,
        backdrop: &wgpu::TextureView,
        uniform: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Glide effect resources"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(backdrop),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniform.as_entire_binding(),
                },
            ],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glow() -> String {
        format!(
            "{EFFECT_PRELUDE}
@fragment fn main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {{
    let color = textureSample(backdrop, backdrop_sampler, uv);
    let glow = effect.params_a.x * (1.0 - length(uv - vec2<f32>(0.5)));
    return vec4<f32>(color.rgb + vec3<f32>(glow), color.a);
}}"
        )
    }

    #[test]
    fn accepts_a_contract_compliant_effect() {
        let effect = SceneEffect::new(&glow()).unwrap();
        assert_eq!(effect.entry.as_ref(), "main");
        assert!(effect.clone().with_entry("missing").is_err());
        assert_eq!(effect.with_padding(48).padding, 48);
    }

    #[test]
    fn rejects_missing_bindings_with_a_useful_message() {
        let error = SceneEffect::new(
            "@fragment fn main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> \
             { return vec4<f32>(uv, 0.0, 1.0); }",
        )
        .unwrap_err();
        assert!(error.to_string().contains("texture 0"));
    }

    #[test]
    fn rejects_a_module_without_a_fragment_entry_point() {
        let error = SceneEffect::new("@compute @workgroup_size(1) fn main() {}").unwrap_err();
        assert!(error.to_string().contains("fragment entry point"));
    }

    #[test]
    fn reload_keeps_the_last_valid_effect_after_a_bad_save() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("glow.wgsl");
        let helper = directory.path().join("helper.wgsl");
        std::fs::write(&helper, "fn strength() -> f32 { return 0.5; }").unwrap();
        std::fs::write(&path, glow()).unwrap();
        let mut effect = SceneEffect::open_with_imports(&path, &["helper.wgsl".into()]).unwrap();
        assert!(!effect.reload().unwrap());

        std::fs::write(&path, "broken").unwrap();
        assert!(effect.reload().is_err());
        assert!(effect.source().wgsl().contains("params_a"));

        std::fs::write(&path, format!("{}// version 2\n", glow())).unwrap();
        assert!(effect.reload().unwrap());
        assert!(effect.source().wgsl().ends_with("// version 2\n"));

        std::fs::write(&helper, "fn strength() -> f32 { return 0.75; }").unwrap();
        assert!(effect.reload().unwrap());
        assert!(effect.source().wgsl().contains("return 0.75"));
    }

    #[test]
    #[ignore = "requires a native GPU adapter"]
    fn reload_retains_the_working_pipeline_when_wgpu_rejects_an_edit() {
        let renderer = pollster::block_on(crate::shaders::preview::PreviewRenderer::new()).unwrap();
        let format = crate::shaders::preview::PREVIEW_FORMAT;
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("effect.wgsl");
        let original = glow();
        std::fs::write(&path, &original).unwrap();
        let mut effect = SceneEffect::open(&path).unwrap();
        effect
            .prepare_target(renderer.device(), format, None)
            .unwrap();
        let cache = effect.pipelines.clone();

        let rejected = original.replace("@location(0) uv", "@location(1) uv");
        assert!(SceneEffect::new(&rejected).is_ok());
        std::fs::write(&path, rejected).unwrap();
        assert!(matches!(
            effect.reload(),
            Err(SceneEffectError::Pipeline(_))
        ));
        assert_eq!(effect.source().wgsl(), original);
        assert!(Arc::ptr_eq(&cache, &effect.pipelines));

        std::fs::write(&path, original.replace("1.0 - length", "0.8 - length")).unwrap();
        assert!(effect.reload().unwrap());
        assert!(!Arc::ptr_eq(&cache, &effect.pipelines));
        assert!(effect.pipelines.lock().unwrap()[0].state.is_ok());
    }

    #[test]
    fn uniform_layout_matches_the_shader_declaration() {
        let input = EffectInput {
            time: 2.,
            pointer: [3., 4.],
            params: [5., 6., 7., 8., 9., 10., 11., 12.],
        };
        let parameters = input.parameters([1., 2., 3., 4.], [100., 200.], 2.);
        assert_eq!(parameters.as_flattened().len() as u64, UNIFORM_SIZE);
        let value = |index: usize| f32::from_le_bytes(parameters[index]);
        assert_eq!(
            &[value(0), value(1), value(2), value(3)],
            &[100., 200., 2., 2.]
        );
        assert_eq!(&[value(4), value(5), value(6), value(7)], &[1., 2., 3., 4.]);
        assert_eq!(value(8), 3.);
        assert_eq!(value(19), 12.);
    }

    #[test]
    fn the_material_example_effects_are_valid() {
        for source in [
            include_str!("../../examples/materials/aurora.wgsl"),
            include_str!("../../examples/materials/focus.wgsl"),
        ] {
            let effect = SceneEffect::new(source).unwrap();
            assert_eq!(effect.entry.as_ref(), "main");
        }
    }

    #[test]
    #[ignore = "requires a native GPU adapter"]
    fn renders_a_custom_effect_over_a_backdrop() {
        use crate::shaders::preview::wgpu;
        use crate::shaders::preview::{PreviewBinding, PreviewRenderer};

        pollster::block_on(async {
            let renderer = PreviewRenderer::new().await.unwrap();
            let device = renderer.device();
            let queue = renderer.queue();

            let solid = ShaderSource::parse(
                "@group(0) @binding(0) var<uniform> color: vec4<f32>;
                 @fragment fn main() -> @location(0) vec4<f32> { return color; }",
            )
            .unwrap();
            let solid_pipeline = renderer.compile(&solid, "main").await.unwrap();
            let color = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("effect test color"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            queue.write_buffer(
                &color,
                0,
                &[0.25_f32, 0.25, 0.25, 1.].map(f32::to_le_bytes).concat(),
            );
            let solid_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &solid_pipeline.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: color.as_entire_binding(),
                }],
            });
            let mut backdrop = renderer.create_target(4, 4).await.unwrap();
            renderer
                .draw(
                    &solid_pipeline,
                    &[PreviewBinding::new(0, &solid_group)],
                    &backdrop,
                )
                .await
                .unwrap();
            let plain = renderer.snapshot(&mut backdrop).await.unwrap();
            let plain_luma = plain.as_bytes(0).unwrap()[0];

            let effect = SceneEffect::new(&format!(
                "{EFFECT_PRELUDE}
                 @group(1) @binding(0) var extra: texture_2d<f32>;
                 @fragment fn main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {{
                     let color = textureSample(backdrop, backdrop_sampler, uv);
                     let tint = textureSample(extra, backdrop_sampler, uv);
                     return vec4<f32>(color.rgb + tint.rgb * effect.params_a.x, color.a);
                 }}"
            ))
            .unwrap();
            let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                }],
            });
            let effect = effect
                .with_resources(
                    device,
                    &layout,
                    &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(backdrop.view()),
                    }],
                )
                .unwrap();
            let extra = effect.resources.as_deref().unwrap();
            let parameters = EffectInput {
                params: [1., 0., 0., 0., 0., 0., 0., 0.],
                ..Default::default()
            }
            .parameters([0., 0., 4., 4.], [4., 4.], 1.);
            let mut resources = None;
            with_pipeline(
                &effect.pipelines,
                device,
                crate::shaders::preview::PREVIEW_FORMAT,
                effect.source(),
                &effect.entry,
                Some(extra),
                |state| {
                    let slot = state.bind(queue, 0, backdrop.view(), parameters);
                    resources = Some((state.pipeline.clone(), state.bindings[slot].group.clone()));
                },
            )
            .unwrap();
            let (pipeline, group) = resources.unwrap();
            let mut output = renderer.create_target(4, 4).await.unwrap();
            renderer
                .draw(
                    &pipeline,
                    &[
                        PreviewBinding::new(0, &group),
                        PreviewBinding::new(1, &extra.group),
                    ],
                    &output,
                )
                .await
                .unwrap();
            let brightened = renderer.snapshot(&mut output).await.unwrap();
            assert!(
                brightened.as_bytes(0).unwrap()[0] > plain_luma,
                "the effect should brighten the sampled backdrop"
            );
        });
    }
}
