use crate::{
    ContainerLayout, NodeId, PointerEvent, UiId, UiMut, UiScene, Widget, WidgetId, WidgetNode,
};
use bevy::prelude::{Rect, Vec2};
use grafo::{
    Color,
    cosmic_text::{Buffer, Metrics},
    lyon::path::Path,
};
use std::any::Any;

#[derive(Clone, Copy, Default)]
pub struct WidgetLayout {
    offset: Option<Vec2>,
    size: Option<Vec2>,
}

impl WidgetLayout {
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = Some(Vec2::new(width, height));
        self
    }

    pub fn at(mut self, x: f32, y: f32) -> Self {
        self.offset = Some(Vec2::new(x, y));
        self
    }

    fn resolve(self, offset: Vec2, width: f32) -> (Vec2, Vec2) {
        (
            self.offset.unwrap_or(offset),
            self.size.unwrap_or(Vec2::new(width, 32.)),
        )
    }
}

#[derive(Default)]
pub(super) struct ChildPlacement {
    container_layout: ContainerLayout,
    next: f32,
    grid_column: usize,
    row_bottom: f32,
}

impl ChildPlacement {
    pub(super) fn new(container_layout: ContainerLayout) -> Self {
        Self {
            container_layout,
            ..Self::default()
        }
    }

    pub(super) fn place(&mut self, parent: Rect, layout: WidgetLayout) -> Rect {
        let width = if parent.width() > 0. {
            parent.width()
        } else {
            160.
        };
        let (offset, size) = match self.container_layout {
            ContainerLayout::Column { spacing } => {
                let (offset, size) = layout.resolve(Vec2::new(0., self.next), width);
                self.next = self.next.max(offset.y + size.y + spacing);
                (offset, size)
            }
            ContainerLayout::Row { spacing } => {
                let (offset, size) = layout.resolve(Vec2::new(self.next, 0.), 160.);
                self.next = self.next.max(offset.x + size.x + spacing);
                (offset, size)
            }
            ContainerLayout::Stack => layout.resolve(Vec2::ZERO, width),
            ContainerLayout::Grid { columns, spacing } => {
                let gaps = (columns.get() - 1) as f32 * spacing.x;
                let cell_width = (parent.width() - gaps).max(0.) / columns.get() as f32;
                let x = self.grid_column as f32 * (cell_width + spacing.x);
                let (offset, size) = layout.resolve(Vec2::new(x, self.next), cell_width);
                self.row_bottom = self.row_bottom.max(offset.y + size.y);
                self.grid_column += 1;
                if self.grid_column == columns.get() {
                    self.grid_column = 0;
                    self.next = self.row_bottom + spacing.y;
                    self.row_bottom = self.next;
                }
                (offset, size)
            }
        };
        let min = parent.min + offset;
        Rect::from_corners(min, min + size)
    }
}

pub(crate) struct Caption {
    pub text: String,
    pub bounds: Rect,
    pub buffer: Buffer,
}

pub(crate) enum Drawing {
    Shape {
        path: Path,
        color: Color,
        offset: Vec2,
        key: Option<u64>,
    },
    Text(Box<Caption>),
}

pub(crate) struct VisualPart {
    pub drawing: Drawing,
    pub node: Option<usize>,
    pub is_dirty: bool,
}

pub(crate) struct Visual {
    pub bounds: Rect,
    pub path: Option<Path>,
    pub accepts_input: bool,
    pub root: Option<usize>,
    pub parts: Vec<VisualPart>,
    pub is_queued: bool,
}

impl Visual {
    pub fn new(bounds: Rect) -> Self {
        Self {
            bounds,
            path: None,
            accepts_input: false,
            root: None,
            parts: Vec::new(),
            is_queued: false,
        }
    }
}

#[derive(Clone, Copy)]
pub struct ShapeId {
    owner: NodeId,
    slot: usize,
}
#[derive(Clone, Copy)]
pub struct TextId {
    owner: NodeId,
    slot: usize,
}

/// Construction is synchronous. Draw paths and text in scene coordinates.
/// Child layouts use the top left of this widget as their origin.
pub struct WidgetBuilder<'a> {
    pub(crate) scene: &'a mut UiScene,
    pub(crate) node: NodeId,
}

impl WidgetBuilder<'_> {
    pub fn bounds(&self) -> Rect {
        self.scene.nodes[self.node.index].visual.bounds
    }

    pub fn add<W: Widget>(&mut self, child: W) -> WidgetId<W> {
        self.scene.add(self.node, child)
    }

    /// Set the hit region in scene coordinates without enabling input.
    pub fn set_hit_path(&mut self, path: Path) {
        self.scene.nodes[self.node.index].visual.path = Some(path);
    }

    /// Receive pointer gestures inside the hit path or layout bounds.
    pub fn enable_input(&mut self) {
        self.scene.nodes[self.node.index].visual.accepts_input = true;
    }

    fn push(&mut self, drawing: Drawing) -> usize {
        let parts = &mut self.scene.nodes[self.node.index].visual.parts;
        let slot = parts.len();
        parts.push(VisualPart {
            drawing,
            node: None,
            is_dirty: false,
        });
        slot
    }

    pub fn shape(&mut self, path: Path, color: Color) -> ShapeId {
        ShapeId {
            owner: self.node,
            slot: self.push(Drawing::Shape {
                path,
                color,
                offset: Vec2::ZERO,
                key: None,
            }),
        }
    }

    pub fn text(&mut self, bounds: Rect, text: impl Into<String>) -> TextId {
        let mut buffer = Buffer::new_empty(Metrics::new(16., 22.));
        buffer.set_size(Some(bounds.width()), Some(bounds.height()));
        TextId {
            owner: self.node,
            slot: self.push(Drawing::Text(Box::new(Caption {
                text: text.into(),
                bounds,
                buffer,
            }))),
        }
    }
}

