use bevy::prelude::{Handle, Vec2};
use std::sync::{Arc, Mutex};
use ultramicro::{
    Behavior, Button, Card, Clickable, Column,
    Direction::*,
    EdgeAction,
    NavigationAction::{self, *},
    NavigationScope, SceneError, ScopeEntry, Slider, Stack, Transform, Traversal, UiScene, Widget,
    WidgetBuilder, WidgetView,
};

struct FocusOnly {
    focused: bool,
    activations: usize,
}

impl Widget for FocusOnly {
    type Parts = ();

    fn build(&self, builder: &mut WidgetBuilder<'_>) {
        builder.enable_focus();
    }

    fn sync(&self, _: &(), view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        assert_eq!(view.focused(), self.focused);
        Ok(())
    }

    fn focus_changed(&mut self, focused: bool) {
        self.focused = focused;
    }

    fn navigate(&mut self, action: NavigationAction) -> bool {
        if action == Activate {
            self.activations += 1;
            return true;
        }
        false
    }
}

#[derive(Default, Clone)]
struct FocusEvents(Arc<Mutex<Vec<bool>>>);

impl Behavior for FocusEvents {
    fn focus_changed(&mut self, focused: bool) {
        self.0.lock().unwrap().push(focused);
    }
}

#[test]
fn focus_is_independent_of_hover_and_survives_invalid_requests() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let card = scene.add(scene.root(), Card::new())?;
    let item = scene.add(
        card,
        FocusOnly {
            focused: false,
            activations: 0,
        },
    )?;
    scene.move_pointer(Some(Vec2::splat(10.)));
    assert!(!scene.press());
    assert!(!scene.navigate(Activate));
    assert!(!scene.navigate(Cancel));
    assert!(!scene.take_cancel());
    scene.focus(item)?;
    assert!(!scene.hovered(item)?);
    let events = FocusEvents::default();
    scene.attach(item, events.clone())?;
    scene.focus(item)?;
    assert_eq!(scene.focus(card), Err(SceneError::NotFocusable));
    let foreign = UiScene::new(Handle::default());
    assert_eq!(scene.focus(foreign.root()), Err(SceneError::WrongScene));
    assert!(scene.navigate(Activate));
    assert_eq!(scene.read(item)?.activations, 1);

    scene.set_enabled(card, false)?;
    assert_eq!(scene.focused_widget(), None);
    assert_eq!(scene.focus(item), Err(SceneError::NotFocusable));
    scene.set_enabled(card, true)?;
    scene.focus(item)?;
    scene.set_visible(card, false)?;
    assert_eq!(scene.focused_widget(), None);
    scene.set_visible(card, true)?;
    scene.focus(item)?;
    scene.remove(card)?;
    assert_eq!(scene.focused_widget(), None);
    assert_eq!(scene.focus(item), Err(SceneError::WidgetRemoved));
    assert_eq!(
        *events.0.lock().unwrap(),
        [true, false, true, false, true, false]
    );
    Ok(())
}

#[test]
fn pointer_and_navigation_share_click_counts() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let card = scene.add(scene.root(), Card::new())?;
    let click = scene.attach(card, Clickable::new())?;
    let button = scene.add(scene.root(), Button::new("Quit"))?;
    scene.move_pointer(Some(Vec2::splat(15.)));
    assert!(scene.press());
    scene.release();
    scene.focus(button)?;
    assert!(scene.hovered(card)?);
    assert!(scene.focused(button)?);
    assert!(scene.navigate(Activate));
    assert!(scene.get(button)?.clicked());
    scene.focus(card)?;
    assert!(scene.navigate(Activate));
    assert_eq!(scene.get(click)?.take_clicks(), 2);
    scene.clear_focus();
    assert!(!scene.navigate(Activate));
    Ok(())
}

