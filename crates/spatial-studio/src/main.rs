mod canvas_view;
mod inspector;
mod layers_bridge;

use canvas_view::{CanvasState, show_schematic_canvas};
use circuit_core::commands::dispatch_command;
use circuit_core::fixture::envelope_follower_fixture;
use circuit_core::model::Circuit;
use circuit_core::{ControlEndpoint, remove_control_endpoint, write_control_endpoint};
use craft_automation::control::{ControlChannel, Reply};
use craft_automation::server::{Listening, ServeOptions, serve_with};
use craft_behavior::placement::Defaults;
use craft_ui::canvas::{ViewCommands, ViewRequest};
use craft_ui::runtime::env::{RootEnv, WindowKey};
use craft_ui::runtime::frame::FrameInput;
use craft_ui::runtime::windows::WindowHost;
use craft_ui::shell::AppShell;
use craft_ui::shell::app::{AppSpec, ShellApp};
use craft_ui::shell::embed::CloseDecision;
use egui::{Color32, Context, RichText, Stroke, Ui, UiBuilder};
use inspector::{InspectorState, show_inspector_panel};
use std::net::TcpListener;
use std::time::{SystemTime, UNIX_EPOCH};

const APP_ID: &str = "spatial-studio-prototype";
const WINDOW_TITLE: &str = "PROTOTYPE 1 — Spatial Schematic Canvas & Review Studio (craft-libs)";

struct SpatialStudioApp {
    env: RootEnv,
    circuit: Circuit,
    canvas: CanvasState,
    inspector: InspectorState,
    control_channel: Option<ControlChannel>,
    control_server: Option<Listening>,
    control_addr: Option<String>,
    last_cli_event: String,
    sidebar_width: f32,
    last_frame_nr: u64,
    pass_in_frame: u8,
}

impl SpatialStudioApp {
    fn new(ctx: &Context) -> Self {
        let circuit = envelope_follower_fixture();
        let inspector = InspectorState::new(&circuit);

        // Start loopback `craft-automation` ControlChannel with challenge-response token auth.
        let mut control_channel = None;
        let mut control_server = None;
        let mut control_addr = None;
        let last_cli_event;

        match TcpListener::bind(("127.0.0.1", 0)) {
            Ok(listener) => {
                let token = generate_hex_token();
                let host = WindowHost::of(ctx);
                match serve_with(listener, token.clone(), host, ServeOptions::default()) {
                    Ok((rx, listening)) => {
                        let addr = listening.addr;
                        let ep = ControlEndpoint {
                            addr,
                            token,
                            pid: std::process::id(),
                        };
                        let _ = write_control_endpoint(&ep);
                        control_addr = Some(addr.to_string());
                        last_cli_event = format!("ControlChannel listening on {addr}");
                        control_channel = Some(ControlChannel::new(rx));
                        control_server = Some(listening);
                    }
                    Err(e) => {
                        last_cli_event = format!("ControlChannel error: {e}");
                    }
                }
            }
            Err(e) => {
                last_cli_event = format!("Loopback bind failed: {e}");
            }
        }

        let mut env = RootEnv::default();
        env.mode = craft_theme::Mode::Dark.into();

        Self {
            env,
            circuit,
            canvas: CanvasState::default(),
            inspector,
            control_channel,
            control_server,
            control_addr,
            last_cli_event,
            sidebar_width: 330.0,
            last_frame_nr: u64::MAX,
            pass_in_frame: 0,
        }
    }
}

impl Drop for SpatialStudioApp {
    fn drop(&mut self) {
        remove_control_endpoint();
        let _ = self.control_server.take();
    }
}

impl ShellApp for SpatialStudioApp {
    fn frame_input(&mut self) -> FrameInput {
        FrameInput::new(self.env.clone())
    }

    fn logic(&mut self, ctx: &Context) {
        let Some(channel) = self.control_channel.as_mut() else {
            return;
        };
        let mut handled_any = false;
        while let Some(req) = channel.next_request() {
            let method = req.method.clone();
            let result = dispatch_command(&mut self.circuit, &req.method, &req.params);
            let status = if result.is_ok() { "ok" } else { "err" };
            self.last_cli_event = format!("CLI -> {method} ({status})");
            channel.settle(req, Reply::from_result(result), None, 0.0);
            handled_any = true;
        }
        if handled_any {
            ctx.request_repaint();
        }
    }

    fn close_requested(&mut self) -> CloseDecision {
        remove_control_endpoint();
        CloseDecision::Close
    }

