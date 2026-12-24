use crate::{
    Clickable, HorizontalDrag, PointerEvent, SceneError, ShapeId, TextId, Widget, WidgetBuilder,
    WidgetLayout, WidgetView,
};
use bevy::prelude::{Rect, Vec2, error};
use grafo::{Color, lyon::path::Path};

fn report_sync_error(error: SceneError) {
    error!("Failed to update widget part: {error}");
}

#[derive(Default)]
pub struct Card {
    layout: WidgetLayout,
}

impl Card {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.layout = self.layout.size(width, height);
        self
    }

    pub fn at(mut self, x: f32, y: f32) -> Self {
        self.layout = self.layout.at(x, y);
        self
    }
}

impl Widget for Card {
    type Parts = ();

    fn layout(&self) -> WidgetLayout {
        self.layout
    }

    fn build(&self, builder: &mut WidgetBuilder<'_>) {
        let bounds = builder.bounds();
        builder.set_hit_path(super::rounded_rect(bounds, 12.));
        builder.rounded_rect(bounds, 12., Color::rgb(42, 36, 61));
    }
}

pub struct Label {
    text: String,
}

impl Label {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, text: &str) {
        if self.text != text {
            text.clone_into(&mut self.text);
        }
    }
}

impl Widget for Label {
    type Parts = TextId;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        builder.text(builder.bounds(), &self.text)
    }

    fn sync(&self, id: &Self::Parts, view: &mut WidgetView<'_>) {
        view.set_text(*id, &self.text)
            .unwrap_or_else(report_sync_error);
    }
}

pub struct ButtonParts {
    background: ShapeId,
    caption: TextId,
}

pub struct Button {
    layout: WidgetLayout,
    path: Option<Path>,
    caption: Label,
    click: Clickable,
}

impl Button {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            layout: WidgetLayout::default().size(160., 48.),
            path: None,
            caption: Label::new(text),
            click: Clickable::new(),
        }
    }

    pub fn at(mut self, x: f32, y: f32) -> Self {
        self.layout = self.layout.at(x, y);
        self
    }

    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.layout = self.layout.size(width, height);
        self
    }

    /// The path uses coordinates relative to the button's top left.
    pub fn with_path(mut self, path: Path) -> Self {
        self.path = Some(path);
        self
    }

    /// Consume all pending clicks and report whether any occurred.
    pub fn clicked(&mut self) -> bool {
        self.click.clicked()
    }

    /// Consume all pending clicks, including multiple releases in one input batch.
    pub fn take_clicks(&mut self) -> usize {
        self.click.take_clicks()
    }

    pub fn set_text(&mut self, text: &str) {
        self.caption.set_text(text);
    }
}

impl Widget for Button {
    type Parts = ButtonParts;

    fn layout(&self) -> WidgetLayout {
        self.layout
    }

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        let bounds = builder.bounds();
        builder.enable_input();
        let color = Color::rgb(86, 42, 151);
        let background = if let Some(path) = &self.path {
            builder.set_hit_path(path.clone());
            builder.shape(path.clone(), color)
        } else {
            builder.set_hit_path(super::rounded_rect(bounds, 12.));
            builder.rounded_rect(bounds, 12., color)
        };
        ButtonParts {
            background,
            caption: self.caption.build(builder),
        }
    }

    fn sync(&self, parts: &Self::Parts, view: &mut WidgetView<'_>) {
        view.set_color(
            parts.background,
            if view.hovered() {
                Color::rgb(145, 78, 232)
            } else {
                Color::rgb(86, 42, 151)
            },
        )
        .unwrap_or_else(report_sync_error);
        self.caption.sync(&parts.caption, view);
    }

    fn input(&mut self, event: PointerEvent, bounds: Rect) -> bool {
        self.click.input(event, bounds)
    }
}

pub struct SliderParts {
    track: ShapeId,
    thumb: ShapeId,
}

pub struct Slider {
    drag: HorizontalDrag,
}

impl Slider {
    /// Start at zero clamped to an increasing range with a finite span.
    pub fn new(min: f32, max: f32) -> Self {
        Self {
            drag: HorizontalDrag::new(min, max),
        }
    }

    pub fn value(&self) -> f32 {
        self.drag.value()
    }

    pub fn set_value(&mut self, value: f32) -> bool {
        self.drag.set_value(value)
    }

    fn track_bounds(bounds: Rect) -> Rect {
        let width = (bounds.width() - 32.).max(1.);
        Rect::from_center_size(bounds.center(), Vec2::new(width, 5.))
    }
}

impl Widget for Slider {
    type Parts = SliderParts;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        let bounds = builder.bounds();
        builder.enable_input();
        builder.set_hit_path(super::rounded_rect(bounds, 10.));
        let track =
            builder.rounded_rect(Self::track_bounds(bounds), 2.5, Color::rgb(180, 144, 239));
        let thumb = builder.circle(Vec2::ZERO, 9., Color::rgb(255, 255, 255));
        SliderParts { track, thumb }
    }

    fn sync(&self, parts: &Self::Parts, view: &mut WidgetView<'_>) {
        let track = Self::track_bounds(view.bounds());
        view.set_offset(
            parts.thumb,
            Vec2::new(
                track.min.x + self.drag.fraction() * track.width(),
                track.center().y,
            ),
        )
        .unwrap_or_else(report_sync_error);
        view.set_color(
            parts.track,
            if view.hovered() {
                Color::rgb(222, 199, 255)
            } else {
                Color::rgb(180, 144, 239)
            },
        )
        .unwrap_or_else(report_sync_error);
    }

    fn input(&mut self, event: PointerEvent, bounds: Rect) -> bool {
        self.drag.input(event, Self::track_bounds(bounds))
    }
}
