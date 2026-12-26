use super::Direction;
use crate::{NodeId, SceneError, UiScene};
use std::mem;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Traversal {
    /// Prefer the closest row or column, then the best alignment within it.
    #[default]
    ClosestInEdgeBand,
    /// Require overlap perpendicular to the requested direction.
    Projection,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScopeEntry {
    #[default]
    Spatial,
    /// Restore the last focused descendant if still eligible.
    Remembered,
    /// Prefer this descendant, falling back to spatial entry.
    Focus(NodeId),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EdgeAction {
    /// Continue the search in the parent scope.
    #[default]
    Escape,
    /// Stay put and report the attempt through UiScene::take_edge.
    Stop,
    /// Move to the opposite edge of this scope.
    Wrap,
    /// Jump to a target, which may be outside this scope.
    Focus(NodeId),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NavigationScope {
    pub(super) traversal: Traversal,
    pub(super) entry: ScopeEntry,
    pub(super) edges: [EdgeAction; 4],
}

impl NavigationScope {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn traversal(mut self, traversal: Traversal) -> Self {
        self.traversal = traversal;
        self
    }

    pub fn entry(mut self, entry: ScopeEntry) -> Self {
        self.entry = entry;
        self
    }

    pub fn edges(mut self, action: EdgeAction) -> Self {
        self.edges.fill(action);
        self
    }

    pub fn edge(mut self, direction: Direction, action: EdgeAction) -> Self {
        self.edges[direction as usize] = action;
        self
    }
}

pub(crate) struct Scope {
    pub(super) settings: NavigationScope,
    pub(super) remembered: Option<usize>,
    pub(super) stopped: [bool; 4],
}

impl UiScene {
    /// Override geometric movement. Unavailable targets fall back to spatial search.
    pub fn set_neighbor(
        &mut self,
        from: impl Into<NodeId>,
        direction: Direction,
        to: impl Into<NodeId>,
    ) -> Result<(), SceneError> {
        let from = self.widget_index(from.into())?;
        let to = self.index(to.into())?;
        self.nodes[from].neighbors.get_or_insert_with(Box::default)[direction as usize] = Some(to);
        Ok(())
    }

    pub fn clear_neighbor(
        &mut self,
        from: impl Into<NodeId>,
        direction: Direction,
    ) -> Result<(), SceneError> {
        let from = self.widget_index(from.into())?;
        let neighbors = &mut self.nodes[from].neighbors;
        if let Some(targets) = neighbors {
            targets[direction as usize] = None;
            if targets.iter().all(Option::is_none) {
                *neighbors = None;
            }
        }
        Ok(())
    }

    /// Group descendants for directional movement. The root may also be configured.
    pub fn set_navigation_scope(
        &mut self,
        id: impl Into<NodeId>,
        settings: NavigationScope,
    ) -> Result<(), SceneError> {
        let index = self.index(id.into())?;
        if let ScopeEntry::Focus(target) = settings.entry {
            let target = self.index(target)?;
            if target == index || !self.in_subtree(index, target) {
                return Err(SceneError::OutsideScope);
            }
        }
        for edge in settings.edges {
            if let EdgeAction::Focus(target) = edge {
                self.index(target)?;
            }
        }
        let remembered = self
            .focused
            .filter(|&focused| focused != index && self.in_subtree(index, focused));
        self.nodes[index].scope = Some(Box::new(Scope {
            settings,
            remembered,
            stopped: [false; 4],
        }));
        Ok(())
    }

    pub fn clear_navigation_scope(&mut self, id: impl Into<NodeId>) -> Result<(), SceneError> {
        let index = self.index(id.into())?;
        self.nodes[index].scope = None;
        Ok(())
    }

    /// Consume any attempts stopped at this edge since the previous read.
    pub fn take_edge(
        &mut self,
        id: impl Into<NodeId>,
        direction: Direction,
    ) -> Result<bool, SceneError> {
        let index = self.index(id.into())?;
        Ok(self.nodes[index]
            .scope
            .as_mut()
            .is_some_and(|scope| mem::take(&mut scope.stopped[direction as usize])))
    }

    pub(super) fn remember_focus(&mut self, focused: usize) {
        let mut index = focused;
        while index != 0 {
            index = self.nodes[index].parent;
            if let Some(scope) = &mut self.nodes[index].scope {
                scope.remembered = Some(focused);
            }
        }
    }
}