#[test]
fn slider_adjustment_is_local_to_one_focus_visit() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let immediate = scene.add(scene.root(), Slider::new(0., 100.))?;
    let gated = scene.add(
        scene.root(),
        Slider::new(0., 1.).step(0.5).require_activation(),
    )?;
    scene.focus(immediate)?;
    assert!(scene.navigate(Move(Left)));
    assert!(scene.navigate(Move(Right)));
    assert_eq!(scene.read(immediate)?.value(), 1.);
    assert!(scene.navigate(Cancel));
    assert!(scene.take_cancel());
    assert!(!scene.take_cancel());
    assert!(scene.navigate(Activate));
    assert!(!scene.navigate(Move(Right)));
    assert!(scene.navigate(Activate));
    assert!(scene.navigate(Cancel));
    assert!(!scene.take_cancel());
    assert!(!scene.navigate(Move(Right)));
    scene.focus(gated)?;
    assert!(!scene.navigate(Move(Right)));
    assert!(scene.navigate(Activate));
    assert!(scene.navigate(Move(Right)));
    assert_eq!(scene.read(gated)?.value(), 0.5);
    assert!(scene.navigate(Cancel));
    assert!(scene.focused(gated)?);
    assert!(!scene.take_cancel());
    assert!(scene.navigate(Activate));
    scene.focus(immediate)?;
    assert!(scene.navigate(Move(Left)));
    scene.focus(gated)?;
    assert!(!scene.navigate(Move(Right)));
    Ok(())
}

#[test]
fn manual_neighbors_respect_boundaries_and_fall_back_after_removal() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let root = scene.root();
    let panel = scene.add(root, Stack::new().size(220., 80.))?;
    let a = scene.add(panel, Button::new("a").at(0., 0.).size(50., 40.))?;
    let b = scene.add(panel, Button::new("b").at(60., 0.).size(50., 40.))?;
    let c = scene.add(panel, Button::new("c").at(120., 0.).size(50., 40.))?;
    let outside = scene.add(root, Button::new("d").at(260., 0.))?;
    scene.set_navigation_scope(panel, NavigationScope::new().edges(EdgeAction::Stop))?;
    scene.focus(panel)?;
    scene.set_neighbor(a, Right, c)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(c)?);
    scene.set_neighbor(c, Right, outside)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(c)?);
    assert!(!scene.take_edge(panel, Left)?);
    assert!(scene.take_edge(panel, Right)?);
    assert!(!scene.take_edge(panel, Right)?);
    scene.set_enabled(c, false)?;
    scene.focus(a)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(b)?);
    scene.remove(c)?;
    scene.focus(a)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(b)?);
    scene.clear_neighbor(a, Right)?;
    scene.set_navigation_scope(
        panel,
        NavigationScope::new().edge(Right, EdgeAction::Focus(outside.into())),
    )?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(outside)?);
    scene.remove(outside)?;
    scene.focus(b)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(b)?);
    Ok(())
}

#[test]
fn nested_scopes_remember_focus_and_keep_the_row_when_escaping() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let root = scene.root();
    let left = scene.add(root, Stack::new().size(160., 110.))?;
    let inner = scene.add(left, Stack::new().size(160., 110.))?;
    let right = scene.add(root, Stack::new().at(220., 0.).size(160., 110.))?;
    let upper = scene.add(inner, Button::new("upper"))?;
    let lower = scene.add(inner, Button::new("lower").at(0., 60.))?;
    let first = scene.add(right, Button::new("first"))?;
    let last = scene.add(right, Button::new("last").at(0., 60.))?;
    scene.set_navigation_scope(inner, NavigationScope::new())?;
    scene.set_navigation_scope(left, NavigationScope::new().entry(ScopeEntry::Remembered))?;
    scene.set_navigation_scope(right, NavigationScope::new())?;
    scene.focus(lower)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(last)?);
    assert!(scene.navigate(Move(Up)));
    assert!(scene.focused(first)?);
    assert!(scene.navigate(Move(Left)));
    assert!(scene.focused(lower)?);
    scene.set_visible(lower, false)?;
    scene.focus(left)?;
    assert!(scene.focused(upper)?);
    scene.set_navigation_scope(
        right,
        NavigationScope::new().entry(ScopeEntry::Focus(last.into())),
    )?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(last)?);
    scene.remove(last)?;
    scene.focus(right)?;
    assert!(scene.focused(first)?);
    assert_eq!(
        scene.set_navigation_scope(
            left,
            NavigationScope::new().entry(ScopeEntry::Focus(first.into()))
        ),
        Err(SceneError::OutsideScope)
    );
    assert_eq!(
        scene.set_neighbor(upper, Right, last),
        Err(SceneError::WidgetRemoved)
    );
    assert!(scene.focused(first)?);
    Ok(())
}

