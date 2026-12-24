use super::*;
use crate::{Button, Slider, WidgetId};
use bevy::math::DVec2;

#[derive(Component)]
struct Controls {
    left: WidgetId<Button>,
    right: WidgetId<Button>,
}

fn spawn_controls(mut ui: WindowUi) {
    ui.spawn(|scene| Controls {
        left: scene.add_button(Rect::new(24., 24., 184., 72.), "Left"),
        right: scene.add_button(Rect::new(224., 24., 384., 72.), "Right"),
    });
}

#[test]
fn buttons_share_one_window_target_across_resize_and_scale_changes() {
    let mut app = App::new();
    app.init_resource::<Assets<Image>>()
        .init_resource::<Assets<SceneTexture>>()
        .add_systems(Startup, spawn_controls)
        .add_systems(PostUpdate, resize);
    let mut window = Window::default();
    window.resolution.set_physical_resolution(960, 720);
    window.set_physical_cursor_position(Some(DVec2::new(260., 60.)));
    let window = app.world_mut().spawn((window, PrimaryWindow)).id();
    app.update();

    let mut query = app
        .world_mut()
        .query::<(&UiScene, &MaterialNode<SceneTexture>, &Node, &Controls)>();
    let (scene, material, node, controls) = query.single(app.world()).unwrap();
    assert!(scene.hovered(controls.right));
    let target = scene.target.id();
    let material_id = material.0.id();
    assert_eq!((node.width, node.height), (percent(100), percent(100)));
    assert_eq!(
        app.world()
            .resource::<Assets<Image>>()
            .get(target)
            .unwrap()
            .size(),
        UVec2::new(960, 720)
    );

    let mut resized = app.world_mut().get_mut::<Window>(window).unwrap();
    resized.resolution.set_scale_factor_override(Some(2.));
    resized.resolution.set_physical_resolution(1440, 1080);
    app.update();

    let (scene, material, _, controls) = query.single(app.world()).unwrap();
    assert_eq!(scene.target.id(), target);
    assert_eq!(material.0.id(), material_id);
    assert_eq!(scene.scale_factor, 2.);
    assert!(scene.hovered(controls.left));
    let images = app.world().resource::<Assets<Image>>();
    let materials = app.world().resource::<Assets<SceneTexture>>();
    assert_eq!(images.len(), 1);
    assert_eq!(materials.len(), 1);
    assert_eq!(materials.get(material_id).unwrap().image.id(), target);
    assert_eq!(images.get(target).unwrap().size(), UVec2::new(1440, 1080));
}

#[test]
fn resize_does_not_apply_later_pointer_motion_before_a_press() {
    let mut app = App::new();
    app.init_resource::<Assets<Image>>()
        .init_resource::<Assets<SceneTexture>>()
        .add_systems(Startup, spawn_controls)
        .add_systems(PostUpdate, resize);
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    app.update();
    let mut resized = app.world_mut().get_mut::<Window>(window).unwrap();
    resized.resolution.set_physical_resolution(720, 540);
    let inside = Vec2::new(80., 45.);
    resized.set_cursor_position(Some(inside));
    app.update();
    let mut query = app.world_mut().query::<&mut UiScene>();
    let mut scene = query.single_mut(app.world_mut()).unwrap();
    assert!(!scene.press());
    scene.move_pointer(Some(inside));
    assert_eq!(scene.release(), None);
}

#[test]
fn invalid_scale_during_capture_preserves_the_pointer_and_drag() {
    let mut scene = UiScene::new(Handle::default());
    let zoom = scene.add(scene.root(), Slider::new(-10., 10.));
    let center = Vec2::new(80., 16.);
    scene.move_pointer(Some(center));
    assert!(scene.press());
    for scale in [
        0.,
        -1.,
        f64::INFINITY,
        f64::NAN,
        1e40,
        f64::MAX,
        f64::MIN_POSITIVE,
    ] {
        scene.set_scale_factor(scale);
        assert_eq!(scene.read(zoom).value(), 0.);
        assert_eq!(scene.pointer, Some(center));
        assert_eq!(scene.scale_factor, 1.);
    }
    scene.set_scale_factor(2.);
    scene.move_pointer(Some(Vec2::new(112., 16.)));
    assert_eq!(scene.read(zoom).value(), 5.);
}
