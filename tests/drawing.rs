use bevy::prelude::{Handle, Vec2};
use ultramicro::{
    Button, PartId, SceneError, ShapeId, TextId, Transform, UiScene, Widget, WidgetBuilder,
    WidgetId, WidgetView,
    grafo::{Color, lyon::path::Path},
};

#[derive(Default)]
struct Gauge {
    fraction: f32,
}

struct GaugeParts {
    fill: ShapeId,
    caption: TextId,
    button: WidgetId<Button>,
}

impl Widget for Gauge {
    type Parts = GaugeParts;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        builder.enable_input();
        let bounds = builder.bounds();
        GaugeParts {
            fill: builder.rect(bounds, Color::rgb(0, 160, 48)),
            caption: builder.text(bounds, "Health"),
            button: builder.add(Button::new("Heal").at(180., 0.)),
        }
    }

    fn sync(&self, parts: &Self::Parts, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        view.set_transform(parts.fill, Transform::scale(self.fraction, 1.))?;
        view.set_transform(parts.caption, Transform::rotate_y_deg(40.))
    }
}

#[test]
fn transforming_parts_preserves_pointer_capture_children_and_layout() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let gauge = scene.add(scene.root(), Gauge { fraction: 1. })?;
    let child = scene.parts(gauge)?.button;
    let next = scene.add(scene.root(), Button::new("Next"))?;
    scene.move_pointer(Some(Vec2::new(145., 16.)));
    assert!(scene.press());
    scene.get(gauge)?.fraction = 0.;
    assert_eq!(scene.release(), Some(gauge.into()));
    assert_eq!(scene.position(next)?, Vec2::new(0., 32.));
    scene.move_pointer(Some(Vec2::new(200., 16.)));
    assert!(scene.hovered(child)?);
    Ok(())
}

struct CheckOwner {
    part: PartId,
    shape: ShapeId,
    expected: SceneError,
}

impl Widget for CheckOwner {
    type Parts = ();

    fn build(&self, _: &mut WidgetBuilder<'_>) {}

    fn sync(&self, _: &Self::Parts, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        assert_eq!(
            view.set_transform(self.part, Transform::new()),
            Err(self.expected)
        );
        assert_eq!(view.set_shape(self.shape, Path::new()), Err(self.expected));
        Ok(())
    }
}

#[test]
fn shared_part_ids_keep_their_scene_and_widget_ownership() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let mut other = UiScene::new(Handle::default());
    let gauge = scene.add(scene.root(), Gauge::default())?;
    let fill = scene.parts(gauge)?.fill;
    let caption = PartId::from(scene.parts(gauge)?.caption);
    scene.add(
        scene.root(),
        CheckOwner {
            part: fill.into(),
            shape: fill,
            expected: SceneError::WrongOwner,
        },
    )?;
    other.add(
        other.root(),
        CheckOwner {
            part: caption,
            shape: fill,
            expected: SceneError::WrongScene,
        },
    )?;
    scene.remove(gauge)?;
    scene.add(
        scene.root(),
        CheckOwner {
            part: caption,
            shape: fill,
            expected: SceneError::WidgetRemoved,
        },
    )?;
    Ok(())
}
