use crate::{
    Clickable, HorizontalDrag, PointerEvent, ShapeId, TextId, Widget, WidgetBuilder, WidgetLayout,
    WidgetView,
};
use bevy::prelude::{Rect, Vec2};
use grafo::{
    Color,
    lyon::{math::Transform, path::Path},
};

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
    fn layout(&self) -> WidgetLayout {
        self.layout
    }

    fn build(&mut self, builder: &mut WidgetBuilder<'_>) {
        let path = super::rounded_rect(builder.bounds(), 12.);
        builder.set_hit_path(path.clone());
        builder.shape(path, Color::rgb(42, 36, 61));
    }
}

pub struct Label {
    text: String,
    id: Option<TextId>,
}

impl Label {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            id: None,
        }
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
    fn build(&mut self, builder: &mut WidgetBuilder<'_>) {
        self.id = Some(builder.text(builder.bounds(), &self.text));
    }

    fn sync(&self, view: &mut WidgetView<'_>) {
        if let Some(id) = self.id {
            view.set_text(id, &self.text);
        }
    }
}

pub struct Button {
    layout: WidgetLayout,
    path: Option<Path>,
    background: Option<ShapeId>,
    caption: Label,
    click: Clickable,
}

impl Button {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            layout: WidgetLayout::default().size(160., 48.),
            path: None,
            background: None,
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
    fn layout(&self) -> WidgetLayout {
        self.layout
    }

    fn build(&mut self, builder: &mut WidgetBuilder<'_>) {
        let bounds = builder.bounds();
        let path = match self.path.take() {
            Some(path) => path.transformed(&Transform::translation(bounds.min.x, bounds.min.y)),
            None => super::rounded_rect(bounds, 12.),
        };
        builder.enable_input();
        builder.set_hit_path(path.clone());
        self.background = Some(builder.shape(path, Color::rgb(86, 42, 151)));
        self.caption.build(builder);
    }

    fn sync(&self, view: &mut WidgetView<'_>) {
        if let Some(id) = self.background {
            view.set_color(
                id,
                if view.hovered() {
                    Color::rgb(145, 78, 232)
                } else {
                    Color::rgb(86, 42, 151)
                },
            );
        }
        self.caption.sync(view);
    }

    fn input(&mut self, event: PointerEvent, bounds: Rect) -> bool {
        self.click.input(event, bounds)
    }
}

pub struct Slider {
    drag: HorizontalDrag,
    track: Option<ShapeId>,
    thumb: Option<ShapeId>,
}

impl Slider {
    /// Start at zero clamped to an increasing range with a finite span.
    pub fn new(min: f32, max: f32) -> Self {
        Self {
            drag: HorizontalDrag::new(min, max),
            track: None,
            thumb: None,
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
    fn build(&mut self, builder: &mut WidgetBuilder<'_>) {
        let bounds = builder.bounds();
        builder.enable_input();
        builder.set_hit_path(super::rounded_rect(bounds, 10.));
        self.track = Some(builder.shape(
            super::rounded_rect(Self::track_bounds(bounds), 2.5),
            Color::rgb(180, 144, 239),
        ));
        self.thumb = Some(builder.shape(
            super::rounded_rect(Rect::new(-9., -9., 9., 9.), 9.),
            Color::rgb(255, 255, 255),
        ));
    }

    fn sync(&self, view: &mut WidgetView<'_>) {
        let track = Self::track_bounds(view.bounds());
        if let Some(id) = self.thumb {
            view.set_offset(
                id,
                Vec2::new(
                    track.min.x + self.drag.fraction() * track.width(),
                    track.center().y,
                ),
            );
        }
        if let Some(id) = self.track {
            view.set_color(
                id,
                if view.hovered() {
                    Color::rgb(222, 199, 255)
                } else {
                    Color::rgb(180, 144, 239)
                },
            );
        }
    }

    fn input(&mut self, event: PointerEvent, bounds: Rect) -> bool {
        self.drag.input(event, Self::track_bounds(bounds))
    }
}
