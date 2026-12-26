use super::*;
use crate::{NavigationAction, SceneError};
use bevy::input::{
    InputPlugin,
    gamepad::{
        GamepadConnection, GamepadConnectionEvent, RawGamepadAxisChangedEvent,
        RawGamepadButtonChangedEvent, RawGamepadEvent,
    },
    keyboard::{Key, KeyboardInput},
};
use std::time::Duration;

struct Menu {
    app: App,
    window: Entity,
    panel: Entity,
    left: WidgetId<Button>,
    right: WidgetId<Button>,
    volume: WidgetId<Slider>,
}

impl Menu {
    fn new() -> Result<Self, SceneError> {
        let mut app = App::new();
        app.add_plugins(InputPlugin)
            .init_resource::<Time<Real>>()
            .init_resource::<Assets<Image>>()
            .init_resource::<Assets<SceneTexture>>()
            .add_message::<WindowEvent>()
            .add_systems(Startup, spawn_controls);
        install_input(&mut app);
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        app.update();
        show_layers(app.world_mut());
        let mut query = app.world_mut().query::<(Entity, &mut UiScene, &Controls)>();
        let (panel, mut scene, controls) = query.single_mut(app.world_mut()).unwrap();
        let (left, right) = (controls.left, controls.right);
        let root = scene.root();
        let volume = scene.add(
            root,
            Slider::new(0., 100.).step(5.).at(424., 24.).size(160., 48.),
        )?;
        scene.focus(left)?;
        Ok(Self {
            app,
            window,
            panel,
            left,
            right,
            volume,
        })
    }

    fn scene(&mut self) -> Mut<'_, UiScene> {
        self.app.world_mut().get_mut(self.panel).unwrap()
    }

    fn key(&mut self, key_code: KeyCode, state: ButtonState, repeat: bool) {
        let logical_key = match key_code {
            KeyCode::ArrowRight => Key::ArrowRight,
            KeyCode::Escape => Key::Escape,
            KeyCode::Space => Key::Space,
            _ => Key::Enter,
        };
        let event = KeyboardInput {
            key_code,
            logical_key,
            state,
            repeat,
            text: None,
            window: self.window,
        };
        self.app.world_mut().write_message(event.clone());
        self.app
            .world_mut()
            .write_message(WindowEvent::KeyboardInput(event));
    }

    fn advance(&mut self, ms: u64) {
        self.app
            .world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(ms));
        self.app.update();
    }

    fn button(&mut self, pad: Entity, button: GamepadButton, value: f32) {
        self.app.world_mut().write_message(RawGamepadEvent::Button(
            RawGamepadButtonChangedEvent::new(pad, button, value),
        ));
    }

    fn stick(&mut self, pad: Entity, x: f32) {
        self.app
            .world_mut()
            .write_message(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(
                pad,
                GamepadAxis::LeftStickX,
                x,
            )));
    }
}

#[test]
fn keyboard_preserves_action_order_ignores_os_repeats_and_allows_manual_input()
-> Result<(), SceneError> {
    let mut menu = Menu::new()?;
    let (left, right) = (menu.left, menu.right);
    menu.key(KeyCode::ArrowRight, ButtonState::Pressed, false);
    menu.key(KeyCode::Enter, ButtonState::Pressed, false);
    menu.key(KeyCode::Enter, ButtonState::Pressed, true);
    menu.key(KeyCode::Escape, ButtonState::Pressed, false);
    menu.app.update();
    assert_eq!(menu.scene().get(left)?.take_clicks(), 0);
    assert_eq!(menu.scene().get(right)?.take_clicks(), 1);
    assert!(menu.scene().take_cancel());
    let keys = menu.app.world().resource::<ButtonInput<KeyCode>>();
    assert!(!keys.just_pressed(KeyCode::Enter));
    assert!(
        !menu
            .app
            .world()
            .resource::<ButtonInput<Key>>()
            .just_pressed(Key::Enter)
    );

    menu.scene().set_automatic_navigation(false);
    menu.key(KeyCode::Space, ButtonState::Pressed, false);
    menu.app.update();
    assert!(
        menu.app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::Space)
    );
    assert!(!menu.scene().get(right)?.clicked());
    assert!(menu.scene().navigate(NavigationAction::Activate));
    assert!(menu.scene().get(right)?.clicked());
    Ok(())
}

#[test]
fn keyboard_input_obeys_the_order_of_window_focus_events() -> Result<(), SceneError> {
    let mut menu = Menu::new()?;
    let left = menu.left;
    for focused in [false, true] {
        menu.app
            .world_mut()
            .get_mut::<Window>(menu.window)
            .unwrap()
            .focused = focused;
        menu.key(KeyCode::Enter, ButtonState::Pressed, false);
        menu.key(KeyCode::Enter, ButtonState::Released, false);
        menu.app
            .world_mut()
            .write_message(WindowEvent::WindowFocused(WindowFocused {
                window: menu.window,
                focused,
            }));
        menu.app.update();
        assert_eq!(menu.scene().get(left)?.clicked(), !focused);
    }
    Ok(())
}

