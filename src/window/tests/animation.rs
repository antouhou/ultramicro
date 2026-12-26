use super::*;
use crate::{Animation, Behavior, SceneError, WidgetView};
use std::time::Duration;

struct Hover;

impl Behavior for Hover {
    fn sync(&self, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        view.animate("hover", Animation::to(view.hovered(), 1.))?;
        Ok(())
    }
}

#[test]
fn real_time_advances_each_scene_once_before_window_input() -> Result<(), SceneError> {
    let (mut app, window) = input_app();
    let mut layers = app.world_mut().query::<(Entity, &mut UiScene, &Controls)>();
    let (layer, mut scene, controls) = layers.single_mut(app.world_mut()).unwrap();
    let left = controls.left;
    scene.attach(left, Hover)?;

    let mut offscreen = UiScene::new(Handle::default());
    let id = offscreen.add(offscreen.root(), Hover)?;
    offscreen.move_pointer(Some(Vec2::splat(4.)));
    let other = app.world_mut().spawn(offscreen).id();
    app.init_resource::<Time<Virtual>>();
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    let tick = |app: &mut App, millis| {
        app.world_mut()
            .resource_mut::<Time<Real>>()
            .advance_by(Duration::from_millis(millis));
        app.update();
    };
    move_to(&mut app, window, 80.);
    tick(&mut app, 1500);
    assert!(
        !app.world()
            .get::<UiScene>(other)
            .unwrap()
            .is_animation_playing(id, "hover")?
    );
    assert!(
        app.world()
            .get::<UiScene>(layer)
            .unwrap()
            .is_animation_playing(left, "hover")?
    );
    tick(&mut app, 500);
    assert!(
        app.world()
            .get::<UiScene>(layer)
            .unwrap()
            .is_animation_playing(left, "hover")?
    );
    tick(&mut app, 500);
    assert!(
        !app.world()
            .get::<UiScene>(layer)
            .unwrap()
            .is_animation_playing(left, "hover")?
    );
    let mut changed = app.world_mut().query_filtered::<Entity, Changed<UiScene>>();
    app.world_mut().clear_trackers();
    app.world_mut().run_schedule(PreUpdate);
    assert_eq!(changed.iter(app.world()).count(), 0);
    Ok(())
}
