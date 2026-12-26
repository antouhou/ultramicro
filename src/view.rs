use crate::{
    Anchor, Animation, AnimationOwner, Animations, ContainerLayout, NavigationAction, NodeId,
    Padding, Paint, Placed, PointerEvent, SceneError, StyledText, TextStyle, Transform, UiId,
    UiMut, UiScene, Widget, WidgetId, WidgetNode, position, storage::NodeSlice,
    text::ResolvedTextStyle,
};
use bevy::prelude::{Rect, Vec2, error};
use grafo::{
    BorderRadii, Color, DrawMode, Shape, StrokeGeometryOptions,
    cosmic_text::Buffer,
    lyon::{
        math,
        path::{Path, Winding},
    },
};
use std::any::Any;

#[derive(Clone, Copy, Default)]
enum Location {
    #[default]
    Flow,
    At(Vec2),
    Anchored(Anchor, Vec2),
}

#[derive(Clone, Copy, Default)]
pub struct WidgetLayout {
    location: Location,
    size: Option<Vec2>,
    pub(super) padding: Padding,
}

impl WidgetLayout {
    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.size = Some(Vec2::new(width, height));
        self
    }

    pub fn at(mut self, x: f32, y: f32) -> Self {
        self.location = Location::At(Vec2::new(x, y));
        self
    }

    pub fn anchor(mut self, anchor: Anchor, x: f32, y: f32) -> Self {
        self.location = Location::Anchored(anchor, Vec2::new(x, y));
        self
    }

    pub fn padding(mut self, padding: impl Into<Padding>) -> Self {
        self.padding = padding.into();
        self
    }

    pub(super) fn anchor_offset(self) -> Option<(Anchor, Vec2)> {
        match self.location {
            Location::Anchored(anchor, offset) => Some((anchor, offset)),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct ChildPlacement {
    container_layout: ContainerLayout,
    padding: Padding,
    next: f32,
    grid_column: usize,
    row_bottom: f32,
}

impl ChildPlacement {
    pub(super) fn new(container_layout: ContainerLayout, padding: Padding) -> Self {
        let next = match container_layout {
            ContainerLayout::Row { .. } => padding.left,
            _ => padding.top,
        };
        Self {
            container_layout,
            padding,
            next,
            row_bottom: padding.top,
            grid_column: 0,
        }
    }

    pub(super) fn place(
        &mut self,
        parent: Vec2,
        is_root: bool,
        layout: WidgetLayout,
    ) -> (Vec2, Vec2) {
        let origin = Vec2::new(self.padding.left, self.padding.top);
        let end = Vec2::new(self.padding.right, self.padding.bottom);
        let content = (parent - origin - end).max(Vec2::ZERO);
        let width = match self.container_layout {
            ContainerLayout::Grid {
                columns, spacing, ..
            } => {
                let gaps = (columns.get() - 1) as f32 * spacing.x;
                (content.x - gaps).max(0.) / columns.get() as f32
            }
            ContainerLayout::Row { .. } => 160.,
            // Keep the default width for unsized groups, but honor space taken by padding.
            _ if is_root || (parent.x == 0. && origin.x == 0. && end.x == 0.) => 160.,
            _ => content.x,
        };
        let size = layout.size.unwrap_or(Vec2::new(width, 32.));
        let remaining = content - size;
        let position = match layout.location {
            Location::Anchored(anchor, offset) => {
                return (origin + anchor.offset(remaining) + offset, size);
            }
            Location::At(position) => position,
            Location::Flow => match self.container_layout {
                ContainerLayout::Column { align, .. } => {
                    Vec2::new(origin.x + align.offset(remaining.x), self.next)
                }
                ContainerLayout::Row { align, .. } => {
                    Vec2::new(self.next, origin.y + align.offset(remaining.y))
                }
                ContainerLayout::Stack { align } => origin + align.offset(remaining),
                ContainerLayout::Grid { spacing, align, .. } => {
                    let cell = self.grid_column as f32 * (width + spacing.x);
                    Vec2::new(origin.x + cell + align.offset(width - size.x), self.next)
                }
            },
        };
        match self.container_layout {
            ContainerLayout::Column { spacing, .. } => {
                self.next = self.next.max(position.y + size.y + spacing);
            }
            ContainerLayout::Row { spacing, .. } => {
                self.next = self.next.max(position.x + size.x + spacing);
            }
            ContainerLayout::Stack { .. } => {}
            ContainerLayout::Grid {
                columns, spacing, ..
            } => {
                self.row_bottom = self.row_bottom.max(position.y + size.y);
                self.grid_column += 1;
                if self.grid_column == columns.get() {
                    self.grid_column = 0;
                    self.next = self.row_bottom + spacing.y;
                    self.row_bottom = self.next;
                }
            }
        }
        (position, size)
    }
}

pub(crate) struct Caption {
    pub text: String,
    pub bounds: Rect,
    pub buffer: Buffer,
    pub(super) style: TextStyle,
    pub(super) resolved: ResolvedTextStyle,
    pub(super) clip: Option<usize>,
    pub(super) key: Option<u64>,
    pub(super) needs_shape: bool,
}

pub(crate) enum Drawing {
    Shape {
        shape: Shape,
        draw_mode: DrawMode,
        paint: Paint,
        key: Option<u64>,
        geometry_dirty: bool,
    },
    Text(Box<Caption>),
}

pub(crate) struct VisualPart {
    pub drawing: Drawing,
    pub(super) transform: Option<Box<Transform>>,
    pub node: Option<usize>,
    pub is_dirty: bool,
}

pub(crate) struct Visual {
    pub position: Vec2,
    pub scene_position: Vec2,
    pub(super) local_transform: Option<Box<Transform>>,
    pub(super) world_transform: Option<Box<Transform>>,
    pub(super) transform_dirty: bool,
    pub bounds: Rect,
    pub path: Option<Path>,
    pub accepts_input: bool,
    pub root: Option<usize>,
    pub parts: Vec<VisualPart>,
    pub is_queued: bool,
    pub clip_dirty: bool,
}

impl Visual {
    pub fn queue_update(&mut self, index: usize, pending: &mut Vec<usize>) {
        if self.root.is_some() && !self.is_queued {
            self.is_queued = true;
            pending.push(index);
        }
    }

    pub(super) fn new(position: Vec2, size: Vec2) -> Self {
        Self {
            position,
            scene_position: position,
            local_transform: None,
            world_transform: None,
            transform_dirty: false,
            bounds: Rect::from_corners(Vec2::ZERO, size),
            path: None,
            accepts_input: false,
            root: None,
            parts: Vec::new(),
            is_queued: false,
            clip_dirty: false,
        }
    }
}

/// A shape or text part belonging to a single widget.
#[derive(Clone, Copy)]
pub struct PartId {
    pub(crate) owner: NodeId,
    pub(crate) slot: usize,
}

#[derive(Clone, Copy)]
pub struct ShapeId(PartId);

#[derive(Clone, Copy)]
pub struct TextId(PartId);

impl From<ShapeId> for PartId {
    fn from(id: ShapeId) -> Self {
        id.0
    }
}

impl From<TextId> for PartId {
    fn from(id: TextId) -> Self {
        id.0
    }
}

/// Construction is synchronous. Draw paths and text in widget-local coordinates.
/// Empty bounds, nonpositive circle radii or line widths, and nonfinite
/// geometry in the drawing helpers produce empty shapes.
/// Child layouts use the top left of this widget as their origin.
pub struct WidgetBuilder<'a> {
    pub(crate) scene: &'a mut UiScene,
    pub(crate) node: NodeId,
}

impl WidgetBuilder<'_> {
    pub fn bounds(&self) -> Rect {
        self.scene.nodes[self.node.index].visual.bounds
    }

    pub fn add<W: Widget>(&mut self, child: impl Into<Placed<W>>) -> WidgetId<W> {
        let child = child.into();
        let (node, placement) = WidgetNode::child(&self.scene.nodes, self.node.index, &child);
        let id = self.scene.build_child(node, child.widget);
        self.scene.link_child(id.node, placement);
        id
    }

    /// Set the hit region in widget-local coordinates without enabling input.
    pub fn set_hit_path(&mut self, path: Path) {
        self.scene.nodes[self.node.index].visual.path = Some(path);
    }

    /// Receive pointer gestures inside the hit path or layout bounds.
    pub fn enable_input(&mut self) {
        self.scene.nodes[self.node.index].visual.accepts_input = true;
    }

    /// Receive navigation focus independently of pointer gestures.
    pub fn enable_focus(&mut self) {
        self.scene.nodes[self.node.index].focusable = true;
    }

    pub(super) fn require_fresh_horizontal_press(&mut self) {
        self.scene.nodes[self.node.index].fresh_horizontal_press = true;
    }

    fn push(&mut self, drawing: Drawing) -> PartId {
        let parts = &mut self.scene.nodes[self.node.index].visual.parts;
        let slot = parts.len();
        parts.push(VisualPart {
            drawing,
            transform: None,
            node: None,
            is_dirty: false,
        });
        PartId {
            owner: self.node,
            slot,
        }
    }

    fn push_shape(
        &mut self,
        shape: Shape,
        draw_mode: DrawMode,
        paint: impl Into<Paint>,
    ) -> ShapeId {
        ShapeId(self.push(Drawing::Shape {
            shape,
            draw_mode,
            paint: paint.into(),
            key: None,
            geometry_dirty: false,
        }))
    }

    pub fn shape(&mut self, path: Path, paint: impl Into<Paint>) -> ShapeId {
        self.push_shape(Shape::path(path), DrawMode::Fill, paint)
    }

    pub fn rect(&mut self, bounds: Rect, paint: impl Into<Paint>) -> ShapeId {
        self.rounded_rect(bounds, 0., paint)
    }

    /// Grafo fits the corner radius to the rectangle.
    pub fn rounded_rect(&mut self, bounds: Rect, radius: f32, paint: impl Into<Paint>) -> ShapeId {
        if bounds.is_empty() || !bounds.size().is_finite() || !radius.is_finite() {
            return self.shape(Path::new(), paint);
        }
        let corners = [bounds.min.into(), bounds.max.into()];
        let shape = if radius <= 0. {
            Shape::rect(corners)
        } else {
            Shape::rounded_rect(corners, BorderRadii::new(radius))
        };
        self.push_shape(shape, DrawMode::Fill, paint)
    }

    pub fn circle(&mut self, center: Vec2, radius: f32, paint: impl Into<Paint>) -> ShapeId {
        if radius <= 0. || !(center.abs() + radius).is_finite() {
            return self.shape(Path::new(), paint);
        }
        let mut path = Path::builder();
        path.add_circle(math::point(center.x, center.y), radius, Winding::Positive);
        self.shape(path.build(), paint)
    }

    /// Stroke a segment with flat ends, centered on the given points.
    pub fn line(&mut self, from: Vec2, to: Vec2, width: f32, paint: impl Into<Paint>) -> ShapeId {
        let width = if width.is_finite() { width.max(0.) } else { 0. };
        let shape = if from == to || !from.is_finite() || !to.is_finite() || width == 0. {
            Shape::path(Path::new())
        } else {
            Shape::builder()
                .begin(from.into())
                .line_to(to.into())
                .end()
                .build()
        }
        .with_stroke(StrokeGeometryOptions::new(width));
        self.push_shape(shape, DrawMode::Stroke, paint)
    }

    pub fn text(&mut self, bounds: Rect, text: impl Into<StyledText>) -> TextId {
        let StyledText { text, style } = text.into();
        let resolved = style.resolve(
            &self.scene.nodes[self.node.index]
                .text_style_defaults
                .effective,
        );
        let buffer = Buffer::new_empty(resolved.layout.metrics());
        let bounds = if bounds.is_empty() || !bounds.size().is_finite() {
            Rect::default()
        } else {
            bounds
        };
        TextId(self.push(Drawing::Text(Box::new(Caption {
            text,
            style,
            resolved,
            clip: None,
            key: None,
            bounds,
            buffer,
            needs_shape: true,
        }))))
    }
}

