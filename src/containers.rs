use crate::{Widget, WidgetBuilder, WidgetLayout};
use bevy::prelude::Vec2;
use std::num::NonZeroUsize;
use thiserror::Error;

/// Placement of a widget's direct children in insertion order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ContainerLayout {
    Column {
        spacing: f32,
    },
    Row {
        spacing: f32,
    },
    Stack,
    Grid {
        columns: NonZeroUsize,
        spacing: Vec2,
    },
}

impl Default for ContainerLayout {
    fn default() -> Self {
        Self::Column { spacing: 0. }
    }
}

/// Places children left to right. Unsized children use a width of 160 pixels.
#[derive(Default)]
pub struct Row {
    layout: WidgetLayout,
    spacing: f32,
}

impl Row {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn at(mut self, x: f32, y: f32) -> Self {
        self.layout = self.layout.at(x, y);
        self
    }

    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.layout = self.layout.size(width, height);
        self
    }

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }
}

impl Widget for Row {
    type Parts = ();

    fn layout(&self) -> WidgetLayout {
        self.layout
    }

    fn container_layout(&self) -> ContainerLayout {
        ContainerLayout::Row {
            spacing: self.spacing,
        }
    }

    fn build(&self, _builder: &mut WidgetBuilder<'_>) {}
}

/// Places children top to bottom.
#[derive(Default)]
pub struct Column {
    layout: WidgetLayout,
    spacing: f32,
}

impl Column {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn at(mut self, x: f32, y: f32) -> Self {
        self.layout = self.layout.at(x, y);
        self
    }

    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.layout = self.layout.size(width, height);
        self
    }

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }
}

impl Widget for Column {
    type Parts = ();

    fn layout(&self) -> WidgetLayout {
        self.layout
    }

    fn container_layout(&self) -> ContainerLayout {
        ContainerLayout::Column {
            spacing: self.spacing,
        }
    }

    fn build(&self, _builder: &mut WidgetBuilder<'_>) {}
}

/// Overlays children at the top left, with the last child on top.
#[derive(Default)]
pub struct Stack {
    layout: WidgetLayout,
}

impl Stack {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn at(mut self, x: f32, y: f32) -> Self {
        self.layout = self.layout.at(x, y);
        self
    }

    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.layout = self.layout.size(width, height);
        self
    }
}

impl Widget for Stack {
    type Parts = ();

    fn layout(&self) -> WidgetLayout {
        self.layout
    }

    fn container_layout(&self) -> ContainerLayout {
        ContainerLayout::Stack
    }

    fn build(&self, _builder: &mut WidgetBuilder<'_>) {}
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("a grid requires at least one column")]
pub struct ZeroColumns;

/// Fills equal-width columns left to right. Each row ends at its lowest child edge.
/// Explicit sizes can overflow a cell. A child placed with `at` still uses one cell.
pub struct Grid {
    layout: WidgetLayout,
    columns: NonZeroUsize,
    spacing: Vec2,
}

impl Grid {
    pub fn new(columns: usize) -> Result<Self, ZeroColumns> {
        Ok(Self {
            layout: WidgetLayout::default(),
            columns: NonZeroUsize::new(columns).ok_or(ZeroColumns)?,
            spacing: Vec2::ZERO,
        })
    }

    pub fn at(mut self, x: f32, y: f32) -> Self {
        self.layout = self.layout.at(x, y);
        self
    }

    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.layout = self.layout.size(width, height);
        self
    }

    pub fn spacing(mut self, horizontal: f32, vertical: f32) -> Self {
        self.spacing = Vec2::new(horizontal, vertical);
        self
    }
}

impl Widget for Grid {
    type Parts = ();

    fn layout(&self) -> WidgetLayout {
        self.layout
    }

    fn container_layout(&self) -> ContainerLayout {
        ContainerLayout::Grid {
            columns: self.columns,
            spacing: self.spacing,
        }
    }

    fn build(&self, _builder: &mut WidgetBuilder<'_>) {}
}
