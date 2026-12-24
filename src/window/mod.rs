use crate::UiScene;
use bevy::{
    asset::embedded_asset,
    ecs::system::SystemParam,
    prelude::*,
    reflect::TypePath,
    render::render_resource::{
        AsBindGroup, BlendState, Extent3d, RenderPipelineDescriptor, TextureDimension,
        TextureFormat, TextureUsages,
    },
    shader::ShaderRef,
    window::{PrimaryWindow, WindowResized, WindowScaleFactorChanged},
};

#[derive(AsBindGroup, Asset, TypePath, Clone)]
struct SceneTexture {
    #[texture(0)]
    #[sampler(1)]
    image: Handle<Image>,
}

impl UiMaterial for SceneTexture {
    fn fragment_shader() -> ShaderRef {
        "embedded://ultramicro/window/scene_texture.wesl".into()
    }

    fn specialize(descriptor: &mut RenderPipelineDescriptor, _: UiMaterialKey<Self>) {
        // Grafo already multiplies linear RGB by coverage.
        if let Some(fragment) = &mut descriptor.fragment {
            for target in fragment.targets.iter_mut().flatten() {
                target.blend = Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING);
            }
        }
    }
}

fn extent(window: &Window) -> Extent3d {
    let size = window.physical_size().max(UVec2::ONE);
    Extent3d {
        width: size.x,
        height: size.y,
        depth_or_array_layers: 1,
    }
}

/// Spawns a transparent UI scene covering the primary window.
#[derive(SystemParam)]
pub struct WindowUi<'w, 's> {
    commands: Commands<'w, 's>,
    window: Single<'w, 's, &'static Window, With<PrimaryWindow>>,
    images: ResMut<'w, Assets<Image>>,
    materials: ResMut<'w, Assets<SceneTexture>>,
}

impl WindowUi<'_, '_> {
    /// Build the controls in logical window coordinates and return their game components.
    pub fn spawn<B: Bundle>(&mut self, build: impl FnOnce(&mut UiScene) -> B) -> Entity {
        let mut image = Image::new_uninit(
            extent(&self.window),
            TextureDimension::D2,
            TextureFormat::Rgba8UnormSrgb,
            default(),
        );
        image.texture_descriptor.usage =
            TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT;
        let image = self.images.add(image);
        let mut scene = UiScene::new(image.clone());
        scene.set_scale_factor(self.window.scale_factor().into());
        let controls = build(&mut scene);
        scene.move_pointer(self.window.cursor_position());
        self.commands
            .spawn((
                scene,
                controls,
                MaterialNode(self.materials.add(SceneTexture { image })),
                Pickable::IGNORE,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(0),
                    top: px(0),
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
            ))
            .id()
    }
}

impl UiScene {
    /// Apply a window scale event in order with cursor and button events.
    /// Ignore scales that cannot preserve finite pointer coordinates.
    pub fn set_scale_factor(&mut self, scale: f64) {
        if self.scale_factor == scale || !(scale as f32).is_normal() || scale <= 0. {
            return;
        }
        let ratio = (self.scale_factor / scale) as f32;
        if !ratio.is_normal() {
            return;
        }
        let pointer = self.pointer.map(|point| point * ratio);
        if pointer.is_some_and(|point| !point.is_finite()) {
            return;
        }
        self.scale_factor = scale;
        self.move_pointer(pointer);
    }
}

fn resize(
    window: Single<&Window, With<PrimaryWindow>>,
    mut scenes: Query<(&mut UiScene, &MaterialNode<SceneTexture>)>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SceneTexture>>,
) {
    let size = extent(&window);
    for (mut scene, material) in &mut scenes {
        scene.set_scale_factor(window.scale_factor().into());
        if let Some(mut image) = images.get_mut(&scene.target)
            && image.texture_descriptor.size != size
        {
            image.resize(size);
            // The same image handle now refers to a new GPU view. Refresh its bind group.
            if let Some(material) = materials.get_mut(&material.0) {
                material.into_inner();
            }
        }
    }
}

pub(super) fn install(app: &mut App) {
    embedded_asset!(app, "scene_texture.wesl");
    app.add_plugins(UiMaterialPlugin::<SceneTexture>::default())
        .add_systems(
            PostUpdate,
            resize.run_if(
                on_message::<WindowResized>.or_eager(on_message::<WindowScaleFactorChanged>),
            ),
        );
}

#[cfg(test)]
mod tests;
