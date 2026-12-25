use super::*;
use crate::{Button, Card, Label, TextId, Widget, WidgetBuilder, WidgetId};
use bevy::prelude::Handle;

struct Heading;

impl Widget for Heading {
    type Parts = (TextId, WidgetId<Label>);

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        let title = builder.text(
            builder.bounds(),
            TextStyle::new().italic(false).text("Title"),
        );
        let label = builder.add(Label::new("Subtitle"));
        (title, label)
    }
}

fn caption<W>(scene: &UiScene, id: WidgetId<W>) -> &Caption {
    scene.nodes[id.node.index]
        .visual
        .parts
        .iter()
        .find_map(|part| match &part.drawing {
            Drawing::Text(caption) => Some(caption.as_ref()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn defaults_reach_parts_and_built_children_without_erasing_overrides() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let root = scene.root();
    let base = TextStyle::new().italic(true).font_size(20.);
    scene.set_default_text_style(root, &base)?;
    let card = scene.add(root, Card::new())?;
    scene.set_default_text_style(card, &TextStyle::new().font_size(20.))?;
    let title = scene.add(card, Heading)?;
    let (part, label) = *scene.parts(title)?;
    assert!(caption(&scene, label).resolved.layout.italic);
    assert!(!caption(&scene, title).resolved.layout.italic);
    scene.set_default_text_style(root, &base.font_size(30.))?;
    assert_eq!(caption(&scene, label).resolved.layout.font_size, 20.);
    scene.clear_default_text_style(card)?;
    assert_eq!(caption(&scene, label).resolved.layout.font_size, 30.);
    scene
        .get(title)?
        .view
        .set_text_style(part, &TextStyle::new())?;
    assert!(caption(&scene, title).resolved.layout.italic);
    scene.set_default_text_style(title, &TextStyle::new().font_size(10.))?;
    assert_eq!(caption(&scene, title).resolved.layout.font_size, 10.);
    assert_eq!(caption(&scene, label).resolved.layout.font_size, 10.);
    scene.clear_default_text_style(root)?;
    assert!(!caption(&scene, title).resolved.layout.italic);
    scene.remove(card)?;
    assert_eq!(
        scene.clear_default_text_style(label),
        Err(SceneError::WidgetRemoved)
    );
    assert_eq!(
        UiScene::new(Handle::default()).clear_default_text_style(root),
        Err(SceneError::WrongScene)
    );
    Ok(())
}

#[test]
fn changing_caption_content_preserves_local_style_and_reset_follows_defaults()
-> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let local = TextStyle::new().font_size(32.).line_height(1.25);
    let label = scene.add(scene.root(), Label::new(local.text("Heading")))?;
    let button = scene.add(scene.root(), Button::new(local.text("Start")))?;
    scene.get(label)?.set_text("Updated");
    scene.get(button)?.set_text("Stop");
    for part in [caption(&scene, label), caption(&scene, button)] {
        assert_eq!(part.resolved.layout.metrics(), Metrics::new(32., 40.));
    }
    scene.get(label)?.set_text_style(&TextStyle::new());
    scene.get(button)?.set_text_style(&TextStyle::new());
    scene.set_default_text_style(scene.root(), &TextStyle::new().font_size(8.))?;
    for part in [caption(&scene, label), caption(&scene, button)] {
        assert_eq!(part.resolved.layout.metrics(), Metrics::new(8., 11.));
    }
    assert_eq!(caption(&scene, label).text, "Updated");
    assert_eq!(caption(&scene, button).text, "Stop");
    Ok(())
}
