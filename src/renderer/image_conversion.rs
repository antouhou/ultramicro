use bevy::{platform::collections::HashMap, render::texture::GpuImage};
use grafo::{
    SceneContext, WgpuBackendError,
    wgpu::{
        self, BindGroupDescriptor, BindGroupEntry, BindingResource, Color, Device, Extent3d,
        FragmentState, LoadOp, Operations, RenderPassColorAttachment, RenderPassDescriptor,
        RenderPipeline, RenderPipelineDescriptor, StoreOp, TextureDescriptor, TextureDimension,
        TextureFormat, TextureUsages, TextureView, TextureViewDescriptor, TextureViewDimension,
        VertexState,
    },
};
use thiserror::Error;

#[derive(Debug, Error)]
pub(super) enum ImageError {
    #[error("UI textures require a sampleable, single-sampled 2D view of one image layer")]
    UnsupportedLayout,
    #[error("Unsupported UI image format {0:?}")]
    UnsupportedFormat(TextureFormat),
    #[error(transparent)]
    Registration(#[from] WgpuBackendError),
}

fn pipeline(device: &Device, format: TextureFormat, fragment: &'static str) -> RenderPipeline {
    let shader = device.create_shader_module(wgpu::include_wgsl!("image_conversion.wgsl"));
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("UI image conversion"),
        layout: None,
        vertex: VertexState {
            module: &shader,
            entry_point: Some("fullscreen"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(FragmentState {
            module: &shader,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

#[derive(Default)]
pub(super) struct ImageConverter {
    pipelines: HashMap<(TextureFormat, &'static str), RenderPipeline>,
}

impl ImageConverter {
    pub(super) fn prepare(
        &mut self,
        context: &SceneContext,
        image: &GpuImage,
        premultiplied: bool,
        needs_mipmaps: bool,
    ) -> Result<(TextureView, (u32, u32)), ImageError> {
        let desc = &image.texture_descriptor;
        let view = image.texture_view_descriptor.as_ref();
        let usage = view.and_then(|v| v.usage).unwrap_or(desc.usage);
        let is_2d = view
            .and_then(|v| v.dimension)
            .map_or(desc.size.depth_or_array_layers == 1, |dimension| {
                dimension == TextureViewDimension::D2
            });
        if desc.dimension != TextureDimension::D2
            || desc.sample_count != 1
            || !is_2d
            || !usage.contains(TextureUsages::TEXTURE_BINDING)
        {
            return Err(ImageError::UnsupportedLayout);
        }
        let base = view.map_or(0, |v| v.base_mip_level);
        let size = Extent3d {
            depth_or_array_layers: 1,
            ..desc.size.mip_level_size(base, TextureDimension::D2)
        };
        let dimensions = (size.width, size.height);
        let levels = view
            .and_then(|v| v.mip_level_count)
            .unwrap_or(desc.mip_level_count - base);
        let mip_level_count = if needs_mipmaps {
            size.max_mips(TextureDimension::D2)
        } else {
            1
        };
        let compatible = match image.view_format() {
            TextureFormat::Rgba8UnormSrgb
            | TextureFormat::Rgba8Unorm
            | TextureFormat::Bgra8UnormSrgb
            | TextureFormat::Bgra8Unorm
            | TextureFormat::Rgba16Float => true,
            TextureFormat::Rgba16Unorm | TextureFormat::Rgba32Float => false,
            format => return Err(ImageError::UnsupportedFormat(format)),
        };
        if compatible && premultiplied && (levels > 1 || mip_level_count == 1) {
            return Ok((TextureView::clone(&image.texture_view), dimensions));
        }

        let converted = self.convert(context, image, size, mip_level_count, premultiplied);
        Ok((converted, dimensions))
    }

    fn convert(
        &mut self,
        context: &SceneContext,
        image: &GpuImage,
        size: Extent3d,
        mip_level_count: u32,
        premultiplied: bool,
    ) -> TextureView {
        let format = if image.view_format().is_srgb() {
            TextureFormat::Rgba8UnormSrgb
        } else {
            TextureFormat::Rgba16Float
        };
        let device = context.device();
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("UI image"),
            size,
            mip_level_count,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format,
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        let mut source = TextureView::clone(&image.texture_view);
        let mut fragment = if premultiplied {
            "copy_base"
        } else {
            "premultiply"
        };
        for level in 0..mip_level_count {
            let pipeline = self
                .pipelines
                .entry((format, fragment))
                .or_insert_with(|| pipeline(device, format, fragment));
            let binding = device.create_bind_group(&BindGroupDescriptor {
                label: Some("UI image source"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&source),
                }],
            });
            let target = texture.create_view(&TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            });
            {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    label: Some("UI image conversion"),
                    color_attachments: &[Some(RenderPassColorAttachment {
                        view: &target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: Operations {
                            load: LoadOp::Clear(Color::TRANSPARENT),
                            store: StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &binding, &[]);
                pass.draw(0..3, 0..1);
            }
            source = target;
            fragment = "downsample";
        }
        context.queue().submit([encoder.finish()]);
        texture.create_view(&Default::default())
    }
}
