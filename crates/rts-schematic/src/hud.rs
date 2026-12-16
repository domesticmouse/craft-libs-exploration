use crate::canvas_view::CanvasState;
use crate::state::{NavigatorState, Selection, net_highlight_color, net_kind_color};
use crate::symbols::push_symbol_shapes;
use craft_ui::canvas::{ViewCommands, ViewRequest};
use egui::{
    Align2, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, StrokeKind, Ui, UiBuilder, Vec2,
};
use rts_circuit::model::{Circuit, NetKind};

pub const RTS_HUD_HEIGHT: f32 = 216.0;
const MINIMAP_WIDTH: f32 = 308.0;
const COMMAND_GRID_WIDTH: f32 = 304.0;

/// Render the classic 3-zone RTS Bottom HUD bar:
/// `[ Minimap (Left) ]  [ Unit / Net Detail Card (Center) ]  [ Command Grid (Right) ]`
pub fn show_rts_bottom_hud(
    ui: &mut Ui,
    hud_rect: Rect,
    circuit: &Circuit,
    canvas: &mut CanvasState,
    nav: &mut NavigatorState,
) {
    let painter = ui.painter_at(hud_rect);
    painter.rect_filled(hud_rect, CornerRadius::ZERO, Color32::from_rgb(13, 17, 23));
    painter.line_segment(
        [hud_rect.left_top(), hud_rect.right_top()],
        Stroke::new(2.0, Color32::from_rgb(56, 72, 96)),
    );

    let inner = hud_rect.shrink2(Vec2::new(10.0, 8.0));
    let gap = 10.0;

    let minimap_w = MINIMAP_WIDTH.min(inner.width() * 0.30).max(200.0);
    let cmd_w = COMMAND_GRID_WIDTH.min(inner.width() * 0.30).max(220.0);
    let center_w = (inner.width() - minimap_w - cmd_w - gap * 2.0).max(240.0);

    let minimap_rect = Rect::from_min_size(inner.min, Vec2::new(minimap_w, inner.height()));
    let center_rect = Rect::from_min_size(
        Pos2::new(minimap_rect.right() + gap, inner.top()),
        Vec2::new(center_w, inner.height()),
    );
    let cmd_rect = Rect::from_min_size(
        Pos2::new(center_rect.right() + gap, inner.top()),
        Vec2::new(cmd_w, inner.height()),
    );

    ui.scope_builder(UiBuilder::new().max_rect(minimap_rect), |ui| {
        show_minimap_panel(ui, minimap_rect, circuit, canvas, nav);
    });

    ui.scope_builder(UiBuilder::new().max_rect(center_rect), |ui| {
        show_detail_card(ui, center_rect, circuit, canvas, nav);
    });

    ui.scope_builder(UiBuilder::new().max_rect(cmd_rect), |ui| {
        show_command_grid(ui, cmd_rect, circuit, canvas, nav);
    });
}

fn hud_panel_frame() -> Frame {
    Frame::NONE
        .fill(Color32::from_rgb(20, 25, 34))
        .stroke(Stroke::new(1.0, Color32::from_rgb(50, 64, 86)))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(8))
}

