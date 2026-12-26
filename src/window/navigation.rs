use super::{WindowLayers, is_visible};
use crate::{Direction, NavigationAction, NodeId};
use bevy::{
    ecs::system::SystemParam,
    input::{
        gamepad::GamepadEvent,
        keyboard::{Key, KeyboardInput},
    },
    platform::collections::{HashMap, HashSet},
    prelude::*,
};
use std::time::Duration;

const REPEAT_DELAY: Duration = Duration::from_millis(380);
const REPEAT_INTERVAL: Duration = Duration::from_millis(90);

fn key_action(key: KeyCode) -> Option<NavigationAction> {
    Some(match key {
        KeyCode::ArrowUp => NavigationAction::Move(Direction::Up),
        KeyCode::ArrowDown => NavigationAction::Move(Direction::Down),
        KeyCode::ArrowLeft => NavigationAction::Move(Direction::Left),
        KeyCode::ArrowRight => NavigationAction::Move(Direction::Right),
        KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Space => NavigationAction::Activate,
        KeyCode::Escape => NavigationAction::Cancel,
        _ => return None,
    })
}

fn button_action(button: GamepadButton) -> Option<NavigationAction> {
    Some(match button {
        GamepadButton::DPadUp => NavigationAction::Move(Direction::Up),
        GamepadButton::DPadDown => NavigationAction::Move(Direction::Down),
        GamepadButton::DPadLeft => NavigationAction::Move(Direction::Left),
        GamepadButton::DPadRight => NavigationAction::Move(Direction::Right),
        GamepadButton::South => NavigationAction::Activate,
        GamepadButton::East => NavigationAction::Cancel,
        _ => return None,
    })
}

#[derive(Default)]
struct Pad {
    pressed: HashSet<GamepadButton>,
    stick: Vec2,
    direction: Option<Direction>,
}

