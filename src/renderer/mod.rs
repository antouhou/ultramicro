use crate::{
    UiScene,
    view::{Caption, Drawing, Visual, VisualPart},
    window,
};
use bevy::{
    ecs::{error::ResultSeverityExt, system::SystemState},
    platform::collections::HashSet,
    prelude::*,
    render::{
        ExtractSchedule, MainWorld, Render, RenderApp, RenderStartup, RenderSystems,
        render_asset::RenderAssets,
        render_resource::TextureViewId,
        renderer::{RenderAdapter, RenderDevice, RenderInstance, RenderQueue},
        sync_component::{SyncComponent, SyncComponentPlugin},
        sync_world::RenderEntity,
        texture::GpuImage,
    },
};
use grafo::{
    Color, CosmicText, GlyphContent, PositionedGlyph, Scene, SceneContext, Shape, ShapeDrawOptions,
    TextSource, TransformInstance,
    cosmic_text::{Align, Attrs, CacheKey, FontSystem, Shaping, Weight},
};
use std::sync::{Arc, Mutex, MutexGuard};
use thiserror::Error;

#[derive(Debug, Error)]
enum RendererError {
    #[error("Retained Grafo scenes cannot migrate to a different GPU device")]
    DeviceChanged,
    #[error("UI scene lock poisoned")]
    ScenePoisoned,
}

#[derive(Resource)]
struct UiRenderer {
    context: SceneContext,
    fonts: FontSystem,
    next_shape_key: u64,
}

struct DrawnScene {
    scene: Scene,
    target: Handle<Image>,
    shape_keys: HashSet<u64>,
    last_view: Option<TextureViewId>,
}

impl Drop for DrawnScene {
    fn drop(&mut self) {
        for &key in &self.shape_keys {
            self.scene.remove_shape(key);
        }
    }
}

// Ignore the current viewport's visibility hint. A later resize can expose more glyphs.
struct RetainedText<'a>(CosmicText<'a>);

impl TextSource for RetainedText<'_> {
    type GlyphKey = CacheKey;

    fn next_glyph(&mut self) -> Option<PositionedGlyph<CacheKey>> {
        self.0.next_glyph()
    }

    fn glyph_content(&mut self, key: &CacheKey) -> Option<GlyphContent<'_>> {
        self.0.glyph_content(key)
    }
}

impl Caption {
    fn shape(&mut self, fonts: &mut FontSystem) {
        let buffer = &mut self.buffer;
        buffer.set_text(
            &self.text,
            &Attrs::new().weight(Weight::BOLD),
            Shaping::Advanced,
            Some(Align::Center),
        );
        buffer.shape_until_scroll(fonts, false);
        self.needs_shape = false;
    }

    fn draw_args<'a>(
        &'a self,
        fonts: &'a mut FontSystem,
        transform: TransformInstance,
    ) -> (RetainedText<'a>, ShapeDrawOptions) {
        let bounds = self.bounds;
        let buffer = &self.buffer;
        let height: f32 = buffer.layout_runs().map(|run| run.line_height).sum();
        let top = bounds.min.y.midpoint(bounds.max.y) - height * 0.5;
        let placement = TransformInstance::translation(bounds.min.x, top);
        (
            RetainedText(CosmicText::new(buffer, fonts, None)),
            ShapeDrawOptions::new()
                .color(Color::rgb(255, 255, 255))
                .transform(placement.then(&transform)),
        )
    }
}

impl VisualPart {
    fn scene_transform(&self, widget: TransformInstance) -> TransformInstance {
        match &self.transform {
            Some(part) => TransformInstance::from_cols(part.rows_world()).then(&widget),
            None => widget,
        }
    }

