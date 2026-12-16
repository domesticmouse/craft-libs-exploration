use crate::layers_bridge::{SchematicLayerKey, SchematicLayerTree, apply_layer_events};
use circuit_core::model::{Circuit, ErcSeverity, ReviewMessage};
use craft_layers::ui::panel::LayersPanel;
use craft_ui::contract::Tracked;
use egui::{Color32, RichText, ScrollArea, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InspectorTab {
    Inspector,
    Layers,
    ErcAndReview,
    NetlistStub,
}

pub struct InspectorState {
    pub tab: InspectorTab,
    pub active_layer: Option<SchematicLayerKey>,
    pub tracked_layers: Tracked<SchematicLayerTree>,
    pub reply_draft: String,
}

impl InspectorState {
    pub fn new(circuit: &Circuit) -> Self {
        let tree = SchematicLayerTree::from_circuit(circuit, None);
        Self {
            tab: InspectorTab::Inspector,
            active_layer: None,
            tracked_layers: Tracked::new(tree),
            reply_draft: String::new(),
        }
    }

    pub fn sync_layers(&mut self, circuit: &Circuit) {
        let next = SchematicLayerTree::from_circuit(circuit, self.active_layer);
        if *self.tracked_layers != next {
            self.tracked_layers.edit(|tree| *tree = next);
        }
    }
}

pub fn show_inspector_panel(ui: &mut Ui, circuit: &mut Circuit, state: &mut InspectorState) {
    state.sync_layers(circuit);

    ui.horizontal_wrapped(|ui| {
        ui.selectable_value(&mut state.tab, InspectorTab::Inspector, "Inspector");
        ui.selectable_value(&mut state.tab, InspectorTab::Layers, "Layers");
        let erc_count = circuit.run_erc().len();
        let review_open = circuit.review_pins.iter().filter(|p| !p.resolved).count();
        ui.selectable_value(
            &mut state.tab,
            InspectorTab::ErcAndReview,
            format!("ERC ({erc_count}) / Pins ({review_open})"),
        );
        ui.selectable_value(&mut state.tab, InspectorTab::NetlistStub, ".net");
    });
    ui.separator();

    match state.tab {
        InspectorTab::Inspector => show_component_inspector(ui, circuit),
        InspectorTab::Layers => show_layers_tab(ui, circuit, state),
        InspectorTab::ErcAndReview => show_erc_and_review(ui, circuit, state),
        InspectorTab::NetlistStub => show_netlist_stub(ui, circuit),
    }
}

fn show_component_inspector(ui: &mut Ui, circuit: &mut Circuit) {
    ScrollArea::vertical().show(ui, |ui| {
        let Some(selected_id) = circuit.selected_unit.clone() else {
            ui.label("Click any Component Unit on the Schematic to inspect its BOM Metadata and Pins.");
            return;
        };
        let Some(unit) = circuit.unit(&selected_id).cloned() else {
            ui.label(format!("Unit '{selected_id}' not found."));
            return;
        };

        ui.heading(format!("Unit {} ({})", unit.unit_label, unit.component_ref));
        ui.label(
            RichText::new(format!("Position: ({:.0}, {:.0})  |  Block: {}", unit.x, unit.y, unit.block_id))
                .small()
                .weak(),
        );
        ui.add_space(6.0);

        if let Some(comp) = circuit.component_mut(&unit.component_ref) {
            ui.label(RichText::new(&comp.description).italics());
            ui.add_space(6.0);
            ui.label(RichText::new("BOM Metadata").strong());
            egui::Grid::new("bom_grid").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                ui.label("Value:");
                ui.text_edit_singleline(&mut comp.bom.value);
                ui.end_row();

                ui.label("Footprint:");
                ui.text_edit_singleline(&mut comp.bom.footprint);
                ui.end_row();

                ui.label("LCSC #:");
                ui.text_edit_singleline(&mut comp.bom.lcsc);
                ui.end_row();

                ui.label("MPN:");
                ui.text_edit_singleline(&mut comp.bom.mpn);
                ui.end_row();

                ui.label("Silkscreen:");
                ui.text_edit_singleline(&mut comp.bom.silkscreen_label);
                ui.end_row();

                ui.label("DNP:");
                ui.checkbox(&mut comp.bom.dnp, "Do Not Populate");
                ui.end_row();
            });
        }

        ui.add_space(10.0);
        ui.label(RichText::new("Pins (click Net to highlight)").strong());
        let net_names: Vec<String> = circuit.nets.iter().map(|n| n.name.clone()).collect();
        let mut connect_action: Option<(String, String)> = None;
        let mut highlight_action: Option<String> = None;

        for pin in &unit.pins {
            ui.horizontal(|ui| {
                ui.monospace(format!("#{:<2} {:<6}", pin.number, pin.name));
                match &pin.net {
                    Some(net) => {
                        let active = circuit.highlighted_net.as_deref() == Some(net.as_str());
                        if ui.selectable_label(active, net).clicked() {
                            highlight_action = Some(net.clone());
                        }
                    }
                    None => {
                        ui.colored_label(Color32::from_rgb(239, 83, 80), "UNCONNECTED");
                        egui::ComboBox::from_id_salt(("connect", &unit.id, &pin.number))
                            .selected_text("Connect...")
                            .show_ui(ui, |ui| {
                                for n in &net_names {
                                    if ui.selectable_label(false, n).clicked() {
                                        connect_action = Some((pin.number.clone(), n.clone()));
                                    }
                                }
                            });
                    }
                }
            });
        }

        if let Some(net) = highlight_action {
            circuit.highlighted_net = Some(net);
        }
        if let Some((pin_no, net)) = connect_action {
            if let Some(u) = circuit.unit_mut(&selected_id)
                && let Some(p) = u.pins.iter_mut().find(|p| p.number == pin_no)
            {
                p.net = Some(net.clone());
                circuit.highlighted_net = Some(net);
            }
        }

        ui.add_space(12.0);
        ui.label(RichText::new("Nets in Circuit").strong());
        ui.horizontal_wrapped(|ui| {
            for net in &circuit.nets {
                let is_hl = circuit.highlighted_net.as_deref() == Some(net.name.as_str());
                if ui.selectable_label(is_hl, &net.name).clicked() {
                    circuit.highlighted_net = if is_hl { None } else { Some(net.name.clone()) };
                }
            }
        });
    });
}

