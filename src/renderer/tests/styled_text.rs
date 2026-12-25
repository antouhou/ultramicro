use super::*;
use crate::{Align, ImageFit, TextOverflow, TextStyle, TextWrap, Texture, Transform};
use bevy::{
    ecs::entity_disabling::Disabled,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    text::{DEFAULT_FONT_DATA, Font},
};
use drawing::{pixels, renderer};
use grafo::cosmic_text::{FontSystem, fontdb};

fn test_font() -> (Fonts, Handle<Font>) {
    let mut fonts = Fonts::new();
    let mut assets = Assets::default();
    let font = assets.add(Font::from_bytes(DEFAULT_FONT_DATA.to_vec()));
    fonts.update(&assets, [].iter());
    (fonts, font)
}

#[test]
fn ellipsis_appears_on_the_last_line_that_fits() -> Result {
    let (mut fonts, font) = test_font();
    let mut ui = UiScene::new(Handle::default());
    let style = TextStyle::new()
        .font(font)
        .font_size(16.)
        .line_height(1.5)
        .overflow(TextOverflow::Ellipsis);
    let long = "Long inventory item ".repeat(10);
    let with_header = format!("Header\n{long}");
    for (text, wrap, lines) in [
        (long.as_str(), TextWrap::None, 1),
        (long.as_str(), TextWrap::WordOrCharacter, 2),
        (with_header.as_str(), TextWrap::WordOrCharacter, 2),
        ("Header\nOne\nTwo", TextWrap::WordOrCharacter, 2),
    ] {
        let caption = style.clone().wrap(wrap).text(text);
        let id = ui.add(ui.root(), Label::new(caption).size(120., 48.))?;
        let Drawing::Text(label) = &mut ui.nodes[id.node.index].visual.parts[0].drawing else {
            unreachable!()
        };
        label.shape(&mut fonts);
        let runs: Vec<_> = label.buffer.layout_runs().collect();
        assert_eq!(runs.len(), lines);
        assert_eq!(label.text, text);
        let run = runs.last().unwrap();
        let last = run.glyphs.last().unwrap();
        // Cosmic Text maps the ellipsis to the position of the first omitted byte.
        assert!(
            last.start == last.end || run.text.ends_with('\u{2026}'),
            "missing ellipsis for {text}"
        );
    }
    Ok(())
}

