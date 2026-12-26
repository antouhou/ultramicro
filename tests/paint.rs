use bevy::prelude::{Assets, Handle, Image, Vec2};
use std::sync::Arc;
use ultramicro::{
    Anchor, BlendMode, CubicResampler, ImageFit, Paint, SceneError, ShapeId, Texture,
    TextureMipmapMode, TextureSampling, UiScene, Widget, WidgetBuilder, WidgetId, WidgetView,
    grafo::Color,
};

struct ItemSlot {
    item: Option<Handle<Image>>,
}

impl Widget for ItemSlot {
    type Parts = ShapeId;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> ShapeId {
        builder.enable_input();
        builder.rounded_rect(builder.bounds(), 6., Color::TRANSPARENT)
    }

    fn sync(&self, icon: &ShapeId, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        match &self.item {
            Some(image) => view.set_paint(*icon, Texture::new(image).nearest()),
            None => view.set_color(*icon, Color::TRANSPARENT),
        }
    }
}

#[test]
fn swapping_an_icon_keeps_capture_and_releases_the_previous_image() -> Result<(), SceneError> {
    let assets = Assets::<Image>::default();
    let sword = assets.reserve_handle();
    let Handle::Strong(handle) = &sword else {
        panic!("expected a reserved handle");
    };
    let weak = Arc::downgrade(handle);
    let mut scene = UiScene::new(Handle::default());
    let slot = scene.add(scene.root(), ItemSlot { item: Some(sword) }.size(48., 48.))?;
    scene.move_pointer(Some(Vec2::splat(24.)));
    assert!(scene.press());
    scene.get(slot)?.item = None;
    assert!(weak.upgrade().is_none());
    scene.get(slot)?.item = Some(assets.reserve_handle());
    assert_eq!(scene.release(), Some(slot.into()));
    Ok(())
}

struct Badge {
    image: Handle<Image>,
    foreign: ShapeId,
    expected: SceneError,
}

impl Widget for Badge {
    type Parts = WidgetId<Texture>;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        let frame = Paint::new()
            .fill(Color::WHITE)
            .background(Texture::new(&self.image).fit(ImageFit::Cover))
            .foreground(&self.image)
            .blend_mode(BlendMode::Multiply);
        builder.circle(builder.bounds().center(), 24., frame);
        builder.add(
            Texture::new(&self.image)
                .sampling(TextureSampling::Cubic(CubicResampler::catmull_rom()))
                .size(16., 16.)
                .anchor(Anchor::BottomRight, 0., 0.),
        )
    }

    fn sync(&self, _: &Self::Parts, view: &mut WidgetView<'_>) -> Result<(), SceneError> {
        assert_eq!(
            view.set_paint(self.foreign, &self.image),
            Err(self.expected)
        );
        Ok(())
    }
}

#[test]
fn image_widgets_keep_typed_ids_and_paints_respect_part_ownership() -> Result<(), SceneError> {
    let mut scene = UiScene::new(Handle::default());
    let mut other = UiScene::new(Handle::default());
    let image = Assets::<Image>::default().reserve_handle();
    let slot = scene.add(scene.root(), ItemSlot { item: None })?;
    let foreign = *scene.parts(slot)?;
    let badge = |expected| {
        Badge {
            image: image.clone(),
            foreign,
            expected,
        }
        .size(48., 48.)
    };
    let parent = scene.add(scene.root(), badge(SceneError::WrongOwner))?;
    let icon = *scene.parts(parent)?;
    *scene.get(icon)? = Texture::new(image.clone()).sampling(TextureSampling::Linear {
        mipmap: TextureMipmapMode::Linear,
    });
    assert_eq!(scene.position(icon)?, Vec2::splat(32.));
    other.add(other.root(), badge(SceneError::WrongScene))?;
    scene.remove(slot)?;
    scene.add(scene.root(), badge(SceneError::WidgetRemoved))?;
    Ok(())
}
