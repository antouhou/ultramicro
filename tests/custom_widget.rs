use bevy::prelude::Handle;
use ultramicro::{Card, Label, Slider, UiScene, Widget, WidgetBuilder, WidgetId, WidgetView};

struct HealthBar {
    health: u32,
    caption: Option<WidgetId<Label>>,
}

impl HealthBar {
    fn take_damage(&mut self, amount: u32) {
        self.health = self.health.saturating_sub(amount);
    }
}

impl Widget for HealthBar {
    fn build(&mut self, builder: &mut WidgetBuilder<'_>) {
        assert!(self.caption.is_none());
        self.caption = Some(builder.add(Label::new("")));
    }

    fn sync(&self, view: &mut WidgetView<'_>) {
        view.get(self.caption.unwrap())
            .set_text(&self.health.to_string());
    }
}

#[test]
fn custom_widget_updates_its_child_alongside_builtin_siblings() {
    let mut scene = UiScene::new(Handle::default());
    let root = scene.root();
    let card = scene.add(root, Card::new().size(240., 120.));
    let health = scene.add(
        card,
        HealthBar {
            health: 100,
            caption: None,
        },
    );
    let caption = scene.read(health).caption.unwrap();
    let slider = scene.add(card, Slider::new(-10., 10.));
    scene.get(slider).set_value(5.);
    scene.get(health).take_damage(15);
    assert_eq!(scene.read(caption).text(), "85");
    assert_eq!(scene.get(slider).value(), 5.);
}