/// Access the parts and direct children created by a widget.
pub struct WidgetView<'a> {
    animations: &'a mut Animations,
    slot: usize,
    node: NodeId,
    visual: &'a mut Visual,
    text_style_defaults: &'a ResolvedTextStyle,
    following_nodes: NodeSlice<'a>,
    pending_updates: &'a mut Vec<usize>,
    hovered: Option<usize>,
    focused: Option<usize>,
    enabled: bool,
}

impl WidgetView<'_> {
    fn animation_owner(&self, component_slot: usize) -> AnimationOwner {
        AnimationOwner {
            node_index: self.node.index,
            component_slot,
        }
    }

    pub(super) fn has_pending_sync(&self, slot: usize) -> bool {
        self.animations.is_pending(self.animation_owner(slot))
    }

    /// Sample a widget-local animation. Request it in every sync that needs it.
    /// A successful sync forgets omitted keys. A widget and its attached behaviors
    /// must use distinct keys.
    ///
    /// Prefer enum keys to avoid typos. You can implement `From<YourEnum> for &'static str`
    /// manually or look for a crate that provides a derive macro for this conversion.
    pub fn animate(
        &mut self,
        key: impl Into<&'static str>,
        animation: Animation,
    ) -> Result<f32, SceneError> {
        self.animations
            .request(self.animation_owner(self.slot), key.into(), animation)
    }

    pub fn bounds(&self) -> Rect {
        self.visual.bounds
    }

    /// Whether this widget and its ancestors are enabled.
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn focused(&self) -> bool {
        self.focused == Some(self.node.index)
    }

    pub fn hovered(&self) -> bool {
        self.hovered == Some(self.node.index)
    }

    pub fn get<W: Widget>(&mut self, id: WidgetId<W>) -> Result<UiMut<'_, W>, SceneError> {
        if id.node.scene != self.node.scene {
            return Err(SceneError::WrongScene);
        }
        self.following_nodes
            .check_child(self.node.index, id.node.index)?;
        borrow_component(
            self.following_nodes.borrow(),
            self.animations,
            self.pending_updates,
            self.hovered,
            self.focused,
            id,
        )
    }

    fn check_owner(&self, owner: NodeId) -> Result<(), SceneError> {
        if owner == self.node {
            Ok(())
        } else if owner.scene != self.node.scene {
            Err(SceneError::WrongScene)
        } else if !self.following_nodes.scene_contains(owner.index) {
            Err(SceneError::WidgetRemoved)
        } else {
            Err(SceneError::WrongOwner)
        }
    }

    fn mark_dirty(&mut self, index: usize) {
        let part = &mut self.visual.parts[index];
        if part.node.is_none() {
            return;
        }
        part.is_dirty = true;
        self.visual
            .queue_update(self.node.index, self.pending_updates);
    }

    pub fn set_text(&mut self, TextId(id): TextId, text: &str) -> Result<(), SceneError> {
        self.check_owner(id.owner)?;
        if let Drawing::Text(label) = &mut self.visual.parts[id.slot].drawing
            && label.text != text
        {
            text.clone_into(&mut label.text);
            label.needs_shape = true;
            self.mark_dirty(id.slot);
        }
        Ok(())
    }

    /// Replace all overrides. An empty style restores inheritance.
    pub fn set_text_style(
        &mut self,
        TextId(id): TextId,
        style: &TextStyle,
    ) -> Result<(), SceneError> {
        self.check_owner(id.owner)?;
        if let Drawing::Text(caption) = &mut self.visual.parts[id.slot].drawing
            && caption.style != *style
        {
            caption.style.clone_from(style);
            if caption.inherit(self.text_style_defaults) {
                self.mark_dirty(id.slot);
            }
        }
        Ok(())
    }

    /// Replace the widget-local path, preserving paint, transform and any line stroke.
    /// Layout and hit testing stay unchanged. An empty path clears the drawing.
    pub fn set_shape(&mut self, ShapeId(id): ShapeId, path: Path) -> Result<(), SceneError> {
        self.check_owner(id.owner)?;
        if let Drawing::Shape {
            shape,
            geometry_dirty,
            ..
        } = &mut self.visual.parts[id.slot].drawing
        {
            let mut replacement = Shape::path(path);
            if let Some(stroke) = shape.stroke() {
                replacement = replacement.with_stroke(stroke.clone());
            }
            *shape = replacement;
            *geometry_dirty = true;
            self.mark_dirty(id.slot);
        }
        Ok(())
    }

    pub fn set_color(&mut self, id: ShapeId, value: Color) -> Result<(), SceneError> {
        self.set_paint(id, value)
    }

    /// Replace all paint layers without changing the shape or its transform.
    pub fn set_paint(
        &mut self,
        ShapeId(id): ShapeId,
        value: impl Into<Paint>,
    ) -> Result<(), SceneError> {
        self.check_owner(id.owner)?;
        let value = value.into();
        if let Drawing::Shape { paint, .. } = &mut self.visual.parts[id.slot].drawing
            && *paint != value
        {
            *paint = value;
            self.mark_dirty(id.slot);
        }
        Ok(())
    }

    fn update_transform(
        &mut self,
        slot: usize,
        mut transform: Transform,
    ) -> Result<(), SceneError> {
        // Compose in widget space. The widget can move independently of this part.
        let identity = Transform::new();
        transform.compose(&identity);
        let part = &mut self.visual.parts[slot];
        if part.transform.as_deref().unwrap_or(&identity) == &transform {
            return Ok(());
        }
        position::validate_transform(&transform)?;
        match &mut part.transform {
            Some(value) => **value = transform,
            None => part.transform = Some(Box::new(transform)),
        }
        self.mark_dirty(slot);
        Ok(())
    }

    /// Replace a drawing's transform. The pivot is in widget-local coordinates.
    /// Projection at and behind the camera plane follows Grafo.
    /// Pass `Transform::new()` to reset. Layout and hit testing stay unchanged.
    pub fn set_transform(
        &mut self,
        id: impl Into<PartId>,
        transform: Transform,
    ) -> Result<(), SceneError> {
        let id = id.into();
        self.check_owner(id.owner)?;
        self.update_transform(id.slot, transform)
    }

    /// Replace only the part's position relative to the widget.
    pub fn set_offset(&mut self, id: impl Into<PartId>, value: Vec2) -> Result<(), SceneError> {
        let id = id.into();
        self.check_owner(id.owner)?;
        let current = self.visual.parts[id.slot].transform.as_deref();
        if current.map_or((0., 0.), |transform| transform.position_relative_to_parent)
            == value.into()
        {
            return Ok(());
        }
        let mut transform = current.cloned().unwrap_or_default();
        transform.set_position_relative_to_parent(value.x, value.y);
        self.update_transform(id.slot, transform)
    }
}

