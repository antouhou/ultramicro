# ultramicro

Retained Bevy UI. Grafo renders each widget tree to one transparent window texture.

## Use it

Add `UltramicroPlugin` after `DefaultPlugins` and register `setup` at `Startup`.

```rust
use bevy::prelude::Component;
use ultramicro::{Button, Card, Label, Slider, WidgetId, WindowUi};

#[derive(Component)]
struct Controls { zoom: WidgetId<Slider>, reset: WidgetId<Button> }

fn setup(mut ui: WindowUi) {
    ui.spawn(|scene| {
        let card = scene.add(scene.root(), Card::new().at(24., 24.).size(160., 112.));
        scene.add(card, Label::new("Zoom"));
        let zoom = scene.add(card, Slider::new(-10., 10.));
        let reset = scene.add(card, Button::new("Reset"));
        Controls { zoom, reset }
    });
}
```

Query `(&mut UiScene, &Controls)`. Forward [window events](../supergame/src/hat_scene/mod.rs) in order
via `move_pointer`, `press`, `release` and `set_scale_factor`. Pass `None` on cursor exit.
Call `cancel_press()` on focus loss.

- `scene.get(controls.reset).clicked()` consumes a click after release.
- `scene.get(controls.zoom).set_value(0.)` resets zoom. `scene.read(controls.zoom).value()` reads it.

## Add a widget

Implement [`Widget`](src/lib.rs) on your type. No registration required.

1. `layout` sets parent-relative bounds in logical pixels. Children stack vertically by default.
2. `build` runs once. Store IDs on your widget for anything `sync` needs to access later.
   Static parts stay visible even if you discard their IDs.
   - `builder.add(child)` returns a `WidgetId<W>` for a child widget. Use `view.get(id)` to call its methods.
   - `builder.shape(path, color)` returns a `ShapeId` for a filled Lyon path. A slider saves its thumb's ID so `view.set_offset(id, position)` can move it as the value changes.
   - `builder.text(bounds, text)` returns a `TextId` for text drawn inside a rectangle. Use `view.set_text(id, text)` to change the caption in place.
3. For interaction, call `builder.enable_input()` and handle `PointerEvent` in `input`. Use `set_hit_path` for Lyon shapes.
4. `sync` updates existing parts or direct children through `WidgetView` after input, hover changes or mutation.

See the [custom health bar](tests/custom_widget.rs) and [built-ins](src/widgets.rs).

## How widgets work

Build once. Widgets own their state and API. IDs are typed and scene-local.
Mutations sync when the borrow ends. Grafo updates changed nodes in place.

A behavior is reusable input logic. `Button` uses `Clickable` internally and
exposes `clicked()`. To make just one `Card` clickable, attach the same behavior
during setup and save its `BehaviorId<Clickable>` alongside the label ID.

```rust
let card = scene.add(scene.root(), Card::new().size(160., 48.));
let label = scene.add(card, Label::new("Select"));
let click = scene.attach(card, Clickable::new());
```

After `scene.release()`, use the behavior ID to consume the click and the widget
ID to update the label.

```rust
if scene.get(click).clicked() {
    scene.get(label).set_text("Selected");
}
```
