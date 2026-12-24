use crate::{Align, Anchor, Widget, WidgetBuilder};
use bevy::prelude::Vec2;
use std::num::NonZeroUsize;
use thiserror::Error;

/// Placement of a widget's direct children in insertion order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ContainerLayout {
    Column {
        spacing: f32,
        align: Align,
    },
    Row {
        spacing: f32,
        align: Align,
    },
    Stack {
        align: Anchor,
    },
    Grid {
        columns: NonZeroUsize,
        spacing: Vec2,
        align: Align,
    },
}

impl Default for ContainerLayout {
    fn default() -> Self {
        Self::Column {
            spacing: 0.,
            align: Align::Start,
        }
    }
}

/// Places children left to right. Unsized children use a width of 160 pixels.
#[derive(Default)]
pub struct Row {
    spacing: f32,
    align: Align,
}

impl Row {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }

    /// Align children vertically within the padded row.
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }
}

impl Widget for Row {
    type Parts = ();

    fn container_layout(&self) -> ContainerLayout {
        ContainerLayout::Row {
            spacing: self.spacing,
            align: self.align,
        }
    }

    fn build(&self, _builder: &mut WidgetBuilder<'_>) {}
}

/// Places children top to bottom.
#[derive(Default)]
pub struct Column {
    spacing: f32,
    align: Align,
}

impl Column {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.spacing = spacing;
        self
    }

    /// Align children horizontally within the padded column.
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }
}

impl Widget for Column {
    type Parts = ();

    fn container_layout(&self) -> ContainerLayout {
        ContainerLayout::Column {
            spacing: self.spacing,
            align: self.align,
        }
    }

    fn build(&self, _builder: &mut WidgetBuilder<'_>) {}
}

/// Overlays children, with the last child on top.
#[derive(Default)]
pub struct Stack {
    align: Anchor,
}

impl Stack {
    pub fn new() -> Self {
        Self::default()
    }

    /// Align each child to the same point in the padded stack.
    pub fn align(mut self, align: Anchor) -> Self {
        self.align = align;
        self
    }
}

impl Widget for Stack {
    type Parts = ();

    fn container_layout(&self) -> ContainerLayout {
        ContainerLayout::Stack { align: self.align }
    }

    fn build(&self, _builder: &mut WidgetBuilder<'_>) {}
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("a grid requires at least one column")]
pub struct ZeroColumns;

/// Fills equal-width columns left to right. Each row ends at its lowest child edge.
/// Explicit sizes can overflow a cell. A child placed with `at` still uses one cell.
pub struct Grid {
    columns: NonZeroUsize,
    spacing: Vec2,
    align: Align,
}

impl Grid {
    pub fn new(columns: usize) -> Result<Self, ZeroColumns> {
        Ok(Self {
            columns: NonZeroUsize::new(columns).ok_or(ZeroColumns)?,
            spacing: Vec2::ZERO,
            align: Align::Start,
        })
    }

    pub fn spacing(mut self, horizontal: f32, vertical: f32) -> Self {
        self.spacing = Vec2::new(horizontal, vertical);
        self
    }

    /// Align children horizontally within their cells.
    pub fn align(mut self, align: Align) -> Self {
        self.align = align;
        self
    }
}

impl Widget for Grid {
    type Parts = ();

    fn container_layout(&self) -> ContainerLayout {
        ContainerLayout::Grid {
            columns: self.columns,
            spacing: self.spacing,
            align: self.align,
        }
    }

    fn build(&self, _builder: &mut WidgetBuilder<'_>) {}
}
