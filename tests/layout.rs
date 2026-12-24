use bevy::prelude::{Handle, Vec2};
use ultramicro::{
    Align, Anchor, Button, Card, Column, ContainerLayout, Grid, Label, Padding, Row, SceneError,
    Slider, Stack, Transform, UiScene, Widget, WidgetBuilder, WidgetId, WidgetLayout,
};

struct Toolbar;

impl Widget for Toolbar {
    type Parts = (WidgetId<Label>, WidgetId<Button>);

    fn layout(&self) -> WidgetLayout {
        WidgetLayout::default()
            .at(12., 8.)
            .size(200., 64.)
            .padding(8.)
    }

    fn container_layout(&self) -> ContainerLayout {
        ContainerLayout::Row {
            spacing: 6.,
            align: Align::Center,
        }
    }

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        let title = builder.add(Label::new("Volume").size(64., 20.));
        let close = builder.add(
            Button::new("X")
                .anchor(Anchor::TopRight, -2., 2.)
                .size(24., 24.),
        );
        (title, close)
    }
}

#[test]
fn custom_defaults_and_overrides_apply_to_built_and_late_children() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let toolbar: WidgetId<Toolbar> = scene.add(scene.root(), Toolbar.size(320., 80.))?;
    let (title, close) = *scene.parts(toolbar)?;
    let slider: WidgetId<Slider> = scene.add(toolbar, Slider::new(0., 1.).size(190., 40.))?;
    assert_eq!(scene.position(toolbar)?, Vec2::new(12., 8.));
    assert_eq!(scene.position(title)?, Vec2::new(8., 30.));
    assert_eq!(scene.position(close)?, Vec2::new(286., 10.));
    assert_eq!(scene.position(slider)?, Vec2::new(78., 20.));
    scene.move_pointer(Some(Vec2::new(266., 48.)));
    assert!(scene.hovered(slider)?);
    scene.get(title)?.set_text("Music");
    assert_eq!(scene.read(title)?.text(), "Music");

    scene.set_viewport_size(Vec2::new(640., 360.))?;
    let other = scene.add(
        scene.root(),
        Toolbar.padding(0.).anchor(Anchor::CenterRight, -20., 0.),
    )?;
    let (title, close) = *scene.parts(other)?;
    assert_eq!(scene.position(other)?, Vec2::new(420., 148.));
    assert_eq!(scene.position(title)?, Vec2::new(0., 22.));
    assert_eq!(scene.position(close)?, Vec2::new(174., 2.));
    Ok(())
}

#[test]
fn padded_containers_align_children_and_preserve_explicit_coordinates() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let panel = scene.add(scene.root(), Card::new().padding(10.).size(260., 200.))?;
    let column = scene.add(
        panel,
        Column::new().spacing(6.).align(Align::End).padding(4.),
    )?;
    let button = scene.add(column, Button::new("Reset"))?;
    let explicit = scene.add(
        column,
        Label::new("Status")
            .anchor(Anchor::Center, 0., 0.)
            .at(2., 68.),
    )?;
    let next = scene.add(column, Label::new("Done").size(80., 20.))?;
    assert_eq!(scene.position(column)?, Vec2::splat(10.));
    assert_eq!(scene.position(button)?, Vec2::new(76., 4.));
    assert_eq!(scene.position(explicit)?, Vec2::new(2., 68.));
    assert_eq!(scene.position(next)?, Vec2::new(156., 106.));

    let stack = scene.add(
        panel,
        Stack::new()
            .align(Anchor::Center)
            .size(200., 100.)
            .padding(Padding {
                left: 8.,
                right: 24.,
                top: 18.,
                bottom: 2.,
            }),
    )?;
    let center = scene.add(stack, Button::new("Play").size(80., 40.))?;
    let corner = scene.add(
        stack,
        Label::new("4")
            .size(16., 16.)
            .anchor(Anchor::BottomLeft, 3., -1.),
    )?;
    assert_eq!(scene.position(center)?, Vec2::new(52., 38.));
    assert_eq!(scene.position(corner)?, Vec2::new(11., 81.));
    Ok(())
}

#[test]
fn unsized_controls_keep_their_default_width_in_a_zero_size_group() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let group = scene.add(scene.root(), Stack::new().size(0., 0.))?;
    let slider = scene.add(group, Slider::new(0., 1.))?;
    scene.move_pointer(Some(Vec2::new(80., 16.)));
    assert!(scene.hovered(slider)?);
    assert!(scene.press());
    assert_eq!(scene.read(slider)?.value(), 0.5);
    scene.release();

    for width in [0., 20.] {
        let narrow = scene.add(
            scene.root(),
            Column::new().at(0., 0.).size(width, 64.).padding(10.),
        )?;
        scene.add(narrow, Slider::new(0., 1.))?;
        assert!(scene.hovered(slider)?);
    }
    Ok(())
}

#[test]
fn grid_anchors_do_not_consume_cells_or_extend_rows() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let grid = scene.add(
        scene.root(),
        Grid::new(2)
            .unwrap()
            .spacing(10., 6.)
            .align(Align::Center)
            .padding(Padding::symmetric(12., 8.))
            .size(234., 180.),
    )?;
    let first = scene.add(grid, Button::new("One").size(60., 40.))?;
    let badge = scene.add(
        grid,
        Label::new("3")
            .size(16., 16.)
            .anchor(Anchor::BottomRight, 0., 0.),
    )?;
    let second = scene.add(grid, Label::new("Two"))?;
    let third = scene.add(grid, Button::new("Three").size(80., 24.))?;
    assert_eq!(scene.position(first)?, Vec2::new(32., 8.));
    assert_eq!(scene.position(badge)?, Vec2::new(206., 156.));
    assert_eq!(scene.position(second)?, Vec2::new(122., 8.));
    assert_eq!(scene.position(third)?, Vec2::new(22., 54.));
    Ok(())
}

#[test]
fn viewport_moves_anchored_subtrees_until_manually_positioned() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    scene.set_viewport_size(Vec2::new(800., 600.))?;
    let panel = scene.add(
        scene.root(),
        Row::new()
            .size(200., 48.)
            .anchor(Anchor::BottomCenter, 0., -12.),
    )?;
    let button = scene.add(panel, Button::new("Play"))?;
    let sibling = scene.add(scene.root(), Label::new("Fixed"))?;
    assert_eq!(scene.position(sibling)?, Vec2::ZERO);
    assert_eq!(scene.position(panel)?, Vec2::new(300., 540.));
    scene.set_transform(
        panel,
        Transform::new().with_position_relative_to_parent(32., 4.),
    )?;
    scene.move_pointer(Some(Vec2::new(348., 560.)));
    assert!(scene.hovered(button)?);

    scene.set_viewport_size(Vec2::new(1000., 600.))?;
    assert!(!scene.hovered(button)?);
    assert_eq!(scene.position(panel)?, Vec2::new(400., 540.));
    scene.move_pointer(Some(Vec2::new(580., 560.)));
    assert!(scene.press());
    assert_eq!(scene.release(), Some(button.into()));
    assert!(scene.get(button)?.clicked());

    scene.set_position(panel, scene.position(panel)?)?;
    scene.set_viewport_size(Vec2::new(800., 500.))?;
    assert_eq!(scene.position(panel)?, Vec2::new(400., 540.));
    assert_eq!(scene.position(sibling)?, Vec2::ZERO);
    Ok(())
}
