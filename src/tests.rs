use super::*;
use crate::view::Drawing;

impl UiScene {
    pub(crate) fn add_button(&mut self, bounds: Rect, label: &str) -> WidgetId<Button> {
        self.add(
            self.root(),
            Button::new(label)
                .at(bounds.min.x, bounds.min.y)
                .size(bounds.width(), bounds.height()),
        )
        .unwrap()
    }
}

struct Toggle(bool);

impl Behavior for Toggle {
    fn release(&mut self, clicked: bool) {
        if clicked {
            self.0 = !self.0;
        }
    }
}

#[test]
fn attaching_to_the_scene_root_leaves_it_empty() {
    let mut scene = UiScene::new(Handle::default());
    let root = scene.root();
    assert!(matches!(
        scene.attach(root, Clickable::new()),
        Err(SceneError::SceneRoot)
    ));
    assert!(scene.nodes[root.index].components.is_empty());
}

#[test]
fn attaching_to_a_foreign_widget_does_not_activate_the_local_widget() {
    let mut scene = UiScene::new(Handle::default());
    let mut other = UiScene::new(Handle::default());
    let local = scene.add(scene.root(), Card::new()).unwrap();
    let foreign = other.add(other.root(), Card::new()).unwrap();
    scene.move_pointer(Some(Vec2::splat(16.)));

    assert!(matches!(
        scene.attach(foreign, Clickable::new()),
        Err(SceneError::WrongScene)
    ));
    assert!(!scene.hovered(local).unwrap());
    assert!(!scene.press());

    let click = scene.attach(local, Clickable::new()).unwrap();
    assert!(scene.press());
    scene.release();
    assert!(scene.get(click).unwrap().clicked());
}

#[test]
fn typed_attachments_share_input_and_preserve_independent_state() {
    let mut scene = UiScene::new(Handle::default());
    let widget = scene
        .add(scene.root(), Card::new().size(100., 60.))
        .unwrap();
    let toggle = scene.attach(widget, Toggle(false)).unwrap();
    let click = scene.attach(widget, Clickable::new()).unwrap();
    scene.move_pointer(Some(Vec2::splat(30.)));
    scene.press();
    scene.release();
    assert!(scene.get(click).unwrap().clicked());
    assert!(!scene.get(click).unwrap().clicked());
    assert!(scene.get(toggle).unwrap().0);
}

#[test]
fn only_the_topmost_button_gets_the_click() {
    let mut scene = UiScene::new(Handle::default());
    let back = scene.add_button(Rect::new(0., 0., 100., 100.), "Back");
    let front = scene.add_button(Rect::new(50., 0., 150., 100.), "Front");
    scene.move_pointer(Some(Vec2::splat(75.)));
    assert!(scene.hovered(front).unwrap());
    assert!(!scene.hovered(back).unwrap());
    assert!(scene.press());
    assert_eq!(scene.release(), Some(front.into()));
    assert_eq!(scene.release(), None);
    scene.press();
    scene.move_pointer(Some(Vec2::splat(25.)));
    assert!(scene.hovered(back).unwrap());
    assert_eq!(scene.release(), None);
    scene.press();
    scene.cancel_press();
    scene.move_pointer(Some(Vec2::splat(25.)));
    assert_eq!(scene.release(), None);
}

#[test]
fn transparent_corners_and_releases_outside_do_not_click() {
    let mut scene = UiScene::new(Handle::default());
    let id = scene.add_button(Rect::new(0., 0., 160., 48.), "Rotate hat");
    assert!(!scene.move_pointer(Some(Vec2::ONE)));
    assert!(!scene.press());
    assert!(scene.move_pointer(Some(Vec2::new(80., 24.))));
    assert!(scene.hovered(id).unwrap());
    assert_eq!(scene.release(), None);
    assert!(scene.press());
    assert!(scene.move_pointer(None));
    assert_eq!(scene.release(), None);
}

