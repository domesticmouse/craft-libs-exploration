---
name: craft-libs-data-ui
description: >-
  Build spreadsheets, structured columnar tables, and searchable catalog browsers in
  storytold/craft-libs using craft-table (CellGrid), craft-ui::table (Table), and
  craft-browse (MediaBin). Use when implementing BOM/data grids, inline cell editing,
  ErrorTag quick-fixes, sortable tables, or hierarchical asset/part browsers.
---

# Spreadsheets, Tables & Catalog Browsers in `craft-libs`

Battle-tested patterns and non-obvious API details for `craft-table`, `craft_ui::table`, and `craft-browse`.

## Prerequisites & Tool Audit

Before compiling or testing a `craft-libs` workspace, confirm Rust (`>= 1.95`) and Cargo are installed and on `PATH`:

```sh
rustc --version
cargo --version
```

- **Rust & Cargo (`rustup`)**: Requires **Rust >= 1.95** (Edition 2024, Cargo resolver 3). If missing or older, install or update via `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh` (or `rustup update stable`).
- **Shell configuration**: Add `export PATH="$HOME/.cargo/bin:$PATH"` (or `source "$HOME/.cargo/env"`) to `~/.zshrc` (macOS/zsh) or `~/.bashrc` (bash), reload with `source ~/.zshrc`, and re-verify `rustc --version`.
- **Workspace setup**: See [`craft-libs-app`](../craft-libs-app/SKILL.md) for the required `[patch.crates-io]` `egui`/`winit` fork pins.

## 1. Spreadsheet Grids with `craft-table` (`CellGrid`)

Enable `craft-table = { workspace = true, features = ["ui"] }`.

- **Model (`GridModel`)**:
  - Store row/column metrics in `LineIndex::new(&overrides_map, default_size, count)`.
  - Freeze header rows/columns via `fn frozen(&self) -> (u32, u32)` (e.g., `(1, 1)` freezes row 0 and col 0).
  - Paint cells in `paint_cell(&self, ui: &mut PaintUi<'_>, rect: Rect, cell: CellAt<u32>, zoom: f32)` using `ui.draw().surface(...)` and `TextRun::new(text).role(...).elide()`.
  - Return the editable string for a cell from `cell_text(&self, cell: CellAt<u32>) -> String`.
- **`#[non_exhaustive]` & `Option` gotchas**:
  - `GridState` is `#[non_exhaustive]` — initialize via `let mut grid = GridState::default(); grid.selection = CellSelection::cell(CellAt::new(1, 0));` rather than struct update syntax.
  - `state.grid.selection.active()` returns `Option<&CellAt<u32>>`, not `CellAt<u32>`.
  - `ColumnKey::index(col)` takes `u32` (not `usize`).
- **Filters, inline edits & `ErrorTag` quick-fixes**:
  - Attach `ColumnFilter::new(CellAt::new(0, col)).filtered(bool).sort(Option<ColumnSort>)` and handle clicks via `out.filter` (`Some((cell, FilterButtonEvent::Open))`).
  - Commit inline `F2`/double-click edits from `out.committed: Option<CellEdit>` (`edit.cell`, `edit.text`).
  - Attach a native `ErrorTag` quick-fix menu via `.error_tag(CellProblem::new(cell, title_string, fixes_slice))`. Because `CellProblem` borrows `fixes` across the grid's lifetime, back static quick-fix labels with `std::sync::LazyLock<[Label; N]>` and handle selections via `out.fix: Option<usize>`.
  - Give header columns enough width (e.g. `>= 86.0` px) so the right-aligned `FilterButton` icon does not overlap short header titles.

## 2. Structured Columnar Tables with `craft_ui::table::Table`

Already available through `craft-ui` (no extra crate dependency). Best for structured record lists (nets, diagnostics, file lists) where full spreadsheet cell addressing isn't needed.

```rust
use craft_behavior::{ColumnKey, ColumnWidth, DisplayOrder, ItemSource, Selection};
use craft_ui::contract::{Bind, CollectionEvent, ColumnEvent, ColumnSort, ColumnSpec, ShowCollection as _};
use craft_ui::list::ListRow;
use craft_ui::table::{Table, sort_rows};
```

- Implement `DisplayOrder<K>` + `ItemSource<K>` on a thin slice wrapper over your sorted rows, and call `sort_rows(&mut rows, state.sort.as_ref(), |a, b, col| ...)` before rendering.
- **Selection access**: `Selection<K>` has a public field `selection.anchor: Option<K>` (using `.anchor()` requires importing the `craft_behavior::SelectionModel` trait).
- **`#[non_exhaustive]` sort event**: Match with `..`:
  ```rust
  CollectionEvent::Column(ColumnEvent::Sort { key, descending, .. }) => {
      state.sort = Some(if *descending {
          ColumnSort::descending(key.clone())
      } else {
          ColumnSort::ascending(key.clone())
      });
  }
  ```

## 3. Searchable Part / Asset Browsers with `craft-browse` (`MediaBin`)

Enable `craft-browse = { workspace = true, features = ["ui"] }`. Note that `craft-browse` pulls in `toml` (run `cargo fetch` once if building offline).

- **Import paths**: `BinEntry`, `BinItem`, and `BinModel` live in `craft_browse::ui::bin`, while `MediaBin`, `BinState`, and `BinEvent` are re-exported at `craft_browse::ui`:
  ```rust
  use craft_browse::ui::bin::{BinEntry, BinItem, BinModel};
  use craft_browse::ui::{BinEvent, BinState, MediaBin};
  ```
- **Thumbnails are optional**: `craft_ui::primitives::textures::FakeThumbSource` is gated behind `feature = "testing"`. Omit `.thumbnails(...)` in normal app builds unless you provide a real `ThumbSource<K>`.
- **Default state & activation**:
  - Pre-expand categories with `bin_state.expanded.set(&category_id, true)`.
  - Handle double-click / Enter activation via `BinEvent::Activate(id)` in `out.events`, and read the current selection via `selection.anchor`.
- **No extra raw `egui` wrapper needed**: `MediaBin` ships its own breadcrumb bar, live search input, item count, and List/Icon/Freeform view switcher.
