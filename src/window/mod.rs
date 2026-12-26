use crate::{UiScene, animation};
use bevy::{
    asset::embedded_asset,
    camera::visibility::VisibilitySystems,
    ecs::{error::ResultSeverityExt, system::SystemParam},
    input::InputSystems,
    prelude::*,
    reflect::TypePath,
    render::render_resource::{
        AsBindGroup, BlendState, Extent3d, RenderPipelineDescriptor, TextureDimension,
        TextureFormat, TextureUsages,
    },
    shader::ShaderRef,
    ui::{ComputedStackIndex, UiSystems},
    window::{PrimaryWindow, WindowEvent, WindowResized, WindowScaleFactorChanged},
};
use navigation::NavigationInput;

mod navigation;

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
    pub fn spawn<B: Bundle>(
        &mut self,
        build: impl FnOnce(&mut UiScene) -> Result<B>,
    ) -> Result<Entity> {
        let mut scene = UiScene::new(Handle::default());
        scene.set_scale_factor(self.window.scale_factor().into());
        scene.set_viewport_size(self.window.size()).error()?;
        let controls = build(&mut scene)?;
        scene.move_pointer(self.window.cursor_position());
        let mut image = Image::new_uninit(
            extent(&self.window),
            TextureDimension::D2,
            TextureFormat::Rgba8UnormSrgb,
            default(),
        );
        image.texture_descriptor.usage =
            TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT;
        let image = self.images.add(image);
        scene.target = image.clone();
        Ok(self
            .commands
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
            .id())
    }
}

impl UiScene {
    fn resize_window(&mut self, size: Vec2) {
        match self.resize_viewport(size) {
            Ok(true) => self.cancel_unprojectable_press(0),
            Ok(false) => {}
            Err(error) => error!("Failed to resize UI viewport: {error}"),
        }
    }

    /// Apply a window scale event in order with cursor and button events.
    /// Ignore scales that cannot preserve finite pointer coordinates.
    pub fn set_scale_factor(&mut self, scale: f64) {
        let (scale, pointer) = self.scaled_pointer(scale);
        self.scale_factor = scale;
        self.move_pointer(pointer);
    }

    fn scaled_pointer(&self, scale: f64) -> (f64, Option<Vec2>) {
        let unchanged = (self.scale_factor, self.pointer);
        if self.scale_factor == scale || !(scale as f32).is_normal() || scale <= 0. {
            return unchanged;
        }
        let ratio = (self.scale_factor / scale) as f32;
        if !ratio.is_normal() {
            return unchanged;
        }
        let pointer = self.pointer.map(|point| point * ratio);
        if pointer.is_some_and(|point| !point.is_finite()) {
            return unchanged;
        }
        (scale, pointer)
    }
}

type WindowLayers<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static mut UiScene,
        &'static ComputedStackIndex,
        (
            &'static Visibility,
            &'static Node,
            &'static InheritedVisibility,
            &'static ComputedNode,
        ),
    ),
    With<MaterialNode<SceneTexture>>,
>;

#[derive(Clone, Copy)]
enum PointerUpdate {
    Move(Option<Vec2>),
    Scale(f64),
    Refresh,
}

impl PointerUpdate {
    fn apply(self, scene: &UiScene) -> (f64, Option<Vec2>) {
        match self {
            Self::Move(position) => (scene.scale_factor, position),
            Self::Scale(scale) => scene.scaled_pointer(scale),
            Self::Refresh => (scene.scale_factor, scene.pointer),
        }
    }
}

fn is_visible(
    (visibility, node, inherited, computed): (
        &Visibility,
        &Node,
        &InheritedVisibility,
        &ComputedNode,
    ),
) -> bool {
    *visibility != Visibility::Hidden
        && node.display != Display::None
        && inherited.get()
        && !computed.is_empty()
}

// Only the frontmost hit receives hover. A captured drag keeps receiving
// coordinates even when a different layer covers the pointer.
fn route_pointer(layers: &mut WindowLayers, update: PointerUpdate) {
    let hit = layers
        .iter()
        .filter_map(|(entity, scene, stack, visibility)| {
            if !is_visible(visibility) {
                return None;
            }
            let (_, position) = update.apply(scene);
            let index = scene.hit_test(position?)?;
            Some((stack.0, entity, index))
        })
        .max();
    for (entity, mut scene, stack, visibility) in layers.iter_mut() {
        // Local edits may refresh the hit before the window routes input again.
        scene.bypass_change_detection().pointer_blocked = !is_visible(visibility)
            || hit.is_some_and(|(order, target, _)| (order, target) > (stack.0, entity));
        let layer_hit = hit
            .filter(|(_, target, _)| *target == entity)
            .map(|(_, _, index)| index);
        if !is_visible(visibility) && scene.pressed.is_some() {
            scene.cancel_press();
        }
        let (scale, position) = update.apply(&scene);
        if scene.scale_factor != scale {
            scene.scale_factor = scale;
        }
        if scene
            .bypass_change_detection()
            .update_pointer(position, layer_hit)
        {
            scene.set_changed();
        }
    }
}

