# ultramicro

Retained Bevy UI. Tiny API, gigantic possibilities

## Use it

Add `UltramicroPlugin` after `DefaultPlugins` and register `setup` at `Startup`.

```rust
use bevy::{ecs::error::ResultSeverityExt, prelude::{Component, Result}};
use ultramicro::{Button, Card, Label, Slider, Widget, WidgetId, WindowUi};

#[derive(Component)]
struct Controls { zoom: WidgetId<Slider>, reset: WidgetId<Button> }

fn setup(mut ui: WindowUi) -> Result {
    ui.spawn(|scene| {
        let card = scene.add(scene.root(), Card::new().padding(8.).at(24., 24.).size(176., 128.))?;
        scene.add(card, Label::new("Zoom"))?;
        let zoom = scene.add(card, Slider::new(-10., 10.))?;
        let reset = scene.add(card, Button::new("Reset"))?;
        Ok(Controls { zoom, reset })
    }).error()?;
    Ok(())
}
```

`WindowUi` routes primary-window mouse input in `PreUpdate`. The topmost visible
control consumes the left press and clears Bevy's `just_pressed(MouseButton::Left)`
for gameplay. Disabled controls block presses without receiving input.

Call `scene.focus(reset)?` to start navigation. Arrows, D-pad and left stick move focus.
Enter, Space or South activate. Escape or East cancel. Read unhandled cancels with
`scene.take_cancel()`. With custom Bevy features, enable `bevy_gilrs` for gamepads.
Use `scene.set_automatic_navigation(false)` for manual `scene.navigate(action)` routing.
See [navigation tests](tests/navigation.rs) for scopes, neighbors and slider controls.

Query `(&mut UiScene, &Controls)` with `Changed<UiScene>` in `Update`.

- `scene.get(controls.reset).error()?.clicked()` consumes pending clicks. Use `take_clicks()` for the count.
- `scene.get(controls.zoom).error()?.set_value(0.)` resets zoom. `scene.read(controls.zoom).error()?.value()` reads it.

Import `Widget` for `.size(w, h)`, `.padding(8.)`, `.at(x, y)` and `.anchor(Anchor::TopRight, -24., 24.)`.
Configure spacing and alignment first. Anchors stay out of flow and follow the parent's padded
edges or the window. Standalone scenes set their logical size with `scene.set_viewport_size(size)`.

`scene.set_position(id, position)` replaces anchoring without reflow.
`scene.set_transform(id, transform)` preserves anchors and transforms descendants and hit regions.
Use `scene.transform(id)` for local edits and `scene.world_transform(id)` for scene coordinates.
Children inherit `set_visible` and `set_enabled` changes.
`scene.remove(id).error()?` invalidates the subtree's widget and behavior IDs.

Standalone `UiScene::new` targets use manual `move_pointer`, `press`, `release` and `cancel_press`.

## Add a widget

Implement [`Widget`](src/lib.rs) on your type. No registration required.

1. `layout` sets parent-relative bounds in logical pixels. Children stack vertically by default.
   Use `Row`, `Column`, `Stack` or `Grid` as parents, or override `container_layout` on your widget.
2. `build` runs once and returns the IDs `sync` needs as `Self::Parts`. Use `()` for static parts.
   Paths, text bounds and pointer events use widget-local coordinates.
   - `builder.add(child)` returns a `WidgetId<W>` for a child widget. Use `view.get(id)` to call its methods.
   - `rect`, `rounded_rect`, `circle`, `line` and `shape` accept a color, gradient, image or layered `Paint`. Use `view.set_shape(id, path)` or `view.set_paint(id, paint)` to update them.
   - Pass a Bevy `Handle<Image>` to `builder.rect(bounds, &icon)` or add `Texture::new(&icon).nearest().size(32., 32.)` for pixel art. Use `.premultiplied()` for opaque or premultiplied images.
     To release the CPU copy, set `ImageLoaderSettings.asset_usage` to `RenderAssetUsages::RENDER_WORLD` when loading the image in Bevy.
   - `builder.text(bounds, text)` returns a `TextId` for text drawn inside a rectangle. Use `view.set_text(id, text)` to change the caption in place.
     Labels, buttons and `builder.text` also accept `style.text("Settings")` with `let style = TextStyle::new().font_size(24.);`.
     Use `.font("Arial, sans-serif")` or pass a Bevy font handle. Set inherited properties with `scene.set_default_text_style(card, &style)?`.
     Use `view.set_text_style(id, &style)?` to change one caption's overrides.
3. For interaction, call `builder.enable_input()` and handle `PointerEvent` in `input`. Use `set_hit_path` for Lyon shapes. For navigation, call `builder.enable_focus()`, handle `navigate` and style with `view.focused()`.
4. In `sync`, use `view.enabled()` to style disabled widgets.
   Animate hover with `view.animate("hover", Animation::to(view.hovered(), 0.15))?`.
   `UltramicroPlugin` advances animations automatically. For standalone scenes, call `scene.advance_animations(delta)?`.
   `view.set_transform(id, transform)` applies an `ultramicro::Transform` to a shape or text.
   Pivots are widget-local. `view.set_offset(id, position)` changes only the part's position.
   Neither affects layout or hit testing.

See the [custom health bar](tests/custom_widget.rs) and [built-ins](src/widgets.rs).

## How widgets work

Build once. Widgets own their state and API. IDs are typed and scene-local.
Mutations sync when the borrow ends. Grafo updates changed nodes in place.

A behavior is reusable input logic. `Button` uses `Clickable` internally and
exposes `clicked()`. To make just one `Card` clickable, attach the same behavior
during setup and save its `BehaviorId<Clickable>` alongside the label ID.

```rust
let card = scene.add(scene.root(), Card::new().size(160., 48.))?;
let label = scene.add(card, Label::new("Select"))?;
let click = scene.attach(card, Clickable::new())?;
```

In `Update`, use the behavior ID to consume the click and the widget
ID to update the label.

```rust
if scene.get(click).error()?.clicked() {
    scene.get(label).error()?.set_text("Selected");
}
```
