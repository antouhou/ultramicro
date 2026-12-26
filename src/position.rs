use crate::{NodeId, SceneError, Transform, UiScene, WidgetNode, view::Visual};
use bevy::prelude::Vec2;

pub(super) fn validate_transform(transform: &Transform) -> Result<(), SceneError> {
    if transform
        .rows_world()
        .into_iter()
        .flatten()
        .all(f32::is_finite)
    {
        Ok(())
    } else {
        Err(SceneError::InvalidTransform)
    }
}

impl Visual {
    fn local_transform(&self) -> Transform {
        self.local_transform.as_deref().cloned().unwrap_or_default()
    }

    fn scene_translation(&self) -> Transform {
        Transform::new()
            .with_position_relative_to_parent(self.scene_position.x, self.scene_position.y)
            .compose_2(&Transform::new())
    }

    fn set_local_transform(&mut self, transform: Transform) {
        if transform == Transform::new() {
            self.local_transform = None;
        } else {
            **self.local_transform.get_or_insert_with(Box::default) = transform;
        }
    }

    fn composed_transform(&self, parent: &Visual) -> Transform {
        let mut world = self.local_transform();
        // Layout and the caller's offset both precede parent perspective.
        world.position_relative_to_parent.0 += self.position.x;
        world.position_relative_to_parent.1 += self.position.y;
        match &parent.world_transform {
            Some(parent_world) => world.compose(parent_world),
            None => world.compose(&parent.scene_translation()),
        }
        world
    }

    pub(super) fn resolve_transform(&mut self, parent: &Visual) {
        self.scene_position = parent.scene_position + self.position;
        if self.local_transform.is_none() && parent.world_transform.is_none() {
            self.world_transform = None;
        } else {
            let world = self.composed_transform(parent);
            **self.world_transform.get_or_insert_with(Box::default) = world;
        }
    }

    pub(super) fn validate_placement(&self) -> Result<(), SceneError> {
        if !self.scene_position.is_finite() {
            return Err(SceneError::InvalidPosition);
        }
        if let Some(world) = &self.world_transform {
            validate_transform(world)?;
        }
        Ok(())
    }

    pub(super) fn local_point(&self, position: Vec2) -> Option<Vec2> {
        let Some(world) = &self.world_transform else {
            return Some(position - self.scene_position);
        };
        let local = Vec2::from(world.project_screen_point_to_local_2d(position.into())?);
        local.is_finite().then_some(local)
    }
}

impl WidgetNode {
    fn viewport_position(&self, size: Vec2) -> Option<Vec2> {
        let (anchor, offset) = self.viewport_anchor?;
        Some(anchor.offset(size - self.visual.bounds.size()) + offset)
    }
}

impl UiScene {
    fn resolve_viewport(&mut self, size: Vec2) -> Result<(), SceneError> {
        let mut child = self.nodes[0].last_child;
        while let Some(index) = child {
            let node = &mut self.nodes[index];
            child = node.previous_sibling;
            if let Some(position) = node.viewport_position(size)
                && node.visual.position != position
            {
                node.visual.position = position;
                self.resolve_transforms(index)?;
            }
        }
        Ok(())
    }

    pub(super) fn viewport_size(&self) -> Vec2 {
        self.nodes[0].visual.bounds.size()
    }

    // Window layers resolve hover together after all viewports have moved.
    pub(super) fn resize_viewport(&mut self, size: Vec2) -> Result<bool, SceneError> {
        if !size.is_finite() || size.min_element() < 0. {
            return Err(SceneError::InvalidViewportSize);
        }
        let previous = self.viewport_size();
        if previous == size {
            return Ok(false);
        }
        if let Err(error) = self.resolve_viewport(size) {
            self.resolve_viewport(previous)?;
            return Err(error);
        }
        self.nodes[0].visual.bounds.max = size;
        let mut child = self.nodes[0].last_child;
        let mut moved = false;
        while let Some(index) = child {
            let node = &self.nodes[index];
            child = node.previous_sibling;
            if node
                .viewport_position(previous)
                .is_some_and(|position| position != node.visual.position)
            {
                self.queue_transforms(index);
                moved = true;
            }
        }
        if moved {
            self.clear_invalid_focus();
        }
        Ok(moved)
    }

