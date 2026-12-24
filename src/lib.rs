pub use behavior::{AttachError, Behavior, Clickable, HorizontalDrag, PointerEvent};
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
use grafo::{Scene, SceneContext, SceneCreationError, WgpuBackendError, WgpuRenderTarget};
use renderer::SceneOutput;
pub use renderer::UltramicroPlugin;
use std::{
    any::Any,
    marker::PhantomData,
    ops::{Deref, DerefMut},
};
use view::{ChildPlacement, ErasedWidget, MountedWidget, Visual};
pub use view::{ShapeId, TextId, WidgetBuilder, WidgetLayout, WidgetView};
pub use widgets::{Button, Card, Label, Slider};
pub use window::WindowUi;

mod behavior;
mod containers;
mod renderer;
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

    /// Choose how to place direct children as they are added.
    fn container_layout(&self) -> ContainerLayout {
        ContainerLayout::default()
    }

    /// Create visuals and children once and return the parts needed for updates.
    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts;

    /// Update the parts after construction, input, hover changes or mutation.
    fn sync(&self, _parts: &Self::Parts, _view: &mut WidgetView<'_>) {}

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
    parent: usize,
    depth: usize,
    jump: usize,
    last_child: Option<usize>,
    previous_sibling: Option<usize>,
    children: ChildPlacement,
    visual: Visual,
    components: Vec<Box<dyn ErasedWidget>>,
}

impl WidgetNode {
    fn root() -> Self {
        Self {
            parent: 0,
            depth: 0,
            jump: 0,
            last_child: None,
            previous_sibling: None,
            children: ChildPlacement::default(),
            visual: Visual::new(Rect::default()),
            components: Vec::new(),
        }
    }

    fn child(nodes: &mut [Self], parent: usize, widget: &impl Widget) -> Self {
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
        let index = nodes.len();
        let container = &mut nodes[parent];
        let bounds = container
            .children
            .place(container.visual.bounds, widget.layout());
        Self {
            parent,
            depth: container.depth + 1,
            jump,
            last_child: None,
            previous_sibling: container.last_child.replace(index),
            children: ChildPlacement::new(widget.container_layout()),
            visual: Visual::new(bounds),
            components: Vec::new(),
        }
    }