#[test]
fn scoped_columns_keep_the_focused_row_past_the_default_container_height() -> Result<(), SceneError>
{
    let mut scene = UiScene::new(Handle::default());
    let root = scene.root();
    let left = scene.add(root, Column::new())?;
    let right = scene.add(root, Column::new().at(180., 0.))?;
    let top = scene.add(right, Button::new("Top"))?;
    scene.add(left, Button::new("Left"))?;
    for _ in 1..5 {
        scene.add(left, Button::new("Left"))?;
        scene.add(right, Button::new("Right"))?;
    }
    let start = scene.add(left, Button::new("Start"))?;
    let end = scene.add(right, Button::new("End"))?;
    scene.set_navigation_scope(left, NavigationScope::new())?;
    scene.set_navigation_scope(right, NavigationScope::new())?;
    scene.focus(start)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(end)?);
    scene.set_navigation_scope(
        root,
        NavigationScope::new().traversal(Traversal::Projection),
    )?;
    assert!(scene.navigate(Move(Left)));
    assert!(scene.focused(start)?);
    for entry in [ScopeEntry::Remembered, ScopeEntry::Focus(top.into())] {
        scene.set_navigation_scope(right, NavigationScope::new().entry(entry))?;
        scene.focus(top)?;
        scene.focus(start)?;
        assert!(scene.navigate(Move(Right)));
        assert!(scene.focused(top)?);
        scene.clear_navigation_scope(root)?;
    }
    Ok(())
}

#[test]
fn parent_wrap_includes_the_first_option_in_a_nested_menu() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let root = scene.root();
    let menu = scene.add(root, Column::new())?;
    let first = scene.add(menu, Button::new("Continue"))?;
    let last = scene.add(menu, Button::new("Quit"))?;
    scene.set_navigation_scope(root, NavigationScope::new().edges(EdgeAction::Wrap))?;
    scene.set_navigation_scope(menu, NavigationScope::new().entry(ScopeEntry::Remembered))?;
    scene.focus(last)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(last)?);
    assert!(scene.navigate(Move(Down)));
    assert!(scene.focused(first)?);
    assert!(scene.navigate(Move(Left)));
    assert!(scene.focused(first)?);
    assert!(scene.navigate(Move(Up)));
    assert!(scene.focused(last)?);
    Ok(())
}

#[test]
fn explicit_links_enter_an_offset_scope_with_strict_projection() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let root = scene.root();
    let source = scene.add(root, Button::new("Options"))?;
    let panel = scene.add(root, Column::new().at(200., 100.))?;
    let first = scene.add(panel, Button::new("Audio"))?;
    scene.set_navigation_scope(
        panel,
        NavigationScope::new().traversal(Traversal::Projection),
    )?;
    scene.focus(source)?;
    assert!(!scene.navigate(Move(Right)));
    scene.set_neighbor(source, Right, panel)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(first)?);
    scene.clear_neighbor(source, Right)?;
    scene.set_navigation_scope(
        root,
        NavigationScope::new().edge(Right, EdgeAction::Focus(panel.into())),
    )?;
    scene.focus(source)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(first)?);
    Ok(())
}

#[test]
fn projection_requires_overlap_and_wrap_prefers_the_current_row() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let root = scene.root();
    let a = scene.add(root, Button::new("a").at(0., 0.).size(40., 40.))?;
    let b = scene.add(root, Button::new("b").at(80., 40.).size(40., 40.))?;
    let c = scene.add(root, Button::new("c").at(180., 40.).size(40., 40.))?;
    scene.focus(a)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(b)?);
    scene.set_navigation_scope(
        root,
        NavigationScope::new()
            .traversal(Traversal::Projection)
            .edge(Right, EdgeAction::Wrap),
    )?;
    scene.focus(root)?;
    assert!(scene.focused(a)?);
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(a)?);
    scene.focus(c)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(b)?);
    scene.clear_navigation_scope(root)?;
    assert!(scene.navigate(Move(Left)));
    assert!(scene.focused(a)?);
    Ok(())
}