impl Pad {
    fn stick_direction(&self) -> Option<Direction> {
        let Vec2 { x, y } = self.stick;
        // Latch the chosen axis until it crosses the lower release threshold.
        if let Some(direction) = self.direction {
            let strength = match direction {
                Direction::Left => -x,
                Direction::Right => x,
                Direction::Up => y,
                Direction::Down => -y,
            };
            if strength > 0.35 {
                return Some(direction);
            }
        }
        if x.abs().max(y.abs()) < 0.55 {
            None
        } else if x.abs() > y.abs() {
            Some(if x > 0. {
                Direction::Right
            } else {
                Direction::Left
            })
        } else {
            Some(if y > 0. {
                Direction::Up
            } else {
                Direction::Down
            })
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Key(KeyCode),
    Button(Entity, GamepadButton),
    Stick(Entity),
}

struct HeldDirection {
    source: Source,
    direction: Direction,
    target: NodeId,
    next: Duration,
}

#[derive(Default)]
struct Navigation {
    held: Option<HeldDirection>,
}

impl Navigation {
    fn release(&mut self, source: Source) {
        if self.held.as_ref().is_some_and(|held| held.source == source) {
            self.held = None;
        }
    }

    fn send(
        &mut self,
        layers: &mut WindowLayers,
        source: Source,
        action: NavigationAction,
        now: Duration,
        repeat_target: Option<NodeId>,
    ) -> bool {
        self.held = None;
        let Some((_, mut scene, ..)) = layers
            .iter_mut()
            .filter(|(_, scene, _, visibility)| {
                scene.focused_widget().is_some() && is_visible(*visibility)
            })
            .max_by_key(|(entity, _, stack, _)| (stack.0, *entity))
        else {
            return false;
        };
        let previous = scene.focused_widget();
        if !scene.automatic_navigation || (repeat_target.is_some() && previous != repeat_target) {
            return false;
        }
        let handled = scene.navigate(action);
        if handled
            && let NavigationAction::Move(direction) = action
            && let Some(target) = scene.focused_widget()
        {
            // A held arrow may cross several buttons, but must not start editing a slider.
            if previous != Some(target)
                && matches!(direction, Direction::Left | Direction::Right)
                && scene.nodes[target.index].fresh_horizontal_press
            {
                return true;
            }
            let delay = if repeat_target.is_some() {
                REPEAT_INTERVAL
            } else {
                REPEAT_DELAY
            };
            self.held = Some(HeldDirection {
                source,
                direction,
                target,
                next: now + delay,
            });
        }
        handled
    }
}

#[derive(SystemParam)]
pub(super) struct NavigationInput<'w, 's> {
    time: Option<Res<'w, Time<Real>>>,
    key_codes: Option<ResMut<'w, ButtonInput<KeyCode>>>,
    logical_keys: Option<ResMut<'w, ButtonInput<Key>>>,
    events: Option<MessageReader<'w, 's, GamepadEvent>>,
    gamepads: Query<'w, 's, &'static mut Gamepad>,
    pads: Local<'s, HashMap<Entity, Pad>>,
    navigation: Local<'s, Navigation>,
}

impl NavigationInput<'_, '_> {
    pub(super) fn stop_repeat(&mut self) {
        self.navigation.held = None;
    }

    pub(super) fn keyboard(&mut self, layers: &mut WindowLayers, event: &KeyboardInput) {
        let Some(action) = key_action(event.key_code) else {
            return;
        };
        let source = Source::Key(event.key_code);
        if !event.state.is_pressed() {
            self.navigation.release(source);
        } else if !event.repeat {
            let now = self
                .time
                .as_ref()
                .map_or(Duration::ZERO, |time| time.elapsed());
            if self.navigation.send(layers, source, action, now, None) {
                if let Some(keys) = &mut self.key_codes {
                    keys.clear_just_pressed(event.key_code);
                }
                if let Some(keys) = &mut self.logical_keys {
                    keys.clear_just_pressed(event.logical_key.clone());
                }
            }
        }
    }

    pub(super) fn finish(&mut self, layers: &mut WindowLayers, focused: bool) {
        let now = self
            .time
            .as_ref()
            .map_or(Duration::ZERO, |time| time.elapsed());
        let nav = &mut *self.navigation;
        if !focused {
            nav.held = None;
        }
        for event in self.events.iter_mut().flat_map(|reader| reader.read()) {
            match event {
                GamepadEvent::Connection(event) => {
                    self.pads.remove(&event.gamepad);
                    if nav.held.as_ref().is_some_and(|held| {
                        matches!(held.source,
                        Source::Stick(id) | Source::Button(id, _) if id == event.gamepad)
                    }) {
                        nav.held = None;
                    }
                }
                GamepadEvent::Button(event) => {
                    let Some(action) = button_action(event.button) else {
                        continue;
                    };
                    let pad = self.pads.entry(event.entity).or_default();
                    let source = Source::Button(event.entity, event.button);
                    // Analog pressure changes can emit several events for one press.
                    if !event.state.is_pressed() {
                        pad.pressed.remove(&event.button);
                        nav.release(source);
                    } else if pad.pressed.insert(event.button)
                        && focused
                        && nav.send(layers, source, action, now, None)
                        && let Ok(mut gamepad) = self.gamepads.get_mut(event.entity)
                    {
                        gamepad.digital_mut().clear_just_pressed(event.button);
                    }
                }
                GamepadEvent::Axis(event) => {
                    let pad = self.pads.entry(event.entity).or_default();
                    match event.axis {
                        GamepadAxis::LeftStickX => pad.stick.x = event.value,
                        GamepadAxis::LeftStickY => pad.stick.y = event.value,
                        _ => continue,
                    }
                    let direction = pad.stick_direction();
                    if direction == pad.direction {
                        continue;
                    }
                    pad.direction = direction;
                    let source = Source::Stick(event.entity);
                    nav.release(source);
                    if focused && let Some(direction) = direction {
                        nav.send(layers, source, NavigationAction::Move(direction), now, None);
                    }
                }
            }
        }
        if let Some(held) = nav.held.take_if(|held| now >= held.next) {
            nav.send(
                layers,
                held.source,
                NavigationAction::Move(held.direction),
                now,
                Some(held.target),
            );
        }
    }
}
