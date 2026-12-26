use crate::{NodeId, UiScene, view};
use thiserror::Error;

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum SceneError {
    #[error("the widget belongs to another scene")]
    WrongScene,
    #[error("the scene root is not a widget")]
    SceneRoot,
    #[error("the widget was removed")]
    WidgetRemoved,
    #[error("expected a direct child of this widget")]
    NotDirectChild,
    #[error("the visual part belongs to a different widget")]
    WrongOwner,
    #[error("the ID does not match the widget or behavior")]
    InvalidComponent,
    #[error("the target cannot receive focus")]
    NotFocusable,
    #[error("the entry target must be a descendant of this scope")]
    OutsideScope,
    #[error("viewport dimensions must be finite and nonnegative")]
    InvalidViewportSize,
    #[error("widget position must be finite")]
    InvalidPosition,
    #[error("transform must be finite")]
    InvalidTransform,
    #[error("animation target must be finite")]
    InvalidAnimationTarget,
    #[error(
        "duration and delay must be nonnegative and representable, with a positive duration for repeats"
    )]
    InvalidAnimationTime,
    #[error("the widget did not request this animation")]
    UnknownAnimation,
    #[error("another component on the widget already uses this animation key")]
    AnimationKeyInUse,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct InternalWidgetState {
    pub(super) visible: bool,
    pub(super) enabled: bool,
}

impl Default for InternalWidgetState {
    fn default() -> Self {
        Self {
            visible: true,
            enabled: true,
        }
    }
}

impl InternalWidgetState {
    fn inherited(self, parent: Self) -> Self {
        Self {
            visible: self.visible && parent.visible,
            enabled: self.enabled && parent.enabled,
        }
    }
}

impl UiScene {
    pub(super) fn widget_index(&self, id: NodeId) -> Result<usize, SceneError> {
        let index = self.index(id)?;
        if index == 0 {
            return Err(SceneError::SceneRoot);
        }
        Ok(index)
    }

    /// Whether this widget and all its ancestors are visible.
    pub fn visible(&self, id: impl Into<NodeId>) -> Result<bool, SceneError> {
        Ok(self.nodes[self.widget_index(id.into())?].effective.visible)
    }

    /// Whether this widget and all its ancestors are enabled.
    pub fn enabled(&self, id: impl Into<NodeId>) -> Result<bool, SceneError> {
        Ok(self.nodes[self.widget_index(id.into())?].effective.enabled)
    }

    fn propagate_state(&mut self, root: usize) -> bool {
        let mut next = Some(root);
        while let Some(index) = next {
            let node = &self.nodes[index];
            let effective = node.local.inherited(self.nodes[node.parent].effective);
            let changed = node.effective != effective;
            if changed {
                self.nodes[index].effective = effective;
            } else if index == root {
                return false;
            }
            next = self.next_in_subtree(root, index, changed);
        }
        true
    }

    fn cancel_inactive_input(&mut self) {
        self.clear_invalid_focus();
        if self.pressed.as_ref().is_some_and(|press| {
            let state = self.nodes[press.index].effective;
            !state.visible || !state.enabled
        }) {
            self.cancel_press();
        }
    }

    /// Hide or show this subtree without changing layout or child preferences.
    pub fn set_visible(&mut self, id: impl Into<NodeId>, visible: bool) -> Result<(), SceneError> {
        let index = self.widget_index(id.into())?;
        let node = &mut self.nodes[index];
        if node.local.visible != visible {
            node.local.visible = visible;
            node.visual.clip_dirty = true;
            node.visual.queue_update(index, &mut self.pending_updates);
            if self.propagate_state(index) {
                self.refresh_hit(index);
                self.cancel_inactive_input();
            }
        }
        Ok(())
    }

    /// Disabled controls block presses in their hit regions but receive no input.
    pub fn set_enabled(&mut self, id: impl Into<NodeId>, enabled: bool) -> Result<(), SceneError> {
        let root = self.widget_index(id.into())?;
        self.nodes[root].local.enabled = enabled;
        if !self.propagate_state(root) {
            return Ok(());
        }

        // Disabled controls still block hits. Resolve hover before any callback
        // can access this widget or one of its descendants.
        self.hovered = self
            .hit
            .filter(|&index| self.nodes[index].effective.enabled);
        self.cancel_inactive_input();

        let mut result = Ok(());
        let mut next = Some(root);
        while let Some(index) = next {
            // Locally disabled descendants and their children did not change.
            let changed = index == root || self.nodes[index].local.enabled;
            if changed {
                for slot in 0..self.nodes[index].components.len() {
                    view::collect_sync_error(&mut result, self.sync(index, slot));
                }
            }
            next = self.next_in_subtree(root, index, changed);
        }
        result
    }
}
