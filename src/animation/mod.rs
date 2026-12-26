use crate::{NodeId, SceneError, UiScene, view};
use bevy::{
    platform::collections::{HashMap, HashSet},
    prelude::{Query, Real, Res, Time},
};
pub use ease::{Curve, Ease};
use std::{mem, time::Duration};
pub use track::Animation;
use track::Track;

mod ease;
mod track;

type Key = &'static str;

// Derived ordering visits parents before children, then components in mount order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct AnimationOwner {
    pub(super) node_index: usize,
    pub(super) component_slot: usize,
}

#[derive(Clone, Copy)]
struct TrackLocation {
    component_slot: usize,
    track_index: usize,
}

impl TrackLocation {
    fn owner(self, node_index: usize) -> AnimationOwner {
        AnimationOwner {
            node_index,
            component_slot: self.component_slot,
        }
    }
}

struct OwnerTracks {
    entries: Vec<Track>,
    next_request: usize,
}

impl Default for OwnerTracks {
    fn default() -> Self {
        Self {
            // Leave room for hover and focus without reserving four full tracks.
            entries: Vec::with_capacity(2),
            next_request: 0,
        }
    }
}

#[derive(Default)]
pub(super) struct Animations {
    tracks: HashMap<AnimationOwner, OwnerTracks>,
    // Scene controls address a key without knowing which component owns it.
    locations: HashMap<(usize, Key), TrackLocation>,
    active: HashSet<AnimationOwner>,
    pending: Vec<AnimationOwner>,
}

impl Animations {
    pub(super) fn request(
        &mut self,
        owner: AnimationOwner,
        key: Key,
        animation: Animation,
    ) -> Result<f32, SceneError> {
        animation.validate()?;
        let tracks = self.tracks.entry(owner).or_default();
        // Most widgets request the same keys in the same order on every sync.
        if let Some(track) = tracks.entries.get_mut(tracks.next_request)
            && track.key == key
        {
            tracks.next_request += 1;
            return Ok(track.request(animation));
        }

        let location = self
            .locations
            .entry((owner.node_index, key))
            .or_insert_with(|| {
                let track_index = tracks.entries.len();
                tracks.entries.push(Track::new(key, animation));
                TrackLocation {
                    component_slot: owner.component_slot,
                    track_index,
                }
            });
        if location.component_slot != owner.component_slot {
            return Err(SceneError::AnimationKeyInUse);
        }
        let track = tracks
            .entries
            .get_mut(location.track_index)
            .ok_or(SceneError::UnknownAnimation)?;
        tracks.next_request = location.track_index + 1;
        Ok(track.request(animation))
    }

    pub(super) fn is_pending(&self, owner: AnimationOwner) -> bool {
        self.pending
            .binary_search_by(|other| owner.cmp(other))
            .is_ok()
    }

    pub(super) fn finish_sync(&mut self, owner: AnimationOwner, success: bool) {
        let Some(tracks) = self.tracks.get_mut(&owner) else {
            return;
        };
        tracks.next_request = 0;
        let mut active = false;
        let mut retained = 0;
        let mut removed = false;
        tracks.entries.retain_mut(|track| {
            if !mem::take(&mut track.requested) && success {
                self.locations.remove(&(owner.node_index, track.key));
                removed = true;
                return false;
            }
            // Only entries after a gap need a new index.
            if removed {
                self.locations.insert(
                    (owner.node_index, track.key),
                    TrackLocation {
                        component_slot: owner.component_slot,
                        track_index: retained,
                    },
                );
            }
            active |= track.playing();
            retained += 1;
            true
        });
        if active {
            self.active.insert(owner);
        } else {
            self.active.remove(&owner);
            if tracks.entries.is_empty() {
                self.tracks.remove(&owner);
            }
        }
    }

    pub(super) fn remove(&mut self, owner: AnimationOwner) {
        if let Some(tracks) = self.tracks.remove(&owner) {
            self.active.remove(&owner);
            for track in tracks.entries {
                self.locations.remove(&(owner.node_index, track.key));
            }
        }
    }

