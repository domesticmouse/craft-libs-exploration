// THROWAWAY PROTOTYPE — Ticket #8: Circuit-as-Code Live Split-Pane Studio
// Lives on branch `prototype/circuit-as-code-studio`; do not merge to `main`.

mod canvas;
mod source_pane;

use canvas::{CanvasAction, SchematicCanvasState, show_schematic_canvas};
use circuit_core::commands::{
    ControlEndpoint, dispatch_command, remove_control_endpoint, write_control_endpoint,
};
use circuit_core::fixture::DEFAULT_CKT_SOURCE;
use circuit_core::model::{ErcSeverity, SelectionTarget, StudioState};
use circuit_core::parser::{
    render_kicad_netlist, update_part_attr_in_source, update_part_pos_in_source,
};
use circuit_core::{default_circuit_path, load_or_seed_state};
use craft_automation::control::{ControlChannel, Reply};
use craft_automation::server::{Listening, ServeOptions, serve_with};
use craft_behavior::Axis;
use craft_behavior::dock::{Layout, Node, SplitSize};
use craft_behavior::placement::Defaults;
use craft_host::Wake;
use craft_platform::watch::{FileWatch, ReadPolicy};
use craft_ui::canvas::{ViewCommands, ViewRequest};
use craft_ui::contract::{Bind, ShowContainer as _, SizeLimits};
use craft_ui::docking::tree::FrameRules;
use craft_ui::docking::{DockGroup, PanelKey, PanelTitle, SplitArea, SplitFramesCx as _, Titles};
use craft_ui::runtime::env::{RootEnv, WindowKey};
use craft_ui::runtime::frame::FrameInput;
use craft_ui::runtime::windows::WindowHost;
use craft_ui::shell::AppShell;
use craft_ui::shell::app::{AppSpec, ShellApp};
use craft_ui::shell::embed::CloseDecision;
use egui::{Color32, FontId, RichText, ScrollArea, Ui};
use source_pane::{SourcePaneAction, SourcePaneState, show_source_pane};
use std::collections::HashMap;
use std::net::{SocketAddr, TcpListener};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const WATCH_DOC_KEY: u64 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum DockPane {
    Source,
    Netlist,
    Schematic,
    Erc,
    Events,
}

impl DockPane {
    fn key(self) -> PanelKey {
        PanelKey::of(&self)
    }

    fn title(self, state: &StudioState, dirty: bool, event_count: usize) -> PanelTitle {
        match self {
            DockPane::Source => {
                let label = if dirty { "Source (.ckt) *" } else { "Source (.ckt)" };
                PanelTitle::new(self.key(), label)
                    .count(Some(state.source.lines().count()))
            }
            DockPane::Netlist => PanelTitle::new(self.key(), "KiCad .net Preview"),
            DockPane::Schematic => PanelTitle::new(self.key(), "Live Schematic Canvas")
                .count(Some(state.doc.components.len())),
            DockPane::Erc => PanelTitle::new(self.key(), "ERC & Diagnostics")
                .count(Some(state.erc_issues.len() + state.parse_errors.len())),
            DockPane::Events => PanelTitle::new(self.key(), "Sync & Events Log")
                .count(Some(event_count)),
        }
    }
}

fn default_dock_layout() -> Layout<DockPane> {
    let left = Node::tabs(vec![DockPane::Source, DockPane::Netlist], 0);
    let right_top = Node::tabs(vec![DockPane::Schematic], 0);
    let right_bottom = Node::tabs(vec![DockPane::Erc, DockPane::Events], 0);
    let right = Node::split(Axis::Y, SplitSize::Ratio(0.68), right_top, right_bottom);
    let root = Node::split(Axis::X, SplitSize::Ratio(0.42), left, right);
    Layout::new(Some(root), Vec::new())
}

struct SyncEvent {
    elapsed_s: f32,
    kind: &'static str,
    detail: String,
}

