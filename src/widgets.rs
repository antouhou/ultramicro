use crate::{
    Clickable, Direction, HorizontalDrag, NavigationAction, PointerEvent, SceneError, ShapeId,
    StyledText, TextId, TextStyle, Widget, WidgetBuilder, WidgetLayout, WidgetView,
};
use bevy::prelude::{Rect, Vec2, error};
use grafo::{Color, lyon::path::Path};

fn focus_color() -> Color {
    Color::rgb(33, 158, 172)
}

pub(crate) fn report_sync_error(error: SceneError) {
    error!("Failed to update widget part: {error}");
}

#[derive(Default)]
pub struct Card;

impl Card {
    pub fn new() -> Self {
        Self
    }
}

impl Widget for Card {
    type Parts = ShapeId;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        let bounds = builder.bounds();
        builder.set_hit_path(super::rounded_rect(bounds, 12.));
        builder.rounded_rect(bounds, 12., Color::rgb(42, 36, 61))
    }

    fn sync(&self, background: &ShapeId, view: &mut WidgetView<'_>) {
        view.set_color(
            *background,
            if view.focused() {
                focus_color()
            } else {
                Color::rgb(42, 36, 61)
            },
        )
        .unwrap_or_else(report_sync_error);
    }
}

pub struct Label {
    caption: StyledText,
}

impl Label {
    pub fn new(text: impl Into<StyledText>) -> Self {
        Self {
            caption: text.into(),
        }
    }

    pub fn text(&self) -> &str {
        &self.caption.text
    }

    pub fn set_text(&mut self, text: &str) {
        if self.caption.text != text {
            text.clone_into(&mut self.caption.text);
        }
    }

    pub fn set_text_style(&mut self, style: &TextStyle) {
        self.caption.style.clone_from(style);
    }
}

impl Widget for Label {
    type Parts = TextId;

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        builder.text(builder.bounds(), self.caption.clone())
    }

    fn sync(&self, id: &Self::Parts, view: &mut WidgetView<'_>) {
        view.set_text(*id, self.text())
            .and_then(|()| view.set_text_style(*id, &self.caption.style))
            .unwrap_or_else(report_sync_error);
    }
}

pub struct ButtonParts {
    background: ShapeId,
    caption: TextId,
}

pub struct Button {
    path: Option<Path>,
    caption: Label,
    click: Clickable,
}

impl Button {
    pub fn new(text: impl Into<StyledText>) -> Self {
        Self {
            path: None,
            caption: Label::new(text),
            click: Clickable::new(),
        }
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

    pub fn set_text_style(&mut self, style: &TextStyle) {
        self.caption.set_text_style(style);
    }
}

impl Widget for Button {
    type Parts = ButtonParts;

    fn layout(&self) -> WidgetLayout {
        WidgetLayout::default().size(160., 48.)
    }

    fn build(&self, builder: &mut WidgetBuilder<'_>) -> Self::Parts {
        let bounds = builder.bounds();
        builder.enable_input();
        builder.enable_focus();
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
            if view.focused() {
                focus_color()
            } else if view.hovered() {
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

    fn navigate(&mut self, action: NavigationAction) -> bool {
        self.click.navigate(action)
    }
}

pub struct SliderParts {
    track: ShapeId,
    thumb: ShapeId,
}

#[derive(PartialEq)]
enum Adjustment {
    Idle,
    Automatic,
    Activated,
}

pub struct Slider {
    step: f32,
    require_activation: bool,
    adjustment: Adjustment,
    drag: HorizontalDrag,
}

impl Slider {
    /// Start at zero clamped to an increasing range with a finite span.
    pub fn new(min: f32, max: f32) -> Self {
        Self {
            step: (max - min) / 100.,
            require_activation: false,
            adjustment: Adjustment::Idle,
            drag: HorizontalDrag::new(min, max),
        }
    }

    /// Set a positive finite navigation step. Defaults to one percent of the range.
    pub fn step(mut self, step: f32) -> Self {
        if step.is_finite() && step > 0. {
            self.step = step;
        }
        self
    }

    /// Wait for Activate before left and right adjust the value.
    pub fn require_activation(mut self) -> Self {
        self.require_activation = true;
        self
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
        builder.enable_focus();
        if !self.require_activation {
            builder.require_fresh_horizontal_press();
        }
        builder.set_hit_path(super::rounded_rect(bounds, 10.));
        let track =
            builder.rounded_rect(Self::track_bounds(bounds), 2.5, Color::rgb(180, 144, 239));
        let thumb = builder.circle(Vec2::ZERO, 9., Color::rgb(255, 255, 255));
        SliderParts { track, thumb }
    }

    fn sync(&self, parts: &Self::Parts, view: &mut WidgetView<'_>) {
        let track = Self::track_bounds(view.bounds());
        let thumb = if self.adjustment == Adjustment::Idle {
            Color::rgb(255, 255, 255)
        } else {
            Color::rgb(255, 198, 72)
        };
        view.set_color(parts.thumb, thumb)
            .unwrap_or_else(report_sync_error);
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
            if view.focused() {
                focus_color()
            } else if view.hovered() {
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

    fn focus_changed(&mut self, focused: bool) {
        self.adjustment = if focused && !self.require_activation {
            Adjustment::Automatic
        } else {
            Adjustment::Idle
        };
    }

    fn navigate(&mut self, action: NavigationAction) -> bool {
        match action {
            NavigationAction::Activate => {
                self.adjustment = if self.adjustment == Adjustment::Idle {
                    Adjustment::Activated
                } else {
                    Adjustment::Idle
                };
            }
            NavigationAction::Cancel if self.adjustment == Adjustment::Activated => {
                self.adjustment = Adjustment::Idle;
            }
            NavigationAction::Move(direction @ (Direction::Left | Direction::Right))
                if self.adjustment != Adjustment::Idle =>
            {
                let step = if direction == Direction::Right {
                    self.step
                } else {
                    -self.step
                };
                self.set_value(self.value() + step);
            }
            _ => return false,
        }
        true
    }
}