/// Bottom-Left: Interactive RTS Minimap with live viewport rectangle + click/drag camera panning.
fn show_minimap_panel(
    ui: &mut Ui,
    panel_rect: Rect,
    circuit: &Circuit,
    canvas: &mut CanvasState,
    nav: &mut NavigatorState,
) {
    hud_panel_frame().show(ui, |ui| {
        ui.set_min_size(panel_rect.size() - Vec2::splat(16.0));
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("TACTICAL MINIMAP")
                    .size(10.5)
                    .strong()
                    .color(Color32::from_rgb(138, 178, 224)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{:.0}%", canvas.view.zoom * 100.0))
                        .size(10.0)
                        .monospace()
                        .color(Color32::from_rgb(148, 162, 184)),
                );
            });
        });

        ui.add_space(4.0);

        let avail = ui.available_size();
        let aspect = circuit.sheet_width / circuit.sheet_height;
        let map_size = if avail.x / avail.y.max(1.0) > aspect {
            Vec2::new(avail.y * aspect, avail.y)
        } else {
            Vec2::new(avail.x, avail.x / aspect)
        };
        let (alloc_rect, response) =
            ui.allocate_exact_size(Vec2::new(avail.x.max(10.0), avail.y.max(10.0)), Sense::click_and_drag());
        let map_rect = Rect::from_center_size(alloc_rect.center(), map_size);

        let to_map = |x: f32, y: f32| -> Pos2 {
            let nx = (x / circuit.sheet_width).clamp(0.0, 1.0);
            let ny = (y / circuit.sheet_height).clamp(0.0, 1.0);
            Pos2::new(
                map_rect.left() + nx * map_rect.width(),
                map_rect.top() + ny * map_rect.height(),
            )
        };

        let painter = ui.painter_at(alloc_rect);
        painter.rect_filled(map_rect, CornerRadius::same(3), Color32::from_rgb(12, 15, 21));
        painter.rect_stroke(
            map_rect,
            CornerRadius::same(3),
            Stroke::new(1.0, Color32::from_rgb(66, 84, 110)),
            StrokeKind::Inside,
        );

        let active_net = nav.active_net();
        let selected_comp = nav.selected_component();
        let highlighted_units = nav.highlighted_units(circuit);

        // 1. Functional Block zones on minimap
        for block in &circuit.blocks {
            let b_min = to_map(block.x, block.y);
            let b_max = to_map(block.x + block.width, block.y + block.height);
            let br = Rect::from_min_max(b_min, b_max);
            let [r, g, b] = block.accent_rgb;
            painter.rect_filled(
                br,
                CornerRadius::same(2),
                Color32::from_rgba_unmultiplied(r, g, b, 24),
            );
            painter.rect_stroke(
                br,
                CornerRadius::same(2),
                Stroke::new(0.8, Color32::from_rgba_unmultiplied(r, g, b, 90)),
                StrokeKind::Inside,
            );
            painter.text(
                Pos2::new(br.left() + 3.0, br.top() + 2.0),
                Align2::LEFT_TOP,
                format!("{}", block.hotkey),
                FontId::monospace(8.5),
                Color32::from_rgba_unmultiplied(r, g, b, 175),
            );
        }

        // 2. Signal net lines (subtle) + active traced Net (glowing!)
        for (net_name, net) in &circuit.nets {
            if net.segments.is_empty() {
                continue;
            }
            let is_active = active_net == Some(net_name.as_str());
            let color = if is_active {
                net_highlight_color(net.kind)
            } else {
                Color32::from_rgba_unmultiplied(84, 120, 140, 65)
            };
            let sw = if is_active { 1.8 } else { 0.7 };
            for seg in &net.segments {
                painter.line_segment(
                    [to_map(seg.x1, seg.y1), to_map(seg.x2, seg.y2)],
                    Stroke::new(sw, color),
                );
            }
        }

        // 3. Component blips
        for unit in &circuit.units {
            let p = to_map(unit.x, unit.y);
            let is_sel = selected_comp == Some(unit.component_ref.as_str());
            let is_hl = active_net.is_some() && highlighted_units.contains(&unit.id);

            if is_sel {
                painter.circle_filled(p, 5.0, Color32::from_rgba_unmultiplied(255, 206, 72, 70));
                painter.circle_filled(p, 2.8, Color32::from_rgb(255, 218, 92));
            } else if is_hl {
                let col = active_net
                    .and_then(|n| circuit.nets.get(n))
                    .map(|n| net_highlight_color(n.kind))
                    .unwrap_or(Color32::from_rgb(64, 245, 255));
                painter.circle_filled(p, 4.5, col.gamma_multiply(0.32));
                painter.circle_filled(p, 2.5, col);
            } else {
                painter.rect_filled(
                    Rect::from_center_size(p, Vec2::splat(2.8)),
                    CornerRadius::ZERO,
                    Color32::from_rgb(154, 174, 202),
                );
            }
        }

        // 4. Live Viewport Camera Box showing what the main detail view is looking at
        if canvas.view.rect.is_positive() && canvas.view.rect.min.x.is_finite() {
            let doc_min = canvas.view.to_doc(canvas.view.rect.min);
            let doc_max = canvas.view.to_doc(canvas.view.rect.max);
            let vp_min = to_map(doc_min.x as f32, doc_min.y as f32);
            let vp_max = to_map(doc_max.x as f32, doc_max.y as f32);
            let vp_rect = Rect::from_min_max(vp_min, vp_max).intersect(map_rect);

            if vp_rect.is_positive() {
                painter.rect_filled(
                    vp_rect,
                    CornerRadius::same(1),
                    Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                );
                painter.rect_stroke(
                    vp_rect,
                    CornerRadius::same(1),
                    Stroke::new(1.5, Color32::from_rgb(245, 232, 168)),
                    StrokeKind::Inside,
                );
            }
        }

        // 5. Click or drag anywhere on the minimap to pan the main camera directly!
        if (response.clicked() || response.dragged()) && response.interact_pointer_pos().is_some() {
            if let Some(pos) = response.interact_pointer_pos() {
                let nx = ((pos.x - map_rect.left()) / map_rect.width().max(1.0)).clamp(0.0, 1.0);
                let ny = ((pos.y - map_rect.top()) / map_rect.height().max(1.0)).clamp(0.0, 1.0);
                nav.camera_target = None;
                canvas.view.center.x = f64::from(nx * circuit.sheet_width);
                canvas.view.center.y = f64::from(ny * circuit.sheet_height);
            }
        }

        if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
    });
}