    fn apply(
        &mut self,
        drawn: &mut DrawnScene,
        renderer: &mut UiRenderer,
        root: usize,
        widget: TransformInstance,
    ) -> Result {
        let transform = self.scene_transform(widget);
        match &mut self.drawing {
            Drawing::Shape {
                shape,
                draw_mode,
                color,
                key,
            } => {
                let key = match *key {
                    Some(key) => key,
                    None => {
                        let loaded = drawn.load_shape(renderer, shape)?;
                        *key = Some(loaded);
                        loaded
                    }
                };
                let options = ShapeDrawOptions::new()
                    .draw_mode(*draw_mode)
                    .color(*color)
                    .transform(transform);
                if let Some(node) = self.node {
                    drawn.scene.replace_with_cached_shape(node, key, options)?;
                } else {
                    self.node = Some(drawn.scene.add_cached_shape(key, Some(root), options)?);
                }
            }
            Drawing::Text(caption) => {
                if caption.needs_shape {
                    caption.shape(&mut renderer.fonts);
                }
                let (source, options) = caption.draw_args(&mut renderer.fonts, transform);
                if let Some(node) = self.node {
                    drawn.scene.replace_with_text(node, source, options)?;
                } else {
                    self.node = Some(drawn.scene.add_text(source, Some(root), options)?);
                }
            }
        }
        self.is_dirty = false;
        Ok(())
    }
}

impl Visual {
    fn apply(
        &mut self,
        drawn: &mut DrawnScene,
        renderer: &mut UiRenderer,
        parent: Option<usize>,
        visible: bool,
    ) -> Result {
        // The empty clip is active only while the subtree is hidden.
        let bounds = [(0., 0.); 2];
        let root = match self.root {
            Some(root) if self.clip_dirty => drawn.scene.replace_with_clipping_rect(
                root,
                bounds,
                None::<TransformInstance>,
                !visible,
            )?,
            Some(root) => root,
            None => {
                let root = drawn.scene.add_clipping_rect(
                    bounds,
                    parent,
                    None::<TransformInstance>,
                    !visible,
                )?;
                self.root = Some(root);
                root
            }
        };
        self.clip_dirty = false;
        let widget = match &self.world_transform {
            Some(world) => TransformInstance::from_cols(world.rows_world()),
            None => TransformInstance::translation(self.scene_position.x, self.scene_position.y),
        };
        for part in &mut self.parts {
            if self.transform_dirty || part.node.is_none() || part.is_dirty {
                part.apply(drawn, renderer, root, widget)?;
            }
        }
        self.transform_dirty = false;
        self.is_queued = false;
        Ok(())
    }
}

impl DrawnScene {
    fn new(context: &SceneContext, target: Handle<Image>, size: UVec2) -> Result<Self> {
        let scene = Scene::try_new(context.clone(), size.into(), 1., 1)?;
        Ok(Self {
            scene,
            target,
            shape_keys: HashSet::default(),
            last_view: None,
        })
    }

    fn load_shape(&mut self, renderer: &mut UiRenderer, shape: &Shape) -> Result<u64> {
        let key = renderer.next_shape_key;
        self.scene.load_shape(shape, key, None)?;
        renderer.next_shape_key += 1;
        self.shape_keys.insert(key);
        Ok(key)
    }

    fn apply(&mut self, ui: &mut UiScene, renderer: &mut UiRenderer) -> Result {
        if self.scene.scale_factor() != ui.scale_factor {
            self.scene.change_scale_factor(ui.scale_factor)?;
            self.last_view = None;
        }
        let removed = &mut ui.removed_visuals;
        if !removed.roots.is_empty() {
            self.scene.remove_subtrees(removed.roots.drain(..), |_| {});
            for key in removed.shapes.drain(..) {
                self.scene.remove_shape(key);
                self.shape_keys.remove(&key);
            }
            self.last_view = None;
        }
        while let Some(&index) = ui.pending_updates.last() {
            if !ui.nodes.contains(index) {
                ui.pending_updates.pop();
                continue;
            }
            let node = &mut ui.nodes[index];
            node.visual
                .apply(self, renderer, None, node.local.visible)?;
            ui.pending_updates.pop();
            self.last_view = None;
        }
        while let Some(index) = ui.nodes.next_unattached() {
            let parent = ui.nodes[ui.nodes[index].parent].visual.root;
            let node = &mut ui.nodes[index];
            node.visual
                .apply(self, renderer, parent, node.local.visible)?;
            ui.nodes.mark_attached();
            self.last_view = None;
        }
        Ok(())
    }
}

// The UI owns the scene even while detached from a Bevy entity.
#[derive(Component, Clone)]
pub struct SceneOutput(Arc<Mutex<DrawnScene>>);

