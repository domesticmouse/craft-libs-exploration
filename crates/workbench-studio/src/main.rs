// THROWAWAY PROTOTYPE — Ticket #7: Structured Netlist, BOM & ERC Workbench
// Lives on branch `prototype/structured-workbench`; do not merge to `main`.

mod bom_grid;
mod catalog_bin;
mod nets_table;
mod schematic_preview;

use bom_grid::{BomGridState, show_bom_grid};
use catalog_bin::{CatalogBinState, show_catalog_bin};
use circuit_core::commands::dispatch_command;
use circuit_core::fixture::envelope_follower_fixture;
use circuit_core::model::{Circuit, ErcDiagnostic, ErcSeverity};
use circuit_core::{ControlEndpoint, remove_control_endpoint, write_control_endpoint};
use craft_automation::control::{ControlChannel, Reply};
use craft_automation::server::{Listening, ServeOptions, serve_with};
use craft_behavior::Axis;
use craft_behavior::dock::{Layout, Node, SplitSize};
use craft_behavior::placement::Defaults;
use craft_ui::contract::{Bind, ShowContainer as _, SizeLimits};
use craft_ui::docking::tree::FrameRules;
use craft_ui::docking::{DockGroup, PanelKey, PanelTitle, SplitArea, SplitFramesCx as _, Titles};
use craft_ui::runtime::env::{RootEnv, WindowKey};
use craft_ui::runtime::frame::FrameInput;
use craft_ui::runtime::windows::WindowHost;
use craft_ui::shell::AppShell;
use craft_ui::shell::app::{AppSpec, ShellApp};
use craft_ui::shell::embed::CloseDecision;
use egui::{Color32, RichText, Ui, Vec2};
use nets_table::{NetsTableState, show_nets_table};
use schematic_preview::show_schematic_preview;
use std::net::{SocketAddr, TcpListener};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum DockPane {
    Blocks,
    Bom,
    Nets,
    Netlist,
    Schematic,
    Catalog,
    Erc,
}

impl DockPane {
    fn key(self) -> PanelKey {
        PanelKey::of(&self)
    }

    fn title(self, circuit: &Circuit, erc_count: usize) -> PanelTitle {
        match self {
            DockPane::Blocks => PanelTitle::new(self.key(), "Blocks & Filters")
                .count(Some(circuit.blocks.len())),
            DockPane::Bom => PanelTitle::new(self.key(), "BOM & Components")
                .count(Some(circuit.components.len())),
            DockPane::Nets => PanelTitle::new(self.key(), "Nets & Pins")
                .count(Some(circuit.nets.len())),
            DockPane::Netlist => PanelTitle::new(self.key(), "KiCad .net Preview"),
            DockPane::Schematic => PanelTitle::new(self.key(), "Schematic Preview"),
            DockPane::Catalog => PanelTitle::new(self.key(), "Part Catalog"),
            DockPane::Erc => PanelTitle::new(self.key(), "ERC & Inspector")
                .count(Some(erc_count)),
        }
    }
}

fn default_dock_layout() -> Layout<DockPane> {
    let left = Node::tabs(vec![DockPane::Blocks], 0);
    let center = Node::tabs(vec![DockPane::Bom, DockPane::Nets, DockPane::Netlist], 0);
    let right_top = Node::tabs(vec![DockPane::Schematic, DockPane::Catalog], 0);
    let right_bottom = Node::tabs(vec![DockPane::Erc], 0);
    let right = Node::split(Axis::Y, SplitSize::Ratio(0.56), right_top, right_bottom);
    let center_right = Node::split(Axis::X, SplitSize::Ratio(0.60), center, right);
    let root = Node::split(Axis::X, SplitSize::FixedFirst(220.0), left, center_right);
    Layout::new(Some(root), Vec::new())
}

struct WorkbenchApp {
    env: RootEnv,
    circuit: Circuit,
    dock_layout: Layout<DockPane>,
    dock_revision: u128,
    bom_state: BomGridState,
    nets_state: NetsTableState,
    catalog_state: CatalogBinState,
    control_channel: Option<ControlChannel>,
    _listening: Option<Listening>,
    control_addr: Option<SocketAddr>,
    last_cli_banner: String,
    pane_passes: std::collections::HashMap<DockPane, (u64, u32)>,
}