/// Bottom-Center: RTS Unit Card (Component details) or Net Trace Card (connected parts).
fn show_detail_card(
    ui: &mut Ui,
    panel_rect: Rect,
    circuit: &Circuit,
    canvas: &mut CanvasState,
    nav: &mut NavigatorState,
) {
    hud_panel_frame().show(ui, |ui| {
        ui.set_min_size(panel_rect.size() - Vec2::splat(16.0));
        match nav.selection.clone() {
            Selection::Component { refdes, unit_id } => {
                show_component_unit_card(ui, circuit, canvas, nav, &refdes, unit_id.as_deref());
            }
            Selection::Net {
                net_name,
                focused_unit,
            } => {
                show_net_trace_card(ui, circuit, canvas, nav, &net_name, focused_unit.as_deref());
            }
            Selection::None => {
                show_overview_card(ui, circuit, nav);
            }
        }
    });
}

fn show_component_unit_card(
    ui: &mut Ui,
    circuit: &Circuit,
    canvas: &CanvasState,
    nav: &mut NavigatorState,
    refdes: &str,
    active_unit_id: Option<&str>,
) {
    let Some(comp) = circuit.components.get(refdes) else {
        return;
    };
    let units = circuit.units_for_component(refdes);
    let portrait_unit = active_unit_id
        .and_then(|uid| units.iter().copied().find(|u| u.id == uid))
        .or_else(|| units.first().copied());

    let block = circuit.blocks.iter().find(|b| b.id == comp.block_id);

    ui.horizontal_top(|ui| {
        // 1. RTS Unit Portrait Box (symbol preview + RefDes + Value)
        ui.vertical(|ui| {
            let portrait_size = Vec2::new(82.0, 82.0);
            let (rect, resp) = ui.allocate_exact_size(portrait_size, Sense::click());
            let painter = ui.painter_at(rect);
            painter.rect_filled(rect, CornerRadius::same(6), Color32::from_rgb(14, 18, 25));
            painter.rect_stroke(
                rect,
                CornerRadius::same(6),
                Stroke::new(1.5, Color32::from_rgb(255, 206, 72)),
                StrokeKind::Inside,
            );
            if let Some(u) = portrait_unit {
                let mut shapes = Vec::new();
                push_symbol_shapes(
                    &mut shapes,
                    u.symbol,
                    rect.shrink(16.0),
                    Color32::from_rgb(255, 224, 120),
                    Color32::from_rgb(48, 42, 26),
                    2.0,
                );
                painter.extend(shapes);
            }
            if resp.clicked() {
                if let Some(u) = portrait_unit {
                    nav.focus_unit(circuit, &u.id, 1.15);
                }
            }
            resp.on_hover_text("Click to center camera on this component");

            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("{}  ·  {}", comp.refdes, comp.bom.value))
                    .size(12.5)
                    .strong()
                    .monospace()
                    .color(Color32::from_rgb(255, 224, 120)),
            );
            ui.label(
                RichText::new(&comp.role)
                    .size(10.0)
                    .color(Color32::from_rgb(154, 176, 204)),
            );
        });

        ui.add_space(10.0);

        // 2. Component Specs & BOM Metadata
        let mid_w = (ui.available_width() * 0.56).max(200.0);
        ui.allocate_ui_with_layout(
            Vec2::new(mid_w, ui.available_height()),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(&comp.description)
                            .size(13.0)
                            .strong()
                            .color(Color32::from_rgb(236, 242, 252)),
                    );
                });

                if let Some(b) = block {
                    let [r, g, bl] = b.accent_rgb;
                    ui.horizontal(|ui| {
                        if ui
                            .small_button(
                                RichText::new(format!("[{}] {}", b.hotkey, b.short_name))
                                    .size(10.0)
                                    .color(Color32::from_rgb(r, g, bl)),
                            )
                            .clicked()
                        {
                            nav.focus_block(circuit, &b.id, canvas.last_viewport_size);
                        }
                        if units.len() > 1 {
                            ui.label(
                                RichText::new("Units:")
                                    .size(10.0)
                                    .color(Color32::from_rgb(132, 148, 172)),
                            );
                            for u in &units {
                                let is_cur = active_unit_id == Some(u.id.as_str());
                                let txt = RichText::new(&u.unit_label).size(10.0).monospace().color(
                                    if is_cur {
                                        Color32::from_rgb(255, 224, 120)
                                    } else {
                                        Color32::from_rgb(184, 204, 228)
                                    },
                                );
                                if ui.small_button(txt).clicked() {
                                    nav.selection = Selection::Component {
                                        refdes: comp.refdes.clone(),
                                        unit_id: Some(u.id.clone()),
                                    };
                                    nav.focus_unit(circuit, &u.id, 1.15);
                                }
                            }
                        }
                    });
                }

                ui.add_space(4.0);
                egui::Grid::new(("bom_grid", refdes))
                    .num_columns(2)
                    .spacing([8.0, 2.0])
                    .show(ui, |ui| {
                        bom_row(ui, "MPN / LCSC", &format!("{}  ({})", comp.bom.mpn, comp.bom.lcsc));
                        bom_row(ui, "Footprint", &comp.bom.footprint);
                        bom_row(ui, "Notes", &comp.bom.notes);
                    });
            },
        );

        ui.separator();

        // 3. Clickable Pins & Nets (click any Net to highlight all connected components!)
        ui.vertical(|ui| {
            ui.label(
                RichText::new("CONNECTED NETS (CLICK TO TRACE)")
                    .size(10.0)
                    .strong()
                    .color(Color32::from_rgb(112, 212, 238)),
            );
            ui.add_space(3.0);
            ScrollArea::vertical()
                .id_salt(("comp_nets_scroll", refdes))
                .max_height(145.0)
                .show(ui, |ui| {
                    for u in &units {
                        for pin in &u.pins {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{}·{}", u.unit_label, pin.number))
                                        .size(10.5)
                                        .monospace()
                                        .color(Color32::from_rgb(148, 166, 192)),
                                );
                                ui.label(
                                    RichText::new(&pin.name)
                                        .size(10.5)
                                        .color(Color32::from_rgb(196, 208, 226)),
                                );
                                if let Some(ref net_name) = pin.net {
                                    let kind = circuit
                                        .nets
                                        .get(net_name)
                                        .map(|n| n.kind)
                                        .unwrap_or(NetKind::Signal);
                                    let col = net_kind_color(kind);
                                    if ui
                                        .small_button(
                                            RichText::new(net_name)
                                                .size(10.5)
                                                .monospace()
                                                .strong()
                                                .color(col),
                                        )
                                        .clicked()
                                    {
                                        nav.selection = Selection::Net {
                                            net_name: net_name.clone(),
                                            focused_unit: None,
                                        };
                                    }
                                }
                            });
                        }
                    }
                });
        });
    });
}