#[test]
fn focus_loss_cancels_press_but_allows_a_fresh_click_without_motion() {
    let mut scene = UiScene::new(Handle::default());
    let id = scene.add_button(Rect::new(0., 0., 160., 48.), "Rotate hat");
    scene.move_pointer(Some(Vec2::new(80., 24.)));
    scene.press();
    scene.cancel_press();
    assert_eq!(scene.release(), None);
    assert!(scene.press());
    assert_eq!(scene.release(), Some(id.into()));
}

#[test]
fn appending_over_a_stationary_pointer_transfers_hover_but_not_the_press() {
    let mut scene = UiScene::new(Handle::default());
    let bounds = Rect::new(0., 0., 160., 48.);
    scene.move_pointer(Some(Vec2::new(80., 24.)));
    let first = scene.add_button(bounds, "First");
    assert!(scene.hovered(first).unwrap());
    assert!(scene.press());
    let second = scene.add_button(bounds, "Second");
    assert!(scene.hovered(second).unwrap());
    assert_eq!(scene.release(), None);
    assert!(scene.press());
    assert_eq!(scene.release(), Some(second.into()));
}

#[test]
fn drag_captures_the_pointer_and_clamps_without_clicking_other_widgets() {
    let mut ui = UiScene::new(Handle::default());
    let card = ui
        .add(ui.root(), Card::new().at(24., 84.).size(160., 72.))
        .unwrap();
    ui.add(card, Label::new("Zoom")).unwrap();
    let zoom = ui.add(card, Slider::new(-10., 10.)).unwrap();
    let rotate = ui.add_button(Rect::new(24., 24., 184., 72.), "Rotate");
    ui.move_pointer(Some(Vec2::new(104., 136.)));
    assert!(ui.press());
    assert_eq!(ui.get(zoom).unwrap().value(), 0.);
    assert!(ui.move_pointer(Some(Vec2::new(136., 136.))));
    assert_eq!(ui.get(zoom).unwrap().value(), 5.);
    ui.move_pointer(Some(Vec2::new(250., 136.)));
    assert_eq!(ui.get(zoom).unwrap().value(), 10.);
    ui.move_pointer(Some(Vec2::new(30., 48.)));
    assert_eq!(ui.get(zoom).unwrap().value(), -10.);
    assert!(ui.hovered(rotate).unwrap());
    assert_eq!(ui.release(), None);
    ui.move_pointer(Some(Vec2::new(136., 136.)));
    assert_eq!(ui.get(zoom).unwrap().value(), -10.);
    ui.press();
    ui.cancel_press();
    ui.move_pointer(Some(Vec2::new(104., 136.)));
    assert_eq!(ui.get(zoom).unwrap().value(), 5.);
}

#[test]
fn click_and_drag_can_share_a_visual_without_a_track() {
    let mut ui = UiScene::new(Handle::default());
    let id = ui.add(ui.root(), Card::new().size(100., 60.)).unwrap();
    let click = ui.attach(id, Clickable::new()).unwrap();
    let drag = ui.attach(id, HorizontalDrag::new(0., 1.)).unwrap();
    ui.add(id, Label::new("Decoration")).unwrap();
    ui.move_pointer(Some(Vec2::new(50., 30.)));
    ui.press();
    ui.release();
    assert!(ui.get(click).unwrap().clicked());
    ui.press();
    ui.move_pointer(Some(Vec2::new(75., 30.)));
    assert_eq!(ui.release(), None);
    assert!(!ui.get(click).unwrap().clicked());
    assert_eq!(ui.get(drag).unwrap().value(), 0.75);
}

#[test]
fn hit_testing_follows_grafo_nonzero_fill_for_nested_contours() {
    for (winding, filled) in [(Winding::Positive, true), (Winding::Negative, false)] {
        let mut path = Path::builder();
        path.add_rectangle(
            &Box2D::new(math::point(0., 0.), math::point(100., 100.)),
            Winding::Positive,
        );
        path.add_rectangle(
            &Box2D::new(math::point(25., 25.), math::point(75., 75.)),
            winding,
        );
        let visual = Button::new("").with_path(path.build()).size(100., 100.);
        let mut scene = UiScene::new(Handle::default());
        let id = scene.add(scene.root(), visual).unwrap();
        scene.move_pointer(Some(Vec2::splat(50.)));
        assert_eq!(scene.hovered(id).unwrap(), filled);
    }
}

