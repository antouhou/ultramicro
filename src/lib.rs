pub use animation::{Animation, Curve, Ease};
use animation::{AnimationOwner, Animations};
pub use behavior::{Behavior, Clickable, HorizontalDrag, PointerEvent};
use bevy::{
    asset::uuid::Uuid,
    prelude::{Component, Handle, Image, Rect, Vec2},
    render::{
        render_resource::TextureView,
        renderer::{RenderAdapter, RenderDevice, RenderInstance, RenderQueue},
    },
};
pub use containers::{Column, ContainerLayout, Grid, Row, Stack, ZeroColumns};
pub use grafo;
use grafo::lyon::{
    algorithms::hit_test,
    math::{self, Box2D},
    path::{FillRule, Path, Winding, builder::BorderRadii},
};
pub use grafo::{
    BlendMode, CubicResampler, Fill, Gradient, ShapeTextureFitMode as ImageFit, TextureMipmapMode,
    TextureSampling,
};
use grafo::{Scene, SceneContext, SceneCreationError, WgpuBackendError, WgpuRenderTarget};
use navigation::Scope;
pub use navigation::{
    Direction, EdgeAction, NavigationAction, NavigationScope, ScopeEntry, Traversal,
};
pub use paint::{Paint, Texture};
pub use placement::{Align, Anchor, Padding, Placed};
use removal::RemovedVisuals;
use renderer::SceneOutput;
pub use renderer::UltramicroPlugin;
use state::InternalWidgetState;
pub use state::SceneError;
use std::{
    any::Any,
    marker::PhantomData,
    ops::{Deref, DerefMut},
};
use storage::WidgetNodes;
use text::TextStyleDefaults;
pub use text::{StyledText, TextOverflow, TextStyle, TextWrap};
pub use transformator::Transform;
use view::{ChildPlacement, ErasedWidget, MountedWidget, Visual};
pub use view::{PartId, ShapeId, TextId, WidgetBuilder, WidgetLayout, WidgetView};
pub use widgets::{Button, Card, Label, Slider};
pub use window::WindowUi;

mod animation;
mod behavior;
mod containers;
mod navigation;
mod paint;
mod placement;
mod position;
mod removal;
mod renderer;
mod state;
mod storage;
mod text;
mod view;
mod widgets;
mod window;

/// Creates a shared Grafo context from Bevy's render resources.
pub fn init(
    instance: &RenderInstance,
    adapter: &RenderAdapter,
    device: &RenderDevice,
    queue: &RenderQueue,
) -> Result<SceneContext, SceneCreationError> {
    SceneContext::try_from_device(instance, adapter, device.wgpu_device(), queue)
}

/// Renders the UI into a Bevy texture view, such as `&gpu_image.texture_view`.
///
/// Use a single-sampled 2D render attachment with the parent texture's format,
/// one layer and only mip level zero. Preserve its contents between calls or
/// supply a fresh view after another pass writes to the texture.
pub fn render(scene: &mut Scene, target: &TextureView) -> Result<(), WgpuBackendError> {
    scene.render(WgpuRenderTarget::TextureView(target))
}

fn rounded_rect(bounds: Rect, radius: f32) -> Path {
    let rect = Box2D::new(
        math::point(bounds.min.x, bounds.min.y),
        math::point(bounds.max.x, bounds.max.y),
    );
    let mut builder = Path::builder();
    builder.add_rounded_rectangle(&rect, &BorderRadii::new(radius), Winding::Positive);
    builder.build()
}

/// Build once on insertion. Synchronize retained parts after input or mutation.
pub trait Widget: Any + Send + Sync {
    /// Handles returned by `build` for this instance. Use `()` for static visuals.
    type Parts: Send + Sync + 'static;

    fn layout(&self) -> WidgetLayout {
        WidgetLayout::default()
    }

    /// Set the top left relative to the parent, while keeping this widget in flow.
    fn at(self, x: f32, y: f32) -> Placed<Self>
    where
        Self: Sized,
    {
        Placed::from(self).at(x, y)
    }

