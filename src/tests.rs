use super::*;
use crate::view::Drawing;
use grafo::lyon::algorithms::aabb;

impl UiScene {
    pub(crate) fn add_button(&mut self, bounds: Rect, label: &str) -> WidgetId<Button> {
        self.add(
            self.root(),
            Button::new(label)
                .at(bounds.min.x, bounds.min.y)
                .size(bounds.width(), bounds.height()),
        )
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
        Err(AttachError::SceneRoot)
    ));
    assert!(scene.nodes[root.index].components.is_empty());
}

#[test]
fn attaching_to_a_foreign_widget_does_not_activate_the_local_widget() {
    let mut scene = UiScene::new(Handle::default());
    let mut other = UiScene::new(Handle::default());
    let local = scene.add(scene.root(), Card::new());
    let foreign = other.add(other.root(), Card::new());
    scene.move_pointer(Some(Vec2::splat(16.)));

    assert!(matches!(
        scene.attach(foreign, Clickable::new()),
        Err(AttachError::WrongScene)
    ));
    assert!(!scene.hovered(local));
    assert!(!scene.press());

    let click = scene.attach(local, Clickable::new()).unwrap();
    assert!(scene.press());
    scene.release();
    assert!(scene.get(click).clicked());
}

#[test]
fn typed_attachments_share_input_and_preserve_independent_state() {
    let mut scene = UiScene::new(Handle::default());
    let widget = scene.add(scene.root(), Card::new().size(100., 60.));
    let toggle = scene.attach(widget, Toggle(false)).unwrap();
    let click = scene.attach(widget, Clickable::new()).unwrap();
    scene.move_pointer(Some(Vec2::splat(30.)));
    scene.press();
    scene.release();
    assert!(scene.get(click).clicked());
    assert!(!scene.get(click).clicked());
    assert!(scene.get(toggle).0);
}

#[test]
fn only_the_topmost_button_gets_the_click() {
    let mut scene = UiScene::new(Handle::default());
    let back = scene.add_button(Rect::new(0., 0., 100., 100.), "Back");
    let front = scene.add_button(Rect::new(50., 0., 150., 100.), "Front");
    scene.move_pointer(Some(Vec2::splat(75.)));
    assert!(scene.hovered(front));
    assert!(!scene.hovered(back));
    assert!(scene.press());
    assert_eq!(scene.release(), Some(front.into()));
    assert_eq!(scene.release(), None);
    scene.press();
    scene.move_pointer(Some(Vec2::splat(25.)));
    assert!(scene.hovered(back));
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
    assert!(scene.hovered(id));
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
    assert!(scene.hovered(first));
    assert!(scene.press());
    let second = scene.add_button(bounds, "Second");
    assert!(scene.hovered(second));
    assert_eq!(scene.release(), None);
    assert!(scene.press());
    assert_eq!(scene.release(), Some(second.into()));
}

#[test]
fn drag_captures_the_pointer_and_clamps_without_clicking_other_widgets() {
    let mut ui = UiScene::new(Handle::default());
    let card = ui.add(ui.root(), Card::new().at(24., 84.).size(160., 72.));
    ui.add(card, Label::new("Zoom"));
    let zoom = ui.add(card, Slider::new(-10., 10.));
    let rotate = ui.add_button(Rect::new(24., 24., 184., 72.), "Rotate");
    ui.move_pointer(Some(Vec2::new(104., 136.)));
    assert!(ui.press());
    assert_eq!(ui.get(zoom).value(), 0.);
    assert!(ui.move_pointer(Some(Vec2::new(136., 136.))));
    assert_eq!(ui.get(zoom).value(), 5.);
    ui.move_pointer(Some(Vec2::new(250., 136.)));
    assert_eq!(ui.get(zoom).value(), 10.);
    ui.move_pointer(Some(Vec2::new(30., 48.)));
    assert_eq!(ui.get(zoom).value(), -10.);
    assert!(ui.hovered(rotate));
    assert_eq!(ui.release(), None);
    ui.move_pointer(Some(Vec2::new(136., 136.)));
    assert_eq!(ui.get(zoom).value(), -10.);
    ui.press();
    ui.cancel_press();
    ui.move_pointer(Some(Vec2::new(104., 136.)));
    assert_eq!(ui.get(zoom).value(), 5.);
}

