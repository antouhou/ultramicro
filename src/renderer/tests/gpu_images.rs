use super::*;
use crate::{Texture, TextureMipmapMode, TextureSampling};
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSamplerDescriptor,
    render::{render_asset::RenderAsset, render_resource::DefaultImageSampler},
};
use drawing::{pixels, renderer};
use grafo::wgpu::{
    Extent3d, TexelCopyBufferLayout, TextureDimension, TextureFormat, TextureViewDescriptor,
    TextureViewDimension,
};

pub(super) fn upload(
    context: &SceneContext,
    images: &mut Assets<Image>,
    gpu: &mut RenderAssets<GpuImage>,
) -> Result {
    let mut world = World::new();
    world.insert_resource(RenderDevice::from(context.device().clone()));
    world.insert_resource(RenderQueue::new(context.queue().clone()));
    world.insert_resource(DefaultImageSamplerDescriptor(
        ImageSamplerDescriptor::linear(),
    ));
    world.init_resource::<DefaultImageSampler>();
    let mut state = SystemState::<<GpuImage as RenderAsset>::Param>::new(&mut world);
    let mut params = state.get_mut(&mut world)?;
    for id in images.ids().collect::<Vec<_>>() {
        let image = images.get_mut_untracked(id).unwrap();
        if !image.asset_usage.contains(RenderAssetUsages::RENDER_WORLD)
            || (image.data.is_none() && gpu.get(id).is_some())
        {
            continue;
        }
        let extracted = GpuImage::take_gpu_data(image, gpu.get(id))?;
        let prepared = GpuImage::prepare_asset(extracted, id, &mut params, gpu.get(id))?;
        gpu.insert(id, prepared);
    }
    Ok(())
}

pub(super) fn prepare(
    renderer: Res<UiRenderer>,
    mut main: ResMut<MainWorld>,
    mut gpu: ResMut<RenderAssets<GpuImage>>,
) -> Result {
    upload(
        &renderer.context,
        &mut main.resource_mut::<Assets<Image>>(),
        &mut gpu,
    )?;
    renderer.textures.prepare(&renderer.context, &gpu);
    Ok(())
}