    /// Override the widget's size in logical pixels.
    fn size(self, width: f32, height: f32) -> Placed<Self>
    where
        Self: Sized,
    {
        Placed::from(self).size(width, height)
    }

    /// Match the same point on the parent's padded area and the child, then apply a signed offset.
    /// Anchored widgets take no space in the parent's flow.
    fn anchor(self, anchor: Anchor, x: f32, y: f32) -> Placed<Self>
    where
        Self: Sized,
    {
        Placed::from(self).anchor(anchor, x, y)
    }

    /// Inset the area available to direct children.
    fn padding(self, padding: impl Into<Padding>) -> Placed<Self>
    where
        Self: Sized,
    {
        Placed::from(self).padding(padding)
    }

    /// Choose how to place direct children as they are added.
    fn container_layout(&self) -> ContainerLayout {
        ContainerLayout::default()
    }

    /// Create visuals and children once and return the parts needed for updates.
    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts;

    /// Update the parts after construction, input, hover changes, animation or mutation.
    /// Automatic callbacks and dropped mutable borrows log synchronization errors.
    fn sync(&self, _parts: &Self::Parts, _view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        Ok(())
    }

    /// Called when this widget gains or loses navigation focus.
    fn focus_changed(&mut self, _focused: bool) {}

    /// Return true to consume the action, even if the value stayed the same.
    fn navigate(&mut self, _action: NavigationAction) -> bool {
        false
    }

