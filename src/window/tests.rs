use super::*;
use crate::{Anchor, Button, Card, Slider, Widget, WidgetId};
use bevy::{
    ecs::system::RunSystemOnce,
    input::{ButtonState, mouse::MouseButtonInput},
    math::DVec2,
    window::{WindowEvent, WindowFocused},
};

mod animation;
mod navigation;

#[derive(Component)]
struct Controls {
    left: WidgetId<Button>,
    right: WidgetId<Button>,
    close: WidgetId<Button>,
}

fn spawn_controls(mut ui: WindowUi) {
    ui.spawn(|scene| {
        Ok(Controls {
            left: scene.add_button(Rect::new(24., 24., 184., 72.), "Left"),
            right: scene.add_button(Rect::new(224., 24., 384., 72.), "Right"),
            close: scene.add(
                scene.root(),
                Button::new("Close").anchor(Anchor::TopRight, -24., 24.),
            )?,
        })
    })
    .unwrap();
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
    assert!(scene.hovered(controls.right).unwrap());
    assert_eq!(
        scene.position(controls.close).unwrap(),
        Vec2::new(776., 24.)
    );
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
    assert!(scene.hovered(controls.left).unwrap());
    assert_eq!(
        scene.position(controls.close).unwrap(),
        Vec2::new(536., 24.)
    );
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
    let zoom = scene.add(scene.root(), Slider::new(-10., 10.)).unwrap();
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
        assert_eq!(scene.read(zoom).unwrap().value(), 0.);
        assert_eq!(scene.pointer, Some(center));
        assert_eq!(scene.scale_factor, 1.);
    }
    scene.set_scale_factor(2.);
    scene.move_pointer(Some(Vec2::new(112., 16.)));
    assert_eq!(scene.read(zoom).unwrap().value(), 5.);
}

// Headless tests supply the visibility and size normally computed in PostUpdate.
fn show_layers(world: &mut World) {
    let mut layers =
        world.query_filtered::<(&mut InheritedVisibility, &mut ComputedNode), With<UiScene>>();
    for (mut visibility, mut node) in layers.iter_mut(world) {
        *visibility = InheritedVisibility::VISIBLE;
        node.size = Vec2::new(960., 720.);
    }
}

fn input_app() -> (App, Entity) {
    let mut app = App::new();
    app.init_resource::<Assets<Image>>()
        .init_resource::<Assets<SceneTexture>>()
        .init_resource::<ButtonInput<MouseButton>>()
        .add_message::<WindowEvent>()
        .add_systems(Startup, spawn_controls);
    app.init_resource::<Time<Real>>();
    super::install_input(&mut app);
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    app.update();
    show_layers(app.world_mut());
    (app, window)
}

fn move_to(app: &mut App, window: Entity, x: f32) {
    app.world_mut()
        .write_message(WindowEvent::CursorMoved(CursorMoved {
            window,
            position: Vec2::new(x, 48.),
            delta: None,
        }));
}

fn button(app: &mut App, window: Entity, state: ButtonState) {
    app.world_mut()
        .write_message(WindowEvent::MouseButtonInput(MouseButtonInput {
            window,
            button: MouseButton::Left,
            state,
        }));
}

#[test]
fn anchored_buttons_receive_clicks_in_resize_and_scale_event_order() {
    let (mut app, window) = input_app();
    let mut query = app.world_mut().query::<(&mut UiScene, &Controls)>();
    let width = app.world().get::<Window>(window).unwrap().width();
    let (scene, controls) = query.single(app.world()).unwrap();
    assert_eq!(scene.position(controls.close).unwrap().x, width - 184.);
    move_to(&mut app, window, width - 80.);
    button(&mut app, window, ButtonState::Pressed);
    button(&mut app, window, ButtonState::Released);

    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .resolution
        .set_physical_resolution(800, 600);
    app.world_mut()
        .write_message(WindowEvent::WindowResized(WindowResized {
            window,
            width: 800.,
            height: 600.,
        }));
    move_to(&mut app, window, 720.);
    button(&mut app, window, ButtonState::Pressed);
    button(&mut app, window, ButtonState::Released);

    app.world_mut()
        .get_mut::<Window>(window)
        .unwrap()
        .resolution
        .set_scale_factor(1.25);
    app.world_mut()
        .write_message(WindowEvent::WindowScaleFactorChanged(
            WindowScaleFactorChanged {
                window,
                scale_factor: 1.25,
            },
        ));
    move_to(&mut app, window, 520.);
    button(&mut app, window, ButtonState::Pressed);
    button(&mut app, window, ButtonState::Released);
    app.update();

    let (mut scene, controls) = query.single_mut(app.world_mut()).unwrap();
    assert_eq!(scene.get(controls.close).unwrap().take_clicks(), 3);
}