impl SceneOutput {
    fn lock(&self) -> Result<MutexGuard<'_, DrawnScene>, RendererError> {
        self.0.lock().map_err(|_| RendererError::ScenePoisoned)
    }
}

impl SyncComponent<RenderApp> for UiScene {
    type Target = SceneOutput;
}

fn initialize_renderer(
    mut commands: Commands,
    instance: Res<RenderInstance>,
    adapter: Res<RenderAdapter>,
    device: Res<RenderDevice>,
    queue: Res<RenderQueue>,
    renderer: Option<Res<UiRenderer>>,
) -> Result {
    if let Some(renderer) = renderer {
        if renderer.context.device() != device.wgpu_device() {
            return Err(RendererError::DeviceChanged.into());
        }
        return Ok(());
    }
    commands.insert_resource(UiRenderer {
        context: super::init(&instance, &adapter, &device, &queue)?,
        fonts: FontSystem::new(),
        next_shape_key: 0,
    });
    Ok(())
}

type ChangedScenes = SystemState<(
    Res<'static, Assets<Image>>,
    Query<'static, 'static, (RenderEntity, &'static mut UiScene), Changed<UiScene>>,
)>;

fn update_output(
    ui: &mut UiScene,
    images: &Assets<Image>,
    renderer: &mut UiRenderer,
) -> Result<(SceneOutput, bool)> {
    let output = match &ui.output {
        Some(output) => output.clone(),
        None => {
            let size = images.get(&ui.target).map_or(UVec2::ONE, Image::size);
            let drawn = DrawnScene::new(&renderer.context, ui.target.clone(), size)?;
            let output = SceneOutput(Arc::new(Mutex::new(drawn)));
            ui.output = Some(output.clone());
            output
        }
    };
    let needs_render = {
        let mut drawn = output.lock()?;
        drawn.apply(ui, renderer)?;
        drawn.last_view.is_none()
    };
    Ok((output, needs_render))
}

// Extraction can record the returned Grafo IDs directly in the main world.
fn extract_scenes(
    mut commands: Commands,
    mut main: ResMut<MainWorld>,
    mut state: Local<Option<ChangedScenes>>,
    mut renderer: ResMut<UiRenderer>,
    mut scenes: Query<&mut SceneOutput>,
) -> Result {
    let state = state.get_or_insert_with(|| SystemState::new(&mut main));
    let (images, mut changed) = state.get_mut(&mut main)?;
    for (entity, mut ui) in &mut changed {
        let (output, needs_render) =
            update_output(ui.bypass_change_detection(), &images, &mut renderer).error()?;
        if let Ok(mut existing) = scenes.get_mut(entity)
            && Arc::ptr_eq(&existing.0, &output.0)
        {
            if needs_render {
                existing.set_changed();
            }
        } else {
            commands.entity(entity).insert(output);
        }
    }
    Ok(())
}

fn render_scenes(images: Res<RenderAssets<GpuImage>>, scenes: Query<Ref<SceneOutput>>) -> Result {
    for output in &scenes {
        if !output.is_changed() && !images.is_changed() {
            continue;
        }
        let mut drawn = output.lock().error()?;
        let Some(image) = images.get(&drawn.target) else {
            continue;
        };
        let view = &image.texture_view;
        if drawn.last_view != Some(view.id()) {
            super::render(&mut drawn.scene, view).error()?;
            drawn.last_view = Some(view.id());
        }
    }
    Ok(())
}

pub struct UltramicroPlugin;

impl Plugin for UltramicroPlugin {
    fn build(&self, app: &mut App) {
        window::install(app);
        app.add_plugins(SyncComponentPlugin::<UiScene>::default());
        app.sub_app_mut(RenderApp)
            .add_systems(RenderStartup, initialize_renderer)
            .add_systems(ExtractSchedule, extract_scenes)
            .add_systems(
                Render,
                render_scenes
                    .in_set(RenderSystems::PrepareResources)
                    .run_if(
                        any_match_filter::<Changed<SceneOutput>>
                            .or_eager(resource_changed::<RenderAssets<GpuImage>>),
                    ),
            );
    }
}

#[cfg(test)]
mod tests;