fn show_layers_tab(ui: &mut Ui, circuit: &mut Circuit, state: &mut InspectorState) {
    ui.label(
        RichText::new("Powered by craft-layers (LayersPanel). Click eye to toggle, Alt-click eye to solo.")
            .small()
            .weak(),
    );
    ui.add_space(4.0);
    let out = LayersPanel::new(&state.tracked_layers)
        .blend_rows(false)
        .filter_bar(false)
        .lock_column(false)
        .show(ui);
    if apply_layer_events(circuit, &mut state.active_layer, out.events) {
        state.sync_layers(circuit);
    }
}

fn show_erc_and_review(ui: &mut Ui, circuit: &mut Circuit, state: &mut InspectorState) {
    ScrollArea::vertical().show(ui, |ui| {
        let diagnostics = circuit.run_erc();
        ui.label(RichText::new(format!("Live ERC ({} findings)", diagnostics.len())).strong());
        if diagnostics.is_empty() {
            ui.colored_label(Color32::from_rgb(129, 199, 132), "All ERC checks passing.");
        } else {
            for diag in &diagnostics {
                let color = match diag.severity {
                    ErcSeverity::Error => Color32::from_rgb(239, 83, 80),
                    ErcSeverity::Warning => Color32::from_rgb(255, 193, 7),
                };
                ui.group(|ui| {
                    ui.colored_label(color, format!("[{}] {}", diag.code, diag.message));
                    if let Some(ref uid) = diag.unit_id {
                        if ui.small_button(format!("Focus {uid}")).clicked() {
                            circuit.selected_unit = Some(uid.clone());
                            state.tab = InspectorTab::Inspector;
                        }
                    }
                });
            }
        }

        ui.add_space(10.0);
        ui.separator();
        ui.label(RichText::new(format!("Review Pins ({})", circuit.review_pins.len())).strong());

        let open_id = circuit.open_review_pin;
        let mut toggle_resolve: Option<(u64, bool)> = None;
        let mut focus_pin: Option<(u64, Option<String>)> = None;

        for pin in &circuit.review_pins {
            let is_open = open_id == Some(pin.id);
            ui.group(|ui| {
                ui.horizontal(|ui| {
                    let status = if pin.resolved { "[Resolved]" } else { "[Open]" };
                    let title = format!("#{} {} {status}", pin.id, pin.author);
                    if ui.selectable_label(is_open, title).clicked() {
                        focus_pin = Some((pin.id, pin.target_ref.clone()));
                    }
                    if ui
                        .small_button(if pin.resolved { "Reopen" } else { "Resolve" })
                        .clicked()
                    {
                        toggle_resolve = Some((pin.id, !pin.resolved));
                    }
                });
                for msg in &pin.messages {
                    ui.label(format!("{}: {}", msg.author, msg.text));
                }
            });
        }

        if let Some((id, target)) = focus_pin {
            circuit.open_review_pin = Some(id);
            if let Some(t) = target {
                circuit.selected_unit = Some(t);
            }
        }
        if let Some((id, resolved)) = toggle_resolve {
            if let Some(p) = circuit.review_pins.iter_mut().find(|p| p.id == id) {
                p.resolved = resolved;
                p.unread = false;
            }
        }

        if let Some(open_id) = circuit.open_review_pin {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut state.reply_draft);
                if ui.button("Reply").clicked() && !state.reply_draft.trim().is_empty() {
                    let text = std::mem::take(&mut state.reply_draft);
                    if let Some(p) = circuit.review_pins.iter_mut().find(|p| p.id == open_id) {
                        p.messages.push(ReviewMessage {
                            author: "Brett".into(),
                            text,
                        });
                    }
                }
            });
        }
    });
}

fn show_netlist_stub(ui: &mut Ui, circuit: &Circuit) {
    ui.label(RichText::new("Stub KiCad 10 .net S-expression Preview").strong());
    let text = circuit.render_stub_netlist();
    ScrollArea::both().show(ui, |ui| {
        ui.monospace(text);
    });
}