    fn ui(&mut self, ui: &mut Ui) {
        let frame_nr = ui.ctx().cumulative_frame_nr();
        if frame_nr != self.last_frame_nr {
            self.last_frame_nr = frame_nr;
            self.pass_in_frame = 0;
        } else {
            self.pass_in_frame = self.pass_in_frame.saturating_add(1);
        }

        AppShell::new(WindowKey::main())
            .options_bar(true, |_| None, |ui, _, app: &mut SpatialStudioApp| {
                show_options_bar(ui, app);
            })
            .body_label("Spatial Schematic Canvas")
            .body(|ui, _, app: &mut SpatialStudioApp| {
                let avail = ui.available_rect_before_wrap();
                let side_w = app.sidebar_width.clamp(240.0, (avail.width() * 0.45).max(240.0));
                let split_x = (avail.max.x - side_w).max(avail.min.x + 200.0);

                let canvas_rect = egui::Rect::from_min_max(
                    avail.min,
                    egui::Pos2::new(split_x, avail.max.y),
                );
                let side_rect = egui::Rect::from_min_max(
                    egui::Pos2::new(split_x, avail.min.y),
                    avail.max,
                );

                // Left: craft-ui-canvas Schematic
                ui.scope_builder(UiBuilder::new().max_rect(canvas_rect), |ui| {
                    show_schematic_canvas(ui, &mut app.circuit, &mut app.canvas);
                });

                // Right: Inspector / Layers / ERC / Review / .net sidebar
                let painter = ui.painter();
                painter.rect_filled(side_rect, 0.0, Color32::from_rgb(24, 27, 33));
                painter.line_segment(
                    [side_rect.left_top(), side_rect.left_bottom()],
                    Stroke::new(1.0, Color32::from_rgb(56, 63, 76)),
                );
                let inner_side = side_rect.shrink2(egui::vec2(10.0, 8.0));
                ui.scope_builder(
                    UiBuilder::new()
                        .max_rect(inner_side)
                        .id_salt(("sidebar", app.pass_in_frame)),
                    |ui| {
                        show_inspector_panel(ui, &mut app.circuit, &mut app.inspector);
                    },
                );
            })
            .show(ui, self);
    }
}

fn show_options_bar(ui: &mut Ui, app: &mut SpatialStudioApp) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(&app.circuit.name).strong());
        ui.separator();

        if ui.button("Fit").clicked() {
            app.canvas
                .queued
                .push(ViewRequest::Command(ViewCommands::FitOnScreen));
        }
        if ui.button("100%").clicked() {
            app.canvas
                .queued
                .push(ViewRequest::Command(ViewCommands::ActualPixels));
        }
        if ui.button("-").clicked() {
            app.canvas
                .queued
                .push(ViewRequest::Command(ViewCommands::ZoomOut));
        }
        ui.monospace(format!("{:.0}%", app.canvas.view.zoom * 100.0));
        if ui.button("+").clicked() {
            app.canvas
                .queued
                .push(ViewRequest::Command(ViewCommands::ZoomIn));
        }

        ui.separator();
        ui.checkbox(&mut app.canvas.show_grid, "Grid");
        ui.checkbox(&mut app.canvas.snap_to_grid, "Snap");
        ui.toggle_value(&mut app.canvas.add_pin_mode, "+ Review Pin");

        ui.separator();
        if let Some(ref net) = app.circuit.highlighted_net {
            ui.colored_label(Color32::from_rgb(255, 224, 102), format!("Net: {net}"));
            if ui.small_button("×").clicked() {
                app.circuit.highlighted_net = None;
            }
        } else {
            ui.weak("Net: none");
        }

        ui.separator();
        let erc_count = app.circuit.run_erc().len();
        let erc_color = if erc_count == 0 {
            Color32::from_rgb(129, 199, 132)
        } else {
            Color32::from_rgb(239, 83, 80)
        };
        ui.colored_label(erc_color, format!("ERC: {erc_count}"));

        ui.separator();
        let live_tag = if app.control_addr.is_some() {
            Color32::from_rgb(129, 199, 132)
        } else {
            Color32::from_rgb(239, 83, 80)
        };
        ui.colored_label(live_tag, &app.last_cli_event);
    });
}

fn generate_hex_token() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let pid = u128::from(std::process::id());
    format!("{:032x}{:032x}", nanos ^ (pid << 64), nanos.wrapping_mul(6364136223846793005) ^ pid)
}

fn main() {
    let spec = AppSpec::new(
        APP_ID,
        WINDOW_TITLE,
        Defaults::new([1440.0, 900.0], [960.0, 620.0]),
    );
    if let Err(err) = craft_ui::shell::app::run(spec, SpatialStudioApp::new) {
        eprintln!("spatial-studio failed: {err}");
        std::process::exit(1);
    }
}
