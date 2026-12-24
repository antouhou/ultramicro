use crate::{
    BlendMode, Fill, Gradient, ImageFit, ShapeId, TextureMipmapMode, TextureSampling, Widget,
    WidgetBuilder, WidgetView, widgets,
};
use bevy::prelude::{Handle, Image};
use grafo::{Color, core::gradient::types::GradientGeometry};
use std::{borrow::Borrow, ptr, sync::Arc};

/// A Bevy image, drawn as a widget or as one layer of a shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    pub(crate) image: Handle<Image>,
    pub(crate) premultiplied: bool,
    pub(crate) fit: ImageFit,
    pub(crate) sampling: Option<TextureSampling>,
}

impl Texture {
    /// Center the image inside the bounds and use its Bevy sampler.
    pub fn new(image: impl Borrow<Handle<Image>>) -> Self {
        Self::from(image.borrow())
    }

    pub fn fit(mut self, fit: ImageFit) -> Self {
        self.fit = fit;
        self
    }

    pub fn sampling(mut self, sampling: TextureSampling) -> Self {
        self.sampling = Some(sampling);
        self
    }

    /// Use an opaque image or one whose RGB was multiplied by alpha in linear space.
    /// This allows direct sampling of Bevy's GPU texture.
    pub fn premultiplied(mut self) -> Self {
        self.premultiplied = true;
        self
    }

    pub fn nearest(self) -> Self {
        self.sampling(TextureSampling::Nearest {
            mipmap: TextureMipmapMode::None,
        })
    }
}

impl From<Handle<Image>> for Texture {
    fn from(image: Handle<Image>) -> Self {
        Self {
            image,
            premultiplied: false,
            fit: ImageFit::Contain,
            sampling: None,
        }
    }
}

impl From<&Handle<Image>> for Texture {
    fn from(image: &Handle<Image>) -> Self {
        Self::from(image.clone())
    }
}

impl Widget for Texture {
    type Parts = ShapeId;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> ShapeId {
        builder.rect(builder.bounds(), self.clone())
    }

    fn sync(&self, id: &ShapeId, view: &mut WidgetView<'_>) {
        view.set_paint(*id, self.clone())
            .unwrap_or_else(widgets::report_sync_error);
    }
}

// Grafo gradients share immutable data on clone. Rebuilt gradients can also be equal.
fn same_gradient(left: &Gradient, right: &Gradient) -> bool {
    let (a, b) = (left.data(), right.data());
    if ptr::eq(a, b) {
        return true;
    }
    let same_geometry = match (a.geometry, b.geometry) {
        (GradientGeometry::Linear(a), GradientGeometry::Linear(b)) => a == b,
        (
            GradientGeometry::Radial { center, radius },
            GradientGeometry::Radial {
                center: other,
                radius: other_radius,
            },
        ) => center == other && radius == other_radius,
        (
            GradientGeometry::Conic {
                center,
                start_angle,
            },
            GradientGeometry::Conic {
                center: other,
                start_angle: other_angle,
            },
        ) => center == other && start_angle == other_angle,
        _ => false,
    };
    same_geometry
        && a.units == b.units
        && a.spread == b.spread
        && a.period_start == b.period_start
        && a.period_len == b.period_len
        && a.ramp_cache_key == b.ramp_cache_key
}

/// A shape's fill, background image and foreground image, in drawing order.
#[derive(Clone, Debug, Default)]
pub struct Paint {
    pub(crate) fill: Option<Fill>,
    pub(crate) layers: Option<Arc<[Option<Texture>; 2]>>,
    pub(crate) blend_mode: BlendMode,
}

impl PartialEq for Paint {
    fn eq(&self, other: &Self) -> bool {
        self.blend_mode == other.blend_mode
            && self.layers == other.layers
            && match (&self.fill, &other.fill) {
                (None, None) => true,
                (Some(Fill::Solid(a)), Some(Fill::Solid(b))) => a == b,
                (Some(Fill::Gradient(a)), Some(Fill::Gradient(b))) => same_gradient(a, b),
                _ => false,
            }
    }
}

impl Paint {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn fill(mut self, fill: impl Into<Fill>) -> Self {
        self.fill = Some(fill.into());
        self
    }

    pub fn background(mut self, image: impl Into<Texture>) -> Self {
        Arc::make_mut(self.layers.get_or_insert_default())[0] = Some(image.into());
        self
    }

    pub fn foreground(mut self, image: impl Into<Texture>) -> Self {
        Arc::make_mut(self.layers.get_or_insert_default())[1] = Some(image.into());
        self
    }

    pub fn blend_mode(mut self, blend_mode: BlendMode) -> Self {
        self.blend_mode = blend_mode;
        self
    }
}

impl From<Color> for Paint {
    fn from(color: Color) -> Self {
        Self::new().fill(color)
    }
}

impl From<Gradient> for Paint {
    fn from(gradient: Gradient) -> Self {
        Self::new().fill(gradient)
    }
}

impl From<Fill> for Paint {
    fn from(fill: Fill) -> Self {
        Self::new().fill(fill)
    }
}

impl From<Texture> for Paint {
    fn from(texture: Texture) -> Self {
        Self::new().background(texture)
    }
}

impl From<Handle<Image>> for Paint {
    fn from(image: Handle<Image>) -> Self {
        Self::new().background(image)
    }
}

impl From<&Handle<Image>> for Paint {
    fn from(image: &Handle<Image>) -> Self {
        Self::new().background(image)
    }
}
