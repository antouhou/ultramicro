use super::*;
use crate::{Card, Label, Slider, Widget, WidgetId};
use bevy::tasks;
use grafo::PixmapMut;

mod drawing;

fn nodes<W>(ui: &UiScene, id: WidgetId<W>) -> Vec<usize> {
    let visual = &ui.nodes[id.node.index].visual;
    let mut ids = vec![visual.root.unwrap()];
    ids.extend(visual.parts.iter().map(|part| part.node.unwrap()));
    ids
}

fn caption<W>(ui: &UiScene, id: WidgetId<W>) -> &Caption {
    ui.nodes[id.node.index]
        .visual
        .parts
        .iter()
        .find_map(|part| match &part.drawing {
            Drawing::Text(text) => Some(text.as_ref()),
            _ => None,
        })
        .unwrap()
}

#[test]
#[ignore = "requires a GPU adapter"]
fn appending_and_hovering_preserve_existing_subtrees() -> Result {
    let mut renderer = UiRenderer {
        context: tasks::block_on(SceneContext::try_new())?,
        fonts: FontSystem::new(),
        next_shape_key: 0,
    };
    let mut ui = UiScene::new(Handle::default());
    let first = ui.add_button(Rect::new(0., 0., 160., 48.), "First");
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(160, 108))?;
    drawn.apply(&mut ui, &mut renderer)?;
    let original = nodes(&ui, first);
    let child = drawn
        .scene
        .add_cached_shape(0, Some(original[0]), ShapeDrawOptions::new())?;
    ui.move_pointer(Some(Vec2::splat(24.)));
    drawn.apply(&mut ui, &mut renderer)?;
    drawn.scene.resize((1, 1));
    ui.get(first)?.set_text("First");
    assert!(ui.pending_updates.is_empty());
    ui.get(first)?.set_text("Intermediate");
    ui.get(first)?.set_text("Updated");
    assert_eq!(ui.pending_updates, [first.node.index]);
    drawn.apply(&mut ui, &mut renderer)?;
    assert_eq!(caption(&ui, first).buffer.lines[0].text(), "Updated");
    assert!(ui.pending_updates.is_empty());
    let second = ui.add_button(Rect::new(0., 60., 120., 108.), "Second");
    ui.move_pointer(Some(Vec2::new(60., 80.)));
    drawn.apply(&mut ui, &mut renderer)?;
    assert!(ui.hovered(second)?);
    assert_eq!(renderer.next_shape_key, 2);
    assert_eq!(nodes(&ui, first), original);
    drawn.scene.resize((160, 108));
    let mut glyphs = Vec::new();
    drawn
        .scene
        .remove_subtrees([original[2]], |id| glyphs.push(id));
    assert!(glyphs.iter().any(|&id| id != original[2]));
    let mut removed = Vec::new();
    drawn
        .scene
        .remove_subtrees([original[0]], |id| removed.push(id));
    assert!(removed.contains(&child));
    assert!(!removed.contains(&nodes(&ui, second)[0]));
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn dragging_updates_the_cached_thumb_and_preserves_the_label() -> Result {
    let mut renderer = UiRenderer {
        context: tasks::block_on(SceneContext::try_new())?,
        fonts: FontSystem::new(),
        next_shape_key: 0,
    };
    let mut ui = UiScene::new(Handle::default());
    let card = ui.add(ui.root(), Card::new().size(160., 72.))?;
    let label = ui.add(card, Label::new("Zoom"))?;
    let zoom = ui.add(card, Slider::new(-10., 10.))?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(160, 72))?;
    drawn.apply(&mut ui, &mut renderer)?;
    let original = nodes(&ui, zoom);
    let text = nodes(&ui, label);
    ui.get(label)?.set_text("Distance");
    ui.move_pointer(Some(Vec2::new(80., 52.)));
    ui.press();
    ui.move_pointer(Some(Vec2::new(112., 52.)));
    ui.move_pointer(Some(Vec2::new(144., 52.)));
    assert_eq!(ui.pending_updates, [label.node.index, zoom.node.index]);
    drawn.apply(&mut ui, &mut renderer)?;
    assert_eq!(nodes(&ui, zoom), original);
    assert_eq!(renderer.next_shape_key, 3);
    assert_eq!(ui.get(zoom)?.value(), 10.);
    ui.get(zoom)?.set_value(-5.);
    let thumb = &ui.nodes[zoom.node.index].visual.parts[1];
    let transform = thumb.transform.as_deref().unwrap();
    assert_eq!(transform.position_relative_to_parent.0, 48.);
    drawn.apply(&mut ui, &mut renderer)?;
    assert_eq!(nodes(&ui, zoom), original);
    assert_eq!(nodes(&ui, label), text);
    assert_eq!(caption(&ui, label).buffer.lines[0].text(), "Distance");
    let mut removed = Vec::new();
    drawn
        .scene
        .remove_subtrees([nodes(&ui, card)[0]], |id| removed.push(id));
    assert!(original.iter().chain(&text).all(|id| removed.contains(id)));
    Ok(())
}