struct CodeStudioApp {
    env: RootEnv,
    state: StudioState,
    edit_buffer: String,
    dirty: bool,
    disk_conflict: Option<String>,
    watch: FileWatch<u64>,
    fsevents_reloads: u64,
    dock_layout: Layout<DockPane>,
    dock_revision: u128,
    left_tab: DockPane,
    bottom_tab: DockPane,
    pane_passes: HashMap<DockPane, (u64, u32)>,
    canvas_state: SchematicCanvasState,
    source_state: SourcePaneState,
    control_channel: Option<ControlChannel>,
    _listening: Option<Listening>,
    control_addr: Option<SocketAddr>,
    started_at: Instant,
    event_log: Vec<SyncEvent>,
    sim_toggle: bool,
}

impl CodeStudioApp {
    fn new(ctx: &egui::Context) -> Self {
        let mut env = RootEnv::default();
        env.mode = craft_theme::Mode::Dark.into();

        let file_path = default_circuit_path();
        let state = load_or_seed_state(&file_path).unwrap_or_else(|_| {
            StudioState::from_source(
                file_path.clone(),
                DEFAULT_CKT_SOURCE.to_string(),
                "Fallback Fixture",
            )
        });
        let edit_buffer = state.source.clone();

        // Start FSEvents FileWatch (`craft-platform/watch-events`)
        let wake_ctx = ctx.clone();
        let mut watch = FileWatch::new(Wake::new(move || {
            wake_ctx.request_repaint();
        }))
        .read(ReadPolicy::Whole {
            tail: 0,
            complete: Arc::new(|_| true),
        });
        watch.known_now(WATCH_DOC_KEY, &state.file_path);
        watch.set([(WATCH_DOC_KEY, state.file_path.clone())]);

        // Start loopback ControlChannel (`craft-automation`)
        let (control_channel, listening, control_addr) =
            start_control_channel(ctx, &state.file_path.display().to_string());

        let mut app = Self {
            env,
            state,
            edit_buffer,
            dirty: false,
            disk_conflict: None,
            watch,
            fsevents_reloads: 0,
            dock_layout: default_dock_layout(),
            dock_revision: 1,
            left_tab: DockPane::Source,
            bottom_tab: DockPane::Erc,
            pane_passes: HashMap::new(),
            canvas_state: SchematicCanvasState::default(),
            source_state: SourcePaneState::default(),
            control_channel,
            _listening: listening,
            control_addr,
            started_at: Instant::now(),
            event_log: Vec::new(),
            sim_toggle: false,
        };
        app.log(
            "Startup",
            format!(
                "Watching {} via craft-platform FileWatch (FSEvents)",
                app.state.file_path.display()
            ),
        );
        if let Some(addr) = app.control_addr {
            app.log("Control", format!("ControlChannel listening on {addr}"));
        }
        app
    }

    fn log(&mut self, kind: &'static str, detail: String) {
        self.event_log.push(SyncEvent {
            elapsed_s: self.started_at.elapsed().as_secs_f32(),
            kind,
            detail,
        });
        if self.event_log.len() > 200 {
            self.event_log.remove(0);
        }
    }

    fn next_pane_pass(&mut self, ctx: &egui::Context, pane: DockPane) -> u32 {
        let frame_nr = ctx.cumulative_frame_nr();
        let entry = self.pane_passes.entry(pane).or_insert((u64::MAX, 0));
        if entry.0 == frame_nr {
            entry.1 += 1;
        } else {
            *entry = (frame_nr, 0);
        }
        entry.1
    }

    fn save_buffer_to_disk(&mut self, reason: &str) {
        if let Err(err) = std::fs::write(&self.state.file_path, &self.edit_buffer) {
            self.log("Error", format!("Failed to save: {err}"));
            return;
        }
        self.watch.known_now(WATCH_DOC_KEY, &self.state.file_path);
        self.state.apply_source(self.edit_buffer.clone(), reason);
        self.dirty = false;
        self.disk_conflict = None;
        self.log("Save", format!("{reason} -> wrote {}", self.state.file_path.display()));
    }