impl WorkbenchApp {
    fn new(ctx: &egui::Context) -> Self {
        let mut env = RootEnv::default();
        env.mode = craft_theme::Mode::Dark.into();

        let (control_channel, listening, control_addr) = start_control_server(ctx);

        Self {
            env,
            circuit: envelope_follower_fixture(),
            dock_layout: default_dock_layout(),
            dock_revision: 1,
            bom_state: BomGridState::default(),
            nets_state: NetsTableState::default(),
            catalog_state: CatalogBinState::default(),
            control_channel,
            _listening: listening,
            control_addr,
            last_cli_banner: "Ready — run `workbench-cli circuit.summary` in a terminal".into(),
            pane_passes: std::collections::HashMap::new(),
        }
    }

    /// Returns a stable per-frame pass index (0 on first pass of a frame, 1 on second pass, etc.)
    /// so raw egui widgets inside `DockGroup` never clash during `SplitArea`/`DockGroup` measure+paint passes
    /// while keeping stable IDs across frames for scrolling and clicks.
    fn next_pane_pass(&mut self, ctx: &egui::Context, pane: DockPane) -> u32 {
        let frame_nr = ctx.cumulative_frame_nr();
        let entry = self.pane_passes.entry(pane).or_insert((u64::MAX, 0));
        if entry.0 == frame_nr {
            entry.1 += 1;
        } else {
            entry.0 = frame_nr;
            entry.1 = 0;
        }
        entry.1
    }

    fn active_center_pane(&self) -> DockPane {
        match self.circuit.workbench.active_center_tab.as_str() {
            "nets" => DockPane::Nets,
            "netlist" => DockPane::Netlist,
            _ => DockPane::Bom,
        }
    }

    fn active_right_pane(&self) -> DockPane {
        match self.circuit.workbench.active_right_tab.as_str() {
            "catalog" => DockPane::Catalog,
            _ => DockPane::Schematic,
        }
    }

    fn show_blocks_pane(&mut self, ui: &mut Ui, erc: &[ErcDiagnostic], pass_salt: u32) {
        egui::ScrollArea::vertical()
            .id_salt(("blocks_scroll", pass_salt))
            .show(ui, |ui| {
                ui.strong("Functional Blocks");
                ui.add_space(4.0);

                let all_selected = self.circuit.workbench.filter_block.is_none();
                if ui
                    .selectable_label(
                        all_selected,
                        format!("All Blocks ({} parts)", self.circuit.components.len()),
                    )
                    .clicked()
                {
                    self.circuit.workbench.filter_block = None;
                }

                let blocks = self.circuit.blocks.clone();
                for block in &blocks {
                    let count = self
                        .circuit
                        .components
                        .iter()
                        .filter(|c| c.block_id == block.id)
                        .count();
                    let block_erc = erc
                        .iter()
                        .filter(|d| {
                            d.component_ref.as_deref().is_some_and(|r| {
                                self.circuit
                                    .components
                                    .iter()
                                    .any(|c| c.refdes == r && c.block_id == block.id)
                            })
                        })
                        .count();
                    let selected =
                        self.circuit.workbench.filter_block.as_deref() == Some(block.id.as_str());
                    let label = if block_erc > 0 {
                        format!("{} ({count}) [!{block_erc}]", block.name)
                    } else {
                        format!("{} ({count})", block.name)
                    };
                    if ui.selectable_label(selected, label).clicked() {
                        self.circuit.workbench.filter_block = Some(block.id.clone());
                    }
                }

                ui.add_space(10.0);
                ui.separator();
                ui.strong("Quick Filters");
                ui.checkbox(
                    &mut self.circuit.workbench.filter_erc_only,
                    "Only Components with ERC faults",
                );
                if ui.button("Clear All Filters").clicked() {
                    self.circuit.workbench.filter_block = None;
                    self.circuit.workbench.filter_text.clear();
                    self.circuit.workbench.filter_erc_only = false;
                }

                ui.add_space(10.0);
                ui.separator();
                ui.strong("Highlight Net");
                ui.add_space(2.0);
                if ui
                    .selectable_label(self.circuit.highlighted_net.is_none(), "(none)")
                    .clicked()
                {
                    self.circuit.highlighted_net = None;
                }
                let nets = self.circuit.nets.clone();
                for net in &nets {
                    let sel = self.circuit.highlighted_net.as_deref() == Some(net.name.as_str());
                    let tag = if net.is_power { "PWR" } else { "SIG" };
                    if ui
                        .selectable_label(sel, format!("[{tag}] {}", net.name))
                        .clicked()
                    {
                        self.circuit.highlighted_net = Some(net.name.clone());
                    }
                }
            });
    }

