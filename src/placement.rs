use crate::{Widget, WidgetLayout};
use bevy::prelude::Vec2;

/// Cross-axis placement of a child in a row, column or grid cell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Start,
    Center,
    End,
}

impl Align {
    pub(super) fn offset(self, remaining: f32) -> f32 {
        match self {
            Self::Start => 0.,
            Self::Center => remaining * 0.5,
            Self::End => remaining,
        }
    }
}

/// A point shared by a child and its parent's content rectangle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Anchor {
    #[default]
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    Center,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl Anchor {
    pub(super) fn offset(self, remaining: Vec2) -> Vec2 {
        let x = match self {
            Self::TopLeft | Self::CenterLeft | Self::BottomLeft => 0.,
            Self::TopCenter | Self::Center | Self::BottomCenter => remaining.x * 0.5,
            Self::TopRight | Self::CenterRight | Self::BottomRight => remaining.x,
        };
        let y = match self {
            Self::TopLeft | Self::TopCenter | Self::TopRight => 0.,
            Self::CenterLeft | Self::Center | Self::CenterRight => remaining.y * 0.5,
            Self::BottomLeft | Self::BottomCenter | Self::BottomRight => remaining.y,
        };
        Vec2::new(x, y)
    }
}

/// Insets for placing children, in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Padding {
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Padding {
    pub fn symmetric(horizontal: f32, vertical: f32) -> Self {
        Self {
            left: horizontal,
            right: horizontal,
            top: vertical,
            bottom: vertical,
        }
    }
}

impl From<f32> for Padding {
    fn from(value: f32) -> Self {
        Self::symmetric(value, value)
    }
}

/// A widget with placement overrides, consumed when added to a parent.
pub struct Placed<W> {
    pub(super) widget: W,
    pub(super) layout: WidgetLayout,
}

impl<W: Widget> From<W> for Placed<W> {
    fn from(widget: W) -> Self {
        Self {
            layout: widget.layout(),
            widget,
        }
    }
}

impl<W> Placed<W> {
    pub fn at(mut self, x: f32, y: f32) -> Self {
        self.layout = self.layout.at(x, y);
        self
    }

    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.layout = self.layout.size(width, height);
        self
    }

    pub fn anchor(mut self, anchor: Anchor, x: f32, y: f32) -> Self {
        self.layout = self.layout.anchor(anchor, x, y);
        self
    }

    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.layout = self.layout.padding(padding);
        self
    }
}
