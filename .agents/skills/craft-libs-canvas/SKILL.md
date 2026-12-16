---
name: craft-libs-canvas
description: >-
  Build interactive 2D canvases and review-pin overlays using craft-ui-canvas and
  craft-review. Use when rendering custom vector/diagram/schematic content inside
  craft_ui::canvas::Canvas, handling pan/zoom/hit-testing with CanvasView, or
  placing craft_review::ui::CommentPins on a canvas.
---

# Interactive 2D Canvases & Review Pins in `craft-libs`

Patterns and non-obvious rendering/lifecycle rules for `craft-ui-canvas` and `craft-review`.

## Prerequisites & Tool Audit

Before compiling or testing a `craft-libs` workspace, confirm Rust (`>= 1.95`) and Cargo are installed and on `PATH`:

```sh
rustc --version
cargo --version
```

- **Rust & Cargo (`rustup`)**: Requires **Rust >= 1.95** (Edition 2024, Cargo resolver 3). If missing or older, install or update via `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh` (or `rustup update stable`).
- **Shell configuration**: Add `export PATH="$HOME/.cargo/bin:$PATH"` (or `source "$HOME/.cargo/env"`) to `~/.zshrc` (macOS/zsh) or `~/.bashrc` (bash), reload with `source ~/.zshrc`, and re-verify `rustc --version`.
- **Workspace setup**: See [`craft-libs-app`](../craft-libs-app/SKILL.md) for the required `[patch.crates-io]` `egui`/`winit` fork pins.

## 1. Wiring `Canvas` & Reading `CanvasSpace`

```rust
use craft_behavior::CanvasView;
use craft_behavior::kurbo::{Point, Size};
use craft_ui::canvas::{Canvas, NavigationOptions, ViewRequest, ViewTarget, canvas_space};
use craft_ui::contract::{Bind, ShowContainer as _};

let doc_size = Size::new(1400.0, 840.0);
let queued = std::mem::take(&mut state.queued); // e.g. ViewRequest::Command(ViewCommands::FitOnScreen)
let mut nav = NavigationOptions::default();
nav.overscroll = true;

Canvas::new("Workspace Canvas")
    .view(Bind::bound(&mut state.view))
    .document(ViewTarget::from(doc_size))
    .queued(&queued)
    .navigation(nav)
    .show(ui, |ui, body| {
        let Some(space) = canvas_space(&body.env) else { return };
        let view = space.view;
        let canvas_rect = view.rect;
        // ...
    });
```

- **Read `CanvasSpace` from `&body.env`**: `canvas_space` takes `&EnvView<'_>` (the second closure parameter `body.env`), not `&mut Ui`.
- **Coordinate conversion & zoom**: `view.to_screen(Point::new(x, y))` maps document coordinates to screen `Pos2`; `view.to_doc(screen_pos)` maps screen `Pos2` back to document `kurbo::Point`. Read zoom factor from `view.zoom as f32` (`CanvasView` has `zoom`, not `scale`).
- **Borrow-splitting `state.view`**: Because `Bind::bound(&mut state.view)` borrows `state.view` across `.show(...)`, borrow other fields of `state` (`drag`, toggles) separately before `.show(...)`, and accumulate any custom `pan_delta: Option<Vec2>` to apply to `state.view.center` immediately after `.show(...)` returns.

## 2. Critical Rendering Rules (Avoid Blank Canvases & Startup Panics)

### Rule A: Guard against `Rect::NOTHING` on the first pass
Initialize `CanvasView::new(egui::Rect::NOTHING, center, 1.0)` so `Canvas` auto-fits the document on its first real pass. On that initial/measuring pass, `space.view.rect` can be `Rect::NOTHING` (`min = +inf, max = -inf`). Passing it to `ui.allocate_rect` panics `egui::Layout` (`max_rect is not NaN`). Always guard at the top of the body:

```rust
if !canvas_rect.is_positive() || !canvas_rect.is_finite() {
    return;
}
```

### Rule B: Paint custom content through `space.paint_picture`, NOT `ui.painter_at`
`Canvas` paints its own opaque pasteboard surface over anything drawn directly to `ui.painter_at(canvas_rect)`, making your canvas appear completely blank.

Submit all custom vector/diagram shapes into `Canvas`'s reserved picture slot so they render **above** the pasteboard and **underneath** canvas controls (like `CommentPins`):

```rust
let mut shapes: Vec<egui::Shape> = Vec::new();
// Build Shape::rect_filled, Shape::line_segment, Shape::convex_polygon, etc.
space.paint_picture(ui.ctx(), shapes);
```

For text inside `Vec<egui::Shape>`, lay out a galley directly:

```rust
fn text_shape(
    ui: &egui::Ui,
    pos: egui::Pos2,
    anchor: egui::Align2,
    text: impl Into<String>,
    font_id: egui::FontId,
    color: egui::Color32,
) -> egui::Shape {
    let galley = ui.fonts_mut(|f| f.layout_no_wrap(text.into(), font_id, color));
    let rect = anchor.anchor_size(pos, galley.size());
    egui::Shape::galley(rect.min, galley, color)
}
```

## 3. Overlaying `craft-review` `CommentPins`

Enable `craft-review` with `features = ["ui"]`. Render `CommentPins` **after** `space.paint_picture(...)` inside the same `Canvas::show` body so pins sit above your artwork, cluster automatically when zoomed out, and participate in `Canvas`'s arena:

```rust
use craft_review::comments::ThreadId;
use craft_review::ui::{CommentPin, CommentPins};

let pins: Vec<CommentPin<'_>> = items.iter().map(|p| {
    let screen = view.to_screen(Point::new(f64::from(p.x), f64::from(p.y)));
    CommentPin::new(ThreadId(p.id), screen, &p.author, &p.first_message, p.color)
        .unread(p.unread)
        .resolved(p.resolved)
}).collect();

let out = CommentPins::new("Review Pins", &pins, current_user)
    .open(open_thread_id.map(ThreadId))
    .show(ui);

if let Some(id) = out.opened { /* open thread */ }
if out.closed.is_some() { /* close thread */ }
if let Some(mv) = out.moved {
    let doc = view.to_doc(mv.to);
    // update pin (doc.x, doc.y)
}
```

- Only pins whose `author == current_user` are draggable by `CommentPins` (`PinMove` fires on drop).
- `CommentPins` owns no document state; keep threads in your app model and project them each frame.