// Finish delivering a change to every affected component, even if one fails.
pub(super) fn collect_sync_error(
    result: &mut Result<(), SceneError>,
    next: Result<(), SceneError>,
) {
    if result.is_ok() {
        *result = next;
    } else {
        next.unwrap_or_else(report_sync_error);
    }
}

pub(super) fn report_sync_error(error: SceneError) {
    error!("Failed to sync widget: {error}");
}

pub(super) struct MountedWidget<W: Widget> {
    pub widget: W,
    pub parts: W::Parts,
    pub slot: usize,
}

// A node can store different widget types, each paired with its own parts.
pub(super) trait ErasedWidget: Any + Send + Sync {
    fn sync(&self, view: &mut WidgetView<'_>) -> Result<(), SceneError>;
    fn focus_changed(&mut self, focused: bool);
    fn navigate(&mut self, action: NavigationAction) -> bool;
    fn dispatch(&mut self, event: PointerEvent, view: &mut WidgetView<'_>) -> bool;
}

impl<W: Widget> ErasedWidget for MountedWidget<W> {
    fn sync(&self, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        view.slot = self.slot;
        let result = self.widget.sync(&self.parts, view);
        view.animations
            .finish_sync(view.animation_owner(self.slot), result.is_ok());
        result
    }

    fn focus_changed(&mut self, focused: bool) {
        self.widget.focus_changed(focused);
    }

    fn navigate(&mut self, action: NavigationAction) -> bool {
        self.widget.navigate(action)
    }

    fn dispatch(&mut self, event: PointerEvent, view: &mut WidgetView<'_>) -> bool {
        let consumed = self.widget.input(event, view.bounds());
        self.sync(view).unwrap_or_else(report_sync_error);
        consumed
    }
}

pub(super) fn borrow_node<'a>(
    nodes: NodeSlice<'a>,
    animations: &'a mut Animations,
    pending_updates: &'a mut Vec<usize>,
    hovered: Option<usize>,
    focused: Option<usize>,
    node: NodeId,
) -> (&'a mut [Box<dyn ErasedWidget>], WidgetView<'a>) {
    let (current, following_nodes) = nodes.split(node.index);
    (
        &mut current.components,
        WidgetView {
            animations,
            slot: 0,
            node,
            visual: &mut current.visual,
            text_style_defaults: &current.text_style_defaults.effective,
            enabled: current.effective.enabled,
            following_nodes,
            pending_updates,
            hovered,
            focused,
        },
    )
}

pub(super) fn borrow_component<'a, T: Widget, K>(
    nodes: NodeSlice<'a>,
    animations: &'a mut Animations,
    pending_updates: &'a mut Vec<usize>,
    hovered: Option<usize>,
    focused: Option<usize>,
    id: UiId<T, K>,
) -> Result<UiMut<'a, T>, SceneError> {
    let (components, view) = borrow_node(
        nodes,
        animations,
        pending_updates,
        hovered,
        focused,
        id.node,
    );
    let mounted = components
        .get_mut(id.slot)
        .and_then(|component| (component.as_mut() as &mut dyn Any).downcast_mut())
        .ok_or(SceneError::InvalidComponent)?;
    Ok(UiMut {
        mounted,
        view,
        needs_sync: false,
    })
}
