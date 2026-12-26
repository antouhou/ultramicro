use crate::{AnimationOwner, NodeId, SceneError, UiScene, view::Drawing};

#[derive(Default)]
pub(super) struct RemovedVisuals {
    pub roots: Vec<usize>,
    pub shapes: Vec<u64>,
    pub captions: Vec<u64>,
}

impl UiScene {
    pub(super) fn in_subtree(&self, root: usize, index: usize) -> bool {
        self.ancestor_at_depth(index, self.nodes[root].depth) == root
    }

    /// Remove the widget, its behaviors and all descendants. Surviving
    /// widgets keep their positions and IDs.
    pub fn remove(&mut self, id: impl Into<NodeId>) -> Result<(), SceneError> {
        let root = self.widget_index(id.into())?;
        if self
            .focused
            .is_some_and(|index| self.in_subtree(root, index))
        {
            self.clear_focus();
        }
        if self
            .pressed
            .as_ref()
            .is_some_and(|press| self.in_subtree(root, press.index))
        {
            self.cancel_press();
        }
        let removed_hit = self.hit.is_some_and(|index| self.in_subtree(root, index));
        if removed_hit {
            self.set_hit(None);
        }

        let node = &self.nodes[root];
        let parent = node.parent;
        let previous = node.previous_sibling;
        let next = node.next_sibling;
        if let Some(visual) = node.visual.root {
            self.removed_visuals.roots.push(visual);
        }
        if let Some(next) = next {
            self.nodes[next].previous_sibling = previous;
        } else {
            self.nodes[parent].last_child = previous;
        }
        if let Some(previous) = previous {
            self.nodes[previous].next_sibling = next;
        }

        // Visit children before parents so no temporary list of IDs is needed.
        let mut index = self.last_descendant(root);
        loop {
            let removed = self.nodes.take(index);
            for component_slot in 0..removed.components.len() {
                self.animations.remove(AnimationOwner {
                    node_index: index,
                    component_slot,
                });
            }
            for part in removed.visual.parts {
                match part.drawing {
                    Drawing::Shape { key: Some(key), .. } => self.removed_visuals.shapes.push(key),
                    Drawing::Text(caption) => self.removed_visuals.captions.extend(caption.key),
                    Drawing::Shape { key: None, .. } => {}
                }
            }
            if index == root {
                break;
            }
            index = match removed.previous_sibling {
                Some(sibling) => self.last_descendant(sibling),
                None => removed.parent,
            };
        }
        self.nodes.compact();
        if removed_hit {
            self.refresh_hit(0);
        }
        Ok(())
    }
}
