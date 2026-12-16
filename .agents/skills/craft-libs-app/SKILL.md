---
name: craft-libs-app
description: >-
  Scaffold and build native macOS desktop apps on storytold/craft-libs (Cargo workspace
  patches, ShellApp/AppShell lifecycle, theming, layout, and craft-layers). Use when
  creating a craft-libs Cargo.toml, wiring ShellApp or AppShell, fixing craft-ui
  theme/resize/panel layout bugs, or implementing craft-layers LayerTree.
---

# Building Desktop Apps with `storytold/craft-libs`

Battle-tested patterns and gotchas for consuming `storytold/craft-libs` from an external Rust workspace on macOS.

## 1. Cargo Workspace Setup & Mandatory Patches

`craft-libs` is git-only (not on crates.io), requires **Rust >= 1.95**, **Edition 2024**, and **Cargo resolver 3**. Pin every `craft-*` dependency to the **exact same `rev`** so types never duplicate across crates.

Because Cargo ignores `[patch.crates-io]` in transitive dependencies, every external workspace using `craft-ui` **must** replicate these patches in its root `Cargo.toml` (match the revisions in `craft-libs`'s root `Cargo.toml`):

```toml
[workspace]
resolver = "3"

[workspace.dependencies]
craft = { git = "https://github.com/storytold/craft-libs.git", rev = "<CRAFT_REV>" }
craft-ui = { git = "https://github.com/storytold/craft-libs.git", rev = "<CRAFT_REV>" }
craft-behavior = { git = "https://github.com/storytold/craft-libs.git", rev = "<CRAFT_REV>" }
craft-theme = { git = "https://github.com/storytold/craft-libs.git", rev = "<CRAFT_REV>" }
egui = "0.37"

[patch.crates-io]
ecolor = { git = "https://github.com/storytold/egui.git", rev = "<EGUI_REV>" }
emath = { git = "https://github.com/storytold/egui.git", rev = "<EGUI_REV>" }
epaint = { git = "https://github.com/storytold/egui.git", rev = "<EGUI_REV>" }
epaint_default_fonts = { git = "https://github.com/storytold/egui.git", rev = "<EGUI_REV>" }
egui = { git = "https://github.com/storytold/egui.git", rev = "<EGUI_REV>" }
egui-winit = { git = "https://github.com/storytold/egui.git", rev = "<EGUI_REV>" }
egui-wgpu = { git = "https://github.com/storytold/egui.git", rev = "<EGUI_REV>" }
egui_glow = { git = "https://github.com/storytold/egui.git", rev = "<EGUI_REV>" }
egui_kittest = { git = "https://github.com/storytold/egui.git", rev = "<EGUI_REV>" }
eframe = { git = "https://github.com/storytold/egui.git", rev = "<EGUI_REV>" }
winit = { git = "https://github.com/storytold/winit.git", rev = "<WINIT_REV>" }
skrifa = { git = "https://github.com/storytold/craft-libs.git", rev = "<CRAFT_REV>" }
```

- **macOS dependencies**: Xcode Command Line Tools only (Metal + AppKit via safe-wrapped `objc2`). No Homebrew libraries needed.
- **Verify lockfile**: `craft::egui_fork::check_lockfile(lock_toml)` verifies that every `egui`/`winit` crate resolved to the fork.
- **Offline builds**: Run `cargo fetch` once (requires network), then `cargo check --workspace --offline` / `cargo build --offline` for fast local iteration (~2s incremental).

## 2. `ShellApp` & `AppShell` Entry Point

Enable `craft-ui` with `features = ["app"]` (or `craft` with `features = ["ui", "ui-app"]`).

```rust
use craft_behavior::placement::Defaults;
use craft_ui::runtime::env::{RootEnv, WindowKey};
use craft_ui::runtime::frame::FrameInput;
use craft_ui::shell::AppShell;
use craft_ui::shell::app::{AppSpec, ShellApp};
use craft_ui::shell::embed::CloseDecision;

impl ShellApp for MyApp {
    fn frame_input(&mut self) -> FrameInput {
        FrameInput::new(self.env.clone())
    }
    fn logic(&mut self, ctx: &egui::Context) { /* drain background / control channels */ }
    fn close_requested(&mut self) -> CloseDecision { CloseDecision::Close }
    fn ui(&mut self, ui: &mut egui::Ui) {
        AppShell::new(WindowKey::main())
            .options_bar(true, |_| None, |ui, _, app: &mut Self| { /* top bar */ })
            .body_label("Workspace")
            .body(|ui, _, app: &mut Self| { /* main content */ })
            .show(ui, self);
    }
}

fn main() {
    let spec = AppSpec::new("my-app-id", "My App", Defaults::new([1440.0, 900.0], [960.0, 620.0]));
    craft_ui::shell::app::run(spec, MyApp::new).expect("run app");
}
```

### Theme Alignment
`RootEnv::default()` starts in **Light** mode while standard `egui` widgets default to **Dark** visuals, producing unreadable white-on-light text in options bars if mixed. Set the mode explicitly:

```rust
let mut env = RootEnv::default();
env.mode = craft_theme::Mode::Dark.into();
```

## 3. Layout & Multi-Pass Gotchas with `AppShell`

1. **`AppShell` owns the root window**: An external `egui::Panel::right` placed outside `AppShell::show` gets painted over by `AppShell` (and `Panel::right(...).show(ui, ...)` shrinks `ctx.available_rect()`, not `ui.available_rect_before_wrap()`).
2. **Two-pass layout on window resize**: `AppShell::body` runs a measuring pass (`measure::active`) followed by a paint pass in the same frame during resize. Raw `egui` containers (`egui::Panel`, `egui::Grid`, `egui::ScrollArea`) inside `AppShell::body` register their IDs twice in one frame and flash red debug *"Widget ID clash"* overlays in dev builds.
3. **Clean solutions**:
   - **Production apps**: Use `craft-ui-panels`'s native `DockArea` / `craft-ui-widgets` inside `AppShell::body` (or `AppShell::end(Slot, ...)`).
   - **Prototypes mixing raw `egui` sidebars**: Split `ui.available_rect_before_wrap()` manually inside `AppShell::body` with `UiBuilder::new().max_rect(...)` and pass a per-pass `id_salt` (incremented when `ctx.cumulative_frame_nr()` repeats in the same frame) to the raw `egui` sub-area.
4. **egui 0.37 renames**: `egui::SidePanel` is now `egui::Panel::right(...)` / `egui::Panel::left(...)` with `.default_size()` / `.min_size()` and `.show(ui, ...)`.

## 4. Integrating `craft-layers` (`LayersPanel`)

`craft-layers` renders a read-only projection of your layers wrapped in `craft_ui::contract::Tracked<T>` and returns `LayersEvent`s for your app to apply:

- **Derive `PlainData`** on your layer key (`#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PlainData)]`) and tree struct.
- **Update `Tracked<T>`** via closure: `self.tracked.edit(|tree| *tree = next);` (only when changed, to preserve memoization).
- **`LayerSelection::new(layers, active, LayerPart::Pixels)`** (there is no `single()` or `empty()`).
- **Minimal panel for non-photo tools**: Disable photo-specific chrome with `.blend_rows(false).filter_bar(false).lock_column(false)`.
- **Handle events**:
  - `LayersEvent::Toggle(t)` when `t.column == LayerColumn::Visibility`: read `bool` from `t.edit` (`EditEvent::Set { after, .. } | EditEvent::Commit { after, .. } | EditEvent::Update { value, .. }`), iterate `t.rows` matching `LayerRowKey::Layer(key)`.
  - `LayersEvent::ShowOnly(LayerRowKey::Layer(key))`: Alt-click eye solo/unsolo.
  - `LayersEvent::Select(sel)`: match `SelectionChange::Set(ids)`, `SelectionChange::Toggle(id)`, `SelectionChange::Clear`.
