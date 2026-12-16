mod canvas_view;
mod hud;
mod state;
mod symbols;

use canvas_view::{CanvasState, show_schematic_canvas, update_camera};
use craft_behavior::placement::Defaults;
use craft_ui::canvas::{ViewCommands, ViewRequest};
use craft_ui::runtime::env::{RootEnv, WindowKey};
use craft_ui::runtime::frame::FrameInput;
use craft_ui::shell::AppShell;
use craft_ui::shell::app::{AppSpec, ShellApp};
use craft_ui::shell::embed::CloseDecision;
use egui::{Color32, Context, Pos2, Rect, RichText, Ui, UiBuilder, Vec2};
use hud::{RTS_HUD_HEIGHT, show_rts_bottom_hud};
use rts_circuit::fixture::expanded_envelope_follower_fixture;
use rts_circuit::model::Circuit;
use state::{HoverTarget, NavigatorState, Selection, net_highlight_color};

const APP_ID: &str = "rts-schematic-navigator-prototype";
const WINDOW_TITLE: &str = "PROTOTYPE 4 — RTS Interactive Schematic Navigator (craft-libs)";

struct RtsSchematicApp {
    env: RootEnv,
    circuit: Circuit,
    canvas: CanvasState,
    nav: NavigatorState,
    last_frame_nr: u64,
    pass_in_frame: u8,
}

impl RtsSchematicApp {
    fn new(_ctx: &Context) -> Self {
        let mut env = RootEnv::default();
        env.mode = craft_theme::Mode::Dark.into();

        let circuit = expanded_envelope_follower_fixture();
        let mut canvas = CanvasState::default();
        canvas
            .queued
            .push(ViewRequest::Command(ViewCommands::FitOnScreen));

        Self {
            env,
            circuit,
            canvas,
            nav: NavigatorState::default(),
            last_frame_nr: u64::MAX,
            pass_in_frame: 0,
        }
    }

    fn handle_hotkeys(&mut self, ctx: &Context) {
        let mut pressed_block: Option<u8> = None;
        let mut fit_all = false;
        let mut clear_sel = false;

        ctx.input(|i| {
            if i.key_pressed(egui::Key::Num1) {
                pressed_block = Some(1);
            } else if i.key_pressed(egui::Key::Num2) {
                pressed_block = Some(2);
            } else if i.key_pressed(egui::Key::Num3) {
                pressed_block = Some(3);
            } else if i.key_pressed(egui::Key::Num4) {
                pressed_block = Some(4);
            } else if i.key_pressed(egui::Key::Num5) {
                pressed_block = Some(5);
            } else if i.key_pressed(egui::Key::Num6) {
                pressed_block = Some(6);
            }
            if i.key_pressed(egui::Key::F) {
                fit_all = true;
            }
            if i.key_pressed(egui::Key::Escape) {
                clear_sel = true;
            }
        });

        if let Some(hotkey) = pressed_block {
            if let Some(block_id) = self
                .circuit
                .blocks
                .iter()
                .find(|b| b.hotkey == hotkey)
                .map(|b| b.id.clone())
            {
                self.nav.focus_block(
                    &self.circuit,
                    &block_id,
                    self.canvas.last_viewport_size,
                );
            }
        }
        if fit_all {
            self.nav.camera_target = None;
            self.canvas
                .queued
                .push(ViewRequest::Command(ViewCommands::FitOnScreen));
        }
        if clear_sel {
            self.nav.selection = Selection::None;
        }
    }
}

impl ShellApp for RtsSchematicApp {
    fn frame_input(&mut self) -> FrameInput {
        FrameInput::new(self.env.clone())
    }

    fn logic(&mut self, ctx: &Context) {
        self.handle_hotkeys(ctx);
        update_camera(ctx, &mut self.canvas, &mut self.nav);
    }

    fn close_requested(&mut self) -> CloseDecision {
        CloseDecision::Close
    }

