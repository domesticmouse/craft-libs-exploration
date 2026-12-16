use circuit_core::catalog::{CatalogCategory, CatalogEntry, default_catalog};
use circuit_core::model::Circuit;
use craft_behavior::{ColumnKey, ColumnWidth, IconId, Selection};
use craft_browse::ui::bin::{BinEntry, BinItem, BinModel};
use craft_browse::ui::{BinEvent, BinState, MediaBin};
use craft_theme::Srgba;
use craft_ui::contract::{Bind, ColumnSpec};
use craft_ui::list::ThumbSize;
use egui::{Color32, Rect, RichText, Ui, pos2};

const COL_FOOTPRINT: ColumnKey = ColumnKey::new("footprint");
const COL_LCSC: ColumnKey = ColumnKey::new("lcsc");
const COL_TAYDA: ColumnKey = ColumnKey::new("tayda");

pub struct CatalogBinState {
    pub categories: Vec<CatalogCategory>,
    pub entries: Vec<CatalogEntry>,
    pub bin: BinState<u32>,
    pub selection: Selection<u32>,
    pub status: String,
}

impl Default for CatalogBinState {
    fn default() -> Self {
        let (categories, entries) = default_catalog();
        let mut bin = BinState::<u32>::default();
        bin.settings.thumbnails = ThumbSize::Small;
        // Expand Diodes & Connectors by default so BAT54S & Alpha Pot are immediately visible.
        bin.expanded.set(&3, true);
        bin.expanded.set(&4, true);
        Self {
            categories,
            entries,
            bin,
            selection: Selection::single(301),
            status: "Double-click a part (or click Assign) to apply Footprint/LCSC/Tayda to the selected Component.".into(),
        }
    }
}

struct CatalogModel<'a> {
    categories: &'a [CatalogCategory],
    entries: &'a [CatalogEntry],
}

impl BinModel<u32> for CatalogModel<'_> {
    fn children(&self, parent: Option<&u32>, out: &mut Vec<BinEntry<u32>>) {
        match parent {
            None => {
                for cat in self.categories {
                    out.push(BinEntry::Bin(cat.id));
                }
            }
            Some(cat_id) => {
                for entry in self.entries.iter().filter(|e| e.category_id == *cat_id) {
                    out.push(BinEntry::Item(entry.id));
                }
            }
        }
    }

    fn item(&self, key: &u32, item: &mut BinItem) {
        if let Some(cat) = self.categories.iter().find(|c| c.id == *key) {
            item.name = cat.name.clone();
            item.icon = Some(IconId::new("folder"));
            return;
        }
        if let Some(entry) = self.entries.iter().find(|e| e.id == *key) {
            item.name = entry.name.clone();
            item.icon = Some(IconId::new("file"));
            item.duration = Some(if !entry.lcsc.is_empty() {
                entry.lcsc.clone()
            } else {
                entry.tayda.clone()
            });
            item.label_color = Some(match entry.category_id {
                1 => Srgba::rgb(0.45, 0.72, 0.90),
                2 => Srgba::rgb(0.76, 0.52, 0.88),
                3 => Srgba::rgb(0.92, 0.65, 0.35),
                _ => Srgba::rgb(0.45, 0.82, 0.58),
            });
        }
    }

    fn cell(&self, key: &u32, column: &ColumnKey) -> String {
        let Some(entry) = self.entries.iter().find(|e| e.id == *key) else {
            return String::new();
        };
        if *column == COL_FOOTPRINT {
            entry.footprint.clone()
        } else if *column == COL_LCSC {
            entry.lcsc.clone()
        } else if *column == COL_TAYDA {
            entry.tayda.clone()
        } else {
            String::new()
        }
    }

    fn is_bin(&self, key: &u32) -> bool {
        self.categories.iter().any(|c| c.id == *key)
    }

    fn parent(&self, key: &u32) -> Option<u32> {
        self.entries
            .iter()
            .find(|e| e.id == *key)
            .map(|e| e.category_id)
    }

    fn count(&self, bin: &u32) -> usize {
        self.entries.iter().filter(|e| e.category_id == *bin).count()
    }
}

pub fn show_catalog_bin(
    ui: &mut Ui,
    circuit: &mut Circuit,
    state: &mut CatalogBinState,
    pass_salt: u32,
) {
    let full = ui.available_rect_before_wrap();
    let bar_h = 32.0;
    let bar_rect = Rect::from_min_max(full.min, pos2(full.max.x, (full.min.y + bar_h).min(full.max.y)));
    let bin_rect = Rect::from_min_max(pos2(full.min.x, bar_rect.max.y + 4.0), full.max);

    let selected_entry = state
        .selection
        .anchor
        .and_then(|id| state.entries.iter().find(|e| e.id == id))
        .cloned();
    let target_ref = circuit.workbench.selected_component.clone();

    let mut assign_entry: Option<CatalogEntry> = None;

    ui.scope_builder(egui::UiBuilder::new().max_rect(bar_rect), |ui| {
        ui.push_id(("catalog_bar", pass_salt), |ui| {
            ui.horizontal_centered(|ui| {
                let label = match (&selected_entry, &target_ref) {
                    (Some(e), Some(r)) => format!("Assign '{}' → {}", e.name, r),
                    (None, Some(r)) => format!("Select a part to assign to {r}"),
                    _ => "Select a Component in BOM first".into(),
                };
                let enabled = selected_entry.is_some() && target_ref.is_some();
                if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                    assign_entry = selected_entry.clone();
                }
                ui.label(
                    RichText::new(&state.status)
                        .small()
                        .color(Color32::from_rgb(165, 175, 190)),
                );
            });
        });
    });

    let columns = vec![
        ColumnSpec::new(ColumnKey::new("name"), "Part", ColumnWidth::fill(2.0))
            .sortable()
            .resizable(),
        ColumnSpec::new(COL_LCSC, "LCSC", ColumnWidth::Fixed(72.0))
            .sortable()
            .resizable(),
        ColumnSpec::new(COL_TAYDA, "Tayda", ColumnWidth::Fixed(64.0))
            .sortable()
            .resizable(),
        ColumnSpec::new(COL_FOOTPRINT, "Footprint", ColumnWidth::Fixed(180.0)).resizable(),
    ];

    let model = CatalogModel {
        categories: &state.categories,
        entries: &state.entries,
    };

    let out = ui
        .scope_builder(egui::UiBuilder::new().max_rect(bin_rect), |ui| {
            MediaBin::new("Part Catalog", Bind::bound(&mut state.bin), &model)
                .root_label("Eurorack Stub Library")
                .selection(Bind::bound(&mut state.selection))
                .columns(columns)
                .show(ui)
        })
        .inner;

    for event in out.events {
        if let BinEvent::Activate(id) = event
            && let Some(entry) = state.entries.iter().find(|e| e.id == id).cloned()
        {
            assign_entry = Some(entry);
        }
    }

    if let Some(entry) = assign_entry
        && let Some(refdes) = circuit.workbench.selected_component.clone()
        && let Some(comp) = circuit.component_mut(&refdes)
    {
        comp.bom.footprint = entry.footprint.clone();
        if !entry.lcsc.is_empty() {
            comp.bom.lcsc = entry.lcsc.clone();
        }
        if !entry.tayda.is_empty() {
            comp.bom.tayda = entry.tayda.clone();
        }
        comp.bom.mpn = entry.mpn.clone();
        state.status = format!("Assigned {} → {}", entry.name, refdes);
    }
}