fn bom_row(ui: &mut Ui, label: &str, value: &str) {
    ui.label(
        RichText::new(label)
            .size(10.5)
            .strong()
            .color(Color32::from_rgb(132, 150, 174)),
    );
    ui.label(
        RichText::new(value)
            .size(10.5)
            .color(Color32::from_rgb(208, 220, 236)),
    );
    ui.end_row();
}

fn show_net_trace_card(
    ui: &mut Ui,
    circuit: &Circuit,
    _canvas: &CanvasState,
    nav: &mut NavigatorState,
    net_name: &str,
    focused_unit: Option<&str>,
) {
    let Some(net) = circuit.nets.get(net_name) else {
        return;
    };
    let endpoints = circuit.net_endpoints(net_name);
    let comps = circuit.components_on_net(net_name);
    let hl_col = net_highlight_color(net.kind);
    let kind_label = match net.kind {
        NetKind::Signal => "SIGNAL NET",
        NetKind::PowerPos => "POSITIVE RAIL",
        NetKind::PowerNeg => "NEGATIVE RAIL",
        NetKind::Ground => "GROUND RAIL",
    };

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("NET  {net_name}"))
                .size(14.0)
                .strong()
                .monospace()
                .color(hl_col),
        );
        ui.label(
            RichText::new(format!(
                "[{kind_label}]  ·  {} Components  ·  {} Pins",
                comps.len(),
                endpoints.len()
            ))
            .size(11.0)
            .color(Color32::from_rgb(168, 186, 212)),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("Clear Trace").clicked() {
                nav.selection = Selection::None;
            }
        });
    });

    ui.label(
        RichText::new(&net.description)
            .size(11.0)
            .color(Color32::from_rgb(188, 202, 222)),
    );
    ui.add_space(6.0);

    ui.label(
        RichText::new("CONNECTED PARTS — CLICK TO FOCUS CAMERA (RIGHT-CLICK TO INSPECT PART)")
            .size(9.5)
            .strong()
            .color(Color32::from_rgb(126, 152, 186)),
    );
    ui.add_space(3.0);

    ScrollArea::vertical()
        .id_salt(("net_endpoints_scroll", net_name))
        .max_height(106.0)
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for ep in &endpoints {
                    let is_focused = focused_unit == Some(ep.unit_id.as_str());
                    let block_col = circuit
                        .blocks
                        .iter()
                        .find(|b| b.id == ep.block_id)
                        .map(|b| Color32::from_rgb(b.accent_rgb[0], b.accent_rgb[1], b.accent_rgb[2]))
                        .unwrap_or(Color32::from_rgb(150, 170, 200));

                    let btn = egui::Button::new(
                        RichText::new(format!(
                            "{} · P{} ({})",
                            ep.unit_label, ep.pin_number, ep.pin_name
                        ))
                        .size(11.0)
                        .monospace()
                        .color(if is_focused {
                            Color32::from_rgb(255, 228, 130)
                        } else {
                            Color32::from_rgb(220, 232, 248)
                        }),
                    )
                    .fill(if is_focused {
                        Color32::from_rgb(50, 44, 24)
                    } else {
                        Color32::from_rgb(26, 34, 46)
                    })
                    .stroke(Stroke::new(
                        if is_focused { 1.5 } else { 1.0 },
                        if is_focused {
                            Color32::from_rgb(255, 206, 72)
                        } else {
                            block_col.gamma_multiply(0.75)
                        },
                    ));

                    let resp = ui.add(btn);
                    if resp.clicked() {
                        nav.selection = Selection::Net {
                            net_name: net_name.to_owned(),
                            focused_unit: Some(ep.unit_id.clone()),
                        };
                        nav.focus_unit(circuit, &ep.unit_id, 1.15);
                    }
                    if resp.secondary_clicked() {
                        nav.selection = Selection::Component {
                            refdes: ep.component_ref.clone(),
                            unit_id: Some(ep.unit_id.clone()),
                        };
                        nav.focus_unit(circuit, &ep.unit_id, 1.15);
                    }
                }
            });
        });
}

