use super::*;
use crate::{
    BlendMode, Fill, Gradient, ImageFit, Paint, SceneError, ShapeId, Texture, TextureMipmapMode,
    TextureSampling, Transform, WidgetBuilder, WidgetView,
};
use bevy::{
    asset::RenderAssetUsages,
    ecs::entity_disabling::Disabled,
    image::{CompressedImageFormats, ImageSampler, ImageSamplerDescriptor, ImageType},
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use drawing::{pixels, renderer};
use grafo::{
    GradientStop, LinearGradientDesc, LinearGradientLine, TextureManager,
    lyon::{math, path::Path},
};
use std::mem;

// A 3x1 PNG with opaque red, half-transparent green and transparent blue.
const ICON: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 3, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 27, 224, 20, 180, 0, 0, 0, 24, 73, 68, 65, 84, 120, 1, 1, 13, 0, 242, 255, 0, 255, 0, 0,
    255, 0, 255, 0, 128, 0, 0, 255, 0, 32, 111, 4, 125, 78, 18, 90, 23, 0, 0, 0, 0, 73, 69, 78, 68,
    174, 66, 96, 130,
];

fn solid(color: [u8; 4]) -> Image {
    Image::new_fill(
        Extent3d {
            width: 16,
            height: 16,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &color,
        TextureFormat::Rgba8UnormSrgb,
        default(),
    )
}

#[test]
#[ignore = "requires a GPU adapter"]
fn png_respects_alpha_fit_and_independent_sampling_of_one_image() -> Result {
    let mut renderer = renderer()?;
    let mut images = Assets::default();
    let icon = images.add(Image::from_buffer(
        ICON,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::nearest(),
        RenderAssetUsages::RENDER_WORLD,
    )?);
    let mut gpu = RenderAssets::default();
    gpu_images::upload(&renderer.context, &mut images, &mut gpu)?;
    assert!(images.get(&icon).unwrap().data.is_none());
    let mut ui = UiScene::new(Handle::default());
    let first = ui.add(ui.root(), Texture::new(&icon).size(96., 96.))?;
    let smooth = Texture::new(&icon)
        .fit(ImageFit::Stretch)
        .sampling(TextureSampling::Linear {
            mipmap: TextureMipmapMode::None,
        });
    ui.add(ui.root(), smooth.size(96., 96.).at(96., 0.))?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(192, 96))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    renderer.textures.prepare(&renderer.context, &gpu);
    let original = nodes(&ui, first);
    let before = pixels(&mut drawn)?;
    let sample = |x: usize, y: usize| before[y * 192 + x];
    assert_eq!(sample(16, 8), [0; 4]);
    assert_eq!(sample(31, 48), [0, 0, 255, 255]);
    let [blue, green, red, alpha] = sample(32, 48);
    assert_eq!((blue, red, alpha), (0, 0, 128));
    assert!(green.abs_diff(188) <= 1);
    assert_eq!(sample(80, 48), [0; 4]);
    assert_eq!(sample(104, 8), [0, 0, 255, 255]);
    let [_, green, red, _] = sample(127, 48);
    assert!(green > 0 && red > 0);

    *ui.get(first)? = Texture::new(icon).fit(ImageFit::Cover).nearest();
    drawn.apply(&mut ui, &mut renderer, &images)?;
    let after = pixels(&mut drawn)?;
    assert_eq!(after[8 * 192 + 16], sample(32, 48));
    assert_eq!(nodes(&ui, first), original);
    assert_eq!(renderer.next_shape_key, 2);
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn pixel_art_can_disable_mipmaps_on_an_image_with_multiple_levels() -> Result {
    let mut renderer = renderer()?;
    let mut images = Assets::default();
    let mut stripes = solid([255; 4]);
    let bytes = stripes.data.as_mut().unwrap();
    for pair in bytes.as_chunks_mut::<8>().0 {
        pair[..3].fill(0);
    }
    // An authored green mip distinguishes reuse from regenerated gray stripes.
    bytes.extend_from_slice(&[0, 255, 0, 255].repeat(8 * 8));
    stripes.texture_descriptor.mip_level_count = 2;
    stripes.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        lod_max_clamp: 0.,
        ..ImageSamplerDescriptor::nearest()
    });
    let icon = images.add(stripes);
    let mut gpu = RenderAssets::default();
    gpu_images::upload(&renderer.context, &mut images, &mut gpu)?;
    let mut ui = UiScene::new(Handle::default());
    let ready = Texture::new(icon).premultiplied();
    ui.add(ui.root(), ready.clone().size(8., 8.))?;
    let filtered = ready.sampling(TextureSampling::Nearest {
        mipmap: TextureMipmapMode::Nearest,
    });
    ui.add(ui.root(), filtered.at(8., 0.).size(8., 8.))?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(16, 8))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    renderer.textures.prepare(&renderer.context, &gpu);
    let output = pixels(&mut drawn)?;
    let [_, _, red, _] = output[4 * 16 + 4];
    assert!(matches!(red, 0 | 255), "base-level stripe was {red}");
    assert_eq!(output[4 * 16 + 12], [0, 255, 0, 255]);
    Ok(())
}

