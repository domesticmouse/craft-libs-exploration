use circuit_core::model::{Circuit, Component, ErcDiagnostic, ErcSeverity};
use craft_behavior::{CellDirection, CellSelection, ColumnKey};
use craft_table::ui::{
    CellAt, CellGrid, CellProblem, CellRange, ColumnEdges, ColumnFilter, FilterButtonEvent,
    GridModel, GridState, LineIndex,
};
use craft_ui::contract::{ColumnSort, PaintUi};
use craft_ui::primitives::TextRun;
use craft_ui::runtime::env::{Env, Label};
use craft_ui::style::{Corners, SurfaceKind, TypeRole};
use egui::{Rect, Ui, pos2, vec2};
use std::collections::BTreeMap;
use std::sync::LazyLock;

static FIXES_LCSC: LazyLock<[Label; 2]> = LazyLock::new(|| {
    [
        Label::from("Assign BAT54S LCSC (C85097)"),
        Label::from("Mark Component DNP"),
    ]
});

static FIXES_FOOTPRINT: LazyLock<[Label; 2]> = LazyLock::new(|| {
    [
        Label::from("Assign Alpha 9mm Vertical Pot Footprint"),
        Label::from("Mark Component DNP"),
    ]
});

pub const BOM_COLUMNS: [&str; 9] = [
    "RefDes",
    "Block",
    "Value",
    "Footprint",
    "LCSC",
    "Tayda",
    "DNP",
    "Silkscreen",
    "ERC",
];

pub struct BomGridState {
    pub grid: GridState,
    pub sort_col: Option<usize>,
    pub sort_asc: bool,
    pub last_status: String,
}

impl Default for BomGridState {
    fn default() -> Self {
        let mut grid = GridState::default();
        grid.selection = CellSelection::cell(CellAt::new(1, 0));
        Self {
            grid,
            sort_col: Some(0),
            sort_asc: true,
            last_status: "Double-click or press F2 on any BOM cell to edit inline; click column filter buttons to sort.".into(),
        }
    }
}

struct BomSheetModel {
    rows: LineIndex,
    columns: LineIndex,
    merges: Vec<CellRange<u32>>,
    cells: Vec<Vec<(String, bool)>>,
    pad: f32,
}

impl BomSheetModel {
    fn build(ui: &Ui, rows_data: &[BomRowView]) -> Self {
        let env = Env::of(ui);
        let row_height = (env.tokens.typography.body.line_height + 8.0).max(24.0);
        let total_rows = (rows_data.len() + 1) as u32;

        let col_widths = BTreeMap::from([
            (0, 86.0),  // RefDes
            (1, 140.0), // Block
            (2, 92.0),  // Value
            (3, 250.0), // Footprint
            (4, 88.0),  // LCSC
            (5, 76.0),  // Tayda
            (6, 48.0),  // DNP
            (7, 100.0), // Silkscreen
            (8, 120.0), // ERC
        ]);

        let mut cells = Vec::with_capacity(rows_data.len() + 1);
        cells.push(
            BOM_COLUMNS
                .iter()
                .map(|h| ((*h).to_owned(), false))
                .collect::<Vec<_>>(),
        );

        for row in rows_data {
            cells.push(vec![
                (row.refdes.clone(), false),
                (row.block_name.clone(), false),
                (row.value.clone(), false),
                (row.footprint.clone(), false),
                (row.lcsc.clone(), false),
                (row.tayda.clone(), false),
                (if row.dnp { "YES".into() } else { "no".into() }, false),
                (row.silkscreen.clone(), false),
                (row.erc_summary.clone(), false),
            ]);
        }

        Self {
            rows: LineIndex::new(&BTreeMap::new(), row_height, total_rows),
            columns: LineIndex::new(&col_widths, 110.0, BOM_COLUMNS.len() as u32),
            merges: Vec::new(),
            cells,
            pad: env.tokens.space.gap.inline.max(6.0),
        }
    }

    fn cell(&self, cell: CellAt<u32>) -> Option<&(String, bool)> {
        self.cells
            .get(cell.row as usize)
            .and_then(|row| row.get(cell.column as usize))
    }
}

impl GridModel for BomSheetModel {
    fn rows(&self) -> &LineIndex {
        &self.rows
    }

    fn columns(&self) -> &LineIndex {
        &self.columns
    }

    fn frozen(&self) -> (u32, u32) {
        (1, 1)
    }

    fn merges(&self) -> &[CellRange<u32>] {
        &self.merges
    }

