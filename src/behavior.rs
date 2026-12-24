use crate::{Widget, WidgetBuilder, WidgetView};
use bevy::prelude::{Rect, Vec2};
use std::{any::Any, mem};
use thiserror::Error;

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum AttachError {
    #[error("the widget belongs to another scene")]
    WrongScene,
    #[error("cannot attach a behavior to the scene root")]
    SceneRoot,
}

#[derive(Clone, Copy)]
pub enum PointerEvent {
    Press(Vec2),
    Drag(Vec2),
    Release { clicked: bool },
    Cancel,
}

/// Attach reusable input logic to a widget or delegate to it internally.
pub trait Behavior: Any + Send + Sync {
    fn press(&mut self, _position: Vec2, _bounds: Rect) {}
    fn drag(&mut self, _position: Vec2, _bounds: Rect) -> bool {
        false
    }

    fn release(&mut self, _clicked: bool) {}
    fn cancel(&mut self) {}
    fn sync(&self, _view: &mut WidgetView<'_>) {}
}

impl<B: Behavior> Widget for B {
    type Parts = ();

    fn build(&self, builder: &mut WidgetBuilder<'_>) {
        builder.enable_input();
    }

    fn input(&mut self, event: PointerEvent, bounds: Rect) -> bool {
        match event {
            PointerEvent::Press(position) => self.press(position, bounds),
            PointerEvent::Drag(position) => return self.drag(position, bounds),
            PointerEvent::Release { clicked } => self.release(clicked),
            PointerEvent::Cancel => self.cancel(),
        }
        false
    }

    fn sync(&self, _: &Self::Parts, view: &mut WidgetView<'_>) {
        Behavior::sync(self, view)
    }
}

#[derive(Default)]
pub struct Clickable {
    pending_clicks: usize,
}

impl Clickable {
    pub fn new() -> Self {
        Self::default()
    }

    /// Consume all pending clicks and report whether any occurred.
    pub fn clicked(&mut self) -> bool {
        self.take_clicks() != 0
    }

    /// Consume the number of clicks received since the previous read.
    pub fn take_clicks(&mut self) -> usize {
        mem::take(&mut self.pending_clicks)
    }
}

impl Behavior for Clickable {
    fn release(&mut self, clicked: bool) {
        if clicked {
            self.pending_clicks = self.pending_clicks.saturating_add(1);
        }
    }
}

pub struct HorizontalDrag {
    min: f32,
    max: f32,
    value: f32,
}

impl HorizontalDrag {
    pub fn new(min: f32, max: f32) -> Self {
        assert!((max - min).is_finite() && min < max);
        Self {
            min,
            max,
            value: 0_f32.clamp(min, max),
        }
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn set_value(&mut self, value: f32) -> bool {
        let value = value.clamp(self.min, self.max);
        if !value.is_finite() || self.value == value {
            return false;
        }
        self.value = value;
        true
    }

    pub fn fraction(&self) -> f32 {
        (self.value - self.min) / (self.max - self.min)
    }

    fn seek(&mut self, position: Vec2, bounds: Rect) -> bool {
        let fraction = ((position.x - bounds.min.x) / bounds.width()).clamp(0., 1.);
        self.set_value((1. - fraction) * self.min + fraction * self.max)
    }
}

impl Behavior for HorizontalDrag {
    fn press(&mut self, position: Vec2, bounds: Rect) {
        self.seek(position, bounds);
    }

    fn drag(&mut self, position: Vec2, bounds: Rect) -> bool {
        self.seek(position, bounds)
    }
}