#[test]
fn a_collapsed_rotated_button_cannot_be_activated() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let button = scene.add(scene.root(), Button::new("Play"))?;
    scene.set_transform(button, Transform::rotate_z_deg(45.))?;
    scene.focus(button)?;
    scene.set_transform(button, Transform::scale(0., 1.).then_rotate_z_deg(45.))?;
    assert!(!scene.navigate(Activate));
    assert!(!scene.get(button)?.clicked());
    Ok(())
}

#[test]
fn nearest_band_wins_then_alignment_in_transformed_bounds() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let root = scene.root();
    let source = scene.add(root, Button::new("source").at(100., 100.).size(40., 40.))?;
    scene.add(root, Button::new("wider").at(0., 40.).size(300., 40.))?;
    scene.add(root, Button::new("off axis").at(152., 280.).size(40., 40.))?;
    let near = scene.add(root, Button::new("near").at(180., 161.).size(40., 40.))?;
    let panel = scene.add(root, Stack::new().at(20., 100.))?;
    let aligned = scene.add(panel, Button::new("aligned").size(40., 40.))?;
    scene.add(root, Button::new("far").at(300., 100.).size(40., 40.))?;
    scene.set_transform(
        panel,
        Transform::new().with_position_relative_to_parent(175., 0.),
    )?;
    scene.focus(source)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(aligned)?);
    scene.set_transform(panel, Transform::scale(0., 1.))?;
    assert_eq!(scene.focused_widget(), None);
    scene.focus(source)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(near)?);
    Ok(())
}

#[test]
fn explicit_entry_can_select_a_nested_scope() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let root = scene.root();
    let fallback = scene.add(root, Button::new("fallback"))?;
    let container = scene.add(root, Stack::new().at(200., 0.).size(160., 110.))?;
    let panel = scene.add(container, Stack::new().size(160., 110.))?;
    let top = scene.add(panel, Button::new("top"))?;
    let bottom = scene.add(panel, Button::new("bottom").at(0., 60.))?;
    scene.set_navigation_scope(container, NavigationScope::new())?;
    scene.set_navigation_scope(panel, NavigationScope::new().entry(ScopeEntry::Remembered))?;
    scene.set_navigation_scope(
        root,
        NavigationScope::new().entry(ScopeEntry::Focus(panel.into())),
    )?;
    scene.focus(bottom)?;
    scene.focus(fallback)?;
    scene.focus(root)?;
    assert!(scene.focused(bottom)?);
    scene.remove(bottom)?;
    scene.focus(root)?;
    assert!(scene.focused(top)?);
    scene.remove(top)?;
    scene.focus(root)?;
    assert!(scene.focused(fallback)?);
    Ok(())
}

#[test]
fn inner_edge_jumps_cannot_cross_a_closed_dialog() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let dialog = scene.add(scene.root(), Stack::new().size(200., 100.))?;
    let row = scene.add(dialog, Stack::new())?;
    let button = scene.add(row, Button::new("Only option"))?;
    let outside = scene.add(scene.root(), Button::new("Outside").at(240., 0.))?;
    scene.set_navigation_scope(
        row,
        NavigationScope::new().edge(Right, EdgeAction::Focus(outside.into())),
    )?;
    scene.set_navigation_scope(dialog, NavigationScope::new().edges(EdgeAction::Stop))?;
    scene.focus(button)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(button)?);
    assert!(scene.take_edge(dialog, Right)?);
    scene.set_navigation_scope(dialog, NavigationScope::new().edges(EdgeAction::Wrap))?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(button)?);
    scene.clear_navigation_scope(dialog)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(outside)?);
    scene.focus(button)?;
    scene.set_visible(outside, false)?;
    assert!(scene.navigate(Move(Right)));
    assert!(scene.focused(button)?);
    scene.set_navigation_scope(row, NavigationScope::new().edges(EdgeAction::Wrap))?;
    assert!(scene.navigate(Move(Left)));
    assert!(scene.focused(button)?);
    Ok(())
}