fn square(bytes: &[u8]) -> Image {
    Image::new_fill(
        Extent3d {
            width: 16,
            height: 16,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        bytes,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

#[test]
#[ignore = "requires a GPU adapter"]
fn direct_view_reads_bevys_texture_and_leaves_the_straight_layer_independent() -> Result {
    let mut renderer = renderer()?;
    let mut images = Assets::default();
    let icon = images.add(square(&[188, 0, 0, 128]));
    let mut gpu = RenderAssets::default();
    upload(&renderer.context, &mut images, &mut gpu)?;

    let mut ui = UiScene::new(Handle::default());
    let direct = Texture::new(&icon).premultiplied();
    let first = ui.add(
        ui.root(),
        direct
            .clone()
            .sampling(TextureSampling::Linear {
                mipmap: TextureMipmapMode::Linear,
            })
            .size(16., 16.),
    )?;
    ui.add(ui.root(), Texture::new(&icon).size(16., 16.).at(16., 0.))?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(32, 16))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    renderer.textures.prepare(&renderer.context, &gpu);
    *ui.get(first)? = direct;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    renderer.textures.prepare(&renderer.context, &gpu);
    let source = &gpu.get(&icon).unwrap().texture;
    renderer.context.queue().write_texture(
        source.as_image_copy(),
        &[0, 188, 0, 128].repeat(16 * 16),
        TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(64),
            rows_per_image: None,
        },
        source.size(),
    );
    let result = pixels(&mut drawn)?;
    assert_eq!(result[8 * 32 + 8], [0, 188, 0, 128]);
    let [blue, green, red, alpha] = result[8 * 32 + 24];
    assert_eq!((blue, green, alpha), (0, 0, 128));
    assert!(red.abs_diff(137) <= 1);
    assert!(
        renderer
            .textures
            .prepare(&renderer.context, &gpu)
            .is_empty()
    );
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn missing_mips_filter_in_linear_space_after_premultiplication() -> Result {
    let mut renderer = renderer()?;
    let mut images = Assets::default();
    let straight = images.add(square(&[0, 255, 0, 128, 0, 0, 255, 0]));
    let ready = images.add(square(&[0, 188, 0, 128, 0, 0, 0, 0]));
    let mut gpu = RenderAssets::default();
    upload(&renderer.context, &mut images, &mut gpu)?;
    let mut ui = UiScene::new(Handle::default());
    let filter = TextureSampling::Nearest {
        mipmap: TextureMipmapMode::Nearest,
    };
    ui.add(
        ui.root(),
        Texture::new(straight).sampling(filter).size(8., 8.),
    )?;
    ui.add(
        ui.root(),
        Texture::new(ready)
            .premultiplied()
            .sampling(filter)
            .at(8., 0.)
            .size(8., 8.),
    )?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(16, 8))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    renderer.textures.prepare(&renderer.context, &gpu);
    let result = pixels(&mut drawn)?;
    for x in [4, 12] {
        let [blue, green, red, alpha] = result[4 * 16 + x];
        assert_eq!((blue, red, alpha), (0, 0, 64));
        assert!(green.abs_diff(137) <= 1, "green was {green}");
    }
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn late_gpu_upload_redraws_an_unchanged_bevy_target() -> Result {
    let mut renderer = renderer()?;
    let mut images = Assets::default();
    let target = images.add(Image::new_target_texture(
        16,
        16,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let icon = images.add(square(&[255, 0, 0, 255]));
    let mut gpu = RenderAssets::default();
    upload(&renderer.context, &mut images, &mut gpu)?;
    let deferred = gpu.remove(icon.id()).unwrap();
    let mut ui = UiScene::new(target.clone());
    ui.add(ui.root(), Texture::new(&icon).size(16., 16.))?;
    let (output, _) = update_output(&mut ui, &images, &mut renderer, None, &[])?;

    let mut world = World::new();
    world.insert_resource(gpu);
    world.insert_resource(renderer);
    world.spawn(output.clone());
    let mut schedule = Schedule::default();
    schedule.add_systems(render_scenes);
    schedule.run(&mut world);
    assert!(output.lock()?.last_view.is_some());
    world
        .resource_mut::<RenderAssets<GpuImage>>()
        .insert(&icon, deferred);
    schedule.run(&mut world);

    let mut renderer = world.remove_resource::<UiRenderer>().unwrap();
    let mut preview = UiScene::new(Handle::default());
    preview.add(
        preview.root(),
        Texture::new(target).premultiplied().size(16., 16.),
    )?;
    let mut drawn = DrawnScene::new(&renderer.context, preview.target.clone(), UVec2::splat(16))?;
    drawn.apply(&mut preview, &mut renderer, &images)?;
    renderer.textures.prepare(
        &renderer.context,
        world.resource::<RenderAssets<GpuImage>>(),
    );
    assert_eq!(pixels(&mut drawn)?[8 * 16 + 8], [0, 0, 255, 255]);
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn a_two_dimensional_view_selects_one_array_layer_for_both_alpha_modes() -> Result {
    let mut renderer = renderer()?;
    let mut images = Assets::default();
    let mut array = square(&[255, 0, 0, 255]);
    array.data.as_mut().unwrap()[16 * 8 * 4..].copy_from_slice(&[0, 188, 0, 128].repeat(16 * 8));
    array.reinterpret_stacked_2d_as_array(2)?;
    array.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2),
        base_array_layer: 1,
        array_layer_count: Some(1),
        ..default()
    });
    let layer = images.add(array);
    let mut gpu = RenderAssets::default();
    upload(&renderer.context, &mut images, &mut gpu)?;
    let mut ui = UiScene::new(Handle::default());
    ui.add(
        ui.root(),
        Texture::new(&layer).premultiplied().size(16., 8.),
    )?;
    ui.add(ui.root(), Texture::new(layer).at(16., 0.).size(16., 8.))?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(32, 8))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    renderer.textures.prepare(&renderer.context, &gpu);
    let result = pixels(&mut drawn)?;
    assert_eq!(result[4 * 32 + 8], [0, 188, 0, 128]);
    let [blue, green, red, alpha] = result[4 * 32 + 24];
    assert_eq!((blue, red, alpha), (0, 0, 128));
    assert!(green.abs_diff(137) <= 1);
    Ok(())
}
