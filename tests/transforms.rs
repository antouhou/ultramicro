use bevy::prelude::{Handle, Vec2};
use ultramicro::{
    Behavior, Button, SceneError, Slider, Stack, Transform, UiScene, Widget, WidgetBuilder,
    WidgetId,
    grafo::lyon::{math, path::Path},
};

struct Slot;

impl Widget for Slot {
    type Parts = WidgetId<Button>;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        builder.add(Button::new("Use").at(16., 8.).size(64., 32.))
    }
}

#[test]
fn a_late_child_can_anchor_a_tooltip_across_parent_changes() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let hud = scene.add(scene.root(), Stack::new().at(10., 20.))?;
    let panel = scene.add(hud, Stack::new().at(40., 20.))?;
    let tooltip = scene.add(scene.root(), Stack::new())?;
    let layout = scene.position(tooltip)?;
    let zoom = Transform::new()
        .with_origin(10., 10.)
        .then_scale(2., 3.)
        .with_position_relative_to_parent(5., 6.);
    scene.set_transform(panel, zoom.clone())?;

    let slot = scene.add(panel, Slot)?;
    let button = *scene.parts(slot)?;
    let relative = scene.world_transform(button)?.position_relative_to_parent;
    assert_eq!(relative, (16., 8.));
    let top_right = |scene: &UiScene| {
        scene
            .world_transform(button)
            .map(|world| world.transform_local_point2d_to_world(64., 0.))
    };
    assert_eq!(top_right(&scene)?, (205., 50.));
    assert_eq!(scene.position(tooltip)?, layout);
    assert_eq!(scene.position(panel)?, Vec2::new(40., 20.));
    assert_eq!(scene.transform(panel)?, zoom.compose_2(&Transform::new()));

    let shrink = Transform::scale(0.5, 1.).with_position_relative_to_parent(4., 2.);
    scene.set_transform(button, shrink.clone())?;
    let anchor = top_right(&scene)?;
    assert_eq!(anchor, (149., 56.));
    scene.set_position(tooltip, anchor.into())?;
    scene.set_position(hud, Vec2::new(20., 30.))?;
    assert_eq!(top_right(&scene)?, (159., 66.));
    assert_eq!(
        scene
            .world_transform(tooltip)?
            .transform_local_point2d_to_world(0., 0.),
        anchor
    );

    scene.set_transform(panel, Transform::new())?;
    assert_eq!(top_right(&scene)?, (112., 60.));
    assert_eq!(
        scene.transform(button)?,
        shrink.compose_2(&Transform::new())
    );
    assert_eq!(scene.position(button)?, Vec2::new(16., 8.));
    scene.set_transform(button, Transform::new())?;
    let reset = scene.world_transform(button)?;
    assert_eq!(reset.position_relative_to_parent, relative);
    assert_eq!(reset.transform_local_point2d_to_world(0., 0.), (76., 58.));
    assert_eq!(
        reset,
        reset.clone().compose_2(&scene.world_transform(slot)?)
    );
    Ok(())
}

#[test]
fn rotating_a_custom_path_under_the_pointer_preserves_paint_order() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let back = scene.add(scene.root(), Button::new("Back").size(160., 100.))?;
    let panel = scene.add(scene.root(), Stack::new().at(120., 20.))?;
    let mut path = Path::builder();
    path.begin(math::point(0., 0.));
    path.line_to(math::point(40., 0.));
    path.line_to(math::point(0., 40.));
    path.close();
    let front = scene.add(
        panel,
        Button::new("Play").size(40., 40.).with_path(path.build()),
    )?;
    scene.move_pointer(Some(Vec2::new(112., 28.)));
    assert!(scene.hovered(back)?);
    scene.set_transform(panel, Transform::rotate_z_deg(90.).then_translate_z(-20.))?;
    assert!(scene.hovered(front)?);
    assert!(scene.press());
    assert_eq!(scene.release(), Some(front.into()));
    scene.set_enabled(panel, false)?;
    assert!(!scene.hovered(front)?);
    assert!(!scene.hovered(back)?);
    assert!(scene.press());
    assert_eq!(scene.release(), None);

    // Inside the rotated rectangle, outside its triangle.
    scene.move_pointer(Some(Vec2::new(88., 52.)));
    assert!(scene.hovered(back)?);
    scene.set_enabled(panel, true)?;
    scene.move_pointer(Some(Vec2::new(112., 28.)));
    scene.set_transform(panel, Transform::new())?;
    assert!(scene.hovered(back)?);
    Ok(())
}

