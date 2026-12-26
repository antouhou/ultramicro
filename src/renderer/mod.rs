use crate::{
    Align as Placement, NodeId, PartId, TextOverflow, TextWrap, UiScene,
    view::{Caption, Drawing, Visual, VisualPart},
    window,
};
use bevy::{
    ecs::{
        error::ResultSeverityExt, lifecycle::HookContext, system::SystemState, world::DeferredWorld,
    },
    platform::collections::{HashMap, HashSet},
    prelude::*,
    render::{
        ExtractSchedule, MainWorld, Render, RenderApp, RenderStartup, RenderSystems,
        render_asset::RenderAssets,
        render_resource::{DefaultImageSamplerDescriptor, TextureViewId},
        renderer::{RenderAdapter, RenderDevice, RenderInstance, RenderQueue},
        sync_component::{SyncComponent, SyncComponentPlugin},
        sync_world::{MainEntity, RenderEntity},
        texture::GpuImage,
    },
};
use fonts::Fonts;
use grafo::{
    Color, CosmicText, GlyphContent, PositionedGlyph, Scene, SceneContext, Shape, ShapeDrawOptions,
    TextSource, TransformInstance,
    cosmic_text::{Align, CacheKey, Ellipsize, EllipsizeHeightLimit, Shaping, Wrap},
};
use std::sync::{Arc, Mutex, MutexGuard};
use textures::{TextureBinding, TextureCache};
use thiserror::Error;

mod fonts;
mod image_conversion;
mod paragraphs;
mod textures;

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
    fonts: Fonts,
    next_shape_key: u64,
    textures: TextureCache,
}

struct DrawnScene {
    scene: Scene,
    target: Handle<Image>,
    shape_keys: HashSet<u64>,
    texture_bindings: HashMap<u64, TextureBinding>,
    render_entity: Option<Entity>,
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
    fn shape(&mut self, fonts: &mut Fonts) {
        let buffer = &mut self.buffer;
        // On platforms without system fonts the first Bevy font may still be loading.
        if fonts.system.db().is_empty() {
            buffer.lines.clear();
            self.needs_shape = false;
            return;
        }
        let layout = &self.resolved.layout;
        let metrics = layout.metrics();
        buffer.set_metrics(metrics);
        buffer.set_wrap(match layout.wrap {
            TextWrap::None => Wrap::None,
            TextWrap::Character => Wrap::Glyph,
            TextWrap::Word => Wrap::Word,
            TextWrap::WordOrCharacter => Wrap::WordOrGlyph,
        });
        // Align the full block before Grafo clips it. Only ellipsis needs a layout limit.
        let (height, overflow) = match layout.overflow {
            TextOverflow::Clip => (None, Ellipsize::None),
            TextOverflow::Ellipsis => {
                let height = self.bounds.height();
                (
                    Some(height),
                    Ellipsize::End(EllipsizeHeightLimit::Height(height)),
                )
            }
        };
        buffer.set_size(Some(self.bounds.width()), height);
        buffer.set_ellipsize(overflow);
        let align = match layout.align {
            Placement::Start => Align::Left,
            Placement::Center => Align::Center,
            Placement::End => Align::Right,
        };
        // Cosmic Text uses the attributes' line height when deciding where to ellipsize.
        let mut attrs = fonts.attrs(layout).metrics(metrics);
        let spacing = layout.letter_spacing / metrics.font_size;
        if spacing.is_finite() && spacing != 0. {
            attrs = attrs.letter_spacing(spacing);
        }
        let text = paragraphs::normalize(&self.text);
        buffer.set_text(&text, &attrs, Shaping::Advanced, Some(align));
        buffer.shape_until_scroll(&mut fonts.system, false);
        if let Some(height) = height {
            paragraphs::fit_ellipsis(buffer, &mut fonts.system, height);
        }
        self.needs_shape = false;
    }

