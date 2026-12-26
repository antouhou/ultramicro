use super::{Direction, Traversal};
use bevy::prelude::{Rect, Vec2};
use std::cmp::Ordering;

impl Direction {
    // Use x for forward progress and y for alignment in every direction.
    fn axes(self, rect: Rect) -> Rect {
        let Rect { min, max } = rect;
        match self {
            Self::Right => rect,
            Self::Left => Rect::new(-max.x, min.y, -min.x, max.y),
            Self::Down => Rect::new(min.y, min.x, max.y, max.x),
            Self::Up => Rect::new(-max.y, min.x, -min.y, max.x),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Search {
    direction: Direction,
    origin: Option<Rect>,
    wrap: bool,
}

impl Search {
    pub(super) fn first() -> Self {
        Self {
            direction: Direction::Down,
            origin: None,
            wrap: false,
        }
    }

    pub(super) fn movement(direction: Direction, origin: Rect) -> Self {
        Self {
            direction,
            origin: Some(direction.axes(origin)),
            wrap: false,
        }
    }

    pub(super) fn wrapped(self) -> Self {
        Self { wrap: true, ..self }
    }

    pub(super) fn candidate(
        self,
        bounds: Rect,
        traversal: Traversal,
        entering: bool,
        preferred: bool,
    ) -> Option<Position> {
        let rect = self.direction.axes(bounds);
        let mut position = Position {
            rect,
            gap: 0.,
            center: 0.,
            overlaps: false,
            preferred,
        };
        if preferred {
            return Some(position);
        }
        let Some(origin) = self.origin else {
            return Some(position);
        };
        let gap = (origin.min.y - rect.max.y).max(rect.min.y - origin.max.y);
        position.overlaps = gap < 0.;
        position.gap = gap.max(0.);
        position.center = (midpoint(rect).y - midpoint(origin).y).abs();
        if traversal == Traversal::Projection && !position.overlaps {
            return None;
        }
        if self.wrap {
            // Wrapping a single column horizontally must not change rows.
            if !entering && (rect.min.x >= origin.min.x || rect.max.x > origin.max.x) {
                return None;
            }
        } else {
            let progress = rect.min.x - origin.min.x;
            if progress <= 0.
                || rect.max.x < origin.max.x
                || (!position.overlaps && midpoint(rect).x < origin.max.x)
                || (!entering && progress < gap)
            {
                return None;
            }
        }
        Some(position)
    }

    pub(super) fn choose(self, choices: &[Candidate], traversal: Traversal) -> Option<usize> {
        let anchor = choices.iter().min_by(|a, b| {
            b.position
                .preferred
                .cmp(&a.position.preferred)
                .then_with(|| {
                    (self.wrap && !a.position.overlaps).cmp(&(self.wrap && !b.position.overlaps))
                })
                .then_with(|| a.leading_order(b))
        })?;
        if self.origin.is_none() || anchor.position.preferred {
            return Some(anchor.target);
        }
        // The nearest leading edge defines the row or column. A slightly
        // staggered control in the same band can be a better alignment.
        choices
            .iter()
            .filter(|candidate| {
                let p = candidate.position;
                let first = anchor.position;
                if self.wrap && p.overlaps != first.overlaps {
                    return false;
                }
                if traversal == Traversal::Projection {
                    p.rect.min.x == first.rect.min.x
                } else {
                    p.rect.min.x < first.rect.max.x
                }
            })
            .min_by(|a, b| {
                a.position
                    .gap
                    .total_cmp(&b.position.gap)
                    .then_with(|| a.position.center.total_cmp(&b.position.center))
                    .then_with(|| a.leading_order(b))
            })
            .map(|choice| choice.target)
    }
}

fn midpoint(rect: Rect) -> Vec2 {
    rect.min + rect.size() * 0.5
}

#[derive(Clone, Copy)]
pub(super) struct Position {
    rect: Rect,
    gap: f32,
    center: f32,
    overlaps: bool,
    preferred: bool,
}

pub(super) struct Candidate {
    pub position: Position,
    pub target: usize,
}

impl Candidate {
    fn leading_order(&self, other: &Self) -> Ordering {
        let a = self.position.rect.min;
        let b = other.position.rect.min;
        a.x.total_cmp(&b.x)
            .then_with(|| a.y.total_cmp(&b.y))
            .then_with(|| self.target.cmp(&other.target))
    }
}