#[test]
fn mixed_direction_paragraphs_keep_the_original_caption() -> Result {
    let (mut fonts, font) = test_font();
    let mut ui = UiScene::new(Handle::default());
    ui.set_default_text_style(ui.root(), &TextStyle::new().font(font))?;
    let text = "English\u{2029}\u{05d0}";
    let id = ui.add(ui.root(), Label::new(text).size(120., 48.))?;
    let Drawing::Text(label) = &mut ui.nodes[id.node.index].visual.parts[0].drawing else {
        unreachable!()
    };
    label.shape(&mut fonts);
    assert_eq!(label.buffer.lines.len(), 2);
    assert_eq!(label.text, text);
    assert_eq!(ui.get(id)?.text(), text);
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn replacing_inherited_text_paint_keeps_glyphs_and_releases_the_image() -> Result {
    let mut renderer = renderer()?;
    let mut images = Assets::default();
    let red = images.add(Image::new_fill(
        Extent3d::default(),
        TextureDimension::D2,
        &[255, 0, 0, 255],
        TextureFormat::Rgba8UnormSrgb,
        default(),
    ));
    let mut gpu = RenderAssets::default();
    gpu_images::upload(&renderer.context, &mut images, &mut gpu)?;
    let mut ui = UiScene::new(Handle::default());
    let texture = Texture::new(&red).fit(ImageFit::Stretch);
    ui.set_default_text_style(ui.root(), &TextStyle::new().paint(texture))?;
    let heading = TextStyle::new().font_size(28.);
    let title = ui.add(ui.root(), Label::new(heading.text("PLAY")).size(128., 48.))?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(128, 48))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    renderer.textures.prepare(&renderer.context, &gpu);
    let original = nodes(&ui, title);
    let before = pixels(&mut drawn)?;
    assert!(before.iter().any(|&[_, _, r, _]| r > 200));

    ui.set_default_text_style(ui.root(), &TextStyle::new().color(Color::rgb(0, 255, 0)))?;
    assert!(!caption(&ui, title).needs_shape);
    drawn.apply(&mut ui, &mut renderer, &images)?;
    let after = pixels(&mut drawn)?;
    assert!(after.iter().any(|&[_, g, _, _]| g > 200));
    for (first, second) in before.iter().zip(&after) {
        assert_eq!(first[3], second[3]);
        assert_eq!((first[1], second[2]), (0, 0));
    }
    assert_eq!(nodes(&ui, title), original);
    let events = [AssetEvent::Modified { id: red.id() }];
    assert!(renderer.textures.invalidate(events.iter()).is_empty());
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn vertical_alignment_positions_the_entire_text_block_before_clipping() -> Result {
    let mut renderer = renderer()?;
    let images = Assets::default();
    let mut ui = UiScene::new(Handle::default());
    let style = TextStyle::new().font_size(16.).line_height(1.5);
    let title = ui.add(ui.root(), Label::new(style.text("A\nB\nC")).size(48., 24.))?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(48, 24))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    for (align, visible) in [(Align::End, "C"), (Align::Center, "B"), (Align::Start, "A")] {
        ui.get(title)?
            .set_text_style(&style.clone().vertical_align(align));
        assert!(!caption(&ui, title).needs_shape);
        drawn.apply(&mut ui, &mut renderer, &images)?;
        let clipped = pixels(&mut drawn)?;
        ui.get(title)?.set_text(visible);
        drawn.apply(&mut ui, &mut renderer, &images)?;
        let single = pixels(&mut drawn)?;
        assert!(single.iter().any(|pixel| pixel[3] > 128));
        assert!(clipped == single, "expected {visible} for {align:?}");
        ui.get(title)?.set_text("A\nB\nC");
        drawn.apply(&mut ui, &mut renderer, &images)?;
    }
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn an_unwrapped_caption_clips_in_widget_space_even_after_rotation() -> Result {
    let mut renderer = renderer()?;
    let images = Assets::default();
    let mut ui = UiScene::new(Handle::default());
    let style = TextStyle::new()
        .align(Align::Start)
        .font_size(24.)
        .wrap(TextWrap::None)
        .overflow(TextOverflow::Clip);
    let title = ui.add(
        ui.root(),
        Label::new(style.text("MMMMMMMMMMMM"))
            .size(64., 32.)
            .at(48., 64.),
    )?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::splat(160))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    let original = nodes(&ui, title);
    let check_ink = |output: &[[u8; 4]], bounds: Rect| {
        let mut count = 0;
        for (i, pixel) in output.iter().enumerate() {
            if pixel[3] > 64 {
                count += 1;
                let point = Vec2::new((i % 160) as f32, (i / 160) as f32);
                assert!(bounds.contains(point), "glyph outside clip at {point}");
            }
        }
        assert!(count > 0);
    };
    check_ink(&pixels(&mut drawn)?, Rect::new(48., 64., 112., 96.));
    ui.set_transform(
        title,
        Transform::new()
            .with_origin(32., 16.)
            .then_rotate_z_deg(90.),
    )?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    check_ink(&pixels(&mut drawn)?, Rect::new(64., 48., 96., 112.));
    assert_eq!(nodes(&ui, title), original);
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn a_late_font_replaces_the_fallback_on_an_unchanged_label() -> Result {
    check_late_font(renderer()?)
}

#[test]
#[ignore = "requires a GPU adapter"]
fn a_label_waits_for_its_first_font_and_clears_when_the_last_is_removed() -> Result {
    let mut renderer = renderer()?;
    renderer.fonts.system =
        FontSystem::new_with_locale_and_db("en-US".into(), fontdb::Database::new());
    check_late_font(renderer)
}

fn check_late_font(renderer: UiRenderer) -> Result {
    let has_fallback = !renderer.fonts.system.db().is_empty();
    let mut world = World::new();
    world.insert_resource(renderer);
    let mut schedule = Schedule::default();
    schedule.add_systems(extract_scenes);
    let mut main = MainWorld::default();
    main.init_resource::<Messages<AssetEvent<Image>>>();
    main.init_resource::<Messages<AssetEvent<Font>>>();
    main.init_resource::<Assets<Font>>();
    let mut images = Assets::default();
    let target = images.add(Image::new_target_texture(
        180,
        48,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    main.insert_resource(images);
    let handle = main.resource::<Assets<Font>>().reserve_handle();
    let id = handle.id();
    let mut ui = UiScene::new(target);
    ui.set_default_text_style(ui.root(), &TextStyle::new().font(handle).font_size(24.))?;
    let label = ui.add(ui.root(), Label::new("I WWW 123").size(180., 48.))?;
    let owner = main.spawn(ui).id();
    let entity = world.spawn(MainEntity::from(owner)).id();
    main.entity_mut(owner).insert(RenderEntity::from(entity));
    world.insert_resource(main);
    schedule.run(&mut world);

    let current_nodes = |world: &World| {
        nodes(
            world.resource::<MainWorld>().get::<UiScene>(owner).unwrap(),
            label,
        )
    };
    let original = current_nodes(&world);
    let output = world.get::<SceneOutput>(entity).unwrap().clone();
    let before = pixels(&mut *output.lock()?)?;
    assert_eq!(before.iter().any(|pixel| pixel[3] > 0), has_fallback);
    let mut main = world.resource_mut::<MainWorld>();
    main.resource_mut::<Assets<Font>>()
        .insert(id, Font::from_bytes(DEFAULT_FONT_DATA.to_vec()))?;
    main.write_message(AssetEvent::Added { id });
    schedule.run(&mut world);
    let loaded = pixels(&mut *output.lock()?)?;
    assert!(loaded != before, "font arrival did not update the label");
    assert!(loaded.iter().any(|p| p[3] > 128));
    assert_eq!(current_nodes(&world), original);

    let mut main = world.resource_mut::<MainWorld>();
    main.resource_mut::<Assets<Font>>().remove(id);
    main.write_message(AssetEvent::Removed { id });
    schedule.run(&mut world);
    assert!(
        pixels(&mut *output.lock()?)? == before,
        "font removal left stale glyphs"
    );
    assert_eq!(current_nodes(&world), original);

    // The font event has already been consumed by the time the menu reopens.
    let mut main = world.resource_mut::<MainWorld>();
    main.entity_mut(owner).insert(Disabled);
    main.resource_mut::<Assets<Font>>()
        .insert(id, Font::from_bytes(DEFAULT_FONT_DATA.to_vec()))?;
    main.write_message(AssetEvent::Added { id });
    schedule.run(&mut world);
    assert!(world.get::<SceneOutput>(entity).is_none());
    world
        .resource_mut::<MainWorld>()
        .entity_mut(owner)
        .remove::<Disabled>();
    schedule.run(&mut world);
    let resumed = world.get::<SceneOutput>(entity).unwrap();
    assert!(pixels(&mut *resumed.lock()?)? == loaded);
    assert_eq!(current_nodes(&world), original);
    Ok(())
}