#[test]
fn label_centers_both_lines_inside_the_button() {
    let mut ui = UiScene::new(Handle::default());
    let bounds = Rect::new(24., 24., 184., 72.);
    let id = ui.add_button(bounds, "Rotate\nhat");
    let Drawing::Text(label) = &mut ui.nodes[id.node.index].visual.parts[1].drawing else {
        panic!()
    };
    let mut fonts = FontSystem::new();
    label.shape(&mut fonts);
    let (_, options) = label.draw_args(
        &mut fonts,
        TransformInstance::translation(bounds.min.x, bounds.min.y),
    );
    assert_eq!(label.buffer.layout_runs().count(), 2);
    assert_eq!(options.compositing.transform.unwrap().col3[1], 26.);

    let (_, scaled) = label.draw_args(
        &mut fonts,
        TransformInstance::scale(1., 2.)
            .then(&TransformInstance::translation(bounds.min.x, bounds.min.y)),
    );
    assert_eq!(scaled.compositing.transform.unwrap().col3[1], 28.);
}

#[test]
#[ignore = "requires a GPU adapter"]
fn hiding_a_subtree_keeps_its_nodes_and_shows_the_latest_visuals() -> Result {
    let mut renderer = UiRenderer {
        context: tasks::block_on(SceneContext::try_new())?,
        fonts: FontSystem::new(),
        next_shape_key: 0,
    };
    let mut ui = UiScene::new(Handle::default());
    let card = ui.add(ui.root(), Card::new().size(160., 72.))?;
    let label = ui.add(card, Label::new("Zoom"))?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(160, 72))?;
    let mut pixels = vec![0; 160 * 72 * 4];
    let size = drawn.scene.size();
    drawn.apply(&mut ui, &mut renderer)?;
    let original = nodes(&ui, label);
    drawn.scene.render(PixmapMut::bgra8(&mut pixels, size)?)?;
    let before = pixels.clone();
    assert!(before.iter().any(|&v| v != 0));

    ui.set_visible(card, false)?;
    drawn.apply(&mut ui, &mut renderer)?;
    drawn.scene.render(PixmapMut::bgra8(&mut pixels, size)?)?;
    assert!(pixels.iter().all(|&v| v == 0));
    ui.get(label)?.set_text("Distance");
    drawn.apply(&mut ui, &mut renderer)?;
    drawn.scene.render(PixmapMut::bgra8(&mut pixels, size)?)?;
    assert!(pixels.iter().all(|&v| v == 0));

    ui.set_visible(card, true)?;
    drawn.apply(&mut ui, &mut renderer)?;
    drawn.scene.render(PixmapMut::bgra8(&mut pixels, size)?)?;
    assert!(pixels.iter().any(|&v| v != 0));
    assert_ne!(pixels, before);
    assert_eq!(nodes(&ui, label), original);
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn moving_a_hidden_parent_translates_cached_shapes_and_text_together() -> Result {
    let mut renderer = UiRenderer {
        context: tasks::block_on(SceneContext::try_new())?,
        fonts: FontSystem::new(),
        next_shape_key: 0,
    };
    let mut ui = UiScene::new(Handle::default());
    let panel = ui.add(ui.root(), Card::new().at(8., 8.).size(160., 72.))?;
    let label = ui.add(panel, Label::new("Distance"))?;
    let slider = ui.add(panel, Slider::new(-10., 10.))?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(384, 96))?;
    let size = drawn.scene.size();
    let mut pixels = vec![0; 384 * 96 * 4];
    drawn.apply(&mut ui, &mut renderer)?;
    let label_nodes = nodes(&ui, label);
    let slider_nodes = nodes(&ui, slider);
    drawn.scene.render(PixmapMut::bgra8(&mut pixels, size)?)?;
    let before = pixels.clone();
    assert!(before.iter().any(|&v| v != 0));

    ui.set_visible(panel, false)?;
    ui.set_position(panel, Vec2::new(200., 8.))?;
    drawn.apply(&mut ui, &mut renderer)?;
    drawn.scene.render(PixmapMut::bgra8(&mut pixels, size)?)?;
    assert!(pixels.iter().all(|&v| v == 0));
    ui.set_visible(panel, true)?;
    drawn.apply(&mut ui, &mut renderer)?;
    drawn.scene.render(PixmapMut::bgra8(&mut pixels, size)?)?;
    for (old, new) in before
        .as_chunks::<{ 384 * 4 }>()
        .0
        .iter()
        .zip(pixels.as_chunks::<{ 384 * 4 }>().0)
    {
        assert!(new[..192 * 4].iter().all(|&v| v == 0));
        assert_eq!(&old[..192 * 4], &new[192 * 4..]);
    }
    assert_eq!(label_nodes, nodes(&ui, label));
    assert_eq!(slider_nodes, nodes(&ui, slider));
    assert_eq!(renderer.next_shape_key, 3);
    Ok(())
}

