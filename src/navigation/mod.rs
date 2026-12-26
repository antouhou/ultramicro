use crate::{NodeId, SceneError, UiScene, WidgetNode, view};
use bevy::prelude::{Rect, Vec2};
pub(super) use scope::Scope;
pub use scope::{EdgeAction, NavigationScope, ScopeEntry, Traversal};
use std::mem;

mod resolution;
mod scope;
mod spatial;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NavigationAction {
    Move(Direction),
    Activate,
    Cancel,
}

impl WidgetNode {
    fn screen_bounds(&self) -> Option<Rect> {
        let visual = &self.visual;
        let Rect { min, max } = visual.bounds;
        if !self.effective.visible || !self.effective.enabled || visual.bounds.is_empty() {
            return None;
        }
        let bounds = if let Some(world) = &visual.world_transform {
            let mut bounds = Rect::EMPTY;
            for (x, y) in [
                (min.x, min.y),
                (max.x, min.y),
                (max.x, max.y),
                (min.x, max.y),
            ] {
                let point = Vec2::from(world.transform_local_point2d_to_world(x, y));
                if !point.is_finite() {
                    return None;
                }
                bounds = bounds.union_point(point);
            }
            // A rotated control can collapse to a line with a nonempty bounding box.
            visual.local_point(bounds.center())?;
            bounds
        } else {
            Rect {
                min: min + visual.scene_position,
                max: max + visual.scene_position,
            }
        };
        (!bounds.is_empty() && bounds.size().is_finite()).then_some(bounds)
    }

    fn can_focus(&self) -> bool {
        self.focusable && self.screen_bounds().is_some()
    }
}

impl UiScene {
    /// Allow WindowUi to route navigation while this scene has focus. Enabled by default.
    pub fn set_automatic_navigation(&mut self, enabled: bool) {
        self.automatic_navigation = enabled;
    }

    pub fn focused_widget(&self) -> Option<NodeId> {
        self.focused.map(|index| self.node_id(index))
    }

    pub fn focused(&self, id: impl Into<NodeId>) -> Result<bool, SceneError> {
        Ok(self.focused == Some(self.widget_index(id.into())?))
    }

    pub fn focus(&mut self, id: impl Into<NodeId>) -> Result<(), SceneError> {
        let index = self.index(id.into())?;
        if index == 0 && self.nodes[index].scope.is_none() {
            return Err(SceneError::SceneRoot);
        }
        let target = self
            .focus_target(index, None)
            .ok_or(SceneError::NotFocusable)?;
        self.change_focus(Some(target))
    }

    pub fn clear_focus(&mut self) {
        self.change_focus(None)
            .unwrap_or_else(view::report_sync_error);
    }

    pub(super) fn clear_invalid_focus(&mut self) {
        if self
            .focused
            .is_some_and(|index| !self.nodes[index].can_focus())
        {
            self.clear_focus();
        }
    }

    fn change_focus(&mut self, next: Option<usize>) -> Result<(), SceneError> {
        if self.focused == next {
            return Ok(());
        }
        let previous = mem::replace(&mut self.focused, next);
        if let Some(index) = next {
            self.remember_focus(index);
        }
        let mut result = Ok(());
        for index in [previous, next].into_iter().flatten() {
            let (components, mut view) = self.components_mut(index);
            for component in components {
                component.focus_changed(view.focused());
                view::collect_sync_error(&mut result, component.sync(&mut view));
            }
        }
        result
    }

    /// Deliver one action and report whether the scene consumed it.
    pub fn navigate(&mut self, action: NavigationAction) -> bool {
        let Some(index) = self.focused else {
            return false;
        };
        let (components, mut view) = self.components_mut(index);
        for component in components {
            let consumed = component.navigate(action);
            component
                .sync(&mut view)
                .unwrap_or_else(view::report_sync_error);
            if consumed {
                return true;
            }
        }
        match action {
            NavigationAction::Move(direction) => self.move_focus(index, direction),
            NavigationAction::Activate => false,
            NavigationAction::Cancel => {
                self.pending_cancel = true;
                true
            }
        }
    }

    /// Consume any cancel requests left unhandled by the focused control.
    pub fn take_cancel(&mut self) -> bool {
        mem::take(&mut self.pending_cancel)
    }
}