    fn show_erc_inspector_pane(&mut self, ui: &mut Ui, erc: &[ErcDiagnostic], pass_salt: u32) {
        egui::ScrollArea::vertical()
            .id_salt(("erc_inspector_scroll", pass_salt))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let heading = if erc.is_empty() {
                        RichText::new("ERC: 0 issues — Clean")
                            .color(Color32::from_rgb(110, 215, 140))
                            .strong()
                    } else {
                        RichText::new(format!("ERC Diagnostics ({})", erc.len()))
                            .color(Color32::from_rgb(245, 175, 85))
                            .strong()
                    };
                    ui.label(heading);
                });
                ui.add_space(4.0);

                let mut fix_action: Option<&'static str> = None;
                for diag in erc {
                    let badge_col = match diag.severity {
                        ErcSeverity::Error => Color32::from_rgb(245, 95, 95),
                        ErcSeverity::Warning => Color32::from_rgb(240, 190, 75),
                    };
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&diag.code).color(badge_col).strong().monospace());
                            if ui.small_button("Locate").clicked() {
                                if let Some(r) = &diag.component_ref {
                                    self.circuit.workbench.selected_component = Some(r.clone());
                                }
                                if let Some(u) = &diag.unit_id {
                                    self.circuit.selected_unit = Some(u.clone());
                                }
                            }
                            if diag.code == "ERC-001" && ui.small_button("Fix: Wire ENV_OUT").clicked() {
                                fix_action = Some("erc001");
                            }
                            if diag.code == "ERC-002" && ui.small_button("Fix: Alpha Pot").clicked() {
                                fix_action = Some("erc002");
                            }
                            if diag.code == "ERC-003" && ui.small_button("Fix: C85097").clicked() {
                                fix_action = Some("erc003");
                            }
                        });
                        ui.label(RichText::new(&diag.message).small());
                    });
                }

                match fix_action {
                    Some("erc001") => {
                        if let Some(u) = self.circuit.unit_mut("U1D")
                            && let Some(p) = u.pins.iter_mut().find(|p| p.number == "13")
                        {
                            p.net = Some("ENV_OUT".into());
                            self.circuit.highlighted_net = Some("ENV_OUT".into());
                        }
                    }
                    Some("erc002") => {
                        if let Some(c) = self.circuit.component_mut("RV2") {
                            c.bom.footprint =
                                "Potentiometer_THT:Potentiometer_Alpha_RD901F-40-00D_Single_Vertical"
                                    .into();
                        }
                    }
                    Some("erc003") => {
                        if let Some(c) = self.circuit.component_mut("D1") {
                            c.bom.lcsc = "C85097".into();
                        }
                    }
                    _ => {}
                }

                ui.add_space(8.0);
                ui.separator();

                // Selected Component Inspector
                if let Some(refdes) = self.circuit.workbench.selected_component.clone()
                    && let Some(comp) = self.circuit.component(&refdes).cloned()
                {
                    ui.strong(format!("Inspector: {} ({})", comp.refdes, comp.bom.value));
                    ui.label(
                        RichText::new(&comp.description)
                            .small()
                            .color(Color32::from_rgb(175, 185, 200)),
                    );
                    ui.add_space(4.0);
                    ui.monospace(format!("Footprint: {}", if comp.bom.footprint.is_empty() { "<missing>" } else { &comp.bom.footprint }));
                    ui.monospace(format!("LCSC: {}   Tayda: {}", if comp.bom.lcsc.is_empty() { "<missing>" } else { &comp.bom.lcsc }, comp.bom.tayda));
                    ui.monospace(format!("MPN: {}   Silk: {}", comp.bom.mpn, comp.bom.silkscreen_label));

                    let units: Vec<String> = self
                        .circuit
                        .units
                        .iter()
                        .filter(|u| u.component_ref == refdes)
                        .map(|u| {
                            let pins: Vec<String> = u
                                .pins
                                .iter()
                                .map(|p| {
                                    format!(
                                        "{}:{}={}",
                                        p.number,
                                        p.name,
                                        p.net.as_deref().unwrap_or("NC")
                                    )
                                })
                                .collect();
                            format!("{} [{}]", u.id, pins.join(", "))
                        })
                        .collect();
                    if !units.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Units & Pins:").small().strong());
                        for line in units {
                            ui.label(RichText::new(line).small().monospace());
                        }
                    }
                } else {
                    ui.label("Select a Component row in BOM to inspect.");
                }
            });
    }
}

impl Drop for WorkbenchApp {
    fn drop(&mut self) {
        remove_control_endpoint();
    }
}

impl ShellApp for WorkbenchApp {
    fn frame_input(&mut self) -> FrameInput {
        FrameInput::new(self.env.clone())
    }

