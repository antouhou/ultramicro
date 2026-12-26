use bevy::prelude::Handle;
use std::time::Duration;
use ultramicro::{
    Animation, Behavior, Curve, Ease, SceneError, UiScene, Widget, WidgetBuilder, WidgetId,
    WidgetView,
};

enum Key {
    Progress,
}

impl From<Key> for &'static str {
    fn from(Key::Progress: Key) -> Self {
        "progress"
    }
}

#[derive(Default)]
struct Display {
    sample: f32,
    syncs: usize,
}

impl Widget for Display {
    type Parts = ();

    fn build(&self, _: &mut WidgetBuilder<'_>) {}
}

struct Meter {
    animation: Animation,
    pulse: bool,
    fail: bool,
}

impl Meter {
    fn new(animation: Animation) -> Self {
        Self {
            animation,
            pulse: false,
            fail: false,
        }
    }
}

impl Widget for Meter {
    type Parts = WidgetId<Display>;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        builder.add(Display::default())
    }

    fn sync(&self, display: &Self::Parts, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        let sample = view.animate(Key::Progress, self.animation)?;
        if self.pulse {
            view.animate("pulse", Animation::new(1.).repeat())?;
        }
        if self.fail {
            return Err(SceneError::InvalidTransform);
        }
        let mut display = view.get(*display)?;
        display.sample = sample;
        display.syncs += 1;
        Ok(())
    }
}

#[test]
fn retargeting_uses_the_current_sample_and_replay_uses_the_last_transition()
-> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let meter = scene.add(scene.root(), Meter::new(Animation::to(8_f32, 1.)))?;
    let display = *scene.parts(meter)?;
    assert_eq!(scene.read(display)?.sample, 8.);
    assert!(!scene.is_animation_playing(meter, Key::Progress)?);
    assert!(!scene.take_animation_finished(meter, "progress")?);
    scene.get(meter)?.animation = Animation::to(16_f32, 1.);
    scene.advance_animations(Duration::from_millis(250))?;
    assert_eq!(scene.read(display)?.sample, 10.);
    scene.get(meter)?.animation = Animation::to(16_f32, 2.).ease(Ease::In(Curve::Cubic));
    scene.advance_animations(Duration::from_millis(250))?;
    assert_eq!(scene.read(display)?.sample, 12.);
    scene.get(meter)?.animation = Animation::to(4_f32, 1.);
    assert_eq!(scene.read(display)?.sample, 12.);
    scene.advance_animations(Duration::from_millis(500))?;
    scene.cancel_animation(meter, Key::Progress)?;
    scene.advance_animations(Duration::from_secs(1))?;
    assert_eq!(scene.read(display)?.sample, 8.);
    assert!(!scene.take_animation_finished(meter, Key::Progress)?);
    scene.play_animation(meter, Key::Progress)?;
    assert_eq!(scene.read(display)?.sample, 12.);
    scene.advance_animations(Duration::from_secs(1))?;
    assert_eq!(scene.read(display)?.sample, 4.);
    assert!(scene.take_animation_finished(meter, Key::Progress)?);
    assert!(!scene.take_animation_finished(meter, Key::Progress)?);
    scene.play_animation(meter, "progress")?;
    assert_eq!(scene.read(display)?.sample, 12.);
    Ok(())
}

#[test]
fn triggered_runs_capture_settings_and_restart_with_a_fresh_delay() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let meter = scene.add(
        scene.root(),
        Meter::new(Animation::triggered(1.).delay(0.1)),
    )?;
    let display = *scene.parts(meter)?;
    scene.advance_animations(Duration::from_secs(2))?;
    assert_eq!(scene.read(display)?.syncs, 1);
    scene.play_animation(meter, "progress")?;
    scene.advance_animations(Duration::from_millis(600))?;
    assert_eq!(scene.read(display)?.sample, 0.5);
    scene.get(meter)?.animation = Animation::triggered(2.)
        .delay(0.1)
        .ease(Ease::Out(Curve::Quad));
    scene.advance_animations(Duration::from_millis(250))?;
    assert_eq!(scene.read(display)?.sample, 0.75);
    scene.play_animation(meter, "progress")?;
    scene.advance_animations(Duration::from_millis(100))?;
    assert_eq!(scene.read(display)?.sample, 0.);
    scene.advance_animations(Duration::from_secs(1))?;
    assert_eq!(scene.read(display)?.sample, 0.75);
    scene.cancel_animation(meter, "progress")?;
    assert_eq!(scene.read(display)?.sample, 0.);
    assert!(!scene.is_animation_playing(meter, Key::Progress)?);
    assert!(!scene.take_animation_finished(meter, Key::Progress)?);
    Ok(())
}

