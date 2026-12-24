use bevy::render::{
    render_resource::TextureView,
    renderer::{RenderAdapter, RenderDevice, RenderInstance, RenderQueue},
};
pub use grafo;
use grafo::{Scene, SceneContext, SceneCreationError, WgpuBackendError, WgpuRenderTarget};

/// Creates a shared Grafo context from Bevy's render resources.
pub fn init(
    instance: &RenderInstance,
    adapter: &RenderAdapter,
    device: &RenderDevice,
    queue: &RenderQueue,
) -> Result<SceneContext, SceneCreationError> {
    SceneContext::try_from_device(instance, adapter, device.wgpu_device(), queue)
}

/// Renders the UI into a Bevy texture view, such as `&gpu_image.texture_view`.
///
/// Use a single-sampled 2D render attachment with the parent texture's format,
/// one layer and only mip level zero. Preserve its contents between calls or
/// supply a fresh view after another pass writes to the texture.
pub fn render(scene: &mut Scene, target: &TextureView) -> Result<(), WgpuBackendError> {
    scene.render(WgpuRenderTarget::TextureView(target))
}