#[test]
fn repeat_moves_through_buttons_but_requires_a_fresh_press_to_adjust() -> Result<(), SceneError> {
    let mut menu = Menu::new()?;
    let (right, volume) = (menu.right, menu.volume);
    menu.key(KeyCode::ArrowRight, ButtonState::Pressed, false);
    menu.app.update();
    menu.advance(150);
    assert!(menu.scene().focused(right)?);
    menu.advance(300);
    assert!(menu.scene().focused(volume)?);
    menu.advance(500);
    assert_eq!(menu.scene().read(volume)?.value(), 0.);

    menu.key(KeyCode::ArrowRight, ButtonState::Released, false);
    menu.key(KeyCode::ArrowRight, ButtonState::Pressed, false);
    menu.app.update();
    menu.advance(400);
    menu.advance(100);
    assert_eq!(menu.scene().read(volume)?.value(), 15.);
    menu.app
        .world_mut()
        .write_message(WindowEvent::WindowFocused(WindowFocused {
            window: menu.window,
            focused: false,
        }));
    menu.advance(500);
    menu.advance(500);
    assert_eq!(menu.scene().read(volume)?.value(), 15.);
    Ok(())
}

#[test]
fn held_direction_can_pass_a_slider_that_requires_activation() -> Result<(), SceneError> {
    let mut menu = Menu::new()?;
    let (right, volume) = (menu.right, menu.volume);
    let root = menu.scene().root();
    menu.scene().set_position(volume, Vec2::new(624., 24.))?;
    let gated = menu.scene().add(
        root,
        Slider::new(0., 100.)
            .require_activation()
            .at(424., 24.)
            .size(160., 48.),
    )?;
    menu.scene().focus(right)?;
    menu.key(KeyCode::ArrowRight, ButtonState::Pressed, false);
    menu.app.update();
    assert!(menu.scene().focused(gated)?);
    menu.advance(400);
    assert!(menu.scene().focused(volume)?);
    assert_eq!(menu.scene().read(gated)?.value(), 0.);
    Ok(())
}

#[test]
fn gamepad_uses_digital_transitions_and_leaves_shoulders_to_the_game() -> Result<(), SceneError> {
    let mut menu = Menu::new()?;
    let pad = menu.app.world_mut().spawn(Gamepad::default()).id();
    let right = menu.right;
    menu.button(pad, GamepadButton::DPadRight, 1.);
    menu.button(pad, GamepadButton::South, 0.9);
    menu.button(pad, GamepadButton::South, 1.);
    menu.button(pad, GamepadButton::RightTrigger, 1.);
    menu.button(pad, GamepadButton::East, 1.);
    menu.app.update();
    assert_eq!(menu.scene().get(right)?.take_clicks(), 1);
    assert!(menu.scene().take_cancel());
    let gamepad = menu.app.world().get::<Gamepad>(pad).unwrap();
    assert!(!gamepad.just_pressed(GamepadButton::South));
    assert!(gamepad.just_pressed(GamepadButton::RightTrigger));
    menu.button(pad, GamepadButton::South, 0.);
    menu.button(pad, GamepadButton::South, 1.);
    menu.app.update();
    assert!(menu.scene().get(right)?.clicked());
    Ok(())
}

#[test]
fn stick_hysteresis_and_disconnect_end_repeat_without_drift() -> Result<(), SceneError> {
    let mut menu = Menu::new()?;
    let pad = menu.app.world_mut().spawn(Gamepad::default()).id();
    let volume = menu.volume;
    menu.scene().focus(volume)?;
    menu.stick(pad, 0.25);
    menu.app.update();
    assert_eq!(menu.scene().read(volume)?.value(), 0.);
    for x in [0.8, 0.5, 0.75] {
        menu.stick(pad, x);
        menu.app.update();
    }
    assert_eq!(menu.scene().read(volume)?.value(), 5.);
    menu.advance(400);
    assert_eq!(menu.scene().read(volume)?.value(), 10.);
    menu.stick(pad, 0.);
    menu.advance(500);
    assert_eq!(menu.scene().read(volume)?.value(), 10.);
    menu.stick(pad, -0.9);
    menu.app.update();
    let disconnect = GamepadConnectionEvent::new(pad, GamepadConnection::Disconnected);
    menu.app.world_mut().write_message(disconnect.clone());
    menu.app
        .world_mut()
        .write_message(RawGamepadEvent::Connection(disconnect));
    menu.advance(500);
    assert_eq!(menu.scene().read(volume)?.value(), 5.);
    Ok(())
}

#[test]
fn only_the_top_visible_focused_layer_receives_navigation() -> Result<(), SceneError> {
    let mut menu = Menu::new()?;
    let left = menu.left;
    menu.app.world_mut().run_system_once(spawn_overlay).unwrap();
    show_layers(menu.app.world_mut());
    let mut overlay = menu.app.world_mut().query::<(Entity, &Overlay)>();
    let (top, slider) = overlay
        .single(menu.app.world())
        .map(|(id, overlay)| (id, overlay.0))
        .unwrap();
    menu.app
        .world_mut()
        .entity_mut(top)
        .insert(ComputedStackIndex(3));
    menu.app
        .world_mut()
        .get_mut::<UiScene>(top)
        .unwrap()
        .focus(slider)?;
    menu.key(KeyCode::Enter, ButtonState::Pressed, false);
    menu.app.update();
    assert!(!menu.scene().get(left)?.clicked());
    menu.app
        .world_mut()
        .entity_mut(top)
        .insert(Visibility::Hidden);
    menu.key(KeyCode::Enter, ButtonState::Released, false);
    menu.key(KeyCode::Enter, ButtonState::Pressed, false);
    menu.app.update();
    assert!(menu.scene().get(left)?.clicked());
    menu.scene().clear_focus();
    menu.key(KeyCode::Space, ButtonState::Pressed, false);
    menu.app.update();
    assert!(
        menu.app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::Space)
    );
    Ok(())
}
