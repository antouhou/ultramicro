use bevy::prelude::{Handle, error};
use std::mem;
use ultramicro::{
    Card, Label, SceneError, Slider, UiScene, Widget, WidgetBuilder, WidgetId, WidgetView,
};

struct HealthBar {
    health: u32,
}

impl HealthBar {
    fn take_damage(&mut self, amount: u32) {
        self.health = self.health.saturating_sub(amount);
    }
}

impl Widget for HealthBar {
    type Parts = WidgetId<Label>;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        builder.add(Label::new(""))
    }

    fn sync(&self, caption: &Self::Parts, view: &mut WidgetView<'_>) {
        match view.get(*caption) {
            Ok(mut label) => label.set_text(&self.health.to_string()),
            Err(error) => error!("Cannot update health caption: {error}"),
        }
    }
}

#[test]
fn custom_widget_updates_its_child_alongside_builtin_siblings() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let root = scene.root();
    let card = scene.add(root, Card::new().size(240., 120.))?;
    let health = scene.add(card, HealthBar { health: 100 })?;
    let caption = *scene.parts(health)?;
    assert_eq!(scene.read(caption)?.text(), "100");
    let slider = scene.add(card, Slider::new(-10., 10.))?;
    scene.get(slider)?.set_value(5.);
    scene.get(health)?.take_damage(15);
    assert_eq!(scene.read(caption)?.text(), "85");
    assert_eq!(scene.get(slider)?.value(), 5.);
    Ok(())
}

#[test]
fn swapping_widget_state_between_scenes_keeps_the_original_captions() -> Result<(), SceneError> {
    let mut left = UiScene::new(Handle::default());
    let mut right = UiScene::new(Handle::default());
    let first = left.add(left.root(), HealthBar { health: 100 })?;
    let second = right.add(right.root(), HealthBar { health: 40 })?;
    let first_caption = *left.parts(first)?;
    let second_caption = *right.parts(second)?;

    mem::swap(&mut *left.get(first)?, &mut *right.get(second)?);
    assert_eq!(left.read(first_caption)?.text(), "40");
    assert_eq!(right.read(second_caption)?.text(), "100");
    Ok(())
}