    fn commit_canvas_move(&mut self, refdes: &str, x: f32, y: f32) {
        let Some(updated) = update_part_pos_in_source(&self.edit_buffer, refdes, x, y) else {
            return;
        };
        if let Err(err) = std::fs::write(&self.state.file_path, &updated) {
            self.log("Error", format!("Failed to write @pos for {refdes}: {err}"));
            return;
        }
        self.watch.known_now(WATCH_DOC_KEY, &self.state.file_path);
        self.edit_buffer = updated.clone();
        self.state.apply_source(updated, "Canvas Drag Write-Back");
        self.dirty = false;
        self.disk_conflict = None;
        self.log(
            "Canvas→Disk",
            format!("Updated {refdes} @pos({:.0}, {:.0}) in .ckt (known_now suppressed echo)", x, y),
        );
    }

    fn simulate_external_edit(&mut self) {
        // Deliberately write to disk WITHOUT calling `watch.known_now`, simulating Agy or vim editing the file.
        self.sim_toggle = !self.sim_toggle;
        let path = self.state.file_path.clone();
        let current = std::fs::read_to_string(&path).unwrap_or_else(|_| self.edit_buffer.clone());
        let new_fp = if self.sim_toggle {
            "Resistor_SMD:R_0603_1608Metric"
        } else {
            ""
        };
        let next = update_part_attr_in_source(&current, "R8", "fp", new_fp).unwrap_or(current);
        if let Err(err) = std::fs::write(&path, next) {
            self.log("Error", format!("Simulated external edit failed: {err}"));
        } else {
            self.log(
                "SimExternal",
                format!("Wrote R8 fp=\"{new_fp}\" externally — waiting for FSEvents..."),
            );
        }
    }

    fn reset_fixture(&mut self) {
        self.edit_buffer = DEFAULT_CKT_SOURCE.to_string();
        self.save_buffer_to_disk("Reset Fixture");
        self.canvas_state
            .queued
            .push(ViewRequest::Command(ViewCommands::FitOnScreen));
    }

    fn select_by_line(&mut self, line_no: usize) {
        if let Some(c) = self.state.doc.components.iter().find(|c| c.line == line_no) {
            self.state.selection = SelectionTarget::Component(c.refdes.clone());
        } else if let Some(n) = self.state.doc.nets.iter().find(|n| n.line == line_no) {
            self.state.selection = SelectionTarget::Net(n.name.clone());
        } else {
            self.state.selection = SelectionTarget::Line(line_no);
        }
    }
}

impl Drop for CodeStudioApp {
    fn drop(&mut self) {
        remove_control_endpoint();
    }
}

impl ShellApp for CodeStudioApp {
    fn frame_input(&mut self) -> FrameInput {
        FrameInput::new(self.env.clone())
    }