#[test]
fn matching_slots_in_another_scene_cannot_alias() {
    let mut first = UiScene::new(Handle::default());
    let mut second = UiScene::new(Handle::default());
    let bounds = Rect::new(0., 0., 100., 60.);
    let widget = first.add_button(bounds, "First");
    let click = first.attach(widget, Clickable::new()).unwrap();
    second.add_button(bounds, "Second");
    assert!(matches!(second.get(click), Err(SceneError::WrongScene)));
}

#[test]
fn attaching_during_capture_only_participates_in_the_next_press() {
    let mut scene = UiScene::new(Handle::default());
    let widget = scene.add_button(Rect::new(0., 0., 100., 60.), "First");
    scene.move_pointer(Some(Vec2::splat(30.)));
    scene.press();
    let late = scene.attach(widget, Clickable::new()).unwrap();
    scene.release();
    assert!(!scene.get(late).unwrap().clicked());
    scene.press();
    scene.release();
    assert!(scene.get(late).unwrap().clicked());
}

struct HoverLabel;

impl Widget for HoverLabel {
    type Parts = TextId;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        builder.enable_input();
        builder.text(builder.bounds(), "")
    }

    fn sync(&self, caption: &Self::Parts, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        let text = if !view.enabled() {
            "Disabled"
        } else if view.hovered() {
            "Inside"
        } else {
            "Outside"
        };
        view.set_text(*caption, text)
    }
}

fn caption(scene: &UiScene, id: WidgetId<HoverLabel>) -> &str {
    let Drawing::Text(label) = &scene.nodes[id.node.index].visual.parts[0].drawing else {
        panic!()
    };
    &label.text
}

#[test]
fn disabled_parent_updates_child_appearance_and_blocks_hover_only_on_hits() -> Result<(), SceneError>
{
    let mut scene = UiScene::new(Handle::default());
    let back = scene.add(scene.root(), Button::new("Back").size(160., 80.))?;
    let panel = scene.add(scene.root(), Stack::new().at(0., 0.).size(160., 80.))?;
    scene.set_enabled(panel, false)?;
    scene.move_pointer(Some(Vec2::splat(16.)));
    let label = scene.add(panel, HoverLabel)?;
    assert_eq!(caption(&scene, label), "Disabled");
    assert!(!scene.hovered(back)?);
    scene.set_enabled(panel, true)?;
    assert_eq!(caption(&scene, label), "Inside");
    scene.set_enabled(panel, false)?;
    assert_eq!(caption(&scene, label), "Disabled");
    scene.move_pointer(Some(Vec2::new(16., 60.)));
    assert!(scene.hovered(back)?);
    Ok(())
}

#[test]
fn hover_follows_branch_order_even_when_a_child_is_added_late() {
    let mut scene = UiScene::new(Handle::default());
    let back = scene
        .add(scene.root(), Card::new().size(100., 100.))
        .unwrap();
    let first = scene.add(back, HoverLabel).unwrap();
    scene.move_pointer(Some(Vec2::splat(20.)));
    assert_eq!(caption(&scene, first), "Inside");
    let front = scene
        .add(scene.root(), Card::new().at(0., 0.).size(100., 100.))
        .unwrap();
    let second = scene.add(front, HoverLabel).unwrap();
    assert_eq!(caption(&scene, first), "Outside");
    assert_eq!(caption(&scene, second), "Inside");
    let late = scene.add(back, Button::new("Late").at(0., 0.)).unwrap();
    assert!(!scene.hovered(late).unwrap());
    scene.move_pointer(Some(Vec2::splat(19.)));
    assert!(scene.hovered(second).unwrap());
    scene.move_pointer(None);
    assert_eq!(caption(&scene, second), "Outside");
}