fn route_button(layers: &mut WindowLayers, pressed: bool) -> bool {
    route_pointer(layers, PointerUpdate::Refresh);
    let mut captured = false;
    for (_, mut scene, ..) in layers.iter_mut() {
        if pressed {
            if scene.hit.is_some() {
                captured = scene.press();
            } else if scene.pressed.is_some() {
                scene.cancel_press();
            }
        } else if scene.pressed.is_some() {
            scene.release();
        }
    }
    captured
}

fn route_input(
    mut events: MessageReader<WindowEvent>,
    primary: Single<(Entity, &Window), With<PrimaryWindow>>,
    mut previous_focus: Local<Option<(Entity, bool)>>,
    mut layers: WindowLayers,
    mut buttons: ResMut<ButtonInput<MouseButton>>,
    mut navigation: NavigationInput,
) {
    let (window, primary) = *primary;
    // Winit has already written the final focus state for this batch.
    let mut focused = previous_focus
        .filter(|(id, _)| *id == window)
        .map_or(primary.focused, |(_, focused)| focused);
    let mut captured_press = false;
    let mut events = events.read().peekable();
    while let Some(event) = events.next() {
        match event {
            WindowEvent::CursorMoved(event) if event.window == window => {
                route_pointer(&mut layers, PointerUpdate::Move(Some(event.position)));
            }
            WindowEvent::CursorLeft(event) if event.window == window => {
                route_pointer(&mut layers, PointerUpdate::Move(None));
            }
            WindowEvent::WindowResized(event) if event.window == window => {
                for (_, mut scene, ..) in &mut layers {
                    scene.resize_window(Vec2::new(event.width, event.height));
                }
                // A synchronous Bevy resize already includes the accompanying scale override.
                // OS scale changes emit a separate backend event before the scale event.
                let update = if let Some(WindowEvent::WindowScaleFactorChanged(scale)) =
                    events.peek()
                    && scale.window == window
                {
                    let update = PointerUpdate::Scale(scale.scale_factor);
                    events.next();
                    update
                } else {
                    PointerUpdate::Refresh
                };
                route_pointer(&mut layers, update);
            }
            WindowEvent::WindowScaleFactorChanged(event) if event.window == window => {
                for (_, mut scene, ..) in &mut layers {
                    let (scale, _) = scene.scaled_pointer(event.scale_factor);
                    if scale != scene.scale_factor {
                        let size = scene.viewport_size() * (scene.scale_factor / scale) as f32;
                        scene.resize_window(size);
                    }
                }
                route_pointer(&mut layers, PointerUpdate::Scale(event.scale_factor));
            }
            WindowEvent::KeyboardInput(event) if event.window == window && focused => {
                navigation.keyboard(&mut layers, event);
            }
            WindowEvent::WindowFocused(event) if event.window == window => {
                focused = event.focused;
                if focused {
                    continue;
                }
                navigation.stop_repeat();
                for (_, mut scene, ..) in &mut layers {
                    if scene.pressed.is_some() {
                        scene.cancel_press();
                    }
                }
            }
            WindowEvent::MouseButtonInput(event) if event.button == MouseButton::Left => {
                let primary = event.window == window;
                if event.state.is_pressed() {
                    captured_press = primary && route_button(&mut layers, true);
                } else if primary {
                    route_button(&mut layers, false);
                }
            }
            _ => {}
        }
    }
    *previous_focus = Some((window, focused));
    navigation.finish(&mut layers, focused);
    // ButtonInput is shared across windows. Only the last left press can start a drag.
    if captured_press {
        buttons.clear_just_pressed(MouseButton::Left);
    }
}

fn refresh_hover(mut layers: WindowLayers) {
    route_pointer(&mut layers, PointerUpdate::Refresh);
}

type ChangedLayer = (
    With<MaterialNode<SceneTexture>>,
    Or<(
        Changed<ComputedStackIndex>,
        Changed<Visibility>,
        Changed<InheritedVisibility>,
        Changed<Node>,
        Changed<ComputedNode>,
        Changed<UiScene>,
    )>,
);

fn install_input(app: &mut App) {
    app.add_systems(PreUpdate, animation::advance.before(route_input))
        .add_systems(PreUpdate, route_input.after(InputSystems))
        .add_systems(
            PostUpdate,
            refresh_hover
                .after(UiSystems::Stack)
                .after(UiSystems::Layout)
                .after(VisibilitySystems::VisibilityPropagate)
                .after(resize)
                .run_if(
                    any_match_filter::<ChangedLayer>.or_eager(any_component_removed::<UiScene>),
                ),
        );
}

fn resize(
    window: Single<&Window, With<PrimaryWindow>>,
    mut scenes: Query<(&mut UiScene, &MaterialNode<SceneTexture>)>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SceneTexture>>,
) {
    let size = extent(&window);
    for (mut scene, material) in &mut scenes {
        if let Err(error) = scene.set_viewport_size(window.size()) {
            error!("Failed to resize UI viewport: {error}");
        }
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
    install_input(app);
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