    fn logic(&mut self, ctx: &egui::Context) {
        // 1. Handle Cmd+S / Ctrl+S
        let save_pressed = ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S));
        if save_pressed && self.dirty {
            self.save_buffer_to_disk("In-App Save (⌘S)");
        }

        // 2. Drain craft-platform FileWatch (FSEvents) changes
        self.watch.set([(WATCH_DOC_KEY, self.state.file_path.clone())]);
        let changes = self.watch.take_changes();
        for change in changes {
            let text = change
                .bytes
                .as_deref()
                .and_then(|b| std::str::from_utf8(b).ok().map(str::to_string))
                .or_else(|| std::fs::read_to_string(&change.path).ok());
            if let Some(disk_text) = text {
                if disk_text == self.edit_buffer {
                    continue;
                }
                if self.dirty {
                    self.disk_conflict = Some(disk_text);
                    self.log(
                        "Conflict",
                        "External disk edit arrived while in-app buffer has unsaved edits".to_string(),
                    );
                } else {
                    self.fsevents_reloads += 1;
                    self.edit_buffer = disk_text.clone();
                    self.state.apply_source(disk_text, "FSEvents Live Reload");
                    self.log(
                        "FSEvents",
                        format!(
                            "Reload #{} — {} components, {} ERC issues, {} parse errors",
                            self.fsevents_reloads,
                            self.state.doc.components.len(),
                            self.state.erc_issues.len(),
                            self.state.parse_errors.len()
                        ),
                    );
                }
                ctx.request_repaint();
            }
        }

        // 3. Drain craft-automation ControlChannel requests
        let mut handled = false;
        let mut cli_logs: Vec<String> = Vec::new();
        let mut cli_wrote_disk = false;

        if let Some(channel) = self.control_channel.as_mut() {
            while let Some(req) = channel.next_request() {
                let res = dispatch_command(&mut self.state, &req.method, &req.params);
                if res.wrote_disk {
                    cli_wrote_disk = true;
                }
                if let Some(note) = res.log_note {
                    cli_logs.push(note);
                }
                channel.settle(req, Reply::from_result(res.payload), None, 0.0);
                handled = true;
            }
        }

        if cli_wrote_disk {
            self.watch.known_now(WATCH_DOC_KEY, &self.state.file_path);
            if !self.dirty {
                self.edit_buffer = self.state.source.clone();
            }
        }
        for note in cli_logs {
            self.log("CLI", note);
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
                    app.render_options_bar(ui);
                },
            )
            .body_label("Circuit-as-Code Studio")
            .body(|ui, _, app: &mut Self| {
                app.render_dock_workspace(ui);
            })
            .show(ui, self);
    }
}