#[test]
fn alternating_repeats_reverse_the_curve_and_delay_only_once() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let animation = Animation::new(1.)
        .repeat()
        .alternate()
        .delay(0.25)
        .ease(Ease::In(Curve::Quad));
    let meter = scene.add(scene.root(), Meter::new(animation))?;
    let display = *scene.parts(meter)?;
    scene.advance_animations(Duration::from_millis(1250))?;
    assert_eq!(scene.read(display)?.sample, 1.);
    scene.advance_animations(Duration::from_millis(4500))?;
    assert_eq!(scene.read(display)?.sample, 0.25);
    assert!(scene.is_animation_playing(meter, Key::Progress)?);
    assert!(!scene.take_animation_finished(meter, Key::Progress)?);
    scene.cancel_animation(meter, Key::Progress)?;
    assert_eq!(scene.read(display)?.sample, 0.);
    Ok(())
}

struct Pulse(&'static str);

impl Behavior for Pulse {
    fn sync(&self, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        view.animate(self.0, Animation::new(2.))?;
        Ok(())
    }
}

#[test]
fn only_active_owners_sync_and_omitted_keys_stop_scheduling() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let meter = scene.add(scene.root(), Meter::new(Animation::new(1.)))?;
    let display = *scene.parts(meter)?;
    scene.get(meter)?.pulse = true;
    scene.attach(meter, Pulse("attached"))?;
    assert!(matches!(
        scene.attach(meter, Pulse("pulse")),
        Err(SceneError::AnimationKeyInUse)
    ));
    scene.set_enabled(meter, false)?;
    scene.set_visible(meter, false)?;
    let before = scene.read(display)?.syncs;
    scene.advance_animations(Duration::from_secs(1))?;
    assert_eq!(scene.read(display)?.syncs, before + 1);
    assert_eq!(scene.read(display)?.sample, 1.);
    scene.get(meter)?.pulse = false;
    assert_eq!(
        scene.play_animation(meter, "pulse"),
        Err(SceneError::UnknownAnimation)
    );
    scene.advance_animations(Duration::from_secs(1))?;
    assert_eq!(scene.read(display)?.syncs, before + 2);
    assert!(scene.take_animation_finished(meter, "attached")?);
    scene.play_animation(meter, "attached")?;
    scene.remove(meter)?;
    scene.advance_animations(Duration::from_secs(1))?;
    assert_eq!(
        scene.cancel_animation(meter, "attached"),
        Err(SceneError::WidgetRemoved)
    );
    Ok(())
}

struct Effects(&'static [&'static str]);

impl Behavior for Effects {
    fn sync(&self, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        for &key in self.0 {
            view.animate(key, Animation::triggered(1.))?;
        }
        Ok(())
    }
}

#[test]
fn reordered_and_compacted_keys_keep_their_own_playback() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let widget = scene.add(scene.root(), Effects(&["hover", "shake", "focus", "flash"]))?;
    scene.play_animation(widget, "shake")?;
    scene.advance_animations(Duration::from_millis(600))?;

    // Omit two keys and sample the same key twice in one sync.
    scene.get(widget)?.0 = &["flash", "shake", "flash"];
    assert_eq!(
        scene.play_animation(widget, "hover"),
        Err(SceneError::UnknownAnimation)
    );
    scene.attach(widget, Pulse("hover"))?;
    scene.play_animation(widget, "flash")?;
    scene.advance_animations(Duration::from_millis(400))?;
    assert!(scene.take_animation_finished(widget, "shake")?);
    assert!(scene.is_animation_playing(widget, "flash")?);
    assert!(scene.is_animation_playing(widget, "hover")?);

    scene.get(widget)?.0 = &["focus", "flash"];
    scene.cancel_animation(widget, "flash")?;
    scene.play_animation(widget, "focus")?;
    assert!(!scene.is_animation_playing(widget, "flash")?);
    assert!(scene.is_animation_playing(widget, "focus")?);
    assert!(matches!(
        scene.attach(widget, Pulse("focus")),
        Err(SceneError::AnimationKeyInUse)
    ));
    Ok(())
}