#[test]
fn captured_slider_uses_the_current_parent_transform() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let panel = scene.add(scene.root(), Stack::new().at(100., 40.))?;
    let slider = scene.add(panel, Slider::new(0., 100.))?;
    scene.set_transform(panel, Transform::rotate_z_deg(90.))?;
    // The track runs from local x = 16 to 144.
    scene.move_pointer(Some(Vec2::new(84., 88.)));
    assert!(scene.press());
    assert!((scene.read(slider)?.value() - 25.).abs() < 0.01);
    scene.move_pointer(Some(Vec2::new(84., 120.)));
    assert!((scene.read(slider)?.value() - 50.).abs() < 0.01);

    scene.set_transform(panel, Transform::scale(1.5, 1.))?;
    scene.move_pointer(Some(Vec2::new(268., 56.)));
    assert!((scene.read(slider)?.value() - 75.).abs() < 0.01);
    scene.move_pointer(Some(Vec2::new(400., 56.)));
    assert!(!scene.hovered(slider)?);
    assert_eq!(scene.read(slider)?.value(), 100.);
    assert_eq!(scene.release(), None);
    Ok(())
}

#[derive(Default)]
struct CancellationCount(usize);

impl Behavior for CancellationCount {
    fn cancel(&mut self) {
        self.0 += 1;
    }
}

#[test]
fn collapsing_a_parent_cancels_a_press_even_after_the_cursor_leaves() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let panel = scene.add(scene.root(), Stack::new())?;
    let button = scene.add(panel, Button::new("Use"))?;
    let cancellations = scene.attach(button, CancellationCount::default())?;
    let inside = Some(Vec2::splat(24.));
    scene.move_pointer(inside);
    for leave_window in [false, true] {
        assert!(scene.press());
        if leave_window {
            scene.move_pointer(None);
        }
        scene.set_transform(panel, Transform::scale(0., 1.))?;
        scene.move_pointer(inside);
        assert!(!scene.hovered(button)?);
        scene.set_transform(panel, Transform::new())?;
        assert!(scene.hovered(button)?);
        assert_eq!(scene.release(), None);
    }
    assert_eq!(scene.read(cancellations)?.0, 2);
    assert!(!scene.get(button)?.clicked());
    Ok(())
}

#[test]
fn rejected_transforms_preserve_world_coordinates_and_capture() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let other = UiScene::new(Handle::default());
    let panel = scene.add(scene.root(), Stack::new())?;
    let button = scene.add(panel, Button::new("Use"))?;
    scene.set_transform(panel, Transform::scale(2., 2.))?;
    let world = scene.world_transform(button)?;
    scene.move_pointer(Some(Vec2::new(240., 48.)));
    assert!(scene.press());
    assert_eq!(
        scene.set_transform(panel, Transform::scale(f32::NAN, 1.)),
        Err(SceneError::InvalidTransform)
    );
    assert_eq!(scene.world_transform(button)?, world);
    assert_eq!(scene.release(), Some(button.into()));
    assert_eq!(other.transform(panel), Err(SceneError::WrongScene));
    assert_eq!(
        scene.world_transform(scene.root()),
        Err(SceneError::SceneRoot)
    );
    scene.remove(panel)?;
    assert_eq!(
        scene.set_transform(button, Transform::new()),
        Err(SceneError::WidgetRemoved)
    );
    Ok(())
}