impl CodeStudioApp {
    fn render_options_bar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("Circuit-as-Code Studio")
                    .strong()
                    .color(Color32::from_rgb(230, 236, 244)),
            );
            ui.separator();

            // Sync status badge
            let (badge_text, badge_col) = if self.disk_conflict.is_some() {
                ("CONFLICT: Disk changed externally", Color32::from_rgb(245, 95, 95))
            } else if !self.state.parse_errors.is_empty() {
                ("PARSE ERROR (showing last valid)", Color32::from_rgb(245, 130, 80))
            } else if self.dirty {
                ("DIRTY (⌘S to write disk)", Color32::from_rgb(245, 200, 80))
            } else {
                ("SYNCED · FSEvents", Color32::from_rgb(100, 212, 146))
            };
            ui.label(RichText::new(badge_text).strong().color(badge_col));

            ui.separator();
            ui.label(
                RichText::new(format!(
                    "File: {}  |  FSEvents reloads: {}  |  Last: {}",
                    self.state
                        .file_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(".ckt"),
                    self.fsevents_reloads,
                    self.state.last_sync_source
                ))
                .small()
                .color(Color32::from_rgb(165, 180, 200)),
            );

            ui.separator();
            if ui.button("Fit View").clicked() {
                self.canvas_state
                    .queued
                    .push(ViewRequest::Command(ViewCommands::FitOnScreen));
            }
            if ui
                .button("Simulate External Edit")
                .on_hover_text("Writes R8 footprint directly to disk to test FSEvents live reload")
                .clicked()
            {
                self.simulate_external_edit();
            }
            if ui.button("Reset Fixture").clicked() {
                self.reset_fixture();
            }

            if let Some(conflict_text) = self.disk_conflict.clone() {
                ui.separator();
                if ui.button("Reload from Disk").clicked() {
                    self.edit_buffer = conflict_text.clone();
                    self.state.apply_source(conflict_text, "Conflict Resolved (Disk)");
                    self.dirty = false;
                    self.disk_conflict = None;
                    self.log("Conflict", "Accepted external disk version".to_string());
                }
                if ui.button("Keep Buffer & Overwrite").clicked() {
                    self.save_buffer_to_disk("Conflict Resolved (Buffer)");
                }
            }
        });
    }

    fn render_dock_workspace(&mut self, ui: &mut Ui) {
        let mut layout_copy = self.dock_layout.clone();
        let limits = |_: &DockPane| SizeLimits::at_least(egui::vec2(200.0, 140.0));
        let area = SplitArea::new(
            "CodeStudioDock",
            Bind::bound(&mut layout_copy),
            FrameRules::new(&limits),
            self.dock_revision,
        )
        .show(ui, |ui, body| {
            for (anchor, rect) in body.group_frames::<DockPane>() {
                match anchor {
                    DockPane::Source => {
                        let active = self.left_tab;
                        let titles = Titles::from_content(vec![
                            DockPane::Source.title(&self.state, self.dirty, self.event_log.len()),
                            DockPane::Netlist.title(&self.state, self.dirty, self.event_log.len()),
                        ]);
                        let out = DockGroup::new(anchor, titles, active.key()).show_at(
                            ui,
                            rect,
                            |ui, _| {
                                let pass = self.next_pane_pass(ui.ctx(), active);
                                ui.push_id(("pane", active, pass), |ui| {
                                    self.render_pane(ui, active);
                                });
                            },
                        );
                        if let Some(picked) = out.output.picked {
                            if picked == DockPane::Source.key() {
                                self.left_tab = DockPane::Source;
                            } else if picked == DockPane::Netlist.key() {
                                self.left_tab = DockPane::Netlist;
                            }
                        }
                    }
                    DockPane::Schematic => {
                        let titles = Titles::from_content(vec![
                            DockPane::Schematic.title(&self.state, self.dirty, self.event_log.len()),
                        ]);
                        DockGroup::new(anchor, titles, DockPane::Schematic.key()).show_at(
                            ui,
                            rect,
                            |ui, _| {
                                let pass = self.next_pane_pass(ui.ctx(), DockPane::Schematic);
                                ui.push_id(("pane", DockPane::Schematic, pass), |ui| {
                                    self.render_pane(ui, DockPane::Schematic);
                                });
                            },
                        );
                    }
                    DockPane::Erc => {
                        let active = self.bottom_tab;
                        let titles = Titles::from_content(vec![
                            DockPane::Erc.title(&self.state, self.dirty, self.event_log.len()),
                            DockPane::Events.title(&self.state, self.dirty, self.event_log.len()),
                        ]);
                        let out = DockGroup::new(anchor, titles, active.key()).show_at(
                            ui,
                            rect,
                            |ui, _| {
                                let pass = self.next_pane_pass(ui.ctx(), active);
                                ui.push_id(("pane", active, pass), |ui| {
                                    self.render_pane(ui, active);
                                });
                            },
                        );
                        if let Some(picked) = out.output.picked {
                            if picked == DockPane::Erc.key() {
                                self.bottom_tab = DockPane::Erc;
                            } else if picked == DockPane::Events.key() {
                                self.bottom_tab = DockPane::Events;
                            }
                        }
                    }
                    _ => {}
                }
            }
        });

        if area.output.reset.is_some() {
            self.dock_layout = default_dock_layout();
            self.dock_revision = self.dock_revision.wrapping_add(1);
        } else if layout_copy != self.dock_layout {
            self.dock_layout = layout_copy;
            self.dock_revision = self.dock_revision.wrapping_add(1);
        }
    }

    fn render_pane(&mut self, ui: &mut Ui, pane: DockPane) {
        match pane {
            DockPane::Source => {
                if let Some(act) = show_source_pane(
                    ui,
                    &mut self.source_state,
                    &mut self.edit_buffer,
                    self.dirty,
                    &self.state.doc,
                    &self.state.parse_errors,
                    &self.state.erc_issues,
                    &self.state.selection,
                ) {
                    match act {
                        SourcePaneAction::BufferEdited => {
                            self.dirty = true;
                            // Live-parse buffer in memory so the schematic updates as you type!
                            self.state
                                .apply_source(self.edit_buffer.clone(), "Live Buffer Edit");
                        }
                        SourcePaneAction::SaveRequested => {
                            self.save_buffer_to_disk("In-App Save");
                        }
                        SourcePaneAction::SelectLine(line_no) => {
                            self.select_by_line(line_no);
                        }
                    }
                }
            }
            DockPane::Netlist => {
                let netlist = render_kicad_netlist(&self.state.doc);
                ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(netlist)
                                .font(FontId::monospace(11.5))
                                .color(Color32::from_rgb(176, 214, 192)),
                        );
                    });
            }
            DockPane::Schematic => {
                if let Some(act) = show_schematic_canvas(
                    ui,
                    &mut self.canvas_state,
                    &self.state.doc,
                    &self.state.erc_issues,
                    &self.state.selection,
                ) {
                    match act {
                        CanvasAction::Select(target) => {
                            self.state.selection = target;
                        }
                        CanvasAction::CommitMove { refdes, x, y } => {
                            self.commit_canvas_move(&refdes, x, y);
                        }
                    }
                }
            }
            DockPane::Erc => {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.state.parse_errors.is_empty() && self.state.erc_issues.is_empty() {
                            ui.label(
                                RichText::new("No parse errors or ERC issues!")
                                    .color(Color32::from_rgb(112, 218, 152)),
                            );
                            return;
                        }
                        for pe in self.state.parse_errors.clone() {
                            let resp = ui.selectable_label(
                                self.state.selection == SelectionTarget::Line(pe.line),
                                RichText::new(format!("PARSE [L{}] {}", pe.line, pe.message))
                                    .font(FontId::monospace(11.5))
                                    .color(Color32::from_rgb(245, 110, 110)),
                            );
                            if resp.clicked() {
                                self.state.selection = SelectionTarget::Line(pe.line);
                            }
                        }
                        for issue in self.state.erc_issues.clone() {
                            let col = match issue.severity {
                                ErcSeverity::Error => Color32::from_rgb(245, 108, 108),
                                ErcSeverity::Warning => Color32::from_rgb(245, 188, 86),
                            };
                            let text = format!(
                                "{} [L{}] {}",
                                issue.code, issue.line, issue.message
                            );
                            let resp = ui.selectable_label(
                                false,
                                RichText::new(text).font(FontId::monospace(11.5)).color(col),
                            );
                            if resp.clicked() {
                                if let (Some(r), Some(p)) =
                                    (issue.refdes.as_ref(), issue.pin.as_ref())
                                {
                                    self.state.selection = SelectionTarget::Pin {
                                        refdes: r.clone(),
                                        pin: p.clone(),
                                    };
                                } else if let Some(r) = issue.refdes.as_ref() {
                                    self.state.selection = SelectionTarget::Component(r.clone());
                                } else if let Some(n) = issue.net.as_ref() {
                                    self.state.selection = SelectionTarget::Net(n.clone());
                                } else {
                                    self.state.selection = SelectionTarget::Line(issue.line);
                                }
                            }
                        }
                    });
            }
            DockPane::Events => {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .stick_to_bottom(true)
                    .show(ui, |ui| {
                        for ev in &self.event_log {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("[{:>6.2}s]", ev.elapsed_s))
                                        .font(FontId::monospace(11.0))
                                        .color(Color32::from_rgb(120, 134, 152)),
                                );
                                ui.label(
                                    RichText::new(format!("{:<11}", ev.kind))
                                        .font(FontId::monospace(11.0))
                                        .strong()
                                        .color(Color32::from_rgb(138, 198, 255)),
                                );
                                ui.label(
                                    RichText::new(&ev.detail)
                                        .font(FontId::monospace(11.0))
                                        .color(Color32::from_rgb(218, 224, 234)),
                                );
                            });
                        }
                    });
            }
        }
    }
}

fn start_control_channel(
    ctx: &egui::Context,
    file: &str,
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
        file: file.to_string(),
    });
    (Some(ControlChannel::new(rx)), Some(listening), Some(addr))
}

fn generate_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = u128::from(std::process::id());
    format!("{:032x}{:032x}", nanos ^ (pid << 64), nanos.wrapping_mul(6364136223846793005))
}

fn main() {
    let spec = AppSpec::new(
        "craft-code-studio-prototype",
        "Circuit-as-Code Live Split-Pane Studio (Prototype #3)",
        Defaults::new([1480.0, 900.0], [960.0, 620.0]),
    );
    craft_ui::shell::app::run(spec, CodeStudioApp::new).expect("run code-studio");
}
