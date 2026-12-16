use circuit_core::model::Circuit;
use craft_behavior::{ColumnKey, ColumnWidth, DisplayOrder, ItemSource, Selection};
use craft_ui::contract::{
    Bind, CollectionEvent, ColumnEvent, ColumnSort, ColumnSpec, ShowCollection as _,
};
use craft_ui::list::ListRow;
use craft_ui::table::{Table, sort_rows};
use egui::{Color32, Rect, RichText, Ui, pos2};
use std::borrow::Cow;

const COL_NAME: ColumnKey = ColumnKey::new("net_name");
const COL_KIND: ColumnKey = ColumnKey::new("net_kind");
const COL_PINS: ColumnKey = ColumnKey::new("net_pins");
const COL_TERMINALS: ColumnKey = ColumnKey::new("net_terminals");
const COL_STATUS: ColumnKey = ColumnKey::new("net_status");

pub struct NetsTableState {
    pub selection: Selection<String>,
    pub sort: Option<ColumnSort>,
    pub widths: Vec<(ColumnKey, f32)>,
}

impl Default for NetsTableState {
    fn default() -> Self {
        Self {
            selection: Selection::single("ENV_OUT".to_owned()),
            sort: Some(ColumnSort::ascending(COL_NAME)),
            widths: Vec::new(),
        }
    }
}

struct NetRow {
    name: String,
    is_power: bool,
    pin_count: usize,
    terminals: String,
    status: String,
}

struct NetRows<'a>(&'a [NetRow]);

impl DisplayOrder<String> for NetRows<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn key(&self, at: usize) -> String {
        self.0[at].name.clone()
    }

    fn index_of(&self, key: &String) -> Option<usize> {
        self.0.iter().position(|r| &r.name == key)
    }

    fn text(&self, at: usize) -> Option<Cow<'_, str>> {
        self.0.get(at).map(|r| Cow::Borrowed(r.name.as_str()))
    }
}

impl ItemSource<String> for NetRows<'_> {}

fn width_of(widths: &[(ColumnKey, f32)], key: &ColumnKey, default: ColumnWidth) -> ColumnWidth {
    widths
        .iter()
        .find(|(k, _)| k == key)
        .map_or(default, |(_, w)| ColumnWidth::Fixed(*w))
}

