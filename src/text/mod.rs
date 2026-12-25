use crate::{
    Align, NodeId, Paint, SceneError, UiScene,
    view::{Caption, Drawing},
};
use bevy::text::{FontSource, FontWeight, GenericFontFamily};
use grafo::{Color, cosmic_text::Metrics};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextWrap {
    None,
    Word,
    Character,
    WordOrCharacter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextOverflow {
    Clip,
    /// Show an ellipsis when a line is too wide or a wrapped paragraph is too tall.
    Ellipsis,
}

/// Unspecified properties inherit from the widget, then its ancestors.
/// The built-in style is centered, bold white text at 16 px with a 22 px line height.
/// Invalid numeric values leave the previous property unchanged.
///
/// ```
/// use ultramicro::{Button, Label, TextStyle, UiScene};
///
/// # fn menu(scene: &mut UiScene) -> Result<(), ultramicro::SceneError> {
/// let body = TextStyle::new().font("Inter, sans-serif").font_size(18.);
/// scene.set_default_text_style(scene.root(), &body)?;
/// let heading = TextStyle::new().font_size(28.);
/// let title = scene.add(scene.root(), Label::new(heading.text("Inventory")))?;
/// scene.add(scene.root(), Button::new("Close"))?;
/// scene.get(title)?.set_text("Equipment"); // Keeps the heading style.
/// # Ok(())
/// # }
/// ```
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextStyle {
    font: Option<Arc<FontSource>>,
    font_size: Option<f32>,
    line_height: Option<f32>,
    weight: Option<FontWeight>,
    italic: Option<bool>,
    letter_spacing: Option<f32>,
    align: Option<Align>,
    vertical_align: Option<Align>,
    wrap: Option<TextWrap>,
    overflow: Option<TextOverflow>,
    paint: Option<Arc<Paint>>,
}

impl TextStyle {
    pub fn new() -> Self {
        Self::default()
    }

    /// Choose the first available family in a list such as `"Arial, sans-serif"`,
    /// or pass a Bevy font handle for an exact face. Static faces selected by
    /// handle keep their own weight and style. Variable faces support weight changes.
    pub fn font(mut self, font: impl Into<FontSource>) -> Self {
        self.font = Some(Arc::new(font.into()));
        self
    }

    /// Size in logical pixels.
    pub fn font_size(mut self, size: f32) -> Self {
        if size.is_finite() && size > 0. {
            self.font_size = Some(size);
        }
        self
    }

    /// Line height as a multiple of the font size.
    pub fn line_height(mut self, multiplier: f32) -> Self {
        if multiplier.is_finite() && multiplier > 0. {
            self.line_height = Some(multiplier);
        }
        self
    }

    pub fn weight(mut self, weight: FontWeight) -> Self {
        self.weight = Some(weight.clamp());
        self
    }

    pub fn bold(self) -> Self {
        self.weight(FontWeight::BOLD)
    }

    pub fn italic(mut self, italic: bool) -> Self {
        self.italic = Some(italic);
        self
    }

    /// Extra spacing in logical pixels.
    pub fn letter_spacing(mut self, spacing: f32) -> Self {
        if spacing.is_finite() {
            self.letter_spacing = Some(spacing);
        }
        self
    }

    /// Horizontal placement. Start is left and end is right.
    pub fn align(mut self, align: Align) -> Self {
        self.align = Some(align);
        self
    }

    pub fn vertical_align(mut self, align: Align) -> Self {
        self.vertical_align = Some(align);
        self
    }

    pub fn wrap(mut self, wrap: TextWrap) -> Self {
        self.wrap = Some(wrap);
        self
    }

    pub fn overflow(mut self, overflow: TextOverflow) -> Self {
        self.overflow = Some(overflow);
        self
    }

    pub fn paint(mut self, paint: impl Into<Paint>) -> Self {
        self.paint = Some(Arc::new(paint.into()));
        self
    }

    pub fn color(self, color: Color) -> Self {
        self.paint(color)
    }

    pub fn text(&self, text: impl Into<String>) -> StyledText {
        StyledText {
            text: text.into(),
            style: self.clone(),
        }
    }

    pub(super) fn resolve(&self, parent: &ResolvedTextStyle) -> ResolvedTextStyle {
        let inherited = &parent.layout;
        ResolvedTextStyle {
            layout: TextLayout {
                font: self.font.as_ref().unwrap_or(&inherited.font).clone(),
                font_size: self.font_size.unwrap_or(inherited.font_size),
                line_height: self.line_height.unwrap_or(inherited.line_height),
                weight: self.weight.unwrap_or(inherited.weight),
                italic: self.italic.unwrap_or(inherited.italic),
                letter_spacing: self.letter_spacing.unwrap_or(inherited.letter_spacing),
                align: self.align.unwrap_or(inherited.align),
                wrap: self.wrap.unwrap_or(inherited.wrap),
                overflow: self.overflow.unwrap_or(inherited.overflow),
            },
            vertical_align: self.vertical_align.unwrap_or(parent.vertical_align),
            paint: self.paint.as_ref().unwrap_or(&parent.paint).clone(),
        }
    }
}

/// Caption content with optional property overrides.
#[derive(Clone, Debug)]
pub struct StyledText {
    pub(super) text: String,
    pub(super) style: TextStyle,
}

impl<T: Into<String>> From<T> for StyledText {
    fn from(text: T) -> Self {
        Self {
            text: text.into(),
            style: TextStyle::new(),
        }
    }
}

#[derive(PartialEq)]
pub(super) struct TextLayout {
    pub(super) font: Arc<FontSource>,
    pub(super) font_size: f32,
    line_height: f32,
    pub(super) weight: FontWeight,
    pub(super) italic: bool,
    pub(super) letter_spacing: f32,
    pub(super) align: Align,
    pub(super) wrap: TextWrap,
    pub(super) overflow: TextOverflow,
}

impl TextLayout {
    pub(super) fn metrics(&self) -> Metrics {
        let height = self.font_size * self.line_height;
        if height.is_finite() && height > 0. {
            Metrics::new(self.font_size, height)
        } else {
            Metrics::new(16., 22.)
        }
    }
}

#[derive(PartialEq)]
pub(super) struct ResolvedTextStyle {
    pub(super) layout: TextLayout,
    pub(super) vertical_align: Align,
    pub(super) paint: Arc<Paint>,
}

impl Default for ResolvedTextStyle {
    fn default() -> Self {
        Self {
            layout: TextLayout {
                font: Arc::new(GenericFontFamily::SansSerif.into()),
                font_size: 16.,
                line_height: 22. / 16.,
                weight: FontWeight::BOLD,
                italic: false,
                letter_spacing: 0.,
                align: Align::Center,
                wrap: TextWrap::WordOrCharacter,
                overflow: TextOverflow::Clip,
            },
            vertical_align: Align::Center,
            paint: Arc::new(Color::rgb(255, 255, 255).into()),
        }
    }
}

#[derive(Default)]
pub(super) struct TextStyleDefaults {
    local: Option<Box<TextStyle>>,
    pub(super) effective: Arc<ResolvedTextStyle>,
}

impl TextStyleDefaults {
    pub(super) fn child(&self) -> Self {
        Self {
            local: None,
            effective: self.effective.clone(),
        }
    }

    fn inherit(&mut self, parent: &Arc<ResolvedTextStyle>) -> bool {
        if let Some(style) = &self.local {
            let resolved = style.resolve(parent);
            if resolved == *self.effective {
                return false;
            }
            self.effective = Arc::new(resolved);
        } else {
            if self.effective == *parent {
                return false;
            }
            self.effective = parent.clone();
        }
        true
    }
}

impl Caption {
    pub(super) fn inherit(&mut self, parent: &ResolvedTextStyle) -> bool {
        let resolved = self.style.resolve(parent);
        if resolved == self.resolved {
            return false;
        }
        self.needs_shape |= resolved.layout != self.resolved.layout;
        self.resolved = resolved;
        true
    }
}

impl UiScene {
    pub(super) fn invalidate_fonts(&mut self) {
        let mut next = self.nodes[0].last_child;
        while let Some(index) = next {
            let visual = &mut self.nodes[index].visual;
            let mut dirty = false;
            for part in &mut visual.parts {
                if let Drawing::Text(caption) = &mut part.drawing {
                    caption.needs_shape = true;
                    part.is_dirty = true;
                    dirty = true;
                }
            }
            if dirty {
                visual.queue_update(index, &mut self.pending_updates);
            }
            next = self.next_in_subtree(0, index, true);
        }
    }

    /// Replace the defaults for this node's own captions and its descendants.
    pub fn set_default_text_style(
        &mut self,
        node: impl Into<NodeId>,
        style: &TextStyle,
    ) -> Result<(), SceneError> {
        let root = self.index(node.into())?;
        let defaults = &mut self.nodes[root].text_style_defaults;
        let local = (*style != TextStyle::default()).then_some(style);
        if defaults.local.as_deref() == local {
            return Ok(());
        }
        defaults.local = local.cloned().map(Box::new);
        let mut next = Some(root);
        while let Some(index) = next {
            let changed = if index == 0 {
                let base = self.nodes.base_text_style.effective.clone();
                self.nodes[index].text_style_defaults.inherit(&base)
            } else {
                let (parent, child) = self.nodes.parent_and_child(index);
                child
                    .text_style_defaults
                    .inherit(&parent.text_style_defaults.effective)
            };
            if changed {
                let node = &mut self.nodes[index];
                let mut dirty = false;
                for part in &mut node.visual.parts {
                    if let Drawing::Text(caption) = &mut part.drawing
                        && caption.inherit(&node.text_style_defaults.effective)
                        && part.node.is_some()
                    {
                        part.is_dirty = true;
                        dirty = true;
                    }
                }
                if dirty {
                    node.visual.queue_update(index, &mut self.pending_updates);
                }
            }
            next = self.next_in_subtree(root, index, changed);
        }
        Ok(())
    }

    pub fn clear_default_text_style(&mut self, node: impl Into<NodeId>) -> Result<(), SceneError> {
        self.set_default_text_style(node, &TextStyle::new())
    }
}

#[cfg(test)]
mod tests;