/// Access the parts and direct children created by a widget.
pub struct WidgetView<'a> {
    node: NodeId,
    visual: &'a mut Visual,
    following_nodes: &'a mut [WidgetNode],
    pending_updates: &'a mut Vec<usize>,
    hovered: Option<usize>,
}

impl WidgetView<'_> {
    pub fn bounds(&self) -> Rect {
        self.visual.bounds
    }

    pub fn hovered(&self) -> bool {
        self.hovered == Some(self.node.index)
    }

    pub fn get<W: Widget>(&mut self, id: WidgetId<W>) -> UiMut<'_, W> {
        assert_eq!(
            id.node.scene, self.node.scene,
            "widget belongs to another scene"
        );
        let start = self.node.index + 1;
        assert!(
            id.node.index >= start
                && self.following_nodes[id.node.index - start].parent == self.node.index,
            "expected a direct child"
        );
        borrow_component(
            self.following_nodes,
            start,
            self.pending_updates,
            self.hovered,
            id,
        )
    }

    fn mark_dirty(&mut self, index: usize) {
        let part = &mut self.visual.parts[index];
        if part.node.is_none() {
            return;
        }
        part.is_dirty = true;
        if !self.visual.is_queued {
            self.visual.is_queued = true;
            self.pending_updates.push(self.node.index);
        }
    }

    pub fn set_text(&mut self, id: TextId, text: &str) {
        assert_eq!(self.node, id.owner);
        if let Drawing::Text(label) = &mut self.visual.parts[id.slot].drawing
            && label.text != text
        {
            text.clone_into(&mut label.text);
            self.mark_dirty(id.slot);
        }
    }

    pub fn set_color(&mut self, id: ShapeId, value: Color) {
        assert_eq!(self.node, id.owner);
        if let Drawing::Shape { color, .. } = &mut self.visual.parts[id.slot].drawing
            && *color != value
        {
            *color = value;
            self.mark_dirty(id.slot);
        }
    }

    pub fn set_offset(&mut self, id: ShapeId, value: Vec2) {
        assert_eq!(self.node, id.owner);
        if let Drawing::Shape { offset, .. } = &mut self.visual.parts[id.slot].drawing
            && *offset != value
        {
            *offset = value;
            self.mark_dirty(id.slot);
        }
    }
}

pub(super) struct MountedWidget<W: Widget> {
    pub widget: W,
    pub parts: W::Parts,
}

// A node can store different widget types, each paired with its own parts.
pub(super) trait ErasedWidget: Any + Send + Sync {
    fn sync(&self, view: &mut WidgetView<'_>);
    fn dispatch(&mut self, event: PointerEvent, view: &mut WidgetView<'_>) -> bool;
}

impl<W: Widget> ErasedWidget for MountedWidget<W> {
    fn sync(&self, view: &mut WidgetView<'_>) {
        self.widget.sync(&self.parts, view);
    }

    fn dispatch(&mut self, event: PointerEvent, view: &mut WidgetView<'_>) -> bool {
        let consumed = self.widget.input(event, view.bounds());
        self.sync(view);
        consumed
    }
}

pub(super) fn borrow_node<'a>(
    nodes: &'a mut [WidgetNode],
    start: usize,
    pending_updates: &'a mut Vec<usize>,
    hovered: Option<usize>,
    node: NodeId,
) -> (&'a mut [Box<dyn ErasedWidget>], WidgetView<'a>) {
    let (before, following_nodes) = nodes.split_at_mut(node.index - start + 1);
    let current = &mut before[node.index - start];
    (
        &mut current.components,
        WidgetView {
            node,
            visual: &mut current.visual,
            following_nodes,
            pending_updates,
            hovered,
        },
    )
}

pub(super) fn borrow_component<'a, T: Widget, K>(
    nodes: &'a mut [WidgetNode],
    start: usize,
    pending_updates: &'a mut Vec<usize>,
    hovered: Option<usize>,
    id: UiId<T, K>,
) -> UiMut<'a, T> {
    let (components, view) = borrow_node(nodes, start, pending_updates, hovered, id.node);
    let mounted = (components[id.slot].as_mut() as &mut dyn Any)
        .downcast_mut()
        .expect("typed ID must match its slot");
    UiMut {
        mounted,
        view,
        needs_sync: false,
    }
}