    fn location(&self, node_index: usize, key: Key) -> Result<TrackLocation, SceneError> {
        self.locations
            .get(&(node_index, key))
            .copied()
            .ok_or(SceneError::UnknownAnimation)
    }

    fn get_mut(
        &mut self,
        node_index: usize,
        location: TrackLocation,
    ) -> Result<&mut Track, SceneError> {
        self.tracks
            .get_mut(&location.owner(node_index))
            .and_then(|tracks| tracks.entries.get_mut(location.track_index))
            .ok_or(SceneError::UnknownAnimation)
    }
}

impl UiScene {
    fn control_animation(
        &mut self,
        widget: NodeId,
        key: Key,
        action: fn(&mut Track),
    ) -> Result<(), SceneError> {
        let index = self.widget_index(widget)?;
        let location = self.animations.location(index, key)?;
        action(self.animations.get_mut(index, location)?);
        self.sync(index, location.component_slot)
    }

    /// Start or restart with the latest settings, including the initial delay.
    /// Target animations replay from the start of their last transition.
    pub fn play_animation(
        &mut self,
        widget: impl Into<NodeId>,
        key: impl Into<&'static str>,
    ) -> Result<(), SceneError> {
        self.control_animation(widget.into(), key.into(), Track::play)
    }

    /// Stop without completion. Target animations hold their current sample.
    /// Automatic and triggered animations return to zero.
    pub fn cancel_animation(
        &mut self,
        widget: impl Into<NodeId>,
        key: impl Into<&'static str>,
    ) -> Result<(), SceneError> {
        self.control_animation(widget.into(), key.into(), Track::cancel)
    }

    /// Includes the initial delay.
    pub fn is_animation_playing(
        &self,
        widget: impl Into<NodeId>,
        key: impl Into<&'static str>,
    ) -> Result<bool, SceneError> {
        let index = self.widget_index(widget.into())?;
        let location = self.animations.location(index, key.into())?;
        self.animations
            .tracks
            .get(&location.owner(index))
            .and_then(|tracks| tracks.entries.get(location.track_index))
            .map(Track::playing)
            .ok_or(SceneError::UnknownAnimation)
    }

    /// Consume a finite run's completion once. Restarting or cancelling clears it.
    pub fn take_animation_finished(
        &mut self,
        widget: impl Into<NodeId>,
        key: impl Into<&'static str>,
    ) -> Result<bool, SceneError> {
        let index = self.widget_index(widget.into())?;
        let location = self.animations.location(index, key.into())?;
        Ok(mem::take(
            &mut self.animations.get_mut(index, location)?.finished,
        ))
    }

    /// Advance a standalone scene. UltramicroPlugin already advances UiScene
    /// components with Bevy's unscaled real time before routing input.
    pub fn advance_animations(&mut self, delta: Duration) -> Result<(), SceneError> {
        if delta.is_zero() {
            return Ok(());
        }
        let animations = &mut self.animations;
        animations.pending.extend(&animations.active);

        // Apply parent edits before each scheduled child sync. is_pending uses this order.
        animations.pending.sort_unstable_by(|a, b| b.cmp(a));
        let mut result = Ok(());
        while let Some(owner) = self.animations.pending.pop() {
            if let Some(tracks) = self.animations.tracks.get_mut(&owner) {
                for track in &mut tracks.entries {
                    track.advance(delta);
                }
            }
            view::collect_sync_error(
                &mut result,
                self.sync(owner.node_index, owner.component_slot),
            );
        }
        result
    }
}

pub(super) fn advance(time: Res<Time<Real>>, mut scenes: Query<&mut UiScene>) {
    let delta = time.delta();
    if delta.is_zero() {
        return;
    }
    for mut scene in &mut scenes {
        if !scene.animations.active.is_empty() {
            scene
                .advance_animations(delta)
                .unwrap_or_else(view::report_sync_error);
        }
    }
}