    fn ui(&mut self, ui: &mut Ui) {
        AppShell::new(WindowKey::main())
            .options_bar(
                true,
                |_| None,
                |ui, _, app: &mut Self| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("RTS SCHEMATIC")
                                .strong()
                                .color(Color32::from_rgb(104, 212, 245)),
                        );
                        ui.separator();
                        ui.label(
                            RichText::new(&app.circuit.name)
                                .strong()
                                .color(Color32::from_rgb(232, 238, 248)),
                        );
                        ui.label(
                            RichText::new(format!(
                                "{} Blocks · {} Parts · {} Nets",
                                app.circuit.blocks.len(),
                                app.circuit.components.len(),
                                app.circuit.nets.len(),
                            ))
                            .size(11.5)
                            .color(Color32::from_rgb(144, 162, 188)),
                        );

                        ui.separator();
                        ui.checkbox(&mut app.nav.show_grid, "Grid");
                        ui.checkbox(&mut app.nav.show_net_labels, "Net Labels");

                        // Live hover / active selection readout on the right
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            match &app.nav.selection {
                                Selection::Net { net_name, .. } => {
                                    let col = app
                                        .circuit
                                        .nets
                                        .get(net_name)
                                        .map(|n| net_highlight_color(n.kind))
                                        .unwrap_or(Color32::from_rgb(64, 245, 255));
                                    let count = app.circuit.components_on_net(net_name).len();
                                    ui.label(
                                        RichText::new(format!(
                                            "TRACING NET: {net_name} ({count} parts)"
                                        ))
                                        .monospace()
                                        .strong()
                                        .color(col),
                                    );
                                }
                                Selection::Component { refdes, .. } => {
                                    let val = app
                                        .circuit
                                        .components
                                        .get(refdes)
                                        .map(|c| c.bom.value.as_str())
                                        .unwrap_or("");
                                    ui.label(
                                        RichText::new(format!("SELECTED: {refdes} ({val})"))
                                            .monospace()
                                            .strong()
                                            .color(Color32::from_rgb(255, 224, 120)),
                                    );
                                }
                                Selection::None => {
                                    if let Some(ref hover) = app.nav.hover {
                                        let txt = match hover {
                                            HoverTarget::Unit { unit_id, .. } => {
                                                format!("Hover: Component {unit_id}")
                                            }
                                            HoverTarget::Net { net_name } => {
                                                format!("Hover: Net {net_name} (click to trace)")
                                            }
                                        };
                                        ui.label(
                                            RichText::new(txt)
                                                .size(11.5)
                                                .color(Color32::from_rgb(176, 206, 236)),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new("Ready — Click any Component or Net")
                                                .size(11.5)
                                                .color(Color32::from_rgb(130, 146, 170)),
                                        );
                                    }
                                }
                            }
                        });
                    });
                },
            )
            .body_label("RTS Schematic Navigator")
            .body(|ui, _, app: &mut Self| {
                // Per-pass ID isolation to avoid egui duplicate-ID flashes during AppShell resize/measure passes
                let frame_nr = ui.ctx().cumulative_frame_nr();
                if app.last_frame_nr == frame_nr {
                    app.pass_in_frame = app.pass_in_frame.saturating_add(1);
                } else {
                    app.last_frame_nr = frame_nr;
                    app.pass_in_frame = 0;
                }
                let pass = app.pass_in_frame;

                let total = ui.available_rect_before_wrap();
                if !total.is_positive() || !total.min.x.is_finite() || !total.max.y.is_finite() {
                    return;
                }

                let hud_h = RTS_HUD_HEIGHT.min(total.height() * 0.42).max(168.0);
                let canvas_h = (total.height() - hud_h).max(120.0);

                let canvas_rect =
                    Rect::from_min_size(total.min, Vec2::new(total.width(), canvas_h));
                let hud_rect = Rect::from_min_size(
                    Pos2::new(total.left(), canvas_rect.bottom()),
                    Vec2::new(total.width(), hud_h),
                );

                // Top: Main interactive zoomable schematic canvas
                ui.scope_builder(UiBuilder::new().max_rect(canvas_rect), |ui| {
                    show_schematic_canvas(ui, &app.circuit, &mut app.canvas, &mut app.nav);
                });

                // Bottom: Classic RTS HUD bar (Minimap + Unit/Net Card + Sector Jump Grid)
                ui.push_id(("rts_hud_pass", pass), |ui| {
                    show_rts_bottom_hud(ui, hud_rect, &app.circuit, &mut app.canvas, &mut app.nav);
                });
            })
            .show(ui, self);

        if self.nav.camera_target.is_some() {
            ui.ctx().request_repaint();
        }
    }
}

fn main() {
    let spec = AppSpec::new(
        APP_ID,
        WINDOW_TITLE,
        Defaults::new([1480.0, 920.0], [1040.0, 680.0]),
    );
    craft_ui::shell::app::run(spec, RtsSchematicApp::new).expect("run rts-schematic app");
}
