---
name: craft-libs-app
description: >-
  Scaffold and build native macOS desktop apps on storytold/craft-libs (Cargo workspace
  patches, ShellApp/AppShell lifecycle, theming, SplitArea/DockGroup docking, multi-pass
  ID-clash prevention, craft-layers, craft-platform FileWatch FSEvents live reload, and
  craft-text scope/FindPattern). Use when creating a craft-libs Cargo.toml, wiring
  ShellApp/AppShell/SplitArea/DockGroup/FileWatch, fixing craft-ui theme/resize/panel
  layout or widget-ID-clash bugs, or implementing craft-layers LayerTree.
---

# Building Desktop Apps with `storytold/craft-libs`

Battle-tested patterns and gotchas for consuming `storytold/craft-libs` from an external Rust workspace on macOS.

## Prerequisites & Tool Audit

Before scaffolding or compiling a `craft-libs` workspace, confirm Rust (`>= 1.95`), Cargo, and macOS Xcode Command Line Tools are installed and on `PATH`:

```sh
rustc --version
cargo --version
xcode-select -p
```

- **Rust & Cargo (`rustup`)**: Requires **Rust >= 1.95** (Edition 2024, Cargo resolver 3). If missing or older, install or update via `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh` (or `rustup update stable`).
- **Shell configuration**: Add `export PATH="$HOME/.cargo/bin:$PATH"` (or `source "$HOME/.cargo/env"`) to `~/.zshrc` (macOS/zsh) or `~/.bashrc` (bash), reload with `source ~/.zshrc`, and re-verify `rustc --version`.
- **macOS Command Line Tools**: If `xcode-select -p` fails, install via `xcode-select --install`.

## 1. Cargo Workspace Setup & Mandatory Patches

`craft-libs` is git-only (not on crates.io), requires **Rust >= 1.95**, **Edition 2024**, and **Cargo resolver 3**. Pin every `craft-*` dependency to the **exact same `rev`** so types never duplicate across crates.

