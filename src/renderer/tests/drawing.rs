use super::*;
use crate::{
    Anchor, Button, SceneError, ShapeId, Stack, TextId, Transform, Widget, WidgetBuilder,
    WidgetView,
};
use grafo::lyon::path::Path;

struct Swatch {
    line: Color,
}

impl Widget for Swatch {
    type Parts = ShapeId;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        builder.rect(Rect::new(4., 4., 36., 36.), Color::rgb(255, 0, 0));
        builder.rounded_rect(Rect::new(24., 4., 56., 36.), 10., Color::rgb(0, 255, 0));
        builder.circle(Vec2::new(56., 20.), 12., Color::rgb(0, 0, 255));
        builder.line(Vec2::new(12., 20.), Vec2::new(76., 20.), 4., self.line)
    }

    fn sync(&self, line: &Self::Parts, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        view.set_color(*line, self.line)
    }
}

pub(super) fn renderer() -> Result<UiRenderer> {
    Ok(UiRenderer {
        context: tasks::block_on(SceneContext::try_new())?,
        fonts: Fonts::new(),
        next_shape_key: 0,
        textures: TextureCache::default(),
    })
}

pub(super) fn pixels(drawn: &mut DrawnScene) -> Result<Vec<[u8; 4]>> {
    let size = drawn.scene.size();
    let mut pixels = vec![[0; 4]; (size.0 * size.1) as usize];
    drawn
        .scene
        .render(PixmapMut::bgra8(pixels.as_flattened_mut(), size)?)?;
    Ok(pixels)
}

struct EmptyShapes;

impl Widget for EmptyShapes {
    type Parts = ();

    fn build(&self, builder: &mut WidgetBuilder<'_>) {
        let color = Color::rgb(255, 255, 255);
        let center = Vec2::splat(16.);
        builder.rect(Rect::default(), color);
        builder.rounded_rect(builder.bounds(), f32::NAN, color);
        builder.circle(center, 0., color);
        builder.line(center, center, 4., color);
        builder.line(Vec2::ZERO, center, -1., color);
        builder.line(Vec2::NAN, center, 2., color);
    }
}

#[test]
#[ignore = "requires a GPU adapter"]
fn empty_shapes_draw_no_pixels() -> Result {
    let mut renderer = renderer()?;
    let images = Assets::default();
    let mut ui = UiScene::new(Handle::default());
    ui.add(ui.root(), EmptyShapes)?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::splat(32))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    assert!(pixels(&mut drawn)?.iter().all(|pixel| *pixel == [0; 4]));
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn shapes_overlap_in_draw_order_and_the_line_can_be_recolored() -> Result {
    let mut renderer = renderer()?;
    let images = Assets::default();
    let mut ui = UiScene::new(Handle::default());
    let swatch = ui.add(
        ui.root(),
        Swatch {
            line: Color::rgb(255, 255, 255),
        },
    )?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(80, 40))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    let original = nodes(&ui, swatch);
    let before = pixels(&mut drawn)?;
    // BGRA samples away from antialiased edges.
    assert_eq!(before[2 * 80 + 2], [0; 4]);
    assert_eq!(before[5 * 80 + 25], [0, 0, 255, 255]);
    assert_eq!(before[12 * 80 + 30], [0, 255, 0, 255]);
    assert_eq!(before[13 * 80 + 52], [255, 0, 0, 255]);
    assert_eq!(before[20 * 80 + 56], [255; 4]);
    assert_eq!(before[17 * 80 + 70], [0; 4]);
    assert_eq!(before[19 * 80 + 70], [255; 4]);
    assert_eq!(before[20 * 80 + 78], [0; 4]);

    ui.get(swatch)?.line = Color::rgb(255, 0, 0);
    drawn.apply(&mut ui, &mut renderer, &images)?;
    let after = pixels(&mut drawn)?;
    assert_eq!(after[20 * 80 + 56], [0, 0, 255, 255]);
    assert_eq!(after[13 * 80 + 52], before[13 * 80 + 52]);
    assert_eq!(nodes(&ui, swatch), original);
    assert_eq!(renderer.next_shape_key, 4);
    Ok(())
}

struct OutlinedIcon {
    image: Handle<Image>,
    path: Option<Path>,
}