#[test]
#[ignore = "requires a GPU adapter"]
fn removing_a_dirty_subtree_releases_its_shapes_and_preserves_other_widgets() -> Result {
    let mut renderer = UiRenderer {
        context: tasks::block_on(SceneContext::try_new())?,
        fonts: FontSystem::new(),
        next_shape_key: 0,
    };
    let mut ui = UiScene::new(Handle::default());
    let panel = ui.add(ui.root(), Card::new().at(8., 8.).size(160., 72.))?;
    let survivor = ui.add_button(Rect::new(200., 8., 360., 56.), "Keep");
    let label = ui.add(panel, Label::new("Zoom"))?;
    let slider = ui.add(panel, Slider::new(-10., 10.))?;
    let mut drawn = DrawnScene::new(&renderer.context, ui.target.clone(), UVec2::new(384, 96))?;
    let size = drawn.scene.size();
    let mut pixels = vec![0; 384 * 96 * 4];
    drawn.apply(&mut ui, &mut renderer)?;
    let original = nodes(&ui, survivor);
    assert_eq!(drawn.shape_keys.len(), 4);
    drawn.scene.render(PixmapMut::bgra8(&mut pixels, size)?)?;
    let before = pixels.clone();
    let (rows, _) = before.as_chunks::<{ 384 * 4 }>();
    assert!(
        rows.iter()
            .any(|row| row[..192 * 4].iter().any(|&v| v != 0))
    );
    assert!(
        rows.iter()
            .any(|row| row[192 * 4..].iter().any(|&v| v != 0))
    );

    ui.get(label)?.set_text("Discard");
    ui.get(slider)?.set_value(5.);
    assert!(!ui.pending_updates.is_empty());
    ui.remove(panel)?;
    drawn.apply(&mut ui, &mut renderer)?;
    assert!(ui.pending_updates.is_empty());
    assert_eq!(drawn.shape_keys.len(), 1);
    assert_eq!(nodes(&ui, survivor), original);
    drawn.scene.render(PixmapMut::bgra8(&mut pixels, size)?)?;
    for (old, new) in rows.iter().zip(pixels.as_chunks::<{ 384 * 4 }>().0) {
        assert!(new[..192 * 4].iter().all(|&v| v == 0));
        assert_eq!(&old[192 * 4..], &new[192 * 4..]);
    }
    Ok(())
}
