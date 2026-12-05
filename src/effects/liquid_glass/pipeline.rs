use super::{SHADER, UNIFORM_SIZE};
use crate::shaders::preview::{FULLSCREEN_VERTEX, wgpu};

#[derive(Debug)]
pub(in crate::effects) struct LensPipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

impl LensPipeline {
    pub(in crate::effects) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        entry: &str,
        blend: Option<wgpu::BlendState>,
    ) -> Self {
        let vertex = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Glide fullscreen vertex"),
            source: wgpu::ShaderSource::Wgsl(FULLSCREEN_VERTEX.into()),
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Glide glass shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(entry),
            layout: None,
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
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            layout: pipeline.get_bind_group_layout(0),
            pipeline,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("Glide glass sampler"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    pub(in crate::effects) fn bind(
        &self,
        device: &wgpu::Device,
        backdrop: &wgpu::TextureView,
        uniform: &wgpu::Buffer,
        frosted: Option<&wgpu::TextureView>,
    ) -> wgpu::BindGroup {
        let entries = [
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
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(frosted.unwrap_or(backdrop)),
            },
        ];
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Glide glass resources"),
            layout: &self.layout,
            entries: &entries[..if frosted.is_some() { 4 } else { 3 }],
        })
    }

    pub(in crate::effects) fn draw(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        group: &wgpu::BindGroup,
        rect: [u32; 4],
        load: wgpu::LoadOp<wgpu::Color>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Glide glass pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.set_scissor_rect(rect[0], rect[1], rect[2], rect[3]);
        pass.draw(0..3, 0..1);
    }
}

pub(in crate::effects) fn lens_uniform(device: &wgpu::Device) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Glide glass parameters"),
        size: UNIFORM_SIZE,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[derive(Debug)]
pub(in crate::effects) struct LensBlur {
    horizontal: LensPipeline,
    vertical: LensPipeline,
    targets: Option<([u32; 2], [wgpu::TextureView; 2])>,
}

#[derive(Debug)]
pub(in crate::effects) struct BlurBinding {
    backdrop: wgpu::TextureView,
    targets: [wgpu::TextureView; 2],
    groups: [wgpu::BindGroup; 2],
}

impl LensBlur {
    pub(in crate::effects) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        Self {
            horizontal: LensPipeline::new(device, format, "blur_horizontal", None),
            vertical: LensPipeline::new(device, format, "blur_vertical", None),
            targets: None,
        }
    }

    pub(in crate::effects) fn prepare(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        size: [u32; 2],
    ) -> wgpu::TextureView {
        let (current, views) = self
            .targets
            .get_or_insert_with(|| (size, blur_views(device, format, size)));
        if size[0] > current[0] || size[1] > current[1] {
            *current = [size[0].max(current[0]), size[1].max(current[1])];
            *views = blur_views(device, format, *current);
        }
        views[1].clone()
    }

    pub(in crate::effects) fn draw(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        backdrop: &wgpu::TextureView,
        uniform: &wgpu::Buffer,
        binding: &mut Option<BlurBinding>,
        rects: [[u32; 4]; 2],
    ) {
        let targets = &self.targets.as_ref().expect("blur targets prepared").1;
        if !binding
            .as_ref()
            .is_some_and(|bound| &bound.backdrop == backdrop && &bound.targets == targets)
        {
            *binding = Some(BlurBinding {
                backdrop: backdrop.clone(),
                targets: targets.clone(),
                groups: [
                    self.horizontal.bind(device, backdrop, uniform, None),
                    self.vertical.bind(device, &targets[0], uniform, None),
                ],
            });
        }
        let [horizontal, vertical] = &binding.as_ref().expect("blur bindings prepared").groups;
        for (pipeline, output, group, rect) in [
            (&self.horizontal, &targets[0], horizontal, rects[0]),
            (&self.vertical, &targets[1], vertical, rects[1]),
        ] {
            pipeline.draw(
                encoder,
                output,
                group,
                rect,
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
            );
        }
    }
}

fn blur_views(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    [width, height]: [u32; 2],
) -> [wgpu::TextureView; 2] {
    std::array::from_fn(|_| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Glide glass blur intermediate"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shaders::preview::{PREVIEW_FORMAT, PreviewRenderer};

    #[test]
    #[ignore = "requires a native GPU adapter"]
    fn cropped_blur_reuses_targets_and_pass_bind_groups() {
        let renderer = pollster::block_on(PreviewRenderer::new()).unwrap();
        let device = renderer.device();
        let backdrop = pollster::block_on(renderer.create_target(64, 64)).unwrap();
        let uniform = lens_uniform(device);
        let mut blur = LensBlur::new(device, PREVIEW_FORMAT);
        let frosted = blur.prepare(device, PREVIEW_FORMAT, [18, 20]);
        assert_eq!(
            [frosted.texture().width(), frosted.texture().height()],
            [18, 20]
        );
        assert_eq!(blur.prepare(device, PREVIEW_FORMAT, [12, 14]), frosted);

        let mut binding = None;
        let mut encoder = device.create_command_encoder(&Default::default());
        let rects = [[0, 0, 12, 14], [2, 2, 8, 10]];
        blur.draw(
            device,
            &mut encoder,
            backdrop.view(),
            &uniform,
            &mut binding,
            rects,
        );
        let groups = binding.as_ref().unwrap().groups.clone();
        blur.draw(
            device,
            &mut encoder,
            backdrop.view(),
            &uniform,
            &mut binding,
            rects,
        );
        assert_eq!(binding.unwrap().groups, groups);
        renderer.queue().submit([encoder.finish()]);
    }
}