pub fn show_nets_table(
    ui: &mut Ui,
    circuit: &mut Circuit,
    state: &mut NetsTableState,
    pass_salt: u32,
) {
    // Sync selection from CLI `schematic.highlight_net` if needed.
    if let Some(highlighted) = circuit.highlighted_net.as_deref()
        && state.selection.anchor.as_deref() != Some(highlighted)
    {
        state.selection = Selection::single(highlighted.to_owned());
    }

    let mut rows: Vec<NetRow> = circuit
        .nets
        .iter()
        .map(|net| {
            let pins: Vec<String> = circuit
                .units
                .iter()
                .flat_map(|u| {
                    u.pins.iter().filter_map(move |p| {
                        (p.net.as_deref() == Some(net.name.as_str()))
                            .then(|| format!("{}.{}({})", u.id, p.number, p.name))
                    })
                })
                .collect();
            let status = if !net.is_power && pins.len() < 2 {
                "WARN: <2 pins".into()
            } else {
                "OK".into()
            };
            NetRow {
                name: net.name.clone(),
                is_power: net.is_power,
                pin_count: pins.len(),
                terminals: pins.join(", "),
                status,
            }
        })
        .collect();

    sort_rows(&mut rows, state.sort.as_ref(), |a, b, col| match col {
        c if *c == COL_KIND => a.is_power.cmp(&b.is_power),
        c if *c == COL_PINS => a.pin_count.cmp(&b.pin_count),
        c if *c == COL_TERMINALS => a.terminals.cmp(&b.terminals),
        c if *c == COL_STATUS => a.status.cmp(&b.status),
        _ => a.name.cmp(&b.name),
    });

    let columns = vec![
        ColumnSpec::new(COL_NAME, "Net", width_of(&state.widths, &COL_NAME, ColumnWidth::Fixed(120.0)))
            .sortable()
            .resizable(),
        ColumnSpec::new(COL_KIND, "Kind", width_of(&state.widths, &COL_KIND, ColumnWidth::Fixed(72.0)))
            .sortable()
            .resizable(),
        ColumnSpec::new(COL_PINS, "Pins", width_of(&state.widths, &COL_PINS, ColumnWidth::Fixed(52.0)))
            .numeric()
            .sortable()
            .resizable(),
        ColumnSpec::new(
            COL_TERMINALS,
            "Connected Terminals",
            width_of(&state.widths, &COL_TERMINALS, ColumnWidth::fill(2.0)),
        )
        .resizable(),
        ColumnSpec::new(COL_STATUS, "Status", width_of(&state.widths, &COL_STATUS, ColumnWidth::Fixed(105.0)))
            .sortable()
            .resizable(),
    ];

    let full = ui.available_rect_before_wrap();
    let split_y = full.min.y + (full.height() * 0.56).max(160.0);
    let top_rect = Rect::from_min_max(full.min, pos2(full.max.x, split_y));
    let bottom_rect = Rect::from_min_max(pos2(full.min.x, split_y + 6.0), full.max);

    let out = ui
        .scope_builder(egui::UiBuilder::new().max_rect(top_rect), |ui| {
            Table::<String>::new("Nets", columns)
                .striped(true)
                .sort(state.sort.clone())
                .empty("No nets")
                .selection(Bind::bound(&mut state.selection))
                .show_items(ui, &NetRows(&rows), &mut |key, icx| {
                    let row = rows
                        .iter()
                        .find(|r| r.name == *key)
                        .expect("net row present");
                    ListRow::new(row.name.clone())
                        .cells(icx.cells())
                        .striped(icx.row.striped)
                        .cell(COL_KIND, if row.is_power { "Power" } else { "Signal" })
                        .cell(COL_PINS, row.pin_count.to_string())
                        .cell(COL_TERMINALS, row.terminals.clone())
                        .cell(COL_STATUS, row.status.clone())
                })
        })
        .inner;

    for event in &out.events {
        match event {
            CollectionEvent::Column(ColumnEvent::Sort { key, descending, .. }) => {
                state.sort = Some(if *descending {
                    ColumnSort::descending(key.clone())
                } else {
                    ColumnSort::ascending(key.clone())
                });
            }
            CollectionEvent::Column(ColumnEvent::Resized { key, width, .. }) => {
                match state.widths.iter_mut().find(|(k, _)| k == key) {
                    Some((_, w)) => *w = *width,
                    None => state.widths.push((key.clone(), *width)),
                }
            }
            _ => {}
        }
    }

    if let Some(anchor) = state.selection.anchor.as_ref() {
        circuit.highlighted_net = Some(anchor.clone());
    }

    // Bottom half: Pin connectivity editor for the selected Net + Unconnected Pins section.
    ui.scope_builder(egui::UiBuilder::new().max_rect(bottom_rect), |ui| {
        ui.push_id(("nets_pin_editor", pass_salt), |ui| {
        let net_names: Vec<String> = circuit.nets.iter().map(|n| n.name.clone()).collect();
        let active_net = circuit.highlighted_net.clone().unwrap_or_default();

        ui.horizontal(|ui| {
            ui.strong(format!("Pin Connectivity — Net: {active_net}"));
            ui.label(
                RichText::new("(reassign any Pin's Net inline)")
                    .small()
                    .color(Color32::from_rgb(160, 170, 185)),
            );
        });
        ui.separator();

        egui::ScrollArea::vertical().id_salt("net_pins_scroll").show(ui, |ui| {
            // Unconnected pins first (ERC-001) so they stand out immediately.
            let mut has_unconnected = false;
            for unit in &mut circuit.units {
                for pin in &mut unit.pins {
                    if pin.net.is_none() {
                        has_unconnected = true;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("ERC-001 FLOATING")
                                    .color(Color32::from_rgb(245, 105, 105))
                                    .strong(),
                            );
                            ui.label(format!("{}.{} ({})", unit.id, pin.number, pin.name));
                            egui::ComboBox::from_id_salt(format!(
                                "unconn_{}_{}",
                                unit.id, pin.number
                            ))
                            .selected_text("<unconnected>")
                            .show_ui(ui, |ui| {
                                for net_name in &net_names {
                                    if ui.selectable_label(false, net_name).clicked() {
                                        pin.net = Some(net_name.clone());
                                    }
                                }
                            });
                        });
                    }
                }
            }
            if has_unconnected {
                ui.separator();
            }

            // Connected pins on the selected Net.
            for unit in &mut circuit.units {
                for pin in &mut unit.pins {
                    if pin.net.as_deref() == Some(active_net.as_str()) {
                        ui.horizontal(|ui| {
                            ui.monospace(format!("{:<5} pin {:<2} ({:<6})", unit.id, pin.number, pin.name));
                            let current = pin.net.clone().unwrap_or_else(|| "<none>".into());
                            egui::ComboBox::from_id_salt(format!(
                                "pin_net_{}_{}",
                                unit.id, pin.number
                            ))
                            .selected_text(&current)
                            .show_ui(ui, |ui| {
                                if ui.selectable_label(pin.net.is_none(), "<unconnected>").clicked() {
                                    pin.net = None;
                                }
                                for net_name in &net_names {
                                    let selected = pin.net.as_deref() == Some(net_name.as_str());
                                    if ui.selectable_label(selected, net_name).clicked() {
                                        pin.net = Some(net_name.clone());
                                    }
                                }
                            });
                        });
                    }
                }
            }
        });
        });
    });
}