#[test]
fn click_and_drag_can_share_a_visual_without_a_track() {
    let mut ui = UiScene::new(Handle::default());
    let id = ui.add(ui.root(), Card::new().size(100., 60.));
    let click = ui.attach(id, Clickable::new()).unwrap();
    let drag = ui.attach(id, HorizontalDrag::new(0., 1.)).unwrap();
    ui.add(id, Label::new("Decoration"));
    ui.move_pointer(Some(Vec2::new(50., 30.)));
    ui.press();
    ui.release();
    assert!(ui.get(click).clicked());
    ui.press();
    ui.move_pointer(Some(Vec2::new(75., 30.)));
    assert_eq!(ui.release(), None);
    assert!(!ui.get(click).clicked());
    assert_eq!(ui.get(drag).value(), 0.75);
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
        let visual = Button::new("").size(100., 100.).with_path(path.build());
        let mut scene = UiScene::new(Handle::default());
        let id = scene.add(scene.root(), visual);
        scene.move_pointer(Some(Vec2::splat(50.)));
        assert_eq!(scene.hovered(id), filled);
    }
}

#[test]
#[should_panic(expected = "widget belongs to another scene")]
fn matching_slots_in_another_scene_cannot_alias() {
    let mut first = UiScene::new(Handle::default());
    let mut second = UiScene::new(Handle::default());
    let bounds = Rect::new(0., 0., 100., 60.);
    let widget = first.add_button(bounds, "First");
    let click = first.attach(widget, Clickable::new()).unwrap();
    second.add_button(bounds, "Second");
    second.get(click).clicked();
}

#[test]
fn attaching_during_capture_only_participates_in_the_next_press() {
    let mut scene = UiScene::new(Handle::default());
    let widget = scene.add_button(Rect::new(0., 0., 100., 60.), "First");
    scene.move_pointer(Some(Vec2::splat(30.)));
    scene.press();
    let late = scene.attach(widget, Clickable::new()).unwrap();
    scene.release();
    assert!(!scene.get(late).clicked());
    scene.press();
    scene.release();
    assert!(scene.get(late).clicked());
}

struct HoverLabel;

impl Widget for HoverLabel {
    type Parts = TextId;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        builder.enable_input();
        builder.text(builder.bounds(), "")
    }

    fn sync(&self, caption: &Self::Parts, view: &mut WidgetView<'_>) {
        view.set_text(*caption, if view.hovered() { "Inside" } else { "Outside" });
    }
}

fn caption(scene: &UiScene, id: WidgetId<HoverLabel>) -> &str {
    let Drawing::Text(label) = &scene.nodes[id.node.index].visual.parts[0].drawing else {
        panic!()
    };
    &label.text
}

#[test]
fn hover_follows_branch_order_even_when_a_child_is_added_late() {
    let mut scene = UiScene::new(Handle::default());
    let back = scene.add(scene.root(), Card::new().size(100., 100.));
    let first = scene.add(back, HoverLabel);
    scene.move_pointer(Some(Vec2::splat(20.)));
    assert_eq!(caption(&scene, first), "Inside");
    let front = scene.add(scene.root(), Card::new().at(0., 0.).size(100., 100.));
    let second = scene.add(front, HoverLabel);
    assert_eq!(caption(&scene, first), "Outside");
    assert_eq!(caption(&scene, second), "Inside");
    let late = scene.add(back, Button::new("Late").at(0., 0.));
    assert!(!scene.hovered(late));
    scene.move_pointer(Some(Vec2::splat(19.)));
    assert!(scene.hovered(second));
    scene.move_pointer(None);
    assert_eq!(caption(&scene, second), "Outside");
}

#[test]
fn custom_button_path_follows_the_parent_and_button_offsets() {
    let mut scene = UiScene::new(Handle::default());
    let card = scene.add(scene.root(), Card::new().at(120., 80.).size(180., 90.));
    let path = super::rounded_rect(Rect::new(0., 0., 80., 32.), 6.);
    let button = scene.add(
        card,
        Button::new("Play")
            .size(80., 32.)
            .at(20., 12.)
            .with_path(path),
    );
    let visual = &scene.nodes[button.node.index].visual;
    let Drawing::Shape { path, .. } = &visual.parts[0].drawing else {
        panic!("expected the button background");
    };
    let bounds = aabb::bounding_box(path.iter());
    assert_eq!(bounds.min, math::point(140., 92.));
    assert_eq!(bounds.max, math::point(220., 124.));
    scene.move_pointer(Some(Vec2::new(180., 108.)));
    assert!(scene.hovered(button));
    scene.move_pointer(Some(Vec2::new(40., 16.)));
    assert!(!scene.hovered(button));
}

#[test]
fn incremental_hover_agrees_with_hit_testing_across_deep_overlapping_branches() {
    let mut scene = UiScene::new(Handle::default());
    let point = Vec2::splat(16.);
    scene.move_pointer(Some(point));
    let root = scene.root();
    let mut back = scene.add(root, Card::new().at(0., 0.));
    let mut front = scene.add(root, Card::new().at(0., 0.));
    scene.attach(front, Clickable::new()).unwrap();
    for _ in 0..256 {
        front = scene.add(front, Card::new().at(0., 0.));
        scene.attach(front, Clickable::new()).unwrap();
        back = scene.add(back, Card::new().at(0., 0.));
        scene.attach(back, Clickable::new()).unwrap();
        assert!(scene.hovered(front));
    }
    let top = scene.add(front, Button::new("Top").at(0., 0.));
    let late = scene.add(back, Button::new("Behind").at(0., 0.));
    assert!(!scene.hovered(late));
    assert!(scene.hovered(top));
    scene.move_pointer(None);
    scene.move_pointer(Some(point));
    assert!(scene.hovered(top));
    let sibling = scene.add(root, Button::new("New").at(0., 0.));
    assert!(scene.hovered(sibling));
}