    fn draw_args<'a>(
        &'a self,
        fonts: &'a mut Fonts,
        options: ShapeDrawOptions,
        transform: TransformInstance,
    ) -> (RetainedText<'a>, ShapeDrawOptions) {
        let bounds = self.bounds;
        let buffer = &self.buffer;
        let height: f32 = buffer.layout_runs().map(|run| run.line_height).sum();
        let top = bounds.min.y
            + self
                .resolved
                .vertical_align
                .offset(bounds.height() - height);
        let placement = TransformInstance::translation(bounds.min.x, top);
        (
            RetainedText(CosmicText::new(buffer, &mut fonts.system, None)),
            options.transform(placement.then(&transform)),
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
        images: &Assets<Image>,
        location: PartId,
    ) -> Result {
        let transform = self.scene_transform(widget);
        match &mut self.drawing {
            Drawing::Shape {
                shape,
                draw_mode,
                paint,
                key,
                geometry_dirty,
            } => {
                let key = match *key {
                    Some(key) if *geometry_dirty => {
                        drawn.scene.load_shape(&*shape, key, None)?;
                        key
                    }
                    Some(key) => key,
                    None => {
                        let loaded = drawn.load_shape(renderer, shape)?;
                        *key = Some(loaded);
                        loaded
                    }
                };
                *geometry_dirty = false;
                let options = renderer
                    .textures
                    .paint(drawn, images, key, location, paint)
                    .draw_mode(*draw_mode)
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
                let bounds = caption.bounds;
                let rect = Shape::rect([bounds.min.into(), bounds.max.into()]);
                let clip_options = ShapeDrawOptions::new()
                    .color(Color::TRANSPARENT)
                    .transform(transform);
                let clip = match caption.clip {
                    Some(id) => drawn
                        .scene
                        .replace_with_shape(id, &rect, None, clip_options)?,
                    None => {
                        let id = drawn
                            .scene
                            .add_shape(&rect, Some(root), None, clip_options)?;
                        caption.clip = Some(id);
                        id
                    }
                };
                let paint = &caption.resolved.paint;
                let options = if caption.key.is_some() || paint.layers.is_some() {
                    let key = *caption.key.get_or_insert_with(|| {
                        let key = renderer.next_shape_key;
                        renderer.next_shape_key += 1;
                        key
                    });
                    renderer.textures.paint(drawn, images, key, location, paint)
                } else {
                    paint.draw_options()
                };
                let (source, options) = caption.draw_args(&mut renderer.fonts, options, transform);
                if let Some(node) = self.node {
                    drawn.scene.replace_with_text(node, source, options)?;
                } else {
                    self.node = Some(drawn.scene.add_text(source, Some(clip), options)?);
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
        images: &Assets<Image>,
        owner: NodeId,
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
        for (slot, part) in self.parts.iter_mut().enumerate() {
            if self.transform_dirty || part.node.is_none() || part.is_dirty {
                part.apply(
                    drawn,
                    renderer,
                    root,
                    widget,
                    images,
                    PartId { owner, slot },
                )?;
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
            texture_bindings: HashMap::default(),
            render_entity: None,
            last_view: None,
        })
    }

    fn release_textures(&mut self) {
        self.render_entity = None;
        for binding in self.texture_bindings.values_mut() {
            binding.release();
        }
    }

    fn load_shape(&mut self, renderer: &mut UiRenderer, shape: &Shape) -> Result<u64> {
        let key = renderer.next_shape_key;
        self.scene.load_shape(shape, key, None)?;
        renderer.next_shape_key += 1;
        self.shape_keys.insert(key);
        Ok(key)
    }

    fn apply(
        &mut self,
        ui: &mut UiScene,
        renderer: &mut UiRenderer,
        images: &Assets<Image>,
    ) -> Result {
        if self.scene.scale_factor() != ui.scale_factor {
            self.scene.change_scale_factor(ui.scale_factor)?;
            self.last_view = None;
        }
        let removed = &mut ui.removed_visuals;
        if !removed.roots.is_empty() {
            self.scene.remove_subtrees(removed.roots.drain(..), |_| {});
            for key in removed.captions.drain(..) {
                self.texture_bindings.remove(&key);
            }
            for key in removed.shapes.drain(..) {
                self.scene.remove_shape(key);
                self.shape_keys.remove(&key);
                self.texture_bindings.remove(&key);
            }
            self.last_view = None;
        }
        while let Some(&index) = ui.pending_updates.last() {
            if !ui.nodes.contains(index) {
                ui.pending_updates.pop();
                continue;
            }
            let owner = ui.node_id(index);
            let node = &mut ui.nodes[index];
            node.visual
                .apply(self, renderer, None, node.local.visible, images, owner)?;
            ui.pending_updates.pop();
            self.last_view = None;
        }
        while let Some(index) = ui.nodes.next_unattached() {
            let parent = ui.nodes[ui.nodes[index].parent].visual.root;
            let owner = ui.node_id(index);
            let node = &mut ui.nodes[index];
            node.visual
                .apply(self, renderer, parent, node.local.visible, images, owner)?;
            ui.nodes.mark_attached();
            self.last_view = None;
        }
        Ok(())
    }
}

// The UI owns the scene even while detached from a Bevy entity.
#[derive(Component, Clone)]
#[component(on_discard = SceneOutput::release_textures)]
pub struct SceneOutput(Arc<Mutex<DrawnScene>>);

impl SceneOutput {
    fn lock(&self) -> Result<MutexGuard<'_, DrawnScene>, RendererError> {
        self.0.lock().map_err(|_| RendererError::ScenePoisoned)
    }

    // A detached UiScene retains its parts and nodes for later reattachment.
    fn release_textures(world: DeferredWorld, context: HookContext) {
        let Some(output) = world.get::<Self>(context.entity) else {
            return;
        };
        match output.lock() {
            Ok(mut drawn) => {
                // A swap can attach the same scene elsewhere before this discard runs.
                if drawn.render_entity == Some(context.entity) {
                    drawn.release_textures();
                }
            }
            Err(error) => error!("Failed to release UI textures: {error}"),
        }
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
    sampler: Res<DefaultImageSamplerDescriptor>,
) -> Result {
    if let Some(renderer) = renderer {
        if renderer.context.device() != device.wgpu_device() {
            return Err(RendererError::DeviceChanged.into());
        }
        return Ok(());
    }
    commands.insert_resource(UiRenderer {
        context: super::init(&instance, &adapter, &device, &queue)?,
        fonts: Fonts::new(),
        next_shape_key: 0,
        textures: TextureCache::new(sampler.0.clone()),
    });
    Ok(())
}

type SceneExtractionState = SystemState<(
    Res<'static, Assets<Image>>,
    Option<Res<'static, Assets<Font>>>,
    Option<MessageReader<'static, 'static, AssetEvent<Font>>>,
    MessageReader<'static, 'static, AssetEvent<Image>>,
    Query<'static, 'static, (Ref<'static, RenderEntity>, &'static mut UiScene)>,
)>;

fn update_output(
    ui: &mut UiScene,
    images: &Assets<Image>,
    renderer: &mut UiRenderer,
    attachment: Option<Entity>,
    updates: &[PartId],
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
        if let Some(entity) = attachment {
            drawn.render_entity = Some(entity);
            // Disabled and detached scenes can miss asset events while retaining their output.
            for binding in drawn.texture_bindings.values() {
                binding.location.invalidate(ui);
            }
        } else {
            for update in updates {
                update.invalidate(ui);
            }
        }
        if let Err(error) = drawn.apply(ui, renderer, images) {
            // A failed attachment never installs the component that releases texture bindings.
            if attachment.is_some() {
                drawn.release_textures();
            }
            return Err(error);
        }
        drawn.last_view.is_none()
    };
    Ok((output, needs_render))
}

// Extraction can record the returned Grafo IDs directly in the main world.
fn extract_scenes(
    mut commands: Commands,
    mut main: ResMut<MainWorld>,
    mut state: Local<Option<SceneExtractionState>>,
    mut renderer: ResMut<UiRenderer>,
    mut scenes: Query<&mut SceneOutput>,
    outputs: Query<(Entity, MainEntity), With<SceneOutput>>,
) -> Result {
    let state = state.get_or_insert_with(|| SystemState::new(&mut main));
    let (images, fonts, mut font_events, mut events, mut scenes_in_main) =
        state.get_mut(&mut main)?;
    let fonts_changed = fonts.is_some_and(|assets| {
        renderer.fonts.update(
            &assets,
            font_events.iter_mut().flat_map(|reader| reader.read()),
        )
    });
    // Suspend outputs whose owners Bevy has filtered out of the scene query.
    for (entity, owner) in &outputs {
        if !scenes_in_main.contains(owner) {
            commands.entity(entity).remove::<SceneOutput>();
        }
    }
    let affected = renderer.textures.invalidate(events.read());
    for (entity, mut ui) in &mut scenes_in_main {
        let updates = affected.get(&ui.id).map(Vec::as_slice).unwrap_or_default();
        let existing = scenes.get_mut(entity.id()).ok().filter(|current| {
            ui.output
                .as_ref()
                .is_some_and(|output| Arc::ptr_eq(&current.0, &output.0))
        });
        // Missing output can mean a scene is resuming or its previous attachment failed.
        // Retrying an unchanged failure would rebind the same images every frame.
        let resuming = existing.is_none() && !ui.attachment_failed;
        if !ui.is_changed()
            && !entity.is_changed()
            && !resuming
            && !fonts_changed
            && updates.is_empty()
        {
            continue;
        }
        let attachment =
            (ui.is_added() || entity.is_changed() || existing.is_none()).then_some(entity.id());
        let ui = ui.bypass_change_detection();
        if ui.output.is_some() && (fonts_changed || attachment.is_some()) {
            ui.invalidate_fonts();
        }
        // The asset events for every scene have already been read.
        let (output, needs_render) =
            match update_output(ui, &images, &mut renderer, attachment, updates) {
                Ok(result) => {
                    ui.attachment_failed = false;
                    result
                }
                Err(error) => {
                    error!("Failed to update UI scene {}: {error}", ui.id);
                    if attachment.is_some() {
                        ui.attachment_failed = true;
                        commands.entity(entity.id()).remove::<SceneOutput>();
                    }
                    continue;
                }
            };
        if let Some(mut existing) = existing {
            if needs_render {
                existing.set_changed();
            }
        } else {
            commands.entity(entity.id()).insert(output);
        }
    }
    Ok(())
}

fn render_scenes(
    renderer: Res<UiRenderer>,
    images: Res<RenderAssets<GpuImage>>,
    scenes: Query<Ref<SceneOutput>>,
) -> Result {
    let changed = renderer.textures.prepare(&renderer.context, &images);
    for output in &scenes {
        if !output.is_changed() && !images.is_changed() && changed.is_empty() {
            continue;
        }
        let mut drawn = output.lock().error()?;
        let Some(image) = images.get(&drawn.target) else {
            continue;
        };
        let view = &image.texture_view;
        if drawn.last_view != Some(view.id())
            || (!changed.is_empty()
                && drawn
                    .texture_bindings
                    .keys()
                    .any(|key| changed.contains(key)))
        {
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
