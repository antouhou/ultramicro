use super::{
    Direction, EdgeAction, ScopeEntry, Traversal,
    spatial::{Candidate, Search},
};
use crate::{UiScene, view};

struct ScopeSearch {
    root: usize,
    next: Option<usize>,
    traversal: Traversal,
    first_candidate: usize,
    entering: bool,
    preferred_scope: Option<usize>,
    preferred_widget: Option<usize>,
}

impl ScopeSearch {
    fn candidate(
        &self,
        scene: &UiScene,
        search: Search,
        index: usize,
        target: usize,
    ) -> Option<Candidate> {
        let position = |node: usize| {
            search.candidate(
                scene.nodes[node].screen_bounds()?,
                self.traversal,
                self.entering,
                self.preferred_scope
                    .is_some_and(|root| scene.in_subtree(root, target)),
            )
        };
        // An unsized row or column can have children outside its own bounds.
        let position = if index == target {
            position(index)?
        } else {
            position(index).or_else(|| position(target))?
        };
        Some(Candidate { position, target })
    }
}

impl UiScene {
    fn scope_of(&self, mut index: usize) -> usize {
        while index != 0 && self.nodes[index].scope.is_none() {
            index = self.nodes[index].parent;
        }
        index
    }

    fn edge_action(&self, scope: usize, direction: Direction) -> EdgeAction {
        self.nodes[scope]
            .scope
            .as_ref()
            .map_or(EdgeAction::Escape, |scope| {
                scope.settings.edges[direction as usize]
            })
    }

    fn can_leave(&self, mut scope: usize, direction: Direction, target: usize) -> bool {
        while !self.in_subtree(scope, target) {
            if self.edge_action(scope, direction) != EdgeAction::Escape {
                return false;
            }
            scope = self.scope_of(self.nodes[scope].parent);
        }
        true
    }

    fn preferred_entry(&self, root: usize) -> Option<usize> {
        let scope = self.nodes[root].scope.as_ref()?;
        let entry = match scope.settings.entry {
            ScopeEntry::Spatial => return None,
            ScopeEntry::Remembered => scope.remembered?,
            ScopeEntry::Focus(id) => id.index,
        };
        (self.nodes.contains(entry)
            && self.nodes[entry].scope.is_none()
            && self.nodes[entry].can_focus())
        .then_some(entry)
    }

    pub(super) fn focus_target(&self, index: usize, movement: Option<Search>) -> Option<usize> {
        if !self.nodes.contains(index) {
            return None;
        }
        let node = &self.nodes[index];
        if node.scope.is_some() {
            // Explicit links can enter a scope even when no child lines up.
            self.preferred_entry(index)
                .or_else(|| {
                    movement
                        .and_then(|search| self.search_scope(index, search.wrapped(), None, true))
                })
                .or_else(|| self.search_scope(index, Search::first(), None, true))
                .or_else(|| node.can_focus().then_some(index))
        } else {
            node.can_focus().then_some(index)
        }
    }

    fn scope_search(&self, root: usize, first_candidate: usize, entering: bool) -> ScopeSearch {
        let settings = self.nodes[root]
            .scope
            .as_ref()
            .map_or_else(Default::default, |scope| scope.settings);
        let preferred_scope = match settings.entry {
            ScopeEntry::Focus(id)
                if entering
                    && self.nodes.contains(id.index)
                    && self.nodes[id.index].scope.is_some() =>
            {
                Some(id.index)
            }
            _ => None,
        };
        ScopeSearch {
            root,
            next: self.nodes[root].last_child,
            traversal: settings.traversal,
            preferred_scope,
            preferred_widget: None,
            first_candidate,
            entering,
        }
    }