#[test]
fn combined_resolution_and_scale_override_use_the_reported_logical_size() {
    let (mut app, window) = input_app();
    let mut primary = app.world_mut().get_mut::<Window>(window).unwrap();
    primary.resolution.set_scale_factor_override(Some(2.));
    primary.resolution.set_physical_resolution(1440, 1080);
    let size = primary.size();
    // Bevy reports the new logical size before the override when the resize is synchronous.
    app.world_mut()
        .write_message(WindowEvent::WindowResized(WindowResized {
            window,
            width: size.x,
            height: size.y,
        }));
    app.world_mut()
        .write_message(WindowEvent::WindowScaleFactorChanged(
            WindowScaleFactorChanged {
                window,
                scale_factor: 2.,
            },
        ));
    move_to(&mut app, window, 620.);
    button(&mut app, window, ButtonState::Pressed);
    button(&mut app, window, ButtonState::Released);
    app.update();

    let mut query = app.world_mut().query::<(&mut UiScene, &Controls)>();
    let (mut scene, controls) = query.single_mut(app.world_mut()).unwrap();
    assert!(scene.get(controls.close).unwrap().clicked());
    assert_eq!(
        scene.position(controls.close).unwrap(),
        Vec2::new(536., 24.)
    );
}

#[test]
fn routes_ordered_clicks_once_and_consumes_only_the_last_ui_press() {
    let (mut app, window) = input_app();
    let other = app.world_mut().spawn(Window::default()).id();
    move_to(&mut app, window, 80.);
    move_to(&mut app, other, 300.);
    for _ in 0..2 {
        button(&mut app, window, ButtonState::Pressed);
        button(&mut app, window, ButtonState::Released);
    }
    move_to(&mut app, window, 500.);
    button(&mut app, window, ButtonState::Pressed);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();
    let mut query = app.world_mut().query::<(&mut UiScene, &Controls)>();
    let (mut scene, controls) = query.single_mut(app.world_mut()).unwrap();
    assert_eq!(scene.get(controls.left).unwrap().take_clicks(), 2);
    assert!(!scene.get(controls.right).unwrap().clicked());
    assert!(
        app.world()
            .resource::<ButtonInput<MouseButton>>()
            .just_pressed(MouseButton::Left)
    );
    move_to(&mut app, window, 300.);
    button(&mut app, window, ButtonState::Released);
    button(&mut app, window, ButtonState::Pressed);
    app.update();
    assert!(
        !app.world()
            .resource::<ButtonInput<MouseButton>>()
            .just_pressed(MouseButton::Left)
    );
    let (mut scene, controls) = query.single_mut(app.world_mut()).unwrap();
    assert!(!scene.get(controls.right).unwrap().clicked());
}

#[test]
fn routes_scale_leave_and_focus_loss_in_order() {
    let (mut app, window) = input_app();
    move_to(&mut app, window, 260.);
    app.world_mut()
        .write_message(WindowEvent::WindowScaleFactorChanged(
            WindowScaleFactorChanged {
                window,
                scale_factor: 1.5,
            },
        ));
    button(&mut app, window, ButtonState::Pressed);
    app.world_mut()
        .write_message(WindowEvent::CursorLeft(CursorLeft { window }));
    button(&mut app, window, ButtonState::Released);
    move_to(&mut app, window, 80.);
    button(&mut app, window, ButtonState::Pressed);
    app.world_mut()
        .write_message(WindowEvent::WindowFocused(WindowFocused {
            window,
            focused: false,
        }));
    button(&mut app, window, ButtonState::Released);
    app.update();
    let mut query = app.world_mut().query::<(&mut UiScene, &Controls)>();
    let (mut scene, controls) = query.single_mut(app.world_mut()).unwrap();
    assert_eq!(scene.scale_factor, 1.5);
    assert!(!scene.get(controls.left).unwrap().clicked());
    assert!(!scene.get(controls.right).unwrap().clicked());
}

#[derive(Component)]
struct Overlay(WidgetId<Slider>);

fn spawn_overlay(mut ui: WindowUi) {
    ui.spawn(|scene| {
        let card = scene.add(scene.root(), Card::new().at(24., 32.).size(160., 32.))?;
        Ok(Overlay(scene.add(card, Slider::new(-10., 10.))?))
    })
    .unwrap();
}