    /// Resize the logical viewport. Only anchored root children move.
    pub fn set_viewport_size(&mut self, size: Vec2) -> Result<(), SceneError> {
        if self.resize_viewport(size)? {
            self.refresh_hit(0);
            self.cancel_unprojectable_press(0);
        }
        Ok(())
    }

    /// The widget's top left in logical pixels relative to its parent.
    pub fn position(&self, id: impl Into<NodeId>) -> Result<Vec2, SceneError> {
        Ok(self.nodes[self.widget_index(id.into())?].visual.position)
    }

    /// The widget's own transform, excluding layout and ancestors.
    pub fn transform(&self, id: impl Into<NodeId>) -> Result<Transform, SceneError> {
        let visual = &self.nodes[self.widget_index(id.into())?].visual;
        Ok(visual.local_transform())
    }

    /// Maps widget-local coordinates to scene coordinates, including layout and ancestors.
    pub fn world_transform(&self, id: impl Into<NodeId>) -> Result<Transform, SceneError> {
        let node = &self.nodes[self.widget_index(id.into())?];
        Ok(match node.visual.world_transform.as_deref() {
            Some(world) => world.clone(),
            None => node
                .visual
                .composed_transform(&self.nodes[node.parent].visual),
        })
    }

    fn resolve_transforms(&mut self, root: usize) -> Result<(), SceneError> {
        let mut next = Some(root);
        while let Some(index) = next {
            let (parent, node) = self.nodes.parent_and_child(index);
            node.visual.resolve_transform(&parent.visual);
            node.visual.validate_placement()?;
            next = self.next_in_subtree(root, index, true);
        }
        Ok(())
    }

    /// Move a subtree relative to its parent without changing sibling layout.
    /// This clears any anchor even if the position stays the same.
    pub fn set_position(
        &mut self,
        id: impl Into<NodeId>,
        position: Vec2,
    ) -> Result<(), SceneError> {
        let root = self.widget_index(id.into())?;
        if !position.is_finite() {
            return Err(SceneError::InvalidPosition);
        }
        let previous = self.nodes[root].visual.position;
        if previous != position {
            self.nodes[root].visual.position = position;
            if let Err(error) = self.resolve_transforms(root) {
                self.nodes[root].visual.position = previous;
                self.resolve_transforms(root)?;
                return Err(error);
            }
            self.transforms_changed(root);
        }
        self.nodes[root].viewport_anchor = None;
        Ok(())
    }

    /// Transform the widget, its descendants and their hit regions without reflow.
    /// The pivot is widget-local. The transform's position adds to layout.
    /// Pass `Transform::new()` to reset.
    pub fn set_transform(
        &mut self,
        id: impl Into<NodeId>,
        mut transform: Transform,
    ) -> Result<(), SceneError> {
        let root = self.widget_index(id.into())?;
        transform.compose(&Transform::new());
        let visual = &mut self.nodes[root].visual;
        let previous = visual.local_transform();
        if previous == transform {
            return Ok(());
        }
        validate_transform(&transform)?;
        visual.set_local_transform(transform);
        if let Err(error) = self.resolve_transforms(root) {
            self.nodes[root].visual.set_local_transform(previous);
            self.resolve_transforms(root)?;
            return Err(error);
        }
        self.transforms_changed(root);
        Ok(())
    }

    fn transforms_changed(&mut self, root: usize) {
        self.clear_invalid_focus();
        self.queue_transforms(root);
        self.refresh_hit(root);
        self.cancel_unprojectable_press(root);
    }

    fn queue_transforms(&mut self, root: usize) {
        let mut next = Some(root);
        while let Some(index) = next {
            let visual = &mut self.nodes[index].visual;
            if !visual.parts.is_empty() {
                visual.transform_dirty = true;
                visual.queue_update(index, &mut self.pending_updates);
            }
            next = self.next_in_subtree(root, index, true);
        }
    }

    pub(super) fn cancel_unprojectable_press(&mut self, root: usize) {
        if let Some(press) = &self.pressed
            && self.in_subtree(root, press.index)
            && self.nodes[press.index]
                .visual
                .local_point(press.last_position)
                .is_none()
        {
            self.cancel_press();
        }
    }
}