struct Medallion(Paint);

impl Widget for Medallion {
    type Parts = ShapeId;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> ShapeId {
        builder.circle(Vec2::splat(24.), 20., self.0.clone())
    }

    fn sync(&self, circle: &ShapeId, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        view.set_paint(*circle, self.0.clone())?;
        view.set_offset(*circle, Vec2::new(8., 0.))
    }
}

#[test]
#[ignore = "requires a GPU adapter"]
fn retained_shape_switches_layers_and_gradient_without_losing_transforms() -> Result {
    let mut renderer = renderer()?;
    let mut images = Assets::default();
    let mut red = solid([255, 0, 0, 255]);
    red.sampler
        .get_or_init_descriptor()
        .set_anisotropic_filter(32);
    let red = images.add(red);
    let blue = images.add(solid([0, 0, 255, 128]));
    let mut gpu = RenderAssets::default();
    gpu_images::upload(&renderer.context, &mut images, &mut gpu)?;
    let paint = Paint::new()
        .fill(Color::WHITE)
        .background(Texture::new(&red).nearest())
        .foreground(Texture::new(blue).sampling(TextureSampling::Anisotropic { max_anisotropy: 4 }))
        .blend_mode(BlendMode::SourceOver);
    let mut ui = UiScene::new(Handle::default());
    let badge = ui.add(ui.root(), Medallion(paint).size(48., 48.))?;
    ui.set_transform(
        badge,
        Transform::new().with_position_relative_to_parent(16., 0.),
    )?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(80, 48))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    renderer.textures.prepare(&renderer.context, &gpu);
    let original = nodes(&ui, badge);
    let before = pixels(&mut drawn)?;
    let [b, g, r, a] = before[24 * 80 + 48];
    assert_eq!((g, a), (0, 255));
    assert!(b.abs_diff(188) <= 2 && r.abs_diff(187) <= 2);
    assert_eq!(before[8 * 80 + 32], [0; 4]);

    let gradient = Gradient::linear(LinearGradientDesc::new(
        LinearGradientLine {
            start: [4., 24.],
            end: [44., 24.],
        },
        [
            GradientStop::auto(Color::rgb(255, 0, 0)),
            GradientStop::auto(Color::rgb(0, 0, 255)),
        ],
    ))?;
    ui.get(badge)?.0 = gradient.clone().into();
    drawn.apply(&mut ui, &mut renderer, &images)?;
    let after = pixels(&mut drawn)?;
    assert_eq!(after[24 * 80 + 24], [0; 4]);
    assert!(after[24 * 80 + 34][2] > after[24 * 80 + 34][0]);
    assert!(after[24 * 80 + 62][0] > after[24 * 80 + 62][2]);
    ui.get(badge)?.0 = Fill::Gradient(gradient).into();
    assert!(ui.pending_updates.is_empty());
    ui.get(badge)?.0 = Color::WHITE.into();
    drawn.apply(&mut ui, &mut renderer, &images)?;
    assert_eq!(pixels(&mut drawn)?[24 * 80 + 48], [255; 4]);
    // Bevy accepts 32 via wgpu. An explicit Grafo request for 32 is invalid.
    ui.get(badge)?.0 = (&red).into();
    drawn.apply(&mut ui, &mut renderer, &images)?;
    renderer.textures.prepare(&renderer.context, &gpu);
    assert_eq!(pixels(&mut drawn)?[24 * 80 + 48], [0, 0, 255, 255]);
    ui.get(badge)?.0 = Paint::new().fill(Color::WHITE).foreground(
        Texture::new(&red).sampling(TextureSampling::Anisotropic { max_anisotropy: 32 }),
    );
    drawn.apply(&mut ui, &mut renderer, &images)?;
    assert_eq!(pixels(&mut drawn)?[24 * 80 + 48], [255; 4]);
    let changes = [AssetEvent::Modified { id: red.id() }];
    assert!(renderer.textures.invalidate(changes.iter()).is_empty());
    assert_eq!(nodes(&ui, badge), original);
    assert_eq!(renderer.next_shape_key, 1);
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn shared_uploads_last_until_their_final_layer_or_scene_is_removed() -> Result {
    let context = tasks::block_on(SceneContext::try_new())?;
    let cache = TextureCache::new(ImageSamplerDescriptor::nearest());
    let mut images = Assets::default();
    let base = images.add(solid([255; 4]));
    let overlay = images.add(solid([255, 0, 0, 128]));
    let mut gpu = RenderAssets::default();
    gpu_images::upload(&context, &mut images, &mut gpu)?;
    let layer = || -> Result<_> {
        let mut ui = UiScene::new(Handle::default());
        let icon = ui.add(ui.root(), Texture::new(&base))?;
        let drawn = DrawnScene::new(&context, ui.target.clone(), UVec2::splat(16))?;
        Ok((drawn, PartId::from(*ui.parts(icon)?)))
    };
    let (mut first, a) = layer()?;
    let (mut second, b) = layer()?;
    let manager = first.scene.texture_manager().clone();
    let paint = Paint::new().background(&base).foreground(overlay);
    let options = cache.paint(&mut first, &images, 0, a, &paint).paint;
    cache.prepare(&context, &gpu);
    let background = options.background_texture.texture_id.unwrap();
    let foreground = options.foreground_texture.texture_id.unwrap();
    assert_eq!(
        options.background_texture.sampling,
        TextureSampling::Nearest {
            mipmap: TextureMipmapMode::None
        }
    );
    assert!(manager.is_texture_loaded(foreground));
    let simple = Paint::from(&base);
    let updated = cache.paint(&mut first, &images, 0, a, &simple).paint;
    assert_eq!(updated.background_texture.texture_id, Some(background));
    assert!(!manager.is_texture_loaded(foreground));

    let mipmapped = Paint::from(Texture::new(&base).sampling(TextureSampling::Linear {
        mipmap: TextureMipmapMode::Linear,
    }));
    let shared = cache.paint(&mut second, &images, 1, b, &mipmapped).paint;
    assert_eq!(shared.background_texture.texture_id, Some(background));
    cache.prepare(&context, &gpu);

    // A changing minimap can feed both a nearest and a mipmapped view.
    let id = base.id();
    images.insert(id, solid([0, 255, 0, 255]))?;
    cache.invalidate([AssetEvent::Modified { id }].iter());
    assert!(manager.is_texture_loaded(background));
    let nearest = cache.paint(&mut first, &images, 0, a, &simple).paint;
    assert_eq!(nearest.background_texture.texture_id, Some(background));
    let filtered = cache.paint(&mut second, &images, 1, b, &mipmapped).paint;
    assert_eq!(filtered.background_texture.texture_id, Some(background));
    gpu_images::upload(&context, &mut images, &mut gpu)?;
    cache.prepare(&context, &gpu);
    // Once both views use the base level, the next asset update needs no mips.
    cache.paint(&mut second, &images, 1, b, &simple);
    images.insert(id, solid([0, 0, 255, 255]))?;
    cache.invalidate([AssetEvent::Modified { id }].iter());
    cache.paint(&mut first, &images, 0, a, &simple);
    cache.paint(&mut second, &images, 1, b, &simple);
    gpu_images::upload(&context, &mut images, &mut gpu)?;
    cache.prepare(&context, &gpu);
    // Requesting mips again must trigger generation for the shared image.
    cache.paint(&mut second, &images, 1, b, &mipmapped);
    assert!(cache.prepare(&context, &gpu).contains(&1));
    cache.paint(&mut first, &images, 0, a, &Color::WHITE.into());
    assert!(manager.is_texture_loaded(background));

    // Grafo keeps one pending change per distinct ID in the idle scene.
    let icons = [images.add(solid([255; 4])), images.add(solid([0; 4]))];
    let mut ids = HashSet::<u64>::default();
    for icon in icons.iter().cycle().take(8) {
        let paint = cache.paint(&mut first, &images, 0, a, &icon.into()).paint;
        ids.insert(paint.background_texture.texture_id.unwrap());
    }
    assert!(!ids.contains(&background));
    assert!(
        ids.len() <= icons.len(),
        "eight swaps used {} IDs",
        ids.len()
    );
    drop(second);
    assert!(!manager.is_texture_loaded(background));
    Ok(())
}