fn show_overview_card(ui: &mut Ui, circuit: &Circuit, nav: &mut NavigatorState) {
    ui.label(
        RichText::new(format!("{}  —  INTERACTIVE SCHEMATIC", circuit.name))
            .size(13.0)
            .strong()
            .color(Color32::from_rgb(228, 238, 250)),
    );
    ui.label(
        RichText::new(
            "Click any Component to inspect its BOM & pins, or click any Wire / Power Flag to trace every connected part across the map.",
        )
        .size(11.0)
        .color(Color32::from_rgb(164, 182, 206)),
    );
    ui.add_space(6.0);

    ui.label(
        RichText::new("QUICK NET TRACE (CROSS-BLOCK & POWER RAILS)")
            .size(10.0)
            .strong()
            .color(Color32::from_rgb(112, 212, 238)),
    );
    ui.add_space(3.0);
    ui.horizontal_wrapped(|ui| {
        for flagship in [
            "ENV_BUF",
            "PREAMP_OUT",
            "RECT_OUT",
            "GATE_DRV",
            "ENV_CAP",
            "+12V",
            "-12V",
            "GND",
        ] {
            if let Some(net) = circuit.nets.get(flagship) {
                let col = net_kind_color(net.kind);
                let count = circuit.components_on_net(flagship).len();
                let btn = egui::Button::new(
                    RichText::new(format!("{flagship} ({count})"))
                        .size(11.0)
                        .monospace()
                        .color(col),
                )
                .fill(Color32::from_rgb(24, 32, 44))
                .stroke(Stroke::new(1.0, col.gamma_multiply(0.6)));
                if ui.add(btn).clicked() {
                    nav.selection = Selection::Net {
                        net_name: flagship.to_owned(),
                        focused_unit: None,
                    };
                }
            }
        }
    });

    ui.add_space(6.0);
    ui.label(
        RichText::new("Controls: Scroll = Zoom  ·  Drag / WASD = Pan  ·  Minimap Click/Drag = Jump  ·  1-6 = Functional Blocks  ·  F = Fit All  ·  Esc = Clear")
            .size(10.0)
            .color(Color32::from_rgb(124, 142, 168)),
    );
}

