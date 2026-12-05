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
        backdrop: &wgpu::TextureView,
    ) -> wgpu::TextureView {
        let texture = backdrop.texture();
        let size = [texture.width(), texture.height()];
        let (current, views) = self
            .targets
            .get_or_insert_with(|| (size, blur_views(device, texture)));
        if *current != size {
            *views = blur_views(device, texture);
            *current = size;
        }
        views[1].clone()
    }

    pub(in crate::effects) fn draw(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        backdrop: &wgpu::TextureView,
        uniform: &wgpu::Buffer,
        rects: [[u32; 4]; 2],
    ) {
        let [horizontal, vertical] = &self.targets.as_ref().expect("blur targets prepared").1;
        for (pipeline, input, output, rect) in [
            (&self.horizontal, backdrop, horizontal, rects[0]),
            (&self.vertical, horizontal, vertical, rects[1]),
        ] {
            let group = pipeline.bind(device, input, uniform, None);
            pipeline.draw(encoder, output, &group, rect, wgpu::LoadOp::Load);
        }
    }
}

fn blur_views(device: &wgpu::Device, texture: &wgpu::Texture) -> [wgpu::TextureView; 2] {
    std::array::from_fn(|_| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Glide glass blur intermediate"),
                size: texture.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: texture.format(),
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default())
    })
}