    fn last_used(&self) -> CellAt<u32> {
        let rows = self.cells.len() as u32;
        let cols = BOM_COLUMNS.len() as u32;
        CellAt::new(rows.saturating_sub(1), cols.saturating_sub(1))
    }

    fn data_edge(&self, from: CellAt<u32>, direction: CellDirection) -> CellAt<u32> {
        let last = self.last_used();
        match direction {
            CellDirection::Up => CellAt::new(1.min(last.row), from.column),
            CellDirection::Down => CellAt::new(last.row, from.column),
            CellDirection::Left => CellAt::new(from.row, 0),
            CellDirection::Right => CellAt::new(from.row, last.column),
            _ => from,
        }
    }

    fn paint_cell(&self, ui: &mut PaintUi<'_>, rect: Rect, cell: CellAt<u32>, zoom: f32) {
        let draw = ui.draw();
        let header = cell.row == 0;
        if header {
            draw.surface(rect, SurfaceKind::Chrome, Corners::None);
        }
        let Some((text, number)) = self.cell(cell).filter(|(t, _)| !t.is_empty()) else {
            return;
        };
        let inner = rect.shrink2(vec2(self.pad * zoom, 0.0));
        let run = TextRun::new(text.as_str())
            .role(if header || cell.column == 0 {
                TypeRole::BodyStrong
            } else {
                TypeRole::Body
            })
            .elide();
        if *number {
            let layout = draw.layout(&run, inner.width());
            let size = layout.size();
            draw.galley(
                pos2(inner.right() - size.x, inner.center().y - size.y / 2.0),
                &layout,
            );
        } else {
            draw.text(inner, &run);
        }
    }

    fn cell_text(&self, cell: CellAt<u32>) -> String {
        self.cell(cell).map(|(t, _)| t.clone()).unwrap_or_default()
    }
}

struct BomRowView {
    refdes: String,
    block_name: String,
    value: String,
    footprint: String,
    lcsc: String,
    tayda: String,
    dnp: bool,
    silkscreen: String,
    erc_summary: String,
    has_missing_footprint: bool,
    has_missing_lcsc: bool,
    has_erc: bool,
}

fn filtered_sorted_rows(
    circuit: &Circuit,
    erc: &[ErcDiagnostic],
    sort_col: Option<usize>,
    sort_asc: bool,
) -> Vec<BomRowView> {
    let query = circuit.workbench.filter_text.trim().to_ascii_lowercase();
    let mut rows: Vec<BomRowView> = circuit
        .components
        .iter()
        .filter(|comp| {
            if let Some(block_filter) = circuit.workbench.filter_block.as_deref()
                && comp.block_id != block_filter
            {
                return false;
            }
            let comp_erc: Vec<&ErcDiagnostic> = erc
                .iter()
                .filter(|d| d.component_ref.as_deref() == Some(comp.refdes.as_str()))
                .collect();
            if circuit.workbench.filter_erc_only && comp_erc.is_empty() {
                return false;
            }
            if !query.is_empty() {
                let hay = format!(
                    "{} {} {} {} {} {} {}",
                    comp.refdes,
                    comp.description,
                    comp.bom.value,
                    comp.bom.footprint,
                    comp.bom.lcsc,
                    comp.bom.tayda,
                    comp.bom.silkscreen_label
                )
                .to_ascii_lowercase();
                if !hay.contains(&query) {
                    return false;
                }
            }
            true
        })
        .map(|comp| {
            let block_name = circuit
                .blocks
                .iter()
                .find(|b| b.id == comp.block_id)
                .map(|b| b.name.clone())
                .unwrap_or_else(|| comp.block_id.clone());
            let comp_erc: Vec<&ErcDiagnostic> = erc
                .iter()
                .filter(|d| d.component_ref.as_deref() == Some(comp.refdes.as_str()))
                .collect();
            let erc_summary = if comp_erc.is_empty() {
                "OK".into()
            } else {
                let codes: Vec<&str> = comp_erc.iter().map(|d| d.code.as_str()).collect();
                let prefix = if comp_erc.iter().any(|d| d.severity == ErcSeverity::Error) {
                    "ERR"
                } else {
                    "WARN"
                };
                format!("{prefix}: {}", codes.join(", "))
            };
            BomRowView {
                refdes: comp.refdes.clone(),
                block_name,
                value: comp.bom.value.clone(),
                footprint: comp.bom.footprint.clone(),
                lcsc: comp.bom.lcsc.clone(),
                tayda: comp.bom.tayda.clone(),
                dnp: comp.bom.dnp,
                silkscreen: comp.bom.silkscreen_label.clone(),
                erc_summary,
                has_missing_footprint: !comp.bom.dnp && comp.bom.footprint.trim().is_empty(),
                has_missing_lcsc: !comp.bom.dnp && comp.bom.lcsc.trim().is_empty(),
                has_erc: !comp_erc.is_empty(),
            }
        })
        .collect();

    if let Some(col) = sort_col {
        rows.sort_by(|a, b| {
            let ord = match col {
                0 => a.refdes.cmp(&b.refdes),
                1 => a.block_name.cmp(&b.block_name),
                2 => a.value.cmp(&b.value),
                3 => a.footprint.cmp(&b.footprint),
                4 => a.lcsc.cmp(&b.lcsc),
                5 => a.tayda.cmp(&b.tayda),
                6 => a.dnp.cmp(&b.dnp),
                7 => a.silkscreen.cmp(&b.silkscreen),
                8 => b.has_erc.cmp(&a.has_erc).then_with(|| a.erc_summary.cmp(&b.erc_summary)),
                _ => a.refdes.cmp(&b.refdes),
            };
            if sort_asc { ord } else { ord.reverse() }
        });
    }

    rows
}