#[test]
fn text_offsets_preserve_the_pivot_and_failed_transforms_leave_it_intact() -> Result<(), SceneError>
{
    let mut scene = UiScene::new(Handle::default());
    let label = scene.add(scene.root(), Label::new("Zoom"))?;
    let text = *scene.parts(label)?;
    let point = |scene: &UiScene| {
        let part = &scene.nodes[label.node.index].visual.parts[0];
        let transform = part.transform.as_deref().unwrap();
        transform.transform_local_point2d_to_world(6., 9.)
    };
    let mut transform = Transform::new().with_origin(5., 7.).then_scale(2., 0.);
    transform.world_transform.m41 = 100.;
    scene.get(label)?.view.set_transform(text, transform)?;
    assert_eq!(point(&scene), (7., 7.));

    scene.get(label)?.view.set_offset(text, Vec2::new(8., 3.))?;
    let invalid = Transform::scale(f32::NAN, 1.);
    assert_eq!(
        scene.get(label)?.view.set_transform(text, invalid),
        Err(SceneError::InvalidTransform)
    );
    assert_eq!(
        scene.get(label)?.view.set_offset(text, Vec2::NAN),
        Err(SceneError::InvalidTransform)
    );
    assert_eq!(point(&scene), (15., 10.));

    scene
        .get(label)?
        .view
        .set_transform(text, Transform::new())?;
    scene.get(label)?.view.set_offset(text, Vec2::X)?;
    assert_eq!(point(&scene), (7., 9.));
    Ok(())
}

#[test]
fn custom_button_path_follows_the_parent_and_button_offsets() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let card = scene
        .add(scene.root(), Card::new().at(120., 80.).size(180., 90.))
        .unwrap();
    let path = super::rounded_rect(Rect::new(0., 0., 80., 32.), 6.);
    let button = scene
        .add(
            card,
            Button::new("Play")
                .with_path(path)
                .size(80., 32.)
                .at(20., 12.),
        )
        .unwrap();
    let visual = &scene.nodes[button.node.index].visual;
    let Drawing::Shape { shape, .. } = &visual.parts[0].drawing else {
        panic!("expected the button background");
    };
    let bounds = shape.local_bounds();
    assert_eq!(bounds.min, math::point(0., 0.));
    assert_eq!(bounds.max, math::point(80., 32.));
    scene.move_pointer(Some(Vec2::new(180., 108.)));
    assert!(scene.hovered(button).unwrap());
    scene.move_pointer(Some(Vec2::new(40., 16.)));
    assert!(!scene.hovered(button).unwrap());
    scene.set_position(card, Vec2::ZERO)?;
    assert!(scene.hovered(button).unwrap());
    scene.move_pointer(Some(Vec2::new(20., 12.)));
    assert!(!scene.hovered(button).unwrap());
    Ok(())
}

#[test]
fn incremental_hover_agrees_with_hit_testing_across_deep_overlapping_branches() {
    let mut scene = UiScene::new(Handle::default());
    let point = Vec2::splat(16.);
    scene.move_pointer(Some(point));
    let root = scene.root();
    let mut back = scene.add(root, Card::new().at(0., 0.)).unwrap();
    let mut front = scene.add(root, Card::new().at(0., 0.)).unwrap();
    scene.attach(front, Clickable::new()).unwrap();
    for _ in 0..256 {
        front = scene.add(front, Card::new().at(0., 0.)).unwrap();
        scene.attach(front, Clickable::new()).unwrap();
        back = scene.add(back, Card::new().at(0., 0.)).unwrap();
        scene.attach(back, Clickable::new()).unwrap();
        assert!(scene.hovered(front).unwrap());
    }
    let top = scene.add(front, Button::new("Top").at(0., 0.)).unwrap();
    let late = scene.add(back, Button::new("Behind").at(0., 0.)).unwrap();
    assert!(!scene.hovered(late).unwrap());
    assert!(scene.hovered(top).unwrap());
    scene.move_pointer(None);
    scene.move_pointer(Some(point));
    assert!(scene.hovered(top).unwrap());
    let sibling = scene.add(root, Button::new("New").at(0., 0.)).unwrap();
    assert!(scene.hovered(sibling).unwrap());
}