    fn logic(&mut self, ctx: &egui::Context) {
        let Some(channel) = self.control_channel.as_mut() else {
            return;
        };
        let mut handled = false;
        while let Some(req) = channel.next_request() {
            let method = req.method.clone();
            let result = dispatch_command(&mut self.circuit, &req.method, &req.params);
            let ok = result.is_ok();
            channel.settle(req, Reply::from_result(result), None, 0.0);
            self.last_cli_banner = format!(
                "CLI live: `{method}` ({})",
                if ok { "ok" } else { "err" }
            );
            handled = true;
        }
        if handled {
            ctx.request_repaint();
        }
    }

    fn close_requested(&mut self) -> CloseDecision {
        remove_control_endpoint();
        CloseDecision::Close
    }

    fn ui(&mut self, ui: &mut Ui) {
        AppShell::new(WindowKey::main())
            .options_bar(
                true,
                |_| None,
                |ui, _, app: &mut Self| {
                    let erc = app.circuit.run_erc();
                    let err_n = erc.iter().filter(|d| d.severity == ErcSeverity::Error).count();
                    let warn_n = erc.iter().filter(|d| d.severity == ErcSeverity::Warning).count();

                    ui.horizontal_centered(|ui| {
                        ui.strong("PROTOTYPE #2: Structured Netlist, BOM & ERC Workbench");
                        ui.separator();

                        let erc_text = format!("ERC: {err_n}E / {warn_n}W");
                        let erc_col = if err_n > 0 {
                            Color32::from_rgb(245, 95, 95)
                        } else if warn_n > 0 {
                            Color32::from_rgb(240, 190, 75)
                        } else {
                            Color32::from_rgb(110, 215, 140)
                        };
                        ui.label(RichText::new(erc_text).color(erc_col).strong());
                        ui.separator();

                        ui.label("Search:");
                        ui.add(
                            egui::TextEdit::singleline(&mut app.circuit.workbench.filter_text)
                                .hint_text("RefDes, value, LCSC, Tayda...")
                                .desired_width(180.0),
                        );

                        if ui.button("Reset Fixture").clicked() {
                            app.circuit = envelope_follower_fixture();
                            app.bom_state = BomGridState::default();
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(addr) = app.control_addr {
                                ui.label(
                                    RichText::new(format!("ControlChannel {addr} • {}", app.last_cli_banner))
                                        .small()
                                        .color(Color32::from_rgb(145, 195, 155)),
                                );
                            }
                        });
                    });
                },
            )
            .body_label("Structured Workbench")
            .body(|ui, _, app: &mut Self| {
                let erc = app.circuit.run_erc();
                let limits = |_: &DockPane| SizeLimits::at_least(Vec2::new(180.0, 140.0));
                let rules = FrameRules::new(&limits);

                let mut layout_copy = app.dock_layout.clone();
                let revision = app.dock_revision;

                let area = SplitArea::new(
                    "WorkbenchDock",
                    Bind::bound(&mut layout_copy),
                    rules,
                    revision,
                )
                .show(ui, |ui, body| {
                    for (anchor, rect) in body.group_frames::<DockPane>() {
                        match anchor {
                            DockPane::Blocks => {
                                let titles = Titles::from_content(vec![
                                    DockPane::Blocks.title(&app.circuit, erc.len()),
                                ]);
                                DockGroup::new(anchor, titles, DockPane::Blocks.key())
                                    .show_at(ui, rect, |ui, _| {
                                        let pass = app.next_pane_pass(ui.ctx(), DockPane::Blocks);
                                        ui.push_id(("blocks_pane", pass), |ui| {
                                            app.show_blocks_pane(ui, &erc, pass);
                                        });
                                    });
                            }
                            DockPane::Bom => {
                                let active = app.active_center_pane();
                                let titles = Titles::from_content(vec![
                                    DockPane::Bom.title(&app.circuit, erc.len()),
                                    DockPane::Nets.title(&app.circuit, erc.len()),
                                    DockPane::Netlist.title(&app.circuit, erc.len()),
                                ]);
                                let out = DockGroup::new(anchor, titles, active.key())
                                    .show_at(ui, rect, |ui, _| {
                                        let pass = app.next_pane_pass(ui.ctx(), active);
                                        match active {
                                            DockPane::Bom => {
                                                show_bom_grid(ui, &mut app.circuit, &erc, &mut app.bom_state, pass);
                                            }
                                            DockPane::Nets => {
                                                show_nets_table(ui, &mut app.circuit, &mut app.nets_state, pass);
                                            }
                                            DockPane::Netlist => {
                                                ui.push_id(("netlist_pane", pass), |ui| {
                                                    let mut text = app.circuit.render_stub_netlist();
                                                    egui::ScrollArea::vertical()
                                                        .id_salt(("netlist_scroll", pass))
                                                        .show(ui, |ui| {
                                                            ui.add(
                                                                egui::TextEdit::multiline(&mut text)
                                                                    .code_editor()
                                                                    .desired_width(f32::INFINITY),
                                                            );
                                                        });
                                                });
                                            }
                                            _ => {}
                                        }
                                    });
                                if let Some(picked) = out.output.picked {
                                    if picked == DockPane::Bom.key() {
                                        app.circuit.workbench.active_center_tab = "bom".into();
                                    } else if picked == DockPane::Nets.key() {
                                        app.circuit.workbench.active_center_tab = "nets".into();
                                    } else if picked == DockPane::Netlist.key() {
                                        app.circuit.workbench.active_center_tab = "netlist".into();
                                    }
                                }
                            }
                            DockPane::Schematic => {
                                let active = app.active_right_pane();
                                let titles = Titles::from_content(vec![
                                    DockPane::Schematic.title(&app.circuit, erc.len()),
                                    DockPane::Catalog.title(&app.circuit, erc.len()),
                                ]);
                                let out = DockGroup::new(anchor, titles, active.key())
                                    .show_at(ui, rect, |ui, _| {
                                        let pass = app.next_pane_pass(ui.ctx(), active);
                                        match active {
                                            DockPane::Schematic => {
                                                ui.push_id(("schematic_pane", pass), |ui| {
                                                    show_schematic_preview(ui, &mut app.circuit, &erc);
                                                });
                                            }
                                            DockPane::Catalog => {
                                                show_catalog_bin(ui, &mut app.circuit, &mut app.catalog_state, pass);
                                            }
                                            _ => {}
                                        }
                                    });
                                if let Some(picked) = out.output.picked {
                                    if picked == DockPane::Schematic.key() {
                                        app.circuit.workbench.active_right_tab = "schematic".into();
                                    } else if picked == DockPane::Catalog.key() {
                                        app.circuit.workbench.active_right_tab = "catalog".into();
                                    }
                                }
                            }
                            DockPane::Erc => {
                                let titles = Titles::from_content(vec![
                                    DockPane::Erc.title(&app.circuit, erc.len()),
                                ]);
                                DockGroup::new(anchor, titles, DockPane::Erc.key())
                                    .show_at(ui, rect, |ui, _| {
                                        let pass = app.next_pane_pass(ui.ctx(), DockPane::Erc);
                                        ui.push_id(("erc_pane", pass), |ui| {
                                            app.show_erc_inspector_pane(ui, &erc, pass);
                                        });
                                    });
                            }
                            _ => {}
                        }
                    }
                });

                if layout_copy != app.dock_layout {
                    app.dock_layout = layout_copy;
                    app.dock_revision = app.dock_revision.wrapping_add(1);
                }
                if area.output.reset.is_some() {
                    app.dock_layout = default_dock_layout();
                    app.dock_revision = app.dock_revision.wrapping_add(1);
                }
            })
            .show(ui, self);
    }
}

fn start_control_server(
    ctx: &egui::Context,
) -> (Option<ControlChannel>, Option<Listening>, Option<SocketAddr>) {
    let Ok(listener) = TcpListener::bind(("127.0.0.1", 0)) else {
        return (None, None, None);
    };
    let token = generate_token();
    let host = WindowHost::of(ctx);
    let Ok((rx, listening)) = serve_with(listener, token.clone(), host, ServeOptions::default())
    else {
        return (None, None, None);
    };
    let addr = listening.addr;
    let _ = write_control_endpoint(&ControlEndpoint {
        addr,
        token,
        pid: std::process::id(),
    });
    (Some(ControlChannel::new(rx)), Some(listening), Some(addr))
}

fn generate_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u128;
    format!("{:032x}{:032x}", nanos ^ (pid << 64), nanos.wrapping_mul(0x9E37_79B9_7F4A_7C15))
}

fn main() {
    let spec = AppSpec::new(
        "craft-workbench-proto",
        "Structured Netlist, BOM & ERC Workbench (Prototype #2)",
        Defaults::new([1480.0, 920.0], [1040.0, 680.0]),
    );
    craft_ui::shell::app::run(spec, WorkbenchApp::new).expect("run workbench-studio");
}
