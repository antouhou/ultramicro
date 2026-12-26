use super::{Ease, Key};
use crate::SceneError;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Start {
    Automatic,
    Triggered,
    Target(f32),
}

/// Settings for a widget animation, with duration and delay in seconds.
/// Changes to timing and easing apply to the next run.
#[derive(Clone, Copy, Debug)]
pub struct Animation {
    start: Start,
    duration: f32,
    delay: f32,
    ease: Ease,
    repeat: bool,
    alternate: bool,
}

impl Animation {
    /// Run from zero to one on the first request.
    pub fn new(duration: f32) -> Self {
        Self {
            start: Start::Automatic,
            duration,
            delay: 0.,
            ease: Ease::Linear,
            repeat: false,
            alternate: false,
        }
    }

    /// Stay at zero until [play_animation](crate::UiScene::play_animation).
    pub fn triggered(duration: f32) -> Self {
        Self {
            start: Start::Triggered,
            ..Self::new(duration)
        }
    }

    /// Start at the first target. Each changed target starts a run from the
    /// current sample. Booleans map to zero and one.
    pub fn to(target: impl Into<f32>, duration: f32) -> Self {
        Self {
            start: Start::Target(target.into()),
            ..Self::new(duration)
        }
    }

    pub fn ease(mut self, ease: Ease) -> Self {
        self.ease = ease;
        self
    }

    /// Wait once at the start of each run, including replays.
    pub fn delay(mut self, seconds: f32) -> Self {
        self.delay = seconds;
        self
    }

    /// Repeat indefinitely. Requires a positive duration.
    pub fn repeat(mut self) -> Self {
        self.repeat = true;
        self
    }

    /// Play every second iteration of a repeating animation backwards.
    pub fn alternate(mut self) -> Self {
        self.alternate = true;
        self
    }

    pub(super) fn validate(self) -> Result<(), SceneError> {
        if matches!(self.start, Start::Target(value) if !value.is_finite()) {
            return Err(SceneError::InvalidAnimationTarget);
        }
        if Duration::try_from_secs_f32(self.duration).is_err()
            || Duration::try_from_secs_f32(self.delay).is_err()
            || (self.repeat && nanos(self.duration) == 0)
        {
            return Err(SceneError::InvalidAnimationTime);
        }
        Ok(())
    }
}

// Round in the caller's precision so e.g. 0.1 seconds matches a 100 ms tick.
fn nanos(seconds: f32) -> u128 {
    (seconds * 1e9).round() as u128
}

struct Run {
    settings: Animation,
    elapsed: u128,
}

pub(super) struct Track {
    pub(super) key: Key,
    latest: Animation,
    run: Option<Run>,
    from: f32,
    value: f32,
    pub(super) finished: bool,
    pub(super) requested: bool,
}

impl Track {
    pub(super) fn new(key: Key, settings: Animation) -> Self {
        let from = match settings.start {
            Start::Target(target) => target,
            _ => 0.,
        };
        let mut track = Self {
            key,
            latest: settings,
            from,
            value: from,
            run: None,
            finished: false,
            requested: false,
        };
        if settings.start == Start::Automatic {
            track.play();
        }
        track
    }

    pub(super) fn request(&mut self, settings: Animation) -> f32 {
        if settings.start != self.latest.start {
            if matches!(
                (self.latest.start, settings.start),
                (Start::Target(_), Start::Target(_))
            ) {
                self.from = self.value;
                self.latest = settings;
                self.play();
            } else {
                *self = Self::new(self.key, settings);
            }
        }
        self.latest = settings;
        self.requested = true;
        self.value
    }

    pub(super) fn playing(&self) -> bool {
        self.run.is_some()
    }

    pub(super) fn cancel(&mut self) {
        self.run = None;
        self.finished = false;
        if !matches!(self.latest.start, Start::Target(_)) {
            self.value = 0.;
        }
    }

    pub(super) fn play(&mut self) {
        self.cancel();
        self.value = self.from;
        self.run = Some(Run {
            settings: self.latest,
            elapsed: 0,
        });
        self.advance(Duration::ZERO);
    }

    pub(super) fn advance(&mut self, delta: Duration) {
        let Some(run) = &mut self.run else { return };
        let settings = run.settings;
        run.elapsed = run.elapsed.saturating_add(delta.as_nanos());
        let Some(elapsed) = run.elapsed.checked_sub(nanos(settings.delay)) else {
            return;
        };
        let duration = nanos(settings.duration);
        let target = match settings.start {
            Start::Target(value) => value,
            _ => 1.,
        };
        if !settings.repeat && elapsed >= duration {
            self.value = target;
            self.run = None;
            self.finished = true;
            return;
        }
        let position = if settings.repeat {
            elapsed % duration
        } else {
            elapsed
        };
        let mut t = position as f32 / duration as f32;
        if settings.repeat && settings.alternate && (elapsed / duration) % 2 == 1 {
            t = 1. - t;
        }
        let weight = settings.ease.sample(t);
        self.value = (1. - weight) * self.from + weight * target;
    }
}