Because Cargo ignores `[patch.crates-io]` in transitive dependencies, every external workspace using `craft-ui` **must** replicate these patches in its root `Cargo.toml` (resolve `<CRAFT_REV>` with `git ls-remote https://github.com/storytold/craft-libs.git HEAD` and copy the matching `<EGUI_REV>` and `<WINIT_REV>` from `craft-libs`'s root `Cargo.toml`):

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
2. **Multi-pass layout on steady frames & window/splitter resize**: `AppShell::body`, `SplitArea`, and `DockGroup` run a measuring pass followed by a paint pass inside the same frame (especially during window or divider resize). Raw `egui` widgets (`egui::Panel`, `egui::Grid`, `egui::ScrollArea`, `egui::Label`, `egui::Button`) placed inside `AppShell::body` or a `DockGroup` body register the same widget ID twice in one frame and flash red debug *"Second use of widget ID"* overlays in dev builds.
3. **Clean solutions**:
   - **Production apps**: Prefer `craft-ui` native widgets and `craft-ui::docking::{SplitArea, DockGroup}` inside `AppShell::body` (or `AppShell::end(Slot, ...)`).
   - **Mixing raw `egui` widgets inside `DockGroup` bodies**: Track a **per-pane** `(last_frame_nr, pass_in_frame)` counter incremented *inside each `DockGroup` body closure* (not once per `ShellApp::ui()`), and wrap the raw `egui` subtree in `ui.push_id(("pane", pane, pass), |ui| ...)`. Pass `0` stays identical across frames (preserving scroll position, text focus, and clicks) while pass `1` inside the same frame gets a distinct ID, eliminating all resize/measure ID clashes:
     ```rust
     fn next_pane_pass(&mut self, ctx: &egui::Context, pane: DockPane) -> u32 {
         let frame_nr = ctx.cumulative_frame_nr();
         let entry = self.pane_passes.entry(pane).or_insert((u64::MAX, 0));
         if entry.0 == frame_nr { entry.1 += 1; } else { *entry = (frame_nr, 0); }
         entry.1
     }
     ```
4. **Docking with `SplitArea` + `DockGroup` (`craft-ui-panels`, re-exported by `craft-ui`)**:
   - Build a `craft_behavior::dock::Layout<Pane>` tree with `Node::split(Axis, SplitSize, first, second)` and `Node::tabs(vec![...], 0)`.
   - `FrameRules::new(&limits)` takes a closure `let limits = |_: &Pane| SizeLimits::at_least(egui::vec2(200.0, 140.0));` (not a bare `SizeLimits`).
   - Pass `craft_ui::contract::Bind::bound(&mut layout_copy)` and a `dock_revision: u128` to `SplitArea::new("Dock", bind, FrameRules::new(&limits), revision).show(ui, |ui, body| { ... })`. Whenever `layout_copy != self.dock_layout`, store it and increment `dock_revision`. Handle double-click divider reset via `area.output.reset.is_some()`.
   - `body.group_frames::<Pane>()` yields `(anchor: Pane, rect: egui::Rect)` tuples (where `anchor` is the first pane of each tab group). Track the active tab per group on your app struct, render each group with `DockGroup::new(anchor, Titles::from_content(titles), active.key()).show_at(ui, rect, |ui, _| { ... })`, and match `out.output.picked: Option<PanelKey>` against `Pane::key()`.
5. **egui 0.37 renames**: `egui::SidePanel` is now `egui::Panel::right(...)` / `egui::Panel::left(...)` with `.default_size()` / `.min_size()` and `.show(ui, ...)`.

## 4. Integrating `craft-layers` (`LayersPanel`)

`craft-layers` renders a read-only projection of your layers wrapped in `craft_ui::contract::Tracked<T>` and returns `LayersEvent`s for your app to apply:

- **Derive `PlainData`** on your layer key (`#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PlainData)]`) and tree struct.
- **Update `Tracked<T>`** via closure: `self.tracked.edit(|tree| *tree = next);` (only when changed, to preserve memoization).
- **`LayerSelection::new(layers, active, LayerPart::Pixels)`** (there is no `single()` or `empty()`).
- **Minimal panel for non-photo tools**: Disable photo-specific chrome with `.blend_rows(false).filter_bar(false).lock_column(false)`.
- **Handle events**:
  - `LayersEvent::Toggle(t)` when `t.column == LayerColumn::Visibility`: read `bool` from `t.edit` (`EditEvent::Set { after: v, .. } | EditEvent::Commit { after: v, .. } | EditEvent::Update { value: v, .. }`), iterate `t.rows` matching `LayerRowKey::Layer(key)`.
  - `LayersEvent::ShowOnly(LayerRowKey::Layer(key))`: Alt-click eye solo/unsolo.
  - `LayersEvent::Select(sel)`: match `SelectionChange::Set(ids)`, `SelectionChange::Toggle(id)`, `SelectionChange::Clear`.

## 5. File Watching & Live Reload (`craft-platform`)

Enable `craft-platform` with `features = ["watch-events"]` (FSEvents on macOS via `notify`) plus `craft-host` for `Wake`:

```rust
use craft_host::Wake;
use craft_platform::watch::{FileWatch, ReadPolicy};
use std::sync::Arc;

let wake_ctx = ctx.clone();
let mut watch = FileWatch::new(Wake::new(move || wake_ctx.request_repaint()))
    .read(ReadPolicy::Whole { tail: 0, complete: Arc::new(|_| true) });
watch.known_now(doc_key, &path);
watch.set([(doc_key, path.clone())]);
```

- **Drain in `ShellApp::logic(ctx)`**: call `watch.set(...)` (allocates nothing when unchanged) and `watch.take_changes()`. `FileWatch` watches the parent folder (so atomic write-and-rename saves are caught), debounces bursts (`SETTLE = 40 ms`), and wakes the UI thread immediately via `Wake`.
- **Suppress self-echo**: call `watch.known_now(doc_key, &path)` right after initial load and right after every in-app save or programmatic write-back so your own writes never trigger a spurious external reload.
- **Dirty-buffer conflicts**: if the app holds unsaved in-memory edits when `take_changes()` yields new disk bytes, surface a non-destructive conflict prompt (`Reload from Disk` vs `Keep Buffer & Overwrite`) rather than silently clobbering either side.

## 6. `craft-text` Scope & `FindPattern`

- **`craft-text` is a canvas/document typography engine, not a code editor**: its `TextEditor` handles canvas text frames, line-breaking, bidi, and spellcheck—not syntax-highlighted IDE editing. For code/DSL files, keep a git-friendly file on disk edited by external editors/agents and live-reload it in your `craft-libs` visual surfaces via `FileWatch` rather than building a code editor inside `egui::TextEdit`.
- **Linear-time search (`features = ["find"]`)**: `craft_text::find::{FindOptions, FindPattern}` compiles plain, case-sensitive, wildcard, or regex queries (`FindPattern::compile(query, &opts)`) and searches with `pattern.find_all(line, limit)` without catastrophic backtracking.