#[test]
fn disabled_overlay_blocks_gameplay_and_hidden_overlay_passes_through() {
    let (mut app, window) = input_app();
    app.world_mut().run_system_once(spawn_overlay).unwrap();
    show_layers(app.world_mut());
    let mut overlays = app.world_mut().query::<(Entity, &Overlay)>();
    let (overlay, slider) = overlays
        .single(app.world())
        .map(|(entity, overlay)| (entity, overlay.0))
        .unwrap();
    app.world_mut()
        .entity_mut(overlay)
        .insert(ComputedStackIndex(1));
    app.world_mut()
        .get_mut::<UiScene>(overlay)
        .unwrap()
        .set_enabled(slider, false)
        .unwrap();
    let mut buttons = app.world_mut().query::<(&mut UiScene, &Controls)>();
    move_to(&mut app, window, 64.);
    button(&mut app, window, ButtonState::Pressed);
    button(&mut app, window, ButtonState::Released);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();
    assert!(
        !app.world()
            .resource::<ButtonInput<MouseButton>>()
            .just_pressed(MouseButton::Left)
    );
    let scene = app.world().get::<UiScene>(overlay).unwrap();
    assert!(!scene.hovered(slider).unwrap());
    assert_eq!(scene.read(slider).unwrap().value(), 0.);
    let (mut scene, controls) = buttons.single_mut(app.world_mut()).unwrap();
    assert!(!scene.get(controls.left).unwrap().clicked());
    scene.set_enabled(controls.right, false).unwrap();
    assert!(!scene.hovered(controls.left).unwrap());
    scene.set_scale_factor(1.25);
    assert!(!scene.hovered(controls.left).unwrap());
    scene.set_scale_factor(1.);
    app.world_mut()
        .get_mut::<UiScene>(overlay)
        .unwrap()
        .set_visible(slider, false)
        .unwrap();
    app.update();
    let (scene, controls) = buttons.single(app.world()).unwrap();
    assert!(scene.hovered(controls.left).unwrap());
    button(&mut app, window, ButtonState::Pressed);
    button(&mut app, window, ButtonState::Released);
    app.update();
    let (mut scene, controls) = buttons.single_mut(app.world_mut()).unwrap();
    assert!(scene.get(controls.left).unwrap().clicked());
}

#[test]
fn topmost_hit_captures_across_layers_and_visibility_changes_restore_hover() {
    let (mut app, window) = input_app();
    app.world_mut().run_system_once(spawn_overlay).unwrap();
    show_layers(app.world_mut());
    let mut layers = app.world_mut().query::<(Entity, &Overlay)>();
    let (overlay, slider) = layers
        .single(app.world())
        .map(|(entity, overlay)| (entity, overlay.0))
        .unwrap();
    app.world_mut()
        .entity_mut(overlay)
        .insert(ComputedStackIndex(1));
    let mut buttons = app.world_mut().query::<(&mut UiScene, &Controls)>();

    move_to(&mut app, window, 104.);
    button(&mut app, window, ButtonState::Pressed);
    app.update();
    let (scene, controls) = buttons.single(app.world()).unwrap();
    assert!(!scene.hovered(controls.left).unwrap());
    assert!(
        app.world()
            .get::<UiScene>(overlay)
            .unwrap()
            .hovered(slider)
            .unwrap()
    );

    move_to(&mut app, window, 300.);
    button(&mut app, window, ButtonState::Released);
    app.update();
    let (mut scene, controls) = buttons.single_mut(app.world_mut()).unwrap();
    assert!(scene.hovered(controls.right).unwrap());
    assert!(!scene.get(controls.right).unwrap().clicked());
    assert_eq!(
        app.world()
            .get::<UiScene>(overlay)
            .unwrap()
            .read(slider)
            .unwrap()
            .value(),
        10.
    );

    move_to(&mut app, window, 104.);
    button(&mut app, window, ButtonState::Pressed);
    app.update();
    app.world_mut()
        .entity_mut(overlay)
        .insert(Visibility::Hidden);
    app.update();
    let (scene, controls) = buttons.single(app.world()).unwrap();
    assert!(scene.hovered(controls.left).unwrap());
    assert!(
        app.world()
            .get::<UiScene>(overlay)
            .unwrap()
            .pressed
            .is_none()
    );
    app.world_mut()
        .entity_mut(overlay)
        .insert(Visibility::Visible);
    app.update();
    assert!(
        app.world()
            .get::<UiScene>(overlay)
            .unwrap()
            .hovered(slider)
            .unwrap()
    );
    app.world_mut().despawn(overlay);
    app.update();
    let (scene, controls) = buttons.single(app.world()).unwrap();
    assert!(scene.hovered(controls.left).unwrap());
}