impl Widget for OutlinedIcon {
    type Parts = (ShapeId, ShapeId);

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        let fill = builder.rect(Rect::new(0., 4., 16., 20.), &self.image);
        let border = builder.line(Vec2::ZERO, Vec2::ZERO, 4., Color::rgb(255, 0, 0));
        (fill, border)
    }

    fn sync(
        &self,
        (fill, border): &Self::Parts,
        view: &mut WidgetView<'_>,
    ) -> Result<(), SceneError> {
        for id in [*fill, *border] {
            if let Some(path) = &self.path {
                view.set_shape(id, path.clone())?;
            } else {
                view.set_offset(id, Vec2::new(8., 0.))?;
            }
        }
        Ok(())
    }
}

#[test]
#[ignore = "requires a GPU adapter"]
fn replacing_cached_paths_preserves_stroke_texture_and_transform() -> Result {
    let mut renderer = renderer()?;
    let mut images = Assets::default();
    let image = images.add(Image::default());
    let mut gpu = RenderAssets::default();
    gpu_images::upload(&renderer.context, &mut images, &mut gpu)?;
    let mut ui = UiScene::new(Handle::default());
    let icon = ui.add(ui.root(), OutlinedIcon { image, path: None })?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(64, 24))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    renderer.textures.prepare(&renderer.context, &gpu);
    let original = nodes(&ui, icon);
    assert_eq!(pixels(&mut drawn)?[12 * 64 + 16], [255; 4]);

    let path = crate::rounded_rect(Rect::new(24., 4., 40., 20.), 4.);
    ui.get(icon)?.path = Some(Path::new());
    ui.get(icon)?.path = Some(path.clone());
    assert_eq!(ui.pending_updates, [icon.node.index]);
    drawn.apply(&mut ui, &mut renderer, &images)?;
    let changed = pixels(&mut drawn)?;
    assert_eq!(changed[12 * 64 + 16], [0; 4]);
    assert_eq!(changed[12 * 64 + 29], [0; 4]);
    assert_eq!(changed[12 * 64 + 31], [0, 0, 255, 255]);
    assert_eq!(changed[12 * 64 + 40], [255; 4]);

    ui.get(icon)?.path = Some(Path::new());
    drawn.apply(&mut ui, &mut renderer, &images)?;
    assert!(pixels(&mut drawn)?.iter().all(|pixel| *pixel == [0; 4]));
    ui.get(icon)?.path = Some(path);
    drawn.apply(&mut ui, &mut renderer, &images)?;
    assert_eq!(pixels(&mut drawn)?, changed);
    assert_eq!(nodes(&ui, icon), original);
    assert_eq!(renderer.next_shape_key, 2);
    assert_eq!(drawn.texture_bindings.len(), 1);
    ui.remove(icon)?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    assert!(drawn.shape_keys.is_empty());
    assert!(drawn.texture_bindings.is_empty());
    Ok(())
}

#[derive(Default)]
struct Badge {
    transform: Transform,
}

impl Widget for Badge {
    type Parts = (ShapeId, TextId);

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        let badge = builder.rect(Rect::new(8., 8., 24., 24.), Color::rgb(255, 0, 0));
        let caption = builder.text(Rect::new(32., 8., 80., 32.), "HI");
        (badge, caption)
    }

    fn sync(
        &self,
        (badge, caption): &Self::Parts,
        view: &mut WidgetView<'_>,
    ) -> Result<(), SceneError> {
        view.set_transform(*badge, self.transform.clone())?;
        view.set_transform(*caption, self.transform.clone())
    }
}