    /// Return true to consume a drag and suppress the subsequent click.
    fn input(&mut self, _event: PointerEvent, _bounds: Rect) -> bool {
        false
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeId {
    index: usize,
    scene: Uuid,
}

pub struct UiId<T, Kind> {
    node: NodeId,
    slot: usize,
    marker: PhantomData<fn(T) -> (T, Kind)>,
}

impl<T, K> Copy for UiId<T, K> {}
impl<T, K> Clone for UiId<T, K> {
    fn clone(&self) -> Self {
        *self
    }
}

pub enum Attachment {}
pub type BehaviorId<B> = UiId<B, Attachment>;
pub type WidgetId<W> = UiId<W, NodeId>;

impl<W> From<WidgetId<W>> for NodeId {
    fn from(id: WidgetId<W>) -> Self {
        id.node
    }
}

impl<B> BehaviorId<B> {
    pub fn widget(self) -> NodeId {
        self.node
    }
}

struct WidgetNode {
    id: usize,
    parent: usize,
    depth: usize,
    jump: usize,
    last_child: Option<usize>,
    previous_sibling: Option<usize>,
    next_sibling: Option<usize>,
    viewport_anchor: Option<(Anchor, Vec2)>,
    children: ChildPlacement,
    text_style_defaults: TextStyleDefaults,
    local: InternalWidgetState,
    effective: InternalWidgetState,
    focusable: bool,
    fresh_horizontal_press: bool,
    neighbors: Option<Box<[Option<usize>; 4]>>,
    scope: Option<Box<Scope>>,
    visual: Visual,
    components: Vec<Box<dyn ErasedWidget>>,
}

impl WidgetNode {
    fn root(text_style_defaults: TextStyleDefaults) -> Self {
        Self {
            id: 0,
            parent: 0,
            depth: 0,
            jump: 0,
            last_child: None,
            previous_sibling: None,
            next_sibling: None,
            viewport_anchor: None,
            children: ChildPlacement::default(),
            local: InternalWidgetState::default(),
            effective: InternalWidgetState::default(),
            text_style_defaults,
            visual: Visual::new(Vec2::ZERO, Vec2::ZERO),
            focusable: false,
            fresh_horizontal_press: false,
            neighbors: None,
            scope: None,
            components: Vec::new(),
        }
    }

    fn child(
        nodes: &WidgetNodes,
        parent: usize,
        placed: &Placed<impl Widget>,
    ) -> (Self, ChildPlacement) {
        let container = &nodes[parent];
        let first = &nodes[container.jump];
        let second = &nodes[first.jump];
        // Combine two equal ancestor jumps into a longer one. Each node needs
        // one link and a depth to navigate the tree in logarithmic time.
        let jump = if container.depth - first.depth == first.depth - second.depth {
            first.jump
        } else {
            parent
        };
        let mut placement = container.children;
        let (position, size) =
            placement.place(container.visual.bounds.size(), parent == 0, placed.layout);
        let mut visual = Visual::new(position, size);
        visual.resolve_transform(&container.visual);
        let child = Self {
            id: nodes.next_id(),
            parent,
            depth: container.depth + 1,
            jump,
            last_child: None,
            previous_sibling: container.last_child,
            next_sibling: None,
            viewport_anchor: if parent == 0 {
                placed.layout.anchor_offset()
            } else {
                None
            },
            children: ChildPlacement::new(placed.widget.container_layout(), placed.layout.padding),
            local: InternalWidgetState::default(),
            effective: container.effective,
            text_style_defaults: container.text_style_defaults.child(),
            visual,
            focusable: false,
            fresh_horizontal_press: false,
            neighbors: None,
            scope: None,
            components: Vec::new(),
        };
        (child, placement)
    }

    fn contains_pointer(&self, position: Vec2) -> bool {
        let visual = &self.visual;
        if !self.effective.visible || !(visual.accepts_input || self.components.len() > 1) {
            return false;
        }
        let Some(position) = visual.local_point(position) else {
            return false;
        };
        visual.path.as_ref().map_or_else(
            || visual.bounds.contains(position),
            |path| {
                hit_test::hit_test_path(
                    &math::point(position.x, position.y),
                    path.iter(),
                    FillRule::NonZero,
                    0.1,
                )
            },
        )
    }
}

struct PointerCapture {
    index: usize,
    component_count: usize,
    last_position: Vec2,
    consumed_drag: bool,
}

/// A retained UI layer. Each child's position is relative to its parent.
#[derive(Component)]
pub struct UiScene {
    id: Uuid,
    target: Handle<Image>,
    scale_factor: f64,
    nodes: WidgetNodes,
    animations: Animations,
    removed_visuals: RemovedVisuals,
    output: Option<SceneOutput>,
    attachment_failed: bool,
    pending_updates: Vec<usize>,
    pointer: Option<Vec2>,
    pointer_blocked: bool,
    hit: Option<usize>,
    hovered: Option<usize>,
    pressed: Option<PointerCapture>,
    focused: Option<usize>,
    pending_cancel: bool,
    automatic_navigation: bool,
}

impl UiScene {
    pub fn new(target: Handle<Image>) -> Self {
        Self {
            id: Uuid::new_v4(),
            target,
            scale_factor: 1.,
            nodes: WidgetNodes::new(),
            animations: Animations::default(),
            removed_visuals: RemovedVisuals::default(),
            output: None,
            attachment_failed: false,
            pending_updates: Vec::new(),
            pointer: None,
            pointer_blocked: false,
            hit: None,
            hovered: None,
            pressed: None,
            focused: None,
            pending_cancel: false,
            automatic_navigation: true,
        }
    }

    fn node_id(&self, index: usize) -> NodeId {
        NodeId {
            index,
            scene: self.id,
        }
    }

    pub fn root(&self) -> NodeId {
        self.node_id(0)
    }

    fn index(&self, id: NodeId) -> Result<usize, SceneError> {
        if id.scene != self.id {
            return Err(SceneError::WrongScene);
        }
        if !self.nodes.contains(id.index) {
            return Err(SceneError::WidgetRemoved);
        }
        Ok(id.index)
    }

    fn build_child<W: Widget>(&mut self, child: WidgetNode, widget: W) -> WidgetId<W> {
        let node = self.node_id(child.id);
        self.nodes.push(child);
        let parts = widget.build(&mut WidgetBuilder { scene: self, node });
        self.mount(node, widget, parts)
    }

    fn link_child(&mut self, child: NodeId, placement: ChildPlacement) {
        let node = &self.nodes[child.index];
        let parent = node.parent;
        if let Some(previous) = node.previous_sibling {
            self.nodes[previous].next_sibling = Some(child.index);
        }
        self.nodes[parent].last_child = Some(child.index);
        self.nodes[parent].children = placement;
    }

    /// Insert a widget under this scene's root or another widget.
    /// A widget placed with `at` participates in flow. An anchored widget does not.
    pub fn add<W: Widget>(
        &mut self,
        parent: impl Into<NodeId>,
        widget: impl Into<Placed<W>>,
    ) -> Result<WidgetId<W>, SceneError> {
        let parent = self.index(parent.into())?;
        let placed = widget.into();
        let (child, placement) = WidgetNode::child(&self.nodes, parent, &placed);
        child.visual.validate_placement()?;

        // Building can append descendants. Validate the entire new branch before
        // publishing it to the parent or running sync and hover callbacks.
        let first = child.id;
        let id = self.build_child(child, placed.widget);
        let end = self.nodes.next_id();
        for index in first + 1..end {
            if let Err(error) = self.nodes[index].visual.validate_placement() {
                self.nodes.discard_from(first);
                return Err(error);
            }
        }
        for index in (first..end).rev() {
            if let Err(error) = self.sync(index, 0) {
                for node_index in first..end {
                    self.animations.remove(AnimationOwner {
                        node_index,
                        component_slot: 0,
                    });
                }
                self.nodes.discard_from(first);
                return Err(error);
            }
        }
        self.link_child(id.node, placement);
        for index in (first..end).rev() {
            self.consider_hover(index);
        }
        Ok(id)
    }

    /// Share input with the widget and its existing behaviors.
    ///
    /// Returns an error without changing the scene for a foreign ID, a removed widget or the scene root.
    pub fn attach<B: Behavior>(
        &mut self,
        widget: impl Into<NodeId>,
        mut behavior: B,
    ) -> Result<BehaviorId<B>, SceneError> {
        let node = widget.into();
        self.widget_index(node)?;
        let focusable = behavior.focusable();
        if self.focused == Some(node.index) {
            Behavior::focus_changed(&mut behavior, true);
        }
        let id = self.mount(node, behavior, ());
        if let Err(error) = self.sync(node.index, id.slot) {
            self.nodes[node.index].components.pop();
            self.animations.remove(AnimationOwner {
                node_index: node.index,
                component_slot: id.slot,
            });
            return Err(error);
        }
        self.nodes[node.index].focusable |= focusable;
        self.consider_hover(node.index);
        Ok(id)
    }

    fn mount<W: Widget, K>(&mut self, node: NodeId, widget: W, parts: W::Parts) -> UiId<W, K> {
        let components = &mut self.nodes[node.index].components;
        let slot = components.len();
        components.push(Box::new(MountedWidget {
            widget,
            parts,
            slot,
        }));
        UiId {
            node,
            slot,
            marker: PhantomData,
        }
    }

    /// Borrow a widget or attachment. Mutations sync when the borrow ends.
    pub fn get<T: Widget, K>(&mut self, id: UiId<T, K>) -> Result<UiMut<'_, T>, SceneError> {
        self.index(id.node)?;
        view::borrow_component(
            self.nodes.borrow(),
            &mut self.animations,
            &mut self.pending_updates,
            self.hovered,
            self.focused,
            id,
        )
    }

    /// Read state through a shared scene reference.
    pub fn read<T: Widget, K>(&self, id: UiId<T, K>) -> Result<&T, SceneError> {
        Ok(&self.mounted(id)?.widget)
    }

    /// Borrow the parts returned by this widget's build, such as child IDs.
    pub fn parts<W: Widget>(&self, id: WidgetId<W>) -> Result<&W::Parts, SceneError> {
        Ok(&self.mounted(id)?.parts)
    }

    fn mounted<T: Widget, K>(&self, id: UiId<T, K>) -> Result<&MountedWidget<T>, SceneError> {
        self.nodes[self.index(id.node)?]
            .components
            .get(id.slot)
            .and_then(|component| (component.as_ref() as &dyn Any).downcast_ref())
            .ok_or(SceneError::InvalidComponent)
    }

    pub fn hovered(&self, id: impl Into<NodeId>) -> Result<bool, SceneError> {
        Ok(self.hovered == Some(self.widget_index(id.into())?))
    }

    fn components_mut(&mut self, index: usize) -> (&mut [Box<dyn ErasedWidget>], WidgetView<'_>) {
        let node = self.node_id(index);
        view::borrow_node(
            self.nodes.borrow(),
            &mut self.animations,
            &mut self.pending_updates,
            self.hovered,
            self.focused,
            node,
        )
    }

    fn sync(&mut self, index: usize, slot: usize) -> Result<(), SceneError> {
        let (components, mut view) = self.components_mut(index);
        components[slot].sync(&mut view)
    }

    fn ancestor_at_depth(&self, mut index: usize, depth: usize) -> usize {
        while self.nodes[index].depth > depth {
            let node = &self.nodes[index];
            index = if self.nodes[node.jump].depth >= depth {
                node.jump
            } else {
                node.parent
            };
        }
        index
    }

    // Descendants paint over parents. Otherwise compare the first sibling
    // branches below the common ancestor, in insertion order.
    fn paints_above(&self, candidate: usize, current: usize) -> bool {
        let depth = self.nodes[candidate].depth.min(self.nodes[current].depth);
        let mut left = self.ancestor_at_depth(candidate, depth);
        let mut right = self.ancestor_at_depth(current, depth);
        if left == right {
            return self.nodes[candidate].depth > depth;
        }
        while self.nodes[left].parent != self.nodes[right].parent {
            let left_node = &self.nodes[left];
            let right_node = &self.nodes[right];
            (left, right) = if left_node.jump == right_node.jump {
                (left_node.parent, right_node.parent)
            } else {
                (left_node.jump, right_node.jump)
            };
        }
        left > right
    }

    fn consider_hover(&mut self, index: usize) {
        if !self.pointer_blocked
            && self
                .pointer
                .is_some_and(|position| self.nodes[index].contains_pointer(position))
            && self.hit.is_none_or(|top| self.paints_above(index, top))
        {
            self.set_hit(Some(index));
        }
    }

    fn hit_in_subtree(&self, root: usize, position: Vec2) -> Option<usize> {
        let mut index = self.last_descendant(root);
        loop {
            let node = &self.nodes[index];
            if node.contains_pointer(position) {
                return Some(index);
            }
            if index == root {
                return None;
            }
            index = match node.previous_sibling {
                Some(sibling) => self.last_descendant(sibling),
                None => node.parent,
            };
        }
    }

    fn local_hit(&self, position: Option<Vec2>) -> Option<usize> {
        if self.pointer_blocked {
            return None;
        }
        self.hit_test(position?)
    }

    fn refresh_hit(&mut self, root: usize) {
        let Some(position) = self.pointer.filter(|_| !self.pointer_blocked) else {
            return;
        };
        // Only losing the previous hit can uncover an unrelated branch.
        if self.hit.is_some_and(|hit| self.in_subtree(root, hit)) {
            self.set_hit(self.hit_test(position));
        } else if self.nodes[root].effective.visible
            && let Some(candidate) = self.hit_in_subtree(root, position)
            && self.hit.is_none_or(|top| self.paints_above(candidate, top))
        {
            self.set_hit(Some(candidate));
        }
    }

    // Preorder traversal without a stack. Skip descendants of unchanged branches.
    fn next_in_subtree(&self, root: usize, mut index: usize, descend: bool) -> Option<usize> {
        if descend && let Some(child) = self.nodes[index].last_child {
            return Some(child);
        }
        while index != root {
            if let Some(sibling) = self.nodes[index].previous_sibling {
                return Some(sibling);
            }
            index = self.nodes[index].parent;
        }
        None
    }

    fn last_descendant(&self, mut index: usize) -> usize {
        while let Some(child) = self.nodes[index].last_child {
            index = child;
        }
        index
    }

    fn hit_test(&self, position: Vec2) -> Option<usize> {
        self.hit_in_subtree(0, position)
    }

    fn set_hit(&mut self, hit: Option<usize>) -> bool {
        self.hit = hit;
        let hovered = hit.filter(|&index| self.nodes[index].effective.enabled);
        if self.hovered == hovered {
            return false;
        }
        let previous = self.hovered;
        self.hovered = hovered;
        for index in [previous, hovered].into_iter().flatten() {
            for slot in 0..self.nodes[index].components.len() {
                self.sync(index, slot)
                    .unwrap_or_else(view::report_sync_error);
            }
        }
        true
    }

    fn dispatch(&mut self, press: &PointerCapture, event: PointerEvent) -> bool {
        let (components, mut view) = self.components_mut(press.index);
        let mut consumed_drag = false;
        for component in &mut components[..press.component_count] {
            consumed_drag |= component.dispatch(event, &mut view);
        }
        consumed_drag
    }

    /// Returns true on a hover transition or captured movement.
    pub fn move_pointer(&mut self, position: Option<Vec2>) -> bool {
        if self.pointer == position {
            return false;
        }
        let hit = self.local_hit(position);
        self.update_pointer(position, hit)
    }

    fn update_pointer(&mut self, position: Option<Vec2>, hit: Option<usize>) -> bool {
        let moved = self.pointer != position;
        self.pointer = position;
        let changed = self.set_hit(hit);
        if moved
            && let Some(position) = position
            && let Some(mut press) = self.pressed.take()
        {
            if let Some(local) = self.nodes[press.index].visual.local_point(position) {
                press.last_position = position;
                press.consumed_drag |= self.dispatch(&press, PointerEvent::Drag(local));
                self.pressed = Some(press);
            } else {
                self.dispatch(&press, PointerEvent::Cancel);
            }
            return true;
        }
        changed
    }

    /// Returns true when a widget consumes the press, including a disabled hit.
    pub fn press(&mut self) -> bool {
        self.cancel_press();
        let (Some(index), Some(position)) = (self.hovered, self.pointer) else {
            return self.hit.is_some();
        };
        let Some(local) = self.nodes[index].visual.local_point(position) else {
            return false;
        };
        let press = PointerCapture {
            index,
            last_position: position,
            component_count: self.nodes[index].components.len(),
            consumed_drag: false,
        };
        self.dispatch(&press, PointerEvent::Press(local));
        self.pressed = Some(press);
        true
    }

    /// A release inside the pressed widget clicks unless a drag consumed it.
    pub fn release(&mut self) -> Option<NodeId> {
        let press = self.pressed.take()?;
        let clicked = !press.consumed_drag && self.hovered == Some(press.index);
        self.dispatch(&press, PointerEvent::Release { clicked });
        clicked.then_some(self.node_id(press.index))
    }

    pub fn cancel_press(&mut self) {
        if let Some(press) = self.pressed.take() {
            self.dispatch(&press, PointerEvent::Cancel);
        }
    }
}

/// Mutable access synchronizes the retained visual when the borrow ends.
pub struct UiMut<'a, T: Widget> {
    mounted: &'a mut MountedWidget<T>,
    view: WidgetView<'a>,
    needs_sync: bool,
}
impl<T: Widget> Deref for UiMut<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.mounted.widget
    }
}
impl<T: Widget> DerefMut for UiMut<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        self.needs_sync = true;
        &mut self.mounted.widget
    }
}
impl<T: Widget> Drop for UiMut<'_, T> {
    fn drop(&mut self) {
        if self.needs_sync && !self.view.has_pending_sync(self.mounted.slot) {
            self.mounted
                .sync(&mut self.view)
                .unwrap_or_else(view::report_sync_error);
        }
    }
}

#[cfg(test)]
mod tests;