    fn contains_pointer(&self, position: Vec2) -> bool {
        let visual = &self.visual;
        (visual.accepts_input || self.components.len() > 1)
            && visual.path.as_ref().map_or_else(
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
    consumed_drag: bool,
}

/// A retained UI layer. Each child's position is relative to its parent.
#[derive(Component)]
pub struct UiScene {
    id: Uuid,
    target: Handle<Image>,
    scale_factor: f64,
    nodes: Vec<WidgetNode>,
    output: Option<SceneOutput>,
    pending_updates: Vec<usize>,
    pointer: Option<Vec2>,
    hovered: Option<usize>,
    pressed: Option<PointerCapture>,
}

impl UiScene {
    pub fn new(target: Handle<Image>) -> Self {
        Self {
            id: Uuid::new_v4(),
            target,
            scale_factor: 1.,
            nodes: vec![WidgetNode::root()],
            output: None,
            pending_updates: Vec::new(),
            pointer: None,
            hovered: None,
            pressed: None,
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

    fn index(&self, id: NodeId) -> usize {
        assert_eq!(id.scene, self.id, "widget belongs to another scene");
        id.index
    }

    /// Insert a widget under this scene's root or another widget.
    /// An explicit position overrides the parent's container layout.
    pub fn add<W: Widget>(&mut self, parent: impl Into<NodeId>, widget: W) -> WidgetId<W> {
        let parent = self.index(parent.into());
        let index = self.nodes.len();
        let child = WidgetNode::child(&mut self.nodes, parent, &widget);
        self.nodes.push(child);
        let node = self.node_id(index);
        let parts = widget.build(&mut WidgetBuilder { scene: self, node });
        self.mount(node, widget, parts)
    }

    /// Share pointer input with the widget and its existing behaviors.
    ///
    /// Returns an error without changing the scene for a foreign ID or the scene root.
    pub fn attach<B: Behavior>(
        &mut self,
        widget: impl Into<NodeId>,
        behavior: B,
    ) -> Result<BehaviorId<B>, AttachError> {
        let node = widget.into();
        if node.scene != self.id {
            return Err(AttachError::WrongScene);
        }
        if node.index == 0 {
            return Err(AttachError::SceneRoot);
        }
        Ok(self.mount(node, behavior, ()))
    }

    fn mount<W: Widget, K>(&mut self, node: NodeId, widget: W, parts: W::Parts) -> UiId<W, K> {
        let components = &mut self.nodes[node.index].components;
        let slot = components.len();
        components.push(Box::new(MountedWidget { widget, parts }));
        self.sync(node.index, slot);
        self.consider_hover(node.index);
        UiId {
            node,
            slot,
            marker: PhantomData,
        }
    }

    /// Borrow a widget or attachment. Mutations sync when the borrow ends.
    pub fn get<T: Widget, K>(&mut self, id: UiId<T, K>) -> UiMut<'_, T> {
        self.index(id.node);
        view::borrow_component(
            &mut self.nodes,
            0,
            &mut self.pending_updates,
            self.hovered,
            id,
        )
    }

    /// Read state through a shared scene reference.
    pub fn read<T: Widget, K>(&self, id: UiId<T, K>) -> &T {
        &self.mounted(id).widget
    }

    /// Borrow the parts returned by this widget's build, such as child IDs.
    pub fn parts<W: Widget>(&self, id: WidgetId<W>) -> &W::Parts {
        &self.mounted(id).parts
    }

    fn mounted<T: Widget, K>(&self, id: UiId<T, K>) -> &MountedWidget<T> {
        let component = &self.nodes[self.index(id.node)].components[id.slot];
        (component.as_ref() as &dyn Any)
            .downcast_ref()
            .expect("typed ID must match its slot")
    }

    pub fn hovered(&self, id: impl Into<NodeId>) -> bool {
        self.hovered == Some(self.index(id.into()))
    }

    fn sync(&mut self, index: usize, slot: usize) {
        let node = self.node_id(index);
        let (components, mut view) = view::borrow_node(
            &mut self.nodes,
            0,
            &mut self.pending_updates,
            self.hovered,
            node,
        );
        components[slot].sync(&mut view);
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
        if self
            .pointer
            .is_some_and(|position| self.nodes[index].contains_pointer(position))
            && self.hovered.is_none_or(|top| self.paints_above(index, top))
        {
            self.set_hovered(Some(index));
        }
    }

    fn last_descendant(&self, mut index: usize) -> usize {
        while let Some(child) = self.nodes[index].last_child {
            index = child;
        }
        index
    }

    fn hit_test(&self, position: Vec2) -> Option<usize> {
        let mut index = self.last_descendant(0);
        while index != 0 {
            let node = &self.nodes[index];
            if node.contains_pointer(position) {
                return Some(index);
            }
            index = match node.previous_sibling {
                Some(sibling) => self.last_descendant(sibling),
                None => node.parent,
            };
        }
        None
    }

    fn set_hovered(&mut self, hovered: Option<usize>) -> bool {
        if self.hovered == hovered {
            return false;
        }
        let previous = self.hovered;
        self.hovered = hovered;
        for index in [previous, hovered].into_iter().flatten() {
            for slot in 0..self.nodes[index].components.len() {
                self.sync(index, slot);
            }
        }
        true
    }

    fn dispatch(&mut self, press: &PointerCapture, event: PointerEvent) -> bool {
        let node = self.node_id(press.index);
        let (components, mut view) = view::borrow_node(
            &mut self.nodes,
            0,
            &mut self.pending_updates,
            self.hovered,
            node,
        );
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
        let hovered = position.and_then(|position| self.hit_test(position));
        self.update_pointer(position, hovered)
    }

    fn update_pointer(&mut self, position: Option<Vec2>, hovered: Option<usize>) -> bool {
        let moved = self.pointer != position;
        self.pointer = position;
        let changed = self.set_hovered(hovered);
        if moved
            && let Some(position) = position
            && let Some(mut press) = self.pressed.take()
        {
            press.consumed_drag |= self.dispatch(&press, PointerEvent::Drag(position));
            self.pressed = Some(press);
            return true;
        }
        changed
    }

    pub fn press(&mut self) -> bool {
        self.cancel_press();
        let (Some(index), Some(position)) = (self.hovered, self.pointer) else {
            return false;
        };
        let press = PointerCapture {
            index,
            component_count: self.nodes[index].components.len(),
            consumed_drag: false,
        };
        self.dispatch(&press, PointerEvent::Press(position));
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
        if self.needs_sync {
            self.mounted.sync(&mut self.view);
        }
    }
}

#[cfg(test)]
mod tests;
