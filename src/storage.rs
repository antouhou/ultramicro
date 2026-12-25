use crate::{SceneError, TextStyleDefaults, WidgetNode};
use bevy::platform::collections::HashMap;
use std::{
    mem,
    ops::{Index, IndexMut},
};

pub(super) struct NodeSlice<'a> {
    entries: &'a mut [WidgetNode],
    slots: &'a HashMap<usize, usize>,
    start: usize,
}

impl<'a> NodeSlice<'a> {
    pub(super) fn borrow(&mut self) -> NodeSlice<'_> {
        NodeSlice {
            entries: self.entries,
            slots: self.slots,
            start: self.start,
        }
    }

    pub(super) fn scene_contains(&self, id: usize) -> bool {
        self.slots.contains_key(&id)
    }

    pub(super) fn check_child(&self, parent: usize, child: usize) -> Result<(), SceneError> {
        let slot = self.slots.get(&child).ok_or(SceneError::WidgetRemoved)?;
        if *slot < self.start || self.entries[*slot - self.start].parent != parent {
            return Err(SceneError::NotDirectChild);
        }
        Ok(())
    }

    pub(super) fn split(self, id: usize) -> (&'a mut WidgetNode, Self) {
        let index = self.slots[&id] - self.start;
        let (before, after) = self.entries.split_at_mut(index + 1);
        (
            &mut before[index],
            Self {
                entries: after,
                slots: self.slots,
                start: self.start + index + 1,
            },
        )
    }
}

// Insertion order keeps each parent before its children. IDs stay fixed when
// the backing storage is compacted and also determine sibling paint order.
pub(super) struct WidgetNodes {
    pub(super) base_text_style: TextStyleDefaults,
    entries: Vec<WidgetNode>,
    slots: HashMap<usize, usize>,
    next_id: usize,
    first_unattached: usize,
}

impl WidgetNodes {
    pub(super) fn new() -> Self {
        let base_text_style = TextStyleDefaults::default();
        Self {
            entries: vec![WidgetNode::root(base_text_style.child())],
            base_text_style,
            slots: HashMap::from_iter([(0, 0)]),
            next_id: 1,
            first_unattached: 0,
        }
    }

    pub(super) fn next_id(&self) -> usize {
        self.next_id
    }

    pub(super) fn push(&mut self, node: WidgetNode) {
        self.slots.insert(node.id, self.entries.len());
        self.next_id += 1;
        self.entries.push(node);
    }

    pub(super) fn contains(&self, id: usize) -> bool {
        self.slots.contains_key(&id)
    }

    pub(super) fn parent_and_child(&mut self, id: usize) -> (&WidgetNode, &mut WidgetNode) {
        let (before, children) = self.entries.split_at_mut(self.slots[&id]);
        let child = &mut children[0];
        (&before[self.slots[&child.parent]], child)
    }

    pub(super) fn borrow(&mut self) -> NodeSlice<'_> {
        NodeSlice {
            entries: &mut self.entries,
            slots: &self.slots,
            start: 0,
        }
    }

    // Only used for an unpublished branch. Never reuse its IDs.
    pub(super) fn discard_from(&mut self, first: usize) {
        for node in self.entries.drain(self.slots[&first]..) {
            self.slots.remove(&node.id);
        }
    }

    pub(super) fn take(&mut self, id: usize) -> WidgetNode {
        let slot = self.slots[&id];
        self.slots.remove(&id);
        mem::replace(
            &mut self.entries[slot],
            WidgetNode {
                id,
                ..WidgetNode::root(self.base_text_style.child())
            },
        )
    }

    // Avoid shifting all survivors for each individual removal.
    pub(super) fn compact(&mut self) {
        if self.slots.len() > self.entries.len() / 2 {
            return;
        }
        let mut retained = 0;
        let mut attached = 0;
        self.entries.retain(|node| {
            let Some(slot) = self.slots.get_mut(&node.id) else {
                return false;
            };
            if *slot < self.first_unattached {
                attached += 1;
            }
            *slot = retained;
            retained += 1;
            true
        });
        self.first_unattached = attached;
    }

    pub(super) fn next_unattached(&mut self) -> Option<usize> {
        while let Some(node) = self.entries.get(self.first_unattached) {
            if self.contains(node.id) {
                return Some(node.id);
            }
            self.first_unattached += 1;
        }
        None
    }

    pub(super) fn mark_attached(&mut self) {
        self.first_unattached += 1;
    }
}

impl Index<usize> for WidgetNodes {
    type Output = WidgetNode;

    fn index(&self, id: usize) -> &Self::Output {
        &self.entries[self.slots[&id]]
    }
}

impl IndexMut<usize> for WidgetNodes {
    fn index_mut(&mut self, id: usize) -> &mut Self::Output {
        &mut self.entries[self.slots[&id]]
    }
}