pub fn show_bom_grid(
    ui: &mut Ui,
    circuit: &mut Circuit,
    erc: &[ErcDiagnostic],
    state: &mut BomGridState,
    pass_salt: u32,
) {
    let rows = filtered_sorted_rows(circuit, erc, state.sort_col, state.sort_asc);

    // Sync active row from CLI / external selection if the grid's active row doesn't match.
    if let Some(sel_ref) = circuit.workbench.selected_component.as_deref()
        && let Some(idx) = rows.iter().position(|r| r.refdes == sel_ref)
    {
        let target_row = (idx + 1) as u32;
        let active = state.grid.selection.active().copied();
        if active.map(|c| c.row) != Some(target_row) {
            let col = active.map_or(0, |c| c.column);
            state.grid.selection = CellSelection::cell(CellAt::new(target_row, col));
        }
    }

    let model = BomSheetModel::build(ui, &rows);

    let filters: Vec<ColumnFilter> = (0..BOM_COLUMNS.len() as u32)
        .map(|col| {
            let sort = if state.sort_col == Some(col as usize) {
                Some(if state.sort_asc {
                    ColumnSort::ascending(ColumnKey::index(col))
                } else {
                    ColumnSort::descending(ColumnKey::index(col))
                })
            } else {
                None
            };
            let is_filtered = (col == 1 && circuit.workbench.filter_block.is_some())
                || (col == 8 && circuit.workbench.filter_erc_only);
            ColumnFilter::new(CellAt::new(0, col))
                .filtered(is_filtered)
                .sort(sort)
        })
        .collect();

    // Surface the first missing-footprint or missing-LCSC cell as a native `craft-table` ErrorTag!
    let mut problem_target: Option<(CellAt<u32>, String, String, &'static [Label], &'static str)> =
        None;
    for (idx, row) in rows.iter().enumerate() {
        let r = (idx + 1) as u32;
        if row.has_missing_lcsc {
            problem_target = Some((
                CellAt::new(r, 4),
                row.refdes.clone(),
                format!("ERC-003: {} missing LCSC code", row.refdes),
                FIXES_LCSC.as_slice(),
                "lcsc",
            ));
            break;
        }
        if row.has_missing_footprint {
            problem_target = Some((
                CellAt::new(r, 3),
                row.refdes.clone(),
                format!("ERC-002: {} missing Footprint", row.refdes),
                FIXES_FOOTPRINT.as_slice(),
                "footprint",
            ));
            break;
        }
    }

    let full_rect = ui.available_rect_before_wrap();
    let footer_h = 26.0;
    let grid_rect = Rect::from_min_max(
        full_rect.min,
        pos2(full_rect.max.x, (full_rect.max.y - footer_h).max(full_rect.min.y + 80.0)),
    );
    let footer_rect = Rect::from_min_max(pos2(full_rect.min.x, grid_rect.max.y), full_rect.max);

    let out = ui.scope_builder(egui::UiBuilder::new().max_rect(grid_rect), |ui| {
        let mut grid = CellGrid::new("BOM Spreadsheet", &model, &mut state.grid)
            .column_edges(ColumnEdges::Cells)
            .filters(&filters);
        if let Some((cell, _, title, fixes, _)) = problem_target.as_ref() {
            grid = grid.error_tag(CellProblem::new(*cell, title.clone(), *fixes));
        }
        grid.show_sheet(ui)
    }).inner;

    // Handle column sort toggle from FilterButton click.
    if let Some((cell, FilterButtonEvent::Open)) = out.filter {
        let col = cell.column as usize;
        if state.sort_col == Some(col) {
            state.sort_asc = !state.sort_asc;
        } else {
            state.sort_col = Some(col);
            state.sort_asc = true;
        }
        state.last_status = format!(
            "Sorted BOM by '{}' ({})",
            BOM_COLUMNS[col],
            if state.sort_asc { "ascending" } else { "descending" }
        );
    }

    // Handle native ErrorTag quick-fix selection!
    if let Some(fix_idx) = out.fix
        && let Some((_, refdes, _, _, kind)) = problem_target
        && let Some(comp) = circuit.component_mut(&refdes)
    {
        match (kind, fix_idx) {
            ("lcsc", 0) => {
                comp.bom.lcsc = "C85097".into();
                state.last_status = format!("ErrorTag quick-fix: set {refdes} LCSC = C85097");
            }
            ("footprint", 0) => {
                comp.bom.footprint =
                    "Potentiometer_THT:Potentiometer_Alpha_RD901F-40-00D_Single_Vertical".into();
                state.last_status =
                    format!("ErrorTag quick-fix: set {refdes} Footprint = Alpha 9mm Vertical");
            }
            (_, 1) => {
                comp.bom.dnp = true;
                state.last_status = format!("ErrorTag quick-fix: marked {refdes} as DNP");
            }
            _ => {}
        }
    }

    // Handle inline cell edit commits directly into `Circuit::components`.
    if let Some(edit) = out.committed {
        let row_idx = edit.cell.row.saturating_sub(1) as usize;
        if edit.cell.row > 0
            && let Some(row) = rows.get(row_idx)
            && let Some(comp) = circuit.component_mut(&row.refdes)
        {
            apply_bom_cell_edit(comp, edit.cell.column, &edit.text);
            state.last_status = format!(
                "Edited {}.{} = '{}'",
                row.refdes,
                BOM_COLUMNS
                    .get(edit.cell.column as usize)
                    .copied()
                    .unwrap_or("?"),
                edit.text
            );
        }
    }

    // Propagate active row selection back to `circuit.workbench.selected_component` & `selected_unit`.
    if let Some(active_cell) = state.grid.selection.active().copied()
        && active_cell.row > 0
        && let Some(row) = rows.get((active_cell.row - 1) as usize)
    {
        if circuit.workbench.selected_component.as_deref() != Some(row.refdes.as_str()) {
            circuit.workbench.selected_component = Some(row.refdes.clone());
            if let Some(unit) = circuit.units.iter().find(|u| u.component_ref == row.refdes) {
                circuit.selected_unit = Some(unit.id.clone());
            }
        }
    }

    // Compact BOM stats & status footer.
    ui.scope_builder(egui::UiBuilder::new().max_rect(footer_rect), |ui| {
        ui.push_id(("bom_footer", pass_salt), |ui| {
            ui.horizontal_centered(|ui| {
                let clean = rows.iter().filter(|r| !r.has_erc).count();
                ui.label(
                    egui::RichText::new(format!(
                        "Showing {} / {} Components ({} clean, {} with ERC)",
                        rows.len(),
                        circuit.components.len(),
                        clean,
                        rows.len().saturating_sub(clean),
                    ))
                    .small()
                    .strong(),
                );
                ui.separator();
                ui.label(
                    egui::RichText::new(&state.last_status)
                        .small()
                        .color(egui::Color32::from_rgb(175, 185, 200)),
                );
            });
        });
    });
}

fn apply_bom_cell_edit(comp: &mut Component, column: u32, text: &str) {
    let val = text.trim();
    match column {
        2 => comp.bom.value = val.to_owned(),
        3 => comp.bom.footprint = val.to_owned(),
        4 => comp.bom.lcsc = val.to_owned(),
        5 => comp.bom.tayda = val.to_owned(),
        6 => {
            comp.bom.dnp = matches!(
                val.to_ascii_lowercase().as_str(),
                "yes" | "true" | "1" | "dnp" | "y"
            );
        }
        7 => comp.bom.silkscreen_label = val.to_owned(),
        _ => {}
    }
}