#[test]
fn captured_drag_reaches_both_endpoints_of_an_asymmetric_range() {
    let mut scene = UiScene::new(Handle::default());
    let slider = scene
        .add(scene.root(), Slider::new(-100_000_000., 1.))
        .unwrap();
    scene.move_pointer(Some(Vec2::new(80., 16.)));
    assert!(scene.press());
    scene.move_pointer(Some(Vec2::new(-10., 16.)));
    assert_eq!(scene.read(slider).unwrap().value(), -100_000_000.);
    scene.move_pointer(Some(Vec2::new(200., 16.)));
    assert_eq!(scene.read(slider).unwrap().value(), 1.);
}

fn bounds(scene: &UiScene, id: impl Into<NodeId>) -> Rect {
    let visual = &scene.nodes[id.into().index].visual;
    visual.bounds.translate(visual.scene_position)
}

#[test]
fn nested_rows_and_columns_advance_past_positioned_children_and_keep_their_size() {
    let mut scene = UiScene::new(Handle::default());
    let column = scene
        .add(
            scene.root(),
            Column::new().spacing(6.).at(20., 30.).size(400., 100.),
        )
        .unwrap();
    let row = scene
        .add(column, Row::new().spacing(8.).at(10., 8.).size(360., 48.))
        .unwrap();
    scene
        .add(row, Button::new("Cancel").size(80., 48.))
        .unwrap();
    let apply = scene.add(row, Button::new("Apply")).unwrap();
    scene
        .add(row, Button::new("Back").at(0., 0.).size(40., 40.))
        .unwrap();
    let label = scene.add(row, Label::new("Preview")).unwrap();
    let next = scene.add(column, Label::new("Status")).unwrap();
    let below = scene.add(scene.root(), Card::new()).unwrap();

    assert_eq!(bounds(&scene, apply), Rect::new(118., 38., 278., 86.));
    assert_eq!(bounds(&scene, label), Rect::new(286., 38., 446., 70.));
    assert_eq!(bounds(&scene, next), Rect::new(20., 92., 420., 124.));
    assert_eq!(bounds(&scene, below), Rect::new(0., 130., 160., 162.));
    scene.move_pointer(Some(Vec2::new(114., 60.)));
    assert!(!scene.press());
    scene.move_pointer(Some(Vec2::new(150., 60.)));
    assert!(scene.press());
    scene.release();
    assert!(scene.get(apply).unwrap().clicked());
}

#[test]
fn stack_overlays_buttons_but_leaves_empty_space_inactive() {
    let mut scene = UiScene::new(Handle::default());
    let stack = scene
        .add(scene.root(), Stack::new().at(40., 50.).size(240., 90.))
        .unwrap();
    let back = scene.add(stack, Button::new("Back")).unwrap();
    let front = scene
        .add(stack, Button::new("Front").size(80., 48.))
        .unwrap();
    scene.move_pointer(Some(Vec2::new(80., 74.)));
    assert!(scene.press());
    assert_eq!(scene.release(), Some(front.into()));
    scene.move_pointer(Some(Vec2::new(160., 74.)));
    assert!(scene.hovered(back).unwrap());
    scene.move_pointer(Some(Vec2::new(240., 74.)));
    assert!(!scene.press());
}

#[test]
fn grid_uses_equal_columns_and_starts_each_row_below_the_lowest_child() {
    assert!(matches!(Grid::new(0), Err(ZeroColumns)));
    let mut scene = UiScene::new(Handle::default());
    let grid = scene
        .add(
            scene.root(),
            Grid::new(2)
                .unwrap()
                .spacing(10., 6.)
                .at(20., 30.)
                .size(210., 200.),
        )
        .unwrap();
    let first = scene
        .add(grid, Button::new("First").size(70., 48.))
        .unwrap();
    let second = scene.add(grid, Label::new("Second")).unwrap();
    let third = scene.add(grid, Label::new("Third")).unwrap();
    let fourth = scene
        .add(grid, Button::new("Fourth").at(120., 60.).size(60., 40.))
        .unwrap();
    let fifth = scene.add(grid, Label::new("Fifth")).unwrap();
    assert_eq!(bounds(&scene, first), Rect::new(20., 30., 90., 78.));
    assert_eq!(bounds(&scene, second), Rect::new(130., 30., 230., 62.));
    assert_eq!(bounds(&scene, third), Rect::new(20., 84., 120., 116.));
    assert_eq!(bounds(&scene, fourth), Rect::new(140., 90., 200., 130.));
    assert_eq!(bounds(&scene, fifth), Rect::new(20., 136., 120., 168.));
}

