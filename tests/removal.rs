use bevy::prelude::{Handle, Vec2};
use ultramicro::{
    Button, Card, Clickable, Label, SceneError, Stack, UiScene, Widget, WidgetBuilder, WidgetId,
    WidgetView,
};

struct Panel;

impl Widget for Panel {
    type Parts = WidgetId<Label>;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        builder.add(Label::new("Original"))
    }

    fn sync(&self, label: &Self::Parts, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        let text = if view.enabled() {
            "Original"
        } else {
            "Disabled"
        };
        match view.get(*label) {
            Ok(mut label) => label.set_text(text),
            Err(error) => assert_eq!(error, SceneError::WidgetRemoved),
        }
        Ok(())
    }
}

#[test]
fn removing_a_branch_cancels_capture_and_preserves_interleaved_siblings() -> Result<(), SceneError>
{
    let mut scene = UiScene::new(Handle::default());
    let root = scene.root();
    let stack = scene.add(root, Stack::new())?;
    let back = scene.add(stack, Button::new("Back"))?;
    let front = scene.add(stack, Panel)?;
    let label = *scene.parts(front)?;
    let survivor = scene.add(root, Panel)?;
    let late = scene.add(front, Button::new("Late").at(0., 0.))?;
    let click = scene.attach(late, Clickable::new())?;

    scene.move_pointer(Some(Vec2::splat(16.)));
    assert!(scene.hovered(late)?);
    assert!(scene.press());
    scene.remove(front)?;
    assert!(scene.hovered(back)?);
    assert_eq!(scene.release(), None);
    assert!(!scene.get(back)?.clicked());

    let replacement = scene.add(stack, Button::new("New"))?;
    assert!(scene.hovered(replacement)?);
    assert!(matches!(scene.get(late), Err(SceneError::WidgetRemoved)));
    assert!(matches!(scene.read(label), Err(SceneError::WidgetRemoved)));
    assert!(matches!(scene.read(click), Err(SceneError::WidgetRemoved)));
    assert!(matches!(scene.parts(front), Err(SceneError::WidgetRemoved)));
    assert!(matches!(
        scene.add(front, Card::new()),
        Err(SceneError::WidgetRemoved)
    ));
    assert!(matches!(
        scene.attach(late, Clickable::new()),
        Err(SceneError::WidgetRemoved)
    ));
    assert_eq!(
        scene.set_visible(late, false),
        Err(SceneError::WidgetRemoved)
    );
    assert_eq!(scene.remove(front), Err(SceneError::WidgetRemoved));
    assert_eq!(scene.read(*scene.parts(survivor)?)?.text(), "Original");
    assert!(scene.press());
    scene.release();
    assert!(scene.get(replacement)?.clicked());
    Ok(())
}

#[test]
fn invalid_removal_leaves_the_scene_intact() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let mut other = UiScene::new(Handle::default());
    let first = scene.add(scene.root(), Button::new("First"))?;
    let other_button = other.add(other.root(), Button::new("Other"))?;
    scene.move_pointer(Some(Vec2::splat(12.)));
    assert!(scene.press());
    assert_eq!(scene.remove(scene.root()), Err(SceneError::SceneRoot));
    assert_eq!(scene.remove(other_button), Err(SceneError::WrongScene));
    assert_eq!(scene.release(), Some(first.into()));
    assert!(scene.get(first)?.clicked());
    Ok(())
}

#[test]
fn removing_siblings_keeps_child_borrows_and_paint_order_stable() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let stack = scene.add(scene.root(), Stack::new())?;
    let first = scene.add(stack, Panel)?;
    let back = scene.add(stack, Button::new("Back"))?;
    let middle = scene.add(stack, Panel)?;
    let front = scene.add(stack, Button::new("Front"))?;
    let panel = scene.add(stack, Panel)?;
    let label = *scene.parts(panel)?;
    scene.move_pointer(Some(Vec2::splat(16.)));
    scene.remove(middle)?;
    scene.remove(first)?;
    assert!(scene.hovered(front)?);
    scene.remove(front)?;
    assert!(scene.hovered(back)?);

    scene.set_enabled(panel, false)?;
    assert_eq!(scene.read(label)?.text(), "Disabled");
    scene.remove(label)?;
    let replacement = scene.add(panel, Label::new("Replacement"))?;
    scene.set_enabled(panel, true)?;
    assert_eq!(scene.read(replacement)?.text(), "Replacement");
    assert!(matches!(scene.read(label), Err(SceneError::WidgetRemoved)));
    scene.remove(stack)?;
    assert!(!scene.press());
    Ok(())
}