#[test]
fn offscreen_scenes_keep_manual_input_and_idle_motion_does_not_dirty_window_ui() {
    let (mut app, window) = input_app();
    let mut manual = UiScene::new(Handle::default());
    let id = manual.add_button(Rect::new(0., 0., 160., 60.), "Offscreen");
    let offscreen = app.world_mut().spawn(manual).id();
    move_to(&mut app, window, 80.);
    button(&mut app, window, ButtonState::Pressed);
    button(&mut app, window, ButtonState::Released);
    app.update();
    let mut manual = app.world_mut().get_mut::<UiScene>(offscreen).unwrap();
    assert!(!manual.hovered(id).unwrap());
    assert!(!manual.get(id).unwrap().clicked());
    let mut changed = app
        .world_mut()
        .query_filtered::<Entity, (With<Controls>, Changed<UiScene>)>();
    app.world_mut().clear_trackers();
    move_to(&mut app, window, 81.);
    app.world_mut().run_schedule(PreUpdate);
    assert!(changed.iter(app.world()).next().is_none());
    let mut query = app.world_mut().query_filtered::<&UiScene, With<Controls>>();
    let scene = query.single(app.world()).unwrap();
    assert_eq!(scene.pointer, Some(Vec2::new(81., 48.)));
}

#[test]
fn inherited_visibility_and_empty_layout_block_input_without_pointer_motion() {
    let (mut app, window) = input_app();
    move_to(&mut app, window, 80.);
    app.update();
    let mut query = app.world_mut().query::<(Entity, &UiScene, &Controls)>();
    let (layer, scene, controls) = query.single(app.world()).unwrap();
    let left = controls.left;
    assert!(scene.hovered(left).unwrap());
    app.world_mut()
        .entity_mut(layer)
        .insert(InheritedVisibility::HIDDEN);
    app.update();
    assert!(
        !app.world()
            .get::<UiScene>(layer)
            .unwrap()
            .hovered(left)
            .unwrap()
    );
    button(&mut app, window, ButtonState::Pressed);
    button(&mut app, window, ButtonState::Released);
    app.update();
    assert!(
        !app.world_mut()
            .get_mut::<UiScene>(layer)
            .unwrap()
            .get(left)
            .unwrap()
            .clicked()
    );
    app.world_mut()
        .entity_mut(layer)
        .insert(InheritedVisibility::VISIBLE);
    app.update();
    assert!(
        app.world()
            .get::<UiScene>(layer)
            .unwrap()
            .hovered(left)
            .unwrap()
    );
    app.world_mut().get_mut::<ComputedNode>(layer).unwrap().size = Vec2::ZERO;
    app.update();
    assert!(
        !app.world()
            .get::<UiScene>(layer)
            .unwrap()
            .hovered(left)
            .unwrap()
    );
}

#[test]
fn later_press_in_another_window_remains_available_to_gameplay() {
    let (mut app, primary) = input_app();
    let other = app.world_mut().spawn(Window::default()).id();
    move_to(&mut app, primary, 80.);
    button(&mut app, primary, ButtonState::Pressed);
    button(&mut app, primary, ButtonState::Released);
    button(&mut app, other, ButtonState::Pressed);
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();

    assert!(
        app.world()
            .resource::<ButtonInput<MouseButton>>()
            .just_pressed(MouseButton::Left)
    );
    let mut query = app.world_mut().query::<(&mut UiScene, &Controls)>();
    let (mut scene, controls) = query.single_mut(app.world_mut()).unwrap();
    assert_eq!(scene.get(controls.left).unwrap().take_clicks(), 1);
    assert!(scene.pressed.is_none());
}

#[test]
fn failed_controls_leave_no_window_layer_or_render_assets() {
    let (mut app, _) = input_app();
    let world = app.world_mut();
    let images = world.resource::<Assets<Image>>().len();
    let materials = world.resource::<Assets<SceneTexture>>().len();
    let mut layers = world.query::<&UiScene>();
    let count = layers.iter(world).count();
    world
        .run_system_once(|mut ui: WindowUi| {
            let foreign = UiScene::new(Handle::default());
            let result = ui.spawn(|scene| {
                scene.add(foreign.root(), Card::new())?;
                Ok(())
            });
            assert!(result.is_err());
        })
        .unwrap();
    assert_eq!(layers.iter(world).count(), count);
    assert_eq!(world.resource::<Assets<Image>>().len(), images);
    assert_eq!(world.resource::<Assets<SceneTexture>>().len(), materials);
}