    // Reduce each nested scope to a single eligible target before comparing
    // it to siblings. Skip whole branches when climbing out of a scope.
    fn search_scope(
        &self,
        root: usize,
        search: Search,
        excluded: Option<usize>,
        entering: bool,
    ) -> Option<usize> {
        let mut parents = Vec::new();
        let mut candidates = Vec::new();
        let mut current = self.scope_search(root, 0, entering);
        loop {
            while let Some(index) = current.next {
                let node = &self.nodes[index];
                let active =
                    Some(index) != excluded && node.effective.enabled && node.effective.visible;
                current.next =
                    self.next_in_subtree(current.root, index, active && node.scope.is_none());
                if !active
                    || (!node.focusable && node.scope.is_none())
                    || self.focused == Some(index) && !entering
                {
                    continue;
                }
                if node.scope.is_some() {
                    let mut child = self.scope_search(index, candidates.len(), true);
                    // An explicit entry can pass through intermediate scopes.
                    if let Some(through) = current.preferred_scope.filter(|&preferred| {
                        preferred != index && self.in_subtree(index, preferred)
                    }) {
                        child.preferred_scope = Some(through);
                    } else {
                        child.preferred_widget = self
                            .preferred_entry(index)
                            .filter(|&target| entering || self.focused != Some(target));
                    }
                    parents.push(current);
                    current = child;
                    continue;
                }
                if let Some(candidate) = current.candidate(self, search, index, index) {
                    candidates.push(candidate);
                }
            }
            let target = search.choose(&candidates[current.first_candidate..], current.traversal);
            let Some(parent) = parents.pop() else {
                return target;
            };
            candidates.truncate(current.first_candidate);
            // Use the aligned child to reach the group, then honor its entry policy.
            if let Some(target) = target
                .or(current.preferred_widget)
                .or_else(|| self.nodes[current.root].can_focus().then_some(current.root))
                && let Some(mut candidate) = parent.candidate(self, search, current.root, target)
            {
                candidate.target = current.preferred_widget.unwrap_or(target);
                candidates.push(candidate);
            }
            current = parent;
        }
    }

    pub(super) fn move_focus(&mut self, source: usize, direction: Direction) -> bool {
        let Some(bounds) = self.nodes[source].screen_bounds() else {
            return false;
        };
        let search = Search::movement(direction, bounds);
        let mut scope = self.scope_of(source);
        if let Some(neighbors) = &self.nodes[source].neighbors
            && let Some(index) = neighbors[direction as usize]
            && let Some(target) = self.focus_target(index, Some(search))
            && source != target
            && self.can_leave(scope, direction, target)
        {
            self.change_focus(Some(target))
                .unwrap_or_else(view::report_sync_error);
            return true;
        }
        let mut excluded = None;
        loop {
            if let Some(target) = self.search_scope(scope, search, excluded, false) {
                self.change_focus(Some(target))
                    .unwrap_or_else(view::report_sync_error);
                return true;
            }
            match self.edge_action(scope, direction) {
                EdgeAction::Escape if scope == 0 => return false,
                EdgeAction::Escape => {}
                EdgeAction::Stop => {
                    if let Some(scope) = &mut self.nodes[scope].scope {
                        scope.stopped[direction as usize] = true;
                    }
                    return true;
                }
                EdgeAction::Wrap => {
                    if let Some(target) = self.search_scope(scope, search.wrapped(), None, false) {
                        self.change_focus(Some(target))
                            .unwrap_or_else(view::report_sync_error);
                    }
                    return true;
                }
                EdgeAction::Focus(id) => {
                    let Some(target) = self.focus_target(id.index, Some(search)) else {
                        return true;
                    };
                    // The jump overrides this edge alone. An enclosing dialog
                    // still decides whether focus can leave it.
                    let parent = self.scope_of(self.nodes[scope].parent);
                    if self.can_leave(parent, direction, target) {
                        self.change_focus(Some(target))
                            .unwrap_or_else(view::report_sync_error);
                        return true;
                    }
                }
            }
            excluded = Some(scope);
            scope = self.scope_of(self.nodes[scope].parent);
        }
    }
}