fn check_output(world: &World, entity: Entity, expected: [u8; 4]) -> Result {
    let mut output = world.get::<SceneOutput>(entity).unwrap().lock()?;
    assert!(output.last_view.is_none(), "the layer needs a redraw");
    assert_eq!(pixels(&mut output)?[8 * 16 + 8], expected);
    output.last_view = Some(TextureViewId::new());
    Ok(())
}

fn spawn_layer(
    world: &mut World,
    main: &mut MainWorld,
    images: &mut Assets<Image>,
    icon: &Handle<Image>,
) -> Result<(Entity, WidgetId<Texture>, Entity)> {
    let target = images.add(solid([0; 4]));
    let mut scene = UiScene::new(target);
    let image = scene.add(scene.root(), Texture::new(icon).size(16., 16.))?;
    let entity = main.spawn(scene).id();
    let output = world.spawn(MainEntity::from(entity)).id();
    main.entity_mut(entity).insert(RenderEntity::from(output));
    Ok((entity, image, output))
}

#[derive(Component)]
struct Paused;

struct BrokenPath;

impl Widget for BrokenPath {
    type Parts = ();

    fn build(&self, builder: &mut WidgetBuilder<'_>) {
        // Grafo rejects this path during tessellation. Other scenes must still update.
        let mut path = Path::builder();
        path.begin(math::point(0., 0.));
        path.line_to(math::point(4., 0.));
        path.line_to(math::point(0., 4.));
        path.close();
        let invalid = path
            .build()
            .transformed(&math::Transform::translation(f32::NAN, f32::NAN));
        builder.shape(invalid, Color::WHITE);
    }
}

