use super::{DrawnScene, image_conversion::ImageConverter};
use crate::{Paint, PartId, Texture, TextureMipmapMode, TextureSampling, UiScene};
use bevy::{
    asset::{AssetEvent, AssetId, Assets, RenderAssetUsages, uuid::Uuid},
    image::{Image, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    platform::collections::{HashMap, HashSet},
    prelude::error,
    render::{render_asset::RenderAssets, texture::GpuImage},
};
use grafo::{
    SceneContext, ShapeDrawOptions, ShapeTextureOptions, TextureManager, WgpuTextureManager,
};
use std::sync::{Arc, Mutex, MutexGuard};

fn image_sampling(image: &Image, default: &ImageSamplerDescriptor) -> TextureSampling {
    let sampler = match &image.sampler {
        ImageSampler::Descriptor(sampler) => sampler,
        ImageSampler::Default => default,
    };
    if sampler.anisotropy_clamp > 1 {
        return TextureSampling::Anisotropic {
            // Match wgpu's limit when translating a Bevy sampler to Grafo.
            max_anisotropy: sampler.anisotropy_clamp.min(16),
        };
    }
    let mipmap = if image.texture_descriptor.mip_level_count == 1 || sampler.lod_max_clamp == 0. {
        TextureMipmapMode::None
    } else {
        match sampler.mipmap_filter {
            ImageFilterMode::Nearest => TextureMipmapMode::Nearest,
            ImageFilterMode::Linear => TextureMipmapMode::Linear,
        }
    };
    // Grafo uses one filter at all scales. Match Bevy's magnification filter.
    match sampler.mag_filter {
        ImageFilterMode::Nearest => TextureSampling::Nearest { mipmap },
        ImageFilterMode::Linear => TextureSampling::Linear { mipmap },
    }
}

fn needs_mipmaps(sampling: TextureSampling) -> bool {
    !matches!(
        sampling,
        TextureSampling::Nearest {
            mipmap: TextureMipmapMode::None
        } | TextureSampling::Linear {
            mipmap: TextureMipmapMode::None
        } | TextureSampling::Cubic(_)
    )
}

impl Paint {
    pub(super) fn draw_options(&self) -> ShapeDrawOptions {
        let mut options = ShapeDrawOptions::new().blend_mode(self.blend_mode);
        options.paint.fill = self.fill.clone();
        options
    }
}

impl PartId {
    pub(super) fn invalidate(self, ui: &mut UiScene) {
        let widget = self.owner.index;
        if ui.nodes.contains(widget) {
            let visual = &mut ui.nodes[widget].visual;
            visual.parts[self.slot].is_dirty = true;
            visual.queue_update(widget, &mut ui.pending_updates);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Source {
    Straight,
    Premultiplied,
    PremultipliedWithMipmaps,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct ImageKey {
    id: AssetId<Image>,
    source: Source,
}

#[derive(Clone, Copy)]
struct Layer {
    key: ImageKey,
    options: Option<ShapeTextureOptions>,
}

struct CachedImage {
    id: u64,
    manager: WgpuTextureManager,
    users: HashMap<u64, PartId>,
    needs_mipmaps: bool,
}

impl Drop for CachedImage {
    fn drop(&mut self) {
        self.manager.remove_texture(self.id);
    }
}

#[derive(Default)]
struct ImageStore {
    entries: HashMap<ImageKey, CachedImage>,
    pending: HashSet<ImageKey>,
    converter: ImageConverter,
    // Grafo retains one pending change per ID until each scene renders.
    free_ids: Vec<u64>,
    next_id: u64,
}

impl ImageStore {
    fn allocate_id(&mut self, manager: &WgpuTextureManager) -> u64 {
        loop {
            let id = self.free_ids.pop().unwrap_or_else(|| {
                let id = self.next_id;
                self.next_id += 1;
                id
            });
            if !manager.is_texture_loaded(id) {
                return id;
            }
        }
    }

    fn bind(
        &mut self,
        layer: Layer,
        manager: &WgpuTextureManager,
        shape: u64,
        location: PartId,
    ) -> u64 {
        let key = layer.key;
        let mipmaps = layer
            .options
            .is_some_and(|options| needs_mipmaps(options.sampling));
        if let Some(entry) = self.entries.get_mut(&key) {
            entry.users.insert(shape, location);
            if mipmaps && !entry.needs_mipmaps {
                entry.needs_mipmaps = true;
                self.pending.insert(key);
            }
            return entry.id;
        }
        let id = self.allocate_id(manager);
        let mut users = HashMap::default();
        users.insert(shape, location);
        self.entries.insert(
            key,
            CachedImage {
                id,
                manager: manager.clone(),
                users,
                needs_mipmaps: mipmaps,
            },
        );
        self.pending.insert(key);
        id
    }
}

#[derive(Clone, Default)]
struct SharedImages(Arc<Mutex<ImageStore>>);

impl SharedImages {
    fn lock(&self) -> MutexGuard<'_, ImageStore> {
        self.0.lock().unwrap_or_else(|poisoned| {
            error!("UI texture cache lock poisoned");
            poisoned.into_inner()
        })
    }
}

pub(super) struct TextureBinding {
    pub(super) location: PartId,
    images: [Option<ImageKey>; 2],
    cache: SharedImages,
    key: u64,
}

impl TextureBinding {
    pub(super) fn release(&mut self) {
        self.replace([None, None]);
    }

    fn replace(&mut self, images: [Option<ImageKey>; 2]) {
        if self.images == images {
            return;
        }
        let mut store = self.cache.lock();
        for id in self.images.into_iter().flatten() {
            if images.contains(&Some(id)) {
                continue;
            }
            if let Some(image) = store.entries.get_mut(&id) {
                image.users.remove(&self.key);
                if image.users.is_empty() {
                    let released = image.id;
                    store.free_ids.push(released);
                    store.pending.remove(&id);
                    store.entries.remove(&id);
                }
            }
        }
        self.images = images;
    }
}

impl Drop for TextureBinding {
    fn drop(&mut self) {
        self.release();
    }
}

pub(super) struct TextureCache {
    shared: SharedImages,
    default_sampler: ImageSamplerDescriptor,
}

impl Default for TextureCache {
    fn default() -> Self {
        Self {
            shared: SharedImages::default(),
            default_sampler: ImageSamplerDescriptor::linear(),
        }
    }
}

impl TextureCache {
    pub(super) fn new(default_sampler: ImageSamplerDescriptor) -> Self {
        Self {
            default_sampler,
            ..Self::default()
        }
    }

    pub(super) fn invalidate<'a>(
        &self,
        events: impl Iterator<Item = &'a AssetEvent<Image>>,
    ) -> HashMap<Uuid, Vec<PartId>> {
        let mut affected = HashMap::<Uuid, Vec<PartId>>::default();
        let mut invalidated = HashSet::<ImageKey>::default();
        let mut store = self.shared.lock();
        for event in events {
            let id = match event {
                AssetEvent::Added { id }
                | AssetEvent::Modified { id }
                | AssetEvent::Removed { id } => id,
                AssetEvent::LoadedWithDependencies { .. } | AssetEvent::Unused { .. } => continue,
            };
            let ImageStore {
                entries, pending, ..
            } = &mut *store;
            for source in [
                Source::Straight,
                Source::Premultiplied,
                Source::PremultipliedWithMipmaps,
            ] {
                let key = ImageKey { id: *id, source };
                let Some(entry) = entries.get_mut(&key) else {
                    continue;
                };
                // Extraction rebinds every user below before preparing this image.
                entry.needs_mipmaps = false;
                if matches!(event, AssetEvent::Removed { .. }) {
                    pending.remove(&key);
                    entry.manager.remove_texture(entry.id);
                } else {
                    pending.insert(key);
                }
                if invalidated.insert(key) {
                    for &user in entry.users.values() {
                        affected.entry(user.owner.scene).or_default().push(user);
                    }
                }
            }
        }
        affected
    }

    // Bevy can defer an upload past the frame that extracted its shape.
    pub(super) fn prepare(
        &self,
        context: &SceneContext,
        images: &RenderAssets<GpuImage>,
    ) -> HashSet<u64> {
        let mut changed = HashSet::default();
        let ImageStore {
            entries,
            pending,
            converter,
            ..
        } = &mut *self.shared.lock();
        pending.retain(|key| {
            let Some(entry) = entries.get(key) else {
                return false;
            };
            let Some(image) = images.get(key.id) else {
                if entry.manager.is_texture_loaded(entry.id) {
                    entry.manager.remove_texture(entry.id);
                    changed.extend(entry.users.keys().copied());
                }
                return true;
            };
            let result = converter
                .prepare(
                    context,
                    image,
                    key.source != Source::Straight,
                    entry.needs_mipmaps,
                )
                .and_then(|(view, size)| {
                    Ok(entry.manager.register_texture_view(entry.id, &view, size)?)
                });
            if let Err(err) = result {
                entry.manager.remove_texture(entry.id);
                error!("Failed to prepare UI image {:?}: {err}", key.id);
            }
            changed.extend(entry.users.keys().copied());
            false
        });
        changed
    }

    fn layer(&self, texture: &Texture, images: &Assets<Image>) -> Option<Layer> {
        let id = texture.image.id();
        let image = images.get(id);
        let sampling = texture.sampling.unwrap_or_else(|| {
            image.map_or_else(TextureSampling::default, |image| {
                image_sampling(image, &self.default_sampler)
            })
        });
        let options = ShapeTextureOptions::default()
            .sampling(sampling)
            .fit_mode(texture.fit);
        // A rejected sampler needs a paint edit. Asset events cannot make it drawable.
        if let Err(err) = options.validate() {
            error!("Failed to draw UI image {id:?}: {err}");
            return None;
        }
        // A mipmapped copy must never displace a directly usable Bevy view.
        let source = match (texture.premultiplied, needs_mipmaps(sampling)) {
            (false, _) => Source::Straight,
            (true, false) => Source::Premultiplied,
            (true, true) => Source::PremultipliedWithMipmaps,
        };
        let options = image.and_then(|image| {
            if image.asset_usage.contains(RenderAssetUsages::RENDER_WORLD) {
                Some(options)
            } else {
                error!("UI image {id:?} requires RenderAssetUsages::RENDER_WORLD");
                None
            }
        });
        Some(Layer {
            key: ImageKey { id, source },
            options,
        })
    }

    pub(super) fn paint(
        &self,
        drawn: &mut DrawnScene,
        images: &Assets<Image>,
        key: u64,
        location: PartId,
        paint: &Paint,
    ) -> ShapeDrawOptions {
        let mut options = paint.draw_options();
        let Some(layers) = paint.layers.as_deref() else {
            drawn.texture_bindings.remove(&key);
            return options;
        };
        let layers = layers.each_ref().map(|layer| {
            layer
                .as_ref()
                .and_then(|texture| self.layer(texture, images))
        });
        let ids = layers.map(|layer| layer.map(|layer| layer.key));
        let manager = drawn.scene.texture_manager();
        let binding = drawn
            .texture_bindings
            .entry(key)
            .or_insert_with(|| TextureBinding {
                location,
                images: ids,
                cache: self.shared.clone(),
                key,
            });
        binding.replace(ids);
        let mut store = binding.cache.lock();
        for (layer, target) in layers.into_iter().zip([
            &mut options.paint.background_texture,
            &mut options.paint.foreground_texture,
        ]) {
            let Some(layer) = layer else { continue };
            let id = store.bind(layer, manager, key, location);
            if let Some(options) = layer.options {
                *target = ShapeTextureOptions {
                    texture_id: Some(id),
                    ..options
                };
            } else {
                store.pending.remove(&layer.key);
                if manager.is_texture_loaded(id) {
                    manager.remove_texture(id);
                }
            }
        }
        options
    }
}