#[test]
#[ignore = "requires a GPU adapter"]
fn scaling_parts_preserves_text_layout_and_cached_nodes() -> Result {
    let mut renderer = renderer()?;
    let images = Assets::default();
    let mut ui = UiScene::new(Handle::default());
    let badge = ui.add(ui.root(), Badge::default())?;
    ui.set_position(badge, Vec2::new(16., 12.))?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(160, 64))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    let original = nodes(&ui, badge);
    let before = pixels(&mut drawn)?;
    assert_eq!(before[22 * 160 + 26], [0, 0, 255, 255]);

    let transform = Transform::new()
        .with_origin(8., 8.)
        .then_scale(2., 0.5)
        .with_position_relative_to_parent(4., 8.);
    ui.get(badge)?.transform = transform.clone();
    assert!(!caption(&ui, badge).needs_shape);
    drawn.apply(&mut ui, &mut renderer, &images)?;
    let after = pixels(&mut drawn)?;
    // Quadrilateral at (28, 28)..(60, 36), glyphs centered near (124, 34).
    assert_eq!(after[22 * 160 + 26], [0; 4]);
    assert_eq!(after[30 * 160 + 56], [0, 0, 255, 255]);
    assert_eq!(after[38 * 160 + 36], [0; 4]);
    let mut ink = after
        .iter()
        .enumerate()
        .filter(|(_, pixel)| pixel[0] > 64)
        .map(|(index, _)| (index % 160, index / 160))
        .peekable();
    assert!(ink.peek().is_some());
    assert!(ink.all(|(x, y)| (99..149).contains(&x) && (27..41).contains(&y)));

    ui.get(badge)?.transform = transform;
    assert!(ui.pending_updates.is_empty());
    ui.get(badge)?.transform = Transform::scale(0., 1.);
    drawn.apply(&mut ui, &mut renderer, &images)?;
    assert!(pixels(&mut drawn)?.iter().all(|pixel| *pixel == [0; 4]));
    ui.get(badge)?.transform = Transform::new();
    drawn.apply(&mut ui, &mut renderer, &images)?;
    assert_eq!(pixels(&mut drawn)?, before);
    assert_eq!(nodes(&ui, badge), original);
    assert_eq!(renderer.next_shape_key, 1);
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn perspective_and_pivot_stay_local_when_a_widget_moves() -> Result {
    let mut renderer = renderer()?;
    let images = Assets::default();
    let mut ui = UiScene::new(Handle::default());
    let transform = Transform::new()
        .with_origin(16., 16.)
        .with_parent_container_perspective(300., 16., 16.)
        .then_rotate_y_deg(55.)
        .then_rotate_z_deg(20.);
    let badge = ui.add(
        ui.root(),
        Badge {
            transform: transform.clone(),
        },
    )?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(192, 128))?;
    let projected = transform.compose_2(&Transform::new());
    for offset in [Vec2::ZERO, Vec2::new(80., 24.)] {
        ui.set_position(badge, offset)?;
        drawn.apply(&mut ui, &mut renderer, &images)?;
        let image = pixels(&mut drawn)?;
        let point = |x, y| {
            let (x, y) = projected.transform_local_point2d_to_world(x, y);
            image[(y + offset.y) as usize * 192 + (x + offset.x) as usize]
        };
        assert_eq!(point(16., 16.), [0, 0, 255, 255]);
        assert_eq!(point(16., 9.5), [0, 0, 255, 255]);
        assert_eq!(point(4., 16.), [0; 4]);
    }
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn nested_transforms_move_cached_parts_and_text_without_rebuilding() -> Result {
    let mut renderer = renderer()?;
    let images = Assets::default();
    let mut ui = UiScene::new(Handle::default());
    let panel = ui.add(ui.root(), Stack::new().at(16., 8.))?;
    let badge = ui.add(
        panel,
        Badge {
            transform: Transform::new().then_translate_x(6.),
        },
    )?;
    ui.set_position(badge, Vec2::splat(4.))?;
    let sibling = ui.add(ui.root(), Badge::default())?;
    ui.set_position(sibling, Vec2::new(12., 64.))?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(304, 112))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    let original = nodes(&ui, badge);
    let before = pixels(&mut drawn)?;
    assert_eq!(before[24 * 304 + 40], [0, 0, 255, 255]);

    let zoom = Transform::scale(1.5, 2.).with_position_relative_to_parent(4., 4.);
    ui.set_transform(panel, zoom.clone())?;
    let inherited = &ui.nodes[badge.node.index].visual;
    assert!(inherited.local_transform.is_none());
    assert!(inherited.world_transform.is_some());
    assert!(
        ui.nodes[sibling.node.index]
            .visual
            .world_transform
            .is_none()
    );
    ui.set_transform(badge, Transform::scale(2., 1.))?;
    assert_eq!(ui.pending_updates, [badge.node.index]);
    assert!(!caption(&ui, badge).needs_shape);
    drawn.apply(&mut ui, &mut renderer, &images)?;
    let after = pixels(&mut drawn)?;
    // The transformed red rect spans (68, 36)..(116, 68), with text centered at (212, 60).
    assert_eq!(after[24 * 304 + 40], [0; 4]);
    assert_eq!(after[40 * 304 + 70], [0, 0, 255, 255]);
    assert_eq!(after[66 * 304 + 114], [0, 0, 255, 255]);
    assert_eq!(after[66 * 304 + 118], [0; 4]);
    let (rows, _) = after.as_chunks::<304>();
    assert!(
        rows[46..74]
            .iter()
            .any(|row| row[190..234].iter().any(|pixel| pixel[0] > 128))
    );
    assert_eq!(&after[80 * 304..], &before[80 * 304..]);
    ui.set_transform(panel, zoom)?;
    assert!(ui.pending_updates.is_empty());

    ui.set_visible(panel, false)?;
    ui.set_transform(badge, Transform::new())?;
    ui.set_transform(panel, Transform::new())?;
    for index in [panel.node.index, badge.node.index] {
        let visual = &ui.nodes[index].visual;
        assert!(visual.local_transform.is_none());
        assert!(visual.world_transform.is_none());
    }
    drawn.apply(&mut ui, &mut renderer, &images)?;
    assert_eq!(pixels(&mut drawn)?[24 * 304 + 40], [0; 4]);
    ui.set_visible(panel, true)?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    assert_eq!(pixels(&mut drawn)?, before);
    assert_eq!(nodes(&ui, badge), original);
    assert_eq!(renderer.next_shape_key, 2);
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn resizing_moves_the_cached_button_and_its_hit_region_together() -> Result {
    let mut renderer = renderer()?;
    let images = Assets::default();
    let mut ui = UiScene::new(Handle::default());
    ui.set_viewport_size(Vec2::new(160., 64.))?;
    let panel = ui.add(
        ui.root(),
        Stack::new()
            .padding(8.)
            .size(80., 48.)
            .anchor(Anchor::TopRight, -8., 8.),
    )?;
    let button = ui.add(panel, Button::new("").size(64., 32.))?;
    ui.set_transform(panel, Transform::scale(0.5, 1.))?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(160, 64))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    let original = nodes(&ui, button);
    assert_eq!(pixels(&mut drawn)?[32 * 160 + 92][3], 255);

    ui.set_viewport_size(Vec2::new(256., 64.))?;
    drawn.scene.resize((256, 64));
    drawn.apply(&mut ui, &mut renderer, &images)?;
    let image = pixels(&mut drawn)?;
    assert_eq!(nodes(&ui, button), original);
    for (x, inside) in [(92, false), (188, true), (220, false)] {
        assert_eq!(image[32 * 256 + x][3] > 128, inside);
        ui.move_pointer(Some(Vec2::new(x as f32, 32.)));
        assert_eq!(ui.hovered(button)?, inside);
    }
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn tilted_button_hit_region_matches_the_rendered_shape() -> Result {
    let mut renderer = renderer()?;
    let images = Assets::default();
    let mut ui = UiScene::new(Handle::default());
    let panel = ui.add(ui.root(), Stack::new().at(80., 40.))?;
    let button = ui.add(panel, Button::new("").at(16., 8.).size(80., 40.))?;
    let tilt = Transform::new()
        .with_origin(56., 28.)
        .then_rotate_y_deg(55.)
        .then_rotate_z_deg(30.)
        .with_parent_container_perspective(400., 136., 68.);
    ui.set_transform(panel, tilt.clone())?;
    let expected = tilt
        .with_position_relative_to_parent(80., 40.)
        .compose_2(&Transform::new());
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(256, 160))?;
    drawn.apply(&mut ui, &mut renderer, &images)?;
    let image = pixels(&mut drawn)?;
    for (x, y, inside) in [
        (56., 28., true),
        (30., 18., true),
        (106., 28., false),
        (56., 0., false),
    ] {
        let (x, y) = expected.transform_local_point2d_to_world(x, y);
        assert_eq!(image[y as usize * 256 + x as usize][3] > 128, inside);
        ui.move_pointer(Some(Vec2::new(x, y)));
        assert_eq!(ui.hovered(button)?, inside);
    }
    Ok(())
}