struct Panel;

impl Widget for Panel {
    type Parts = WidgetId<Meter>;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        builder.add(Meter::new(Animation::new(1.)))
    }

    fn sync(&self, meter: &Self::Parts, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        let progress = view.animate("progress", Animation::new(2.))?;
        view.get(*meter)?.pulse = progress > 0.;
        view.get(*meter)?.animation = Animation::new(1.);
        Ok(())
    }
}

#[test]
fn parent_and_child_share_a_tick_but_own_their_keys() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let panel = scene.add(scene.root(), Panel)?;
    let meter = *scene.parts(panel)?;
    let display = *scene.parts(meter)?;
    let before = scene.read(display)?.syncs;
    scene.advance_animations(Duration::from_millis(500))?;
    assert_eq!(scene.read(display)?.sample, 0.5);
    assert_eq!(scene.read(display)?.syncs, before + 1);
    scene.advance_animations(Duration::from_millis(500))?;
    assert!(scene.take_animation_finished(meter, Key::Progress)?);
    assert!(!scene.take_animation_finished(panel, Key::Progress)?);
    scene.remove(panel)?;
    scene.advance_animations(Duration::from_secs(1))?;
    assert_eq!(
        scene.play_animation(meter, Key::Progress),
        Err(SceneError::WidgetRemoved)
    );
    Ok(())
}

#[test]
fn a_scheduled_child_reports_sync_errors_after_parent_edits() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let panel = scene.add(scene.root(), Panel)?;
    let meter = *scene.parts(panel)?;
    scene.get(meter)?.fail = true;
    assert_eq!(
        scene.advance_animations(Duration::from_millis(500)),
        Err(SceneError::InvalidTransform)
    );
    Ok(())
}

#[test]
fn invalid_settings_and_sync_errors_do_not_strand_other_animations() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    for animation in [
        Animation::new(-1.),
        Animation::new(0.).repeat(),
        Animation::triggered(1.).delay(f32::NAN),
    ] {
        assert!(matches!(
            scene.add(scene.root(), Meter::new(animation)),
            Err(SceneError::InvalidAnimationTime)
        ));
    }
    assert!(matches!(
        scene.add(scene.root(), Meter::new(Animation::to(f32::INFINITY, 1.))),
        Err(SceneError::InvalidAnimationTarget)
    ));
    let broken = scene.add(scene.root(), Meter::new(Animation::new(1.)))?;
    let other = scene.add(scene.root(), Meter::new(Animation::new(0.).delay(0.1)))?;
    let foreign = UiScene::new(Handle::default());
    assert_eq!(
        foreign.is_animation_playing(other, "progress"),
        Err(SceneError::WrongScene)
    );
    assert_eq!(
        scene.cancel_animation(other, "absent"),
        Err(SceneError::UnknownAnimation)
    );
    scene.get(broken)?.fail = true;
    assert_eq!(
        scene.advance_animations(Duration::from_millis(100)),
        Err(SceneError::InvalidTransform)
    );
    assert_eq!(scene.read(*scene.parts(other)?)?.sample, 1.);
    assert!(scene.take_animation_finished(other, "progress")?);
    Ok(())
}

#[test]
fn overshoot_survives_interruption_and_eased_runs_land_on_the_target() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let meter = scene.add(scene.root(), Meter::new(Animation::to(false, 1.)))?;
    let display = *scene.parts(meter)?;
    scene.get(meter)?.animation = Animation::to(true, 1.).ease(Ease::Out(Curve::Back));
    scene.advance_animations(Duration::from_millis(500))?;
    let peak = scene.read(display)?.sample;
    assert!(peak > 1.);
    scene.get(meter)?.animation = Animation::to(false, 1.).ease(Ease::InOut(Curve::Elastic));
    assert_eq!(scene.read(display)?.sample, peak);
    scene.advance_animations(Duration::from_millis(500))?;
    assert_eq!(scene.read(display)?.sample, peak * 0.5);
    scene.advance_animations(Duration::from_secs(3))?;
    assert_eq!(scene.read(display)?.sample, 0.);
    assert!(scene.take_animation_finished(meter, Key::Progress)?);
    Ok(())
}
