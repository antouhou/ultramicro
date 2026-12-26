use bevy::prelude::{Handle, Vec2};
use ultramicro::{
    Behavior, Button, Card, SceneError, Slider, Stack, UiScene, Widget, WidgetBuilder, WidgetView,
};

struct DistantChild;

impl Widget for DistantChild {
    type Parts = ();

    fn build(&self, builder: &mut WidgetBuilder<'_>) {
        builder.add(Button::new("Inside"));
        builder.add(Card::new().at(f32::MAX, 0.));
    }
}

#[test]
fn rejected_insertions_preserve_the_parent_layout_and_hit() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let panel = scene.add(scene.root(), Card::new())?;
    scene.set_position(panel, Vec2::new(f32::MAX, 0.))?;
    scene.move_pointer(Some(Vec2::new(f32::MAX, 16.)));
    assert!(matches!(
        scene.add(panel, Card::new().at(f32::MAX, 60.)),
        Err(SceneError::InvalidPosition)
    ));
    assert!(matches!(
        scene.add(panel, DistantChild),
        Err(SceneError::InvalidPosition)
    ));
    assert!(!scene.press());
    let next = scene.add(panel, Button::new("Valid"))?;
    assert_eq!(scene.position(next)?, Vec2::ZERO);
    Ok(())
}

#[derive(Default)]
struct Interaction {
    cancellations: usize,
}

impl Behavior for Interaction {
    fn cancel(&mut self) {
        self.cancellations += 1;
    }
}

struct UnderPointer;

impl Behavior for UnderPointer {
    fn sync(&self, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        assert_eq!(view.hovered(), view.enabled());
        Ok(())
    }
}

#[test]
fn child_sync_observes_final_hover_when_a_parent_toggles_enabled() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let panel = scene.add(scene.root(), Stack::new())?;
    let button = scene.add(panel, Button::new("Stay"))?;
    scene.move_pointer(Some(Vec2::splat(16.)));
    scene.attach(button, UnderPointer)?;
    scene.set_enabled(panel, false)?;
    assert!(!scene.hovered(button)?);
    scene.set_enabled(panel, true)?;
    assert!(scene.hovered(button)?);
    Ok(())
}

#[test]
fn moving_and_showing_branches_respects_paint_order_without_pointer_motion()
-> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let back = scene.add(scene.root(), Stack::new().at(200., 0.))?;
    let front = scene.add(scene.root(), Stack::new().at(0., 0.))?;
    let top = scene.add(front, Button::new("Top"))?;
    let bottom = scene.add(back, Button::new("Bottom"))?;
    scene.move_pointer(Some(Vec2::splat(16.)));
    scene.set_position(back, Vec2::ZERO)?;
    assert!(scene.hovered(top)?);
    scene.set_position(front, Vec2::new(200., 0.))?;
    assert!(scene.hovered(bottom)?);
    scene.set_visible(front, false)?;
    scene.set_position(front, Vec2::ZERO)?;
    assert!(scene.hovered(bottom)?);
    scene.set_visible(front, true)?;
    assert!(scene.hovered(top)?);
    Ok(())
}

#[test]
fn parents_preserve_child_preferences_and_cancel_a_drag() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let panel = scene.add(scene.root(), Stack::new())?;
    let controls = scene.add(panel, Stack::new())?;
    let slider = scene.add(controls, Slider::new(-10., 10.))?;
    let interaction = scene.attach(slider, Interaction::default())?;
    scene.move_pointer(Some(Vec2::new(80., 16.)));
    assert!(scene.press());
    scene.set_enabled(panel, false)?;
    scene.set_enabled(controls, false)?;
    scene.set_enabled(panel, true)?;
    assert!(!scene.enabled(slider)?);
    assert!(!scene.hovered(slider)?);
    assert!(scene.press());
    scene.set_enabled(controls, true)?;
    scene.move_pointer(Some(Vec2::new(120., 16.)));
    assert_eq!(scene.release(), None);
    assert_eq!(scene.read(slider)?.value(), 0.);
    assert_eq!(scene.read(interaction)?.cancellations, 1);

    assert!(scene.press());
    scene.set_visible(panel, false)?;
    assert_eq!(scene.read(interaction)?.cancellations, 2);
    assert!(!scene.press());
    let added = scene.add(controls, Button::new("Late"))?;
    assert!(!scene.visible(added)?);
    scene.set_visible(added, false)?;
    scene.set_visible(panel, true)?;
    assert!(!scene.visible(added)?);
    assert!(scene.hovered(slider)?);
    assert_eq!(scene.release(), None);
    Ok(())
}

struct FailingBehavior;

impl Behavior for FailingBehavior {
    fn focusable(&self) -> bool {
        true
    }

    fn sync(&self, _: &mut WidgetView<'_>) -> Result<(), SceneError> {
        Err(SceneError::InvalidTransform)
    }
}

struct BrokenPanel;

impl Widget for BrokenPanel {
    type Parts = ();

    fn build(&self, builder: &mut WidgetBuilder<'_>) {
        builder.add(FailingBehavior);
        builder.add(Button::new("Orphan"));
    }
}

#[test]
fn failed_initial_sync_preserves_layout_focus_and_hit_testing() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    scene.move_pointer(Some(Vec2::splat(8.)));
    assert!(matches!(
        scene.add(scene.root(), BrokenPanel),
        Err(SceneError::InvalidTransform)
    ));
    let card = scene.add(scene.root(), Card::new())?;
    assert_eq!(scene.position(card)?, Vec2::ZERO);
    assert!(matches!(
        scene.attach(card, FailingBehavior),
        Err(SceneError::InvalidTransform)
    ));
    assert_eq!(scene.focus(card), Err(SceneError::NotFocusable));
    scene.move_pointer(Some(Vec2::splat(9.)));
    assert!(!scene.press());
    Ok(())
}