#[test]
#[ignore = "requires a GPU adapter"]
fn a_scene_error_does_not_drop_image_events_for_other_scenes() -> Result {
    let mut world = World::new();
    world.insert_resource(renderer()?);
    let mut schedule = Schedule::default();
    world.init_resource::<RenderAssets<GpuImage>>();
    schedule.add_systems((extract_scenes, gpu_images::prepare).chain());
    let mut main = MainWorld::default();
    main.init_resource::<Messages<AssetEvent<Image>>>();
    let mut images = Assets::<Image>::default();
    let ready = images.add(solid([255; 4]));
    let icon = images.reserve_handle();
    let (panel, _, first) = spawn_layer(&mut world, &mut main, &mut images, &ready)?;
    let (_, _, second) = spawn_layer(&mut world, &mut main, &mut images, &icon)?;
    main.insert_resource(images);
    world.insert_resource(main);
    schedule.run(&mut world);
    check_output(&world, first, [255; 4])?;
    check_output(&world, second, [0; 4])?;

    let mut main = world.resource_mut::<MainWorld>();
    let mut ui = main.get_mut::<UiScene>(panel).unwrap();
    *ui = UiScene::new(ui.target.clone());
    let root = ui.root();
    ui.add(root, Texture::new(&ready).size(16., 16.))?;
    let failed_scene = ui.id;
    let broken = ui.add(root, BrokenPath)?;
    let id = icon.id();
    main.resource_mut::<Assets<Image>>()
        .insert(id, solid([0, 255, 0, 255]))?;
    main.write_message(AssetEvent::Added { id });
    schedule.run(&mut world);
    check_output(&world, second, [0, 255, 0, 255])?;
    let changes = [AssetEvent::Modified { id: ready.id() }];
    let affected = world
        .resource::<UiRenderer>()
        .textures
        .invalidate(changes.iter());
    assert!(!affected.contains_key(&failed_scene));
    assert!(world.get::<SceneOutput>(first).is_none());
    // Idle frames must not keep uploading the icon for the rejected panel.
    let last_update = world.resource_ref::<UiRenderer>().last_changed();
    schedule.run(&mut world);
    assert_eq!(
        world.resource_ref::<UiRenderer>().last_changed(),
        last_update
    );
    world
        .resource_mut::<MainWorld>()
        .get_mut::<UiScene>(panel)
        .unwrap()
        .remove(broken)?;
    schedule.run(&mut world);
    check_output(&world, first, [255; 4])?;
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn a_paused_scene_cannot_render_a_recycled_texture_id() -> Result {
    let mut world = World::new();
    world.insert_resource(renderer()?);
    let mut schedule = Schedule::default();
    world.init_resource::<RenderAssets<GpuImage>>();
    schedule.add_systems((extract_scenes, gpu_images::prepare).chain());
    let mut main = MainWorld::default();
    main.register_disabling_component::<Paused>();
    main.init_resource::<Messages<AssetEvent<Image>>>();
    let mut images = Assets::default();
    let icon = images.add(solid([255, 0, 0, 255]));
    let (panel, _, first) = spawn_layer(&mut world, &mut main, &mut images, &icon)?;
    let (hud, badge, second) = spawn_layer(&mut world, &mut main, &mut images, &icon)?;
    let replacement = images.add(solid([0, 255, 0, 255]));
    main.insert_resource(images);
    world.insert_resource(main);
    schedule.run(&mut world);
    check_output(&world, first, [0, 0, 255, 255])?;
    check_output(&world, second, [0, 0, 255, 255])?;

    let mut main = world.resource_mut::<MainWorld>();
    main.entity_mut(panel).insert(Paused);
    main.resource_mut::<Assets<Image>>().remove(icon.id());
    main.write_message(AssetEvent::Removed { id: icon.id() });
    *main.get_mut::<UiScene>(hud).unwrap().get(badge)? = Texture::new(replacement);
    schedule.run(&mut world);
    check_output(&world, second, [0, 255, 0, 255])?;
    assert!(world.get::<SceneOutput>(first).is_none());
    world
        .resource_mut::<MainWorld>()
        .entity_mut(panel)
        .remove::<Paused>();
    schedule.run(&mut world);
    check_output(&world, first, [0; 4])?;
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn replacing_or_taking_a_panel_releases_its_textures() -> Result {
    let mut world = World::new();
    world.insert_resource(renderer()?);
    let mut schedule = Schedule::default();
    world.init_resource::<RenderAssets<GpuImage>>();
    schedule.add_systems((extract_scenes, gpu_images::prepare).chain());
    let mut main = MainWorld::default();
    main.init_resource::<Messages<AssetEvent<Image>>>();
    let mut images = Assets::default();
    let icon = images.add(solid([255; 4]));
    let (panel, item, output) = spawn_layer(&mut world, &mut main, &mut images, &icon)?;
    let mut saved = UiScene::new(images.add(solid([0; 4])));
    main.insert_resource(images);
    world.insert_resource(main);
    schedule.run(&mut world);
    check_output(&world, output, [255; 4])?;

    let changes = [AssetEvent::Modified { id: icon.id() }];
    for expected in [[0; 4], [255; 4]] {
        let mut main = world.resource_mut::<MainWorld>();
        mem::swap(&mut *main.get_mut::<UiScene>(panel).unwrap(), &mut saved);
        schedule.run(&mut world);
        check_output(&world, output, expected)?;
        let cache = &world.resource::<UiRenderer>().textures;
        assert_eq!(
            cache.invalidate(changes.iter()).is_empty(),
            expected == [0; 4]
        );
    }
    let mut main = world.resource_mut::<MainWorld>();
    let mut scene = main.entity_mut(panel).take::<UiScene>().unwrap();
    // Bevy sync removes the target component before running the extract schedule.
    world.entity_mut(output).remove::<SceneOutput>();
    scene.remove(item)?;
    let cache = &world.resource::<UiRenderer>().textures;
    assert!(cache.invalidate(changes.iter()).is_empty());

    world
        .resource_mut::<MainWorld>()
        .entity_mut(panel)
        .insert(scene);
    schedule.run(&mut world);
    check_output(&world, output, [0; 4])?;
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn asset_events_redraw_only_layers_still_using_the_image() -> Result {
    let mut world = World::new();
    world.insert_resource(renderer()?);
    let mut schedule = Schedule::default();
    world.init_resource::<RenderAssets<GpuImage>>();
    schedule.add_systems((extract_scenes, gpu_images::prepare).chain());
    let mut main = MainWorld::default();
    main.init_resource::<Messages<AssetEvent<Image>>>();
    let mut images = Assets::<Image>::default();
    let icon = images.reserve_handle();
    let id = icon.id();
    let (panel, item, first) = spawn_layer(&mut world, &mut main, &mut images, &icon)?;
    let (hud, badge, second) = spawn_layer(&mut world, &mut main, &mut images, &icon)?;
    main.insert_resource(images);
    world.insert_resource(main);
    schedule.run(&mut world);
    check_output(&world, first, [0; 4])?;
    check_output(&world, second, [0; 4])?;

    let mut main = world.resource_mut::<MainWorld>();
    main.entity_mut(panel).insert(Disabled);
    main.resource_mut::<Assets<Image>>()
        .insert(id, solid([255, 0, 0, 255]))?;
    main.write_message(AssetEvent::Added { id });
    schedule.run(&mut world);
    check_output(&world, second, [0, 0, 255, 255])?;
    assert!(world.get::<SceneOutput>(first).is_none());
    world
        .resource_mut::<MainWorld>()
        .entity_mut(panel)
        .remove::<Disabled>();
    schedule.run(&mut world);
    check_output(&world, first, [0, 0, 255, 255])?;

    let mut main = world.resource_mut::<MainWorld>();
    main.get_mut::<UiScene>(panel).unwrap().remove(item)?;
    schedule.run(&mut world);
    check_output(&world, first, [0; 4])?;
    let mut main = world.resource_mut::<MainWorld>();
    main.resource_mut::<Assets<Image>>()
        .insert(id, solid([0, 0, 255, 255]))?;
    main.write_message(AssetEvent::Modified { id });
    schedule.run(&mut world);
    check_output(&world, second, [255, 0, 0, 255])?;
    assert!(
        world
            .get::<SceneOutput>(first)
            .unwrap()
            .lock()?
            .last_view
            .is_some()
    );

    let mut main = world.resource_mut::<MainWorld>();
    main.resource_mut::<Assets<Image>>().remove(id);
    main.write_message(AssetEvent::Removed { id });
    schedule.run(&mut world);
    check_output(&world, second, [0; 4])?;

    // Bevy keeps the old GPU image when a replacement is main-world only.
    let mut main = world.resource_mut::<MainWorld>();
    let mut cpu_only = solid([255; 4]);
    cpu_only.asset_usage = RenderAssetUsages::MAIN_WORLD;
    main.resource_mut::<Assets<Image>>().insert(id, cpu_only)?;
    main.write_message(AssetEvent::Added { id });
    schedule.run(&mut world);
    check_output(&world, second, [0; 4])?;

    // Reusing the Grafo ID must still show the new image on the retained node.
    for value in [255, 0, 128] {
        let mut main = world.resource_mut::<MainWorld>();
        let color = [value, value, value, 255];
        let replacement = main.resource_mut::<Assets<Image>>().add(solid(color));
        *main.get_mut::<UiScene>(hud).unwrap().get(badge)? = Texture::new(replacement);
        schedule.run(&mut world);
        check_output(&world, second, color)?;
    }
    // The game still owns the asset when it closes the panel and removes the icon.
    let mut main = world.resource_mut::<MainWorld>();
    let mut ui = main.get_mut::<UiScene>(hud).unwrap();
    let retained = ui.read(badge)?.image.clone();
    ui.remove(badge)?;
    main.entity_mut(hud).insert(Disabled);
    schedule.run(&mut world);
    let changes = [AssetEvent::Modified { id: retained.id() }];
    let cache = &world.resource::<UiRenderer>().textures;
    assert!(cache.invalidate(changes.iter()).is_empty());
    Ok(())
}