struct Toolbar;

impl Widget for Toolbar {
    type Parts = WidgetId<Button>;

    fn container_layout(&self) -> ContainerLayout {
        ContainerLayout::Row {
            spacing: 4.,
            align: Align::Start,
        }
    }

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        builder.add(Button::new("Open"))
    }
}

#[test]
fn custom_container_layout_applies_to_children_added_during_build_and_later() {
    let mut scene = UiScene::new(Handle::default());
    let toolbar = scene.add(scene.root(), Toolbar).unwrap();
    let open = *scene.parts(toolbar).unwrap();
    let save = scene.add(toolbar, Button::new("Save")).unwrap();
    assert_eq!(bounds(&scene, open), Rect::new(0., 0., 160., 48.));
    assert_eq!(bounds(&scene, save), Rect::new(164., 0., 324., 48.));
}

#[test]
fn moving_a_panel_rejects_overflow_in_a_descendant_without_moving_its_siblings() {
    let mut scene = UiScene::new(Handle::default());
    let panel = scene.add(scene.root(), Stack::new()).unwrap();
    scene.add(panel, Card::new().at(f32::MAX, 0.)).unwrap();
    let button = scene.add(panel, Button::new("Stay")).unwrap();
    scene.move_pointer(Some(Vec2::splat(20.)));
    assert_eq!(
        scene.set_position(panel, Vec2::new(f32::MAX, 0.)),
        Err(SceneError::InvalidPosition)
    );
    assert_eq!(scene.position(panel), Ok(Vec2::ZERO));
    assert_eq!(bounds(&scene, button).min, Vec2::ZERO);
    assert!(!scene.nodes[button.node.index].visual.transform_dirty);
    assert!(scene.hovered(button).unwrap());
}

#[test]
fn moving_a_parent_during_drag_keeps_child_positions_and_sibling_layout() -> Result<(), SceneError>
{
    let mut scene = UiScene::new(Handle::default());
    let panel = scene
        .add(scene.root(), Card::new().at(10., 20.).size(180., 100.))
        .unwrap();
    let row = scene.add(panel, Row::new().at(10., 4.)).unwrap();
    let slider = scene.add(row, Slider::new(-10., 10.)).unwrap();
    let sibling = scene.add(scene.root(), Label::new("Below")).unwrap();
    scene.move_pointer(Some(Vec2::new(100., 40.)));
    assert!(scene.press());
    assert_eq!(scene.read(slider).unwrap().value(), 0.);

    scene.set_position(panel, Vec2::new(250., 40.))?;
    assert!(!scene.hovered(slider).unwrap());
    assert_eq!(scene.position(row)?, Vec2::new(10., 4.));
    assert_eq!(scene.position(sibling)?, Vec2::new(0., 120.));
    scene.move_pointer(Some(Vec2::new(308., 60.)));
    assert_eq!(scene.read(slider).unwrap().value(), -5.);
    assert!(scene.hovered(slider).unwrap());
    scene.release();

    scene.set_position(slider, Vec2::new(0., 40.))?;
    assert!(!scene.hovered(slider).unwrap());
    let late = scene.add(row, Label::new("After")).unwrap();
    assert_eq!(bounds(&scene, late).min, Vec2::new(420., 44.));
    assert_eq!(
        scene.set_position(panel, Vec2::NAN),
        Err(SceneError::InvalidPosition)
    );
    assert_eq!(scene.position(panel)?, Vec2::new(250., 40.));
    Ok(())
}