/// Bottom-Right: Classic RTS Command Grid (6 Functional Block camera jumps + tactical view buttons).
fn show_command_grid(
    ui: &mut Ui,
    panel_rect: Rect,
    circuit: &Circuit,
    canvas: &mut CanvasState,
    nav: &mut NavigatorState,
) {
    hud_panel_frame().show(ui, |ui| {
        ui.set_min_size(panel_rect.size() - Vec2::splat(16.0));
        ui.label(
            RichText::new("SECTOR JUMP  [1-6]")
                .size(10.5)
                .strong()
                .color(Color32::from_rgb(138, 178, 224)),
        );
        ui.add_space(5.0);

        let cx = canvas.view.center.x as f32;
        let cy = canvas.view.center.y as f32;
        let btn_w = ((ui.available_width() - 12.0) / 3.0).max(76.0);
        let btn_h = 46.0;

        egui::Grid::new("rts_sector_grid")
            .num_columns(3)
            .spacing([6.0, 6.0])
            .show(ui, |ui| {
                for (idx, block) in circuit.blocks.iter().enumerate() {
                    let in_block = cx >= block.x
                        && cx <= block.x + block.width
                        && cy >= block.y
                        && cy <= block.y + block.height;
                    let [r, g, b] = block.accent_rgb;
                    let accent = Color32::from_rgb(r, g, b);

                    let btn = egui::Button::new(
                        RichText::new(format!("[{}]\n{}", block.hotkey, block.short_name))
                            .size(10.0)
                            .strong()
                            .color(if in_block {
                                Color32::from_rgb(245, 250, 255)
                            } else {
                                accent
                            }),
                    )
                    .min_size(Vec2::new(btn_w, btn_h))
                    .fill(if in_block {
                        Color32::from_rgba_unmultiplied(r, g, b, 52)
                    } else {
                        Color32::from_rgb(24, 30, 42)
                    })
                    .stroke(Stroke::new(
                        if in_block { 1.6 } else { 1.0 },
                        if in_block {
                            accent
                        } else {
                            accent.gamma_multiply(0.55)
                        },
                    ));

                    if ui.add(btn).on_hover_text(&block.subtitle).clicked() {
                        nav.focus_block(circuit, &block.id, canvas.last_viewport_size);
                        ui.ctx().request_repaint();
                    }
                    if idx % 3 == 2 {
                        ui.end_row();
                    }
                }
            });

        ui.add_space(8.0);

        // Tactical camera & display buttons
        ui.horizontal(|ui| {
            if ui
                .button(RichText::new("[F] Fit").size(10.5))
                .on_hover_text("Fit entire schematic in view")
                .clicked()
            {
                nav.camera_target = None;
                canvas
                    .queued
                    .push(ViewRequest::Command(ViewCommands::FitOnScreen));
            }
            if ui
                .button(RichText::new(" - ").size(10.5).monospace())
                .on_hover_text("Zoom out")
                .clicked()
            {
                nav.camera_target = None;
                canvas.view.zoom = (canvas.view.zoom * 0.8).clamp(0.2, 4.0);
            }
            if ui
                .button(RichText::new(" + ").size(10.5).monospace())
                .on_hover_text("Zoom in")
                .clicked()
            {
                nav.camera_target = None;
                canvas.view.zoom = (canvas.view.zoom * 1.25).clamp(0.2, 4.0);
            }
            ui.toggle_value(
                &mut nav.dim_unconnected_on_net,
                RichText::new("Dim").size(10.5),
            )
            .on_hover_text("Dim unconnected parts while tracing a Net");

            if ui
                .button(RichText::new("Esc").size(10.5))
                .on_hover_text("Clear selection")
                .clicked()
            {
                nav.selection = Selection::None;
            }
        });
    });
}