#[test]
fn captured_drag_reaches_both_endpoints_of_an_asymmetric_range() {
    let mut scene = UiScene::new(Handle::default());
    let slider = scene.add(scene.root(), Slider::new(-100_000_000., 1.));
    scene.move_pointer(Some(Vec2::new(80., 16.)));
    assert!(scene.press());
    scene.move_pointer(Some(Vec2::new(-10., 16.)));
    assert_eq!(scene.read(slider).value(), -100_000_000.);
    scene.move_pointer(Some(Vec2::new(200., 16.)));
    assert_eq!(scene.read(slider).value(), 1.);
}

fn bounds(scene: &UiScene, id: impl Into<NodeId>) -> Rect {
    scene.nodes[id.into().index].visual.bounds
}

#[test]
fn nested_rows_and_columns_advance_past_positioned_children_and_keep_their_size() {
    let mut scene = UiScene::new(Handle::default());
    let column = scene.add(
        scene.root(),
        Column::new().at(20., 30.).size(400., 100.).spacing(6.),
    );
    let row = scene.add(column, Row::new().at(10., 8.).size(360., 48.).spacing(8.));
    scene.add(row, Button::new("Cancel").size(80., 48.));
    let apply = scene.add(row, Button::new("Apply"));
    scene.add(row, Button::new("Back").at(0., 0.).size(40., 40.));
    let label = scene.add(row, Label::new("Preview"));
    let next = scene.add(column, Label::new("Status"));
    let below = scene.add(scene.root(), Card::new());

    assert_eq!(bounds(&scene, apply), Rect::new(118., 38., 278., 86.));
    assert_eq!(bounds(&scene, label), Rect::new(286., 38., 446., 70.));
    assert_eq!(bounds(&scene, next), Rect::new(20., 92., 420., 124.));
    assert_eq!(bounds(&scene, below), Rect::new(0., 130., 160., 162.));
    scene.move_pointer(Some(Vec2::new(114., 60.)));
    assert!(!scene.press());
    scene.move_pointer(Some(Vec2::new(150., 60.)));
    assert!(scene.press());
    scene.release();
    assert!(scene.get(apply).clicked());
}

#[test]
fn stack_overlays_buttons_but_leaves_empty_space_inactive() {
    let mut scene = UiScene::new(Handle::default());
    let stack = scene.add(scene.root(), Stack::new().at(40., 50.).size(240., 90.));
    let back = scene.add(stack, Button::new("Back"));
    let front = scene.add(stack, Button::new("Front").size(80., 48.));
    scene.move_pointer(Some(Vec2::new(80., 74.)));
    assert!(scene.press());
    assert_eq!(scene.release(), Some(front.into()));
    scene.move_pointer(Some(Vec2::new(160., 74.)));
    assert!(scene.hovered(back));
    scene.move_pointer(Some(Vec2::new(240., 74.)));
    assert!(!scene.press());
}

#[test]
fn grid_uses_equal_columns_and_starts_each_row_below_the_lowest_child() {
    assert!(matches!(Grid::new(0), Err(ZeroColumns)));
    let mut scene = UiScene::new(Handle::default());
    let grid = scene.add(
        scene.root(),
        Grid::new(2)
            .unwrap()
            .at(20., 30.)
            .size(210., 200.)
            .spacing(10., 6.),
    );
    let first = scene.add(grid, Button::new("First").size(70., 48.));
    let second = scene.add(grid, Label::new("Second"));
    let third = scene.add(grid, Label::new("Third"));
    let fourth = scene.add(grid, Button::new("Fourth").at(120., 60.).size(60., 40.));
    let fifth = scene.add(grid, Label::new("Fifth"));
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
        ContainerLayout::Row { spacing: 4. }
    }

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        builder.add(Button::new("Open"))
    }
}

#[test]
fn custom_container_layout_applies_to_children_added_during_build_and_later() {
    let mut scene = UiScene::new(Handle::default());
    let toolbar = scene.add(scene.root(), Toolbar);
    let open = *scene.parts(toolbar);
    let save = scene.add(toolbar, Button::new("Save"));
    assert_eq!(bounds(&scene, open), Rect::new(0., 0., 160., 48.));
    assert_eq!(bounds(&scene, save), Rect::new(164., 0., 324., 48.));
}
