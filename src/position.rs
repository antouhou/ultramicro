use crate::{NodeId, SceneError, UiScene};
use bevy::prelude::Vec2;

impl UiScene {
    /// The widget's top left in logical pixels relative to its parent.
    pub fn position(&self, id: impl Into<NodeId>) -> Result<Vec2, SceneError> {
        Ok(self.nodes[self.widget_index(id.into())?].visual.position)
    }

    fn resolve_positions(&mut self, root: usize, position: Vec2) -> Result<(), SceneError> {
        self.nodes[root].visual.position = position;
        let mut result = Ok(());
        let mut next = Some(root);
        while let Some(index) = next {
            let parent = self.nodes[index].parent;
            let origin = self.nodes[parent].visual.scene_position;
            let visual = &mut self.nodes[index].visual;
            visual.scene_position = origin + visual.position;
            if !visual.scene_position.is_finite() {
                result = Err(SceneError::InvalidPosition);
            }
            next = self.next_in_subtree(root, index, true);
        }
        result
    }

    /// Move a subtree relative to its parent without changing sibling layout.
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
        if previous == position {
            return Ok(());
        }
        // A finite local position can still overflow in a descendant. Only
        // queue drawings after every position in the subtree is valid.
        if let Err(error) = self.resolve_positions(root, position) {
            self.resolve_positions(root, previous)?;
            return Err(error);
        }
        let mut next = Some(root);
        while let Some(index) = next {
            let visual = &mut self.nodes[index].visual;
            if !visual.parts.is_empty() {
                visual.position_dirty = true;
                visual.queue_update(index, &mut self.pending_updates);
            }
            next = self.next_in_subtree(root, index, true);
        }
        self.refresh_hit(root);
        Ok(())
    }
}
