use crate::state::{HoverTarget, NavigatorState, Selection, net_highlight_color, net_kind_color};
use crate::symbols::{push_power_flag_shapes, push_symbol_shapes};
use craft_behavior::CanvasView;
use craft_behavior::kurbo::{Point, Size};
use craft_ui::canvas::{Canvas, NavigationOptions, ViewRequest, ViewTarget, canvas_space};
use craft_ui::contract::{Bind, ShowContainer as _};
use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
};
use rts_circuit::model::{Circuit, NetKind, PinSide, Unit, WireSegment};

/// Interactive state for the `craft-ui-canvas` main viewport.
pub struct CanvasState {
    pub view: CanvasView,
    pub queued: Vec<ViewRequest>,
    pub panning: Option<Pos2>,
    pub last_viewport_size: Vec2,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            view: CanvasView::new(Rect::NOTHING, Point::new(1300.0, 760.0), 0.55),
            queued: Vec::new(),
            panning: None,
            last_viewport_size: Vec2::new(1200.0, 620.0),
        }
    }
}

fn doc_to_screen(view: &CanvasView, x: f32, y: f32) -> Pos2 {
    view.to_screen(Point::new(f64::from(x), f64::from(y)))
}

fn text_shape(
    ui: &Ui,
    pos: Pos2,
    anchor: Align2,
    text: impl Into<String>,
    mut font_id: FontId,
    color: Color32,
) -> Shape {
    // Quantize font size to 0.5 pt increments to prevent glyph-atlas thrashing during smooth zooms.
    font_id.size = (font_id.size * 2.0).round() * 0.5;
    let galley = ui.fonts_mut(|f| f.layout_no_wrap(text.into(), font_id, color));
    let rect = anchor.anchor_size(pos, galley.size());
    Shape::galley(rect.min, galley, color)
}

fn dist_point_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq < 1e-4 {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let proj = a + ab * t;
    p.distance(proj)
}

/// Advance smooth RTS camera glide + WASD/arrow panning before drawing.
pub fn update_camera(ctx: &egui::Context, canvas: &mut CanvasState, nav: &mut NavigatorState) {
    // Keyboard WASD / Arrow panning (RTS style)
    let dt = ctx.input(|i| i.stable_dt).clamp(0.001, 0.05) as f64;
    let mut kb_dx = 0.0_f64;
    let mut kb_dy = 0.0_f64;
    ctx.input(|i| {
        if i.key_down(egui::Key::ArrowLeft) || i.key_down(egui::Key::A) {
            kb_dx -= 1.0;
        }
        if i.key_down(egui::Key::ArrowRight) || i.key_down(egui::Key::D) {
            kb_dx += 1.0;
        }
        if i.key_down(egui::Key::ArrowUp) || i.key_down(egui::Key::W) {
            kb_dy -= 1.0;
        }
        if i.key_down(egui::Key::ArrowDown) || i.key_down(egui::Key::S) {
            kb_dy += 1.0;
        }
    });
    if kb_dx != 0.0 || kb_dy != 0.0 {
        nav.camera_target = None;
        let speed = 780.0 / canvas.view.zoom.max(0.2);
        canvas.view.center.x += kb_dx * speed * dt;
        canvas.view.center.y += kb_dy * speed * dt;
        ctx.request_repaint();
    }

    // Smooth camera glide when jumping to a Functional Block, Unit, or Minimap target
    if let Some(target) = nav.camera_target {
        let alpha = (1.0 - (-14.0 * dt).exp()).clamp(0.06, 0.35);
        canvas.view.center.x += (target.center_x - canvas.view.center.x) * alpha;
        canvas.view.center.y += (target.center_y - canvas.view.center.y) * alpha;
        let mut done = (target.center_x - canvas.view.center.x).abs() < 1.0
            && (target.center_y - canvas.view.center.y).abs() < 1.0;

        if let Some(target_zoom) = target.zoom {
            if (target_zoom - canvas.view.zoom).abs() > 0.002 {
                // Log-space zoom interpolation avoids asymmetric acceleration and jitter
                let ratio = (target_zoom / canvas.view.zoom.max(0.05)).powf(alpha);
                canvas.view.zoom *= ratio;
                if (target_zoom - canvas.view.zoom).abs() > 0.003 {
                    done = false;
                }
            }
        }

        if done {
            canvas.view.center.x = target.center_x;
            canvas.view.center.y = target.center_y;
            if let Some(z) = target.zoom {
                canvas.view.zoom = z;
            }
            nav.camera_target = None;
        } else {
            ctx.request_repaint();
        }
    }
}

/// Render the main zoomable interactive schematic inside `craft_ui::canvas::Canvas`.
pub fn show_schematic_canvas(
    ui: &mut Ui,
    circuit: &Circuit,
    canvas: &mut CanvasState,
    nav: &mut NavigatorState,
) {
    let doc_size = Size::new(f64::from(circuit.sheet_width), f64::from(circuit.sheet_height));
    let queued = std::mem::take(&mut canvas.queued);

    let mut nav_opts = NavigationOptions::default();
    nav_opts.overscroll = true;

    let mut pan_delta: Option<Vec2> = None;
    let panning = &mut canvas.panning;
    let last_viewport_size = &mut canvas.last_viewport_size;

    let active_net = nav.active_net().map(str::to_owned);
    let selected_comp = nav.selected_component().map(str::to_owned);
    let highlighted_units = nav.highlighted_units(circuit);
    let dim_others = active_net.is_some() && nav.dim_unconnected_on_net;

    Canvas::new("RTS Schematic Detail View")
        .view(Bind::bound(&mut canvas.view))
        .document(ViewTarget::from(doc_size))
        .queued(&queued)
        .navigation(nav_opts)
        .show(ui, |ui, body| {
            let Some(space) = canvas_space(&body.env) else {
                return;
            };
            let view = space.view;
            let zoom = view.zoom as f32;
            let canvas_rect = view.rect;
            if !canvas_rect.is_positive()
                || !canvas_rect.min.x.is_finite()
                || !canvas_rect.min.y.is_finite()
                || !canvas_rect.max.x.is_finite()
                || !canvas_rect.max.y.is_finite()
            {
                return;
            }
            *last_viewport_size = canvas_rect.size();

            let response = ui.allocate_rect(canvas_rect, Sense::click_and_drag());

            // Collect hit-testable power flags while painting so clicking +12V/-12V/GND flags selects that Net!
            let mut power_flag_hits: Vec<(Rect, String)> = Vec::new();
            let mut shapes: Vec<Shape> = Vec::with_capacity(1024);

            // 1. Sheet background + border
            let sheet_min = doc_to_screen(&view, 0.0, 0.0);
            let sheet_max = doc_to_screen(&view, circuit.sheet_width, circuit.sheet_height);
            let sheet_rect = Rect::from_min_max(sheet_min, sheet_max);
            shapes.push(Shape::rect_filled(
                sheet_rect,
                CornerRadius::same(6),
                Color32::from_rgb(16, 20, 27),
            ));
            shapes.push(Shape::rect_stroke(
                sheet_rect,
                CornerRadius::same(6),
                Stroke::new(1.5, Color32::from_rgb(64, 78, 100)),
                StrokeKind::Outside,
            ));

            // 2. Tactical dot/line grid
            if nav.show_grid && zoom > 0.25 {
                let step = if zoom > 0.65 { 40.0 } else { 80.0 };
                let grid_color = Color32::from_rgba_unmultiplied(78, 96, 122, 34);
                let mut x = step;
                while x < circuit.sheet_width {
                    let p0 = doc_to_screen(&view, x, 0.0);
                    let p1 = doc_to_screen(&view, x, circuit.sheet_height);
                    shapes.push(Shape::line_segment([p0, p1], Stroke::new(1.0, grid_color)));
                    x += step;
                }
                let mut y = step;
                while y < circuit.sheet_height {
                    let p0 = doc_to_screen(&view, 0.0, y);
                    let p1 = doc_to_screen(&view, circuit.sheet_width, y);
                    shapes.push(Shape::line_segment([p0, p1], Stroke::new(1.0, grid_color)));
                    y += step;
                }
            }

            // 3. Functional Block tactical zones
            for block in &circuit.blocks {
                let b_min = doc_to_screen(&view, block.x, block.y);
                let b_max = doc_to_screen(&view, block.x + block.width, block.y + block.height);
                let b_rect = Rect::from_min_max(b_min, b_max);
                let [r, g, b] = block.accent_rgb;
                let fill = Color32::from_rgba_unmultiplied(r, g, b, if dim_others { 8 } else { 15 });
                let border = Color32::from_rgba_unmultiplied(
                    r,
                    g,
                    b,
                    if dim_others { 45 } else { 95 },
                );

                shapes.push(Shape::rect_filled(b_rect, CornerRadius::same(8), fill));
                shapes.push(Shape::rect_stroke(
                    b_rect,
                    CornerRadius::same(8),
                    Stroke::new(1.5, border),
                    StrokeKind::Inside,
                ));

                // Top header bar inside each Functional Block
                let header_h = (28.0 * zoom).clamp(14.0, 34.0);
                let header_rect =
                    Rect::from_min_size(b_rect.min, Vec2::new(b_rect.width(), header_h));
                shapes.push(Shape::rect_filled(
                    header_rect,
                    CornerRadius::same(4),
                    Color32::from_rgba_unmultiplied(r, g, b, if dim_others { 18 } else { 32 }),
                ));
                if zoom > 0.28 {
                    let title_size = (13.0 * zoom).clamp(8.5, 16.0);
                    shapes.push(text_shape(
                        ui,
                        Pos2::new(b_rect.left() + 10.0 * zoom.max(0.5), b_rect.top() + header_h * 0.5),
                        Align2::LEFT_CENTER,
                        format!("[{}] {}", block.hotkey, block.name),
                        FontId::proportional(title_size),
                        Color32::from_rgba_unmultiplied(r, g, b, if dim_others { 120 } else { 235 }),
                    ));
                }
            }

            // 4. Signal Net Wires (draw non-highlighted first, then highlighted Net on top!)
            let hovered_net = match &nav.hover {
                Some(HoverTarget::Net { net_name }) => Some(net_name.as_str()),
                _ => None,
            };

            let draw_net = |shapes: &mut Vec<Shape>, net_name: &str, is_active: bool, is_hovered: bool| {
                let Some(net) = circuit.nets.get(net_name) else {
                    return;
                };
                if net.segments.is_empty() {
                    return;
                }
                let base_color = if is_active {
                    net_highlight_color(net.kind)
                } else if is_hovered {
                    Color32::from_rgb(240, 248, 255)
                } else if dim_others {
                    net_kind_color(net.kind).gamma_multiply(0.24)
                } else {
                    net_kind_color(net.kind)
                };

                let width = if is_active {
                    (3.4 * zoom).clamp(2.2, 6.0)
                } else if is_hovered {
                    (2.8 * zoom).clamp(1.8, 4.5)
                } else {
                    (1.8 * zoom).clamp(1.0, 3.0)
                };

                // Glow underlay for active traced Net
                if is_active {
                    let glow_color = base_color.gamma_multiply(0.28);
                    let glow_w = (10.0 * zoom).clamp(5.0, 16.0);
                    for seg in &net.segments {
                        let a = doc_to_screen(&view, seg.x1, seg.y1);
                        let b = doc_to_screen(&view, seg.x2, seg.y2);
                        shapes.push(Shape::line_segment([a, b], Stroke::new(glow_w, glow_color)));
                    }
                }

                for seg in &net.segments {
                    let a = doc_to_screen(&view, seg.x1, seg.y1);
                    let b = doc_to_screen(&view, seg.x2, seg.y2);
                    shapes.push(Shape::line_segment([a, b], Stroke::new(width, base_color)));
                }

                // Junction dots
                let j_r = if is_active {
                    (4.5 * zoom).clamp(2.5, 7.5)
                } else {
                    (3.0 * zoom).clamp(1.5, 5.0)
                };
                for &(jx, jy) in &net.junctions {
                    let p = doc_to_screen(&view, jx, jy);
                    shapes.push(Shape::circle_filled(p, j_r, base_color));
                }

                // Net name pill on the longest segment when zoomed in or when active
                if (nav.show_net_labels && zoom > 0.55) || is_active || is_hovered {
                    if let Some(seg) = longest_segment(&net.segments) {
                        let mid = doc_to_screen(
                            &view,
                            (seg.x1 + seg.x2) * 0.5,
                            (seg.y1 + seg.y2) * 0.5 - 9.0,
                        );
                        let font_sz = if is_active {
                            (11.5 * zoom).clamp(10.0, 15.0)
                        } else {
                            (9.5 * zoom).clamp(7.5, 12.0)
                        };
                        let label_color = if is_active {
                            Color32::from_rgb(10, 14, 20)
                        } else {
                            base_color
                        };
                        if is_active {
                            let galley = ui.fonts_mut(|f| {
                                f.layout_no_wrap(
                                    net_name.to_owned(),
                                    FontId::monospace(font_sz),
                                    label_color,
                                )
                            });
                            let pad = Vec2::new(5.0, 2.0);
                            let pill = Rect::from_center_size(mid, galley.size() + pad * 2.0);
                            shapes.push(Shape::rect_filled(
                                pill,
                                CornerRadius::same(3),
                                base_color,
                            ));
                            shapes.push(Shape::galley(pill.min + pad, galley, label_color));
                        } else {
                            shapes.push(text_shape(
                                ui,
                                mid,
                                Align2::CENTER_CENTER,
                                net_name,
                                FontId::monospace(font_sz),
                                label_color,
                            ));
                        }
                    }
                }
            };

            for net_name in circuit.nets.keys() {
                if active_net.as_deref() == Some(net_name.as_str()) {
                    continue;
                }
                let is_hov = hovered_net == Some(net_name.as_str());
                draw_net(&mut shapes, net_name, false, is_hov);
            }
            if let Some(ref active) = active_net {
                draw_net(&mut shapes, active, true, false);
            }

            // 5. Units (Components) + Pins + Power Flags
            let hovered_unit = match &nav.hover {
                Some(HoverTarget::Unit { unit_id, .. }) => Some(unit_id.as_str()),
                _ => None,
            };

            for unit in &circuit.units {
                let is_selected_comp = selected_comp.as_deref() == Some(unit.component_ref.as_str());
                let is_on_active_net =
                    active_net.is_some() && highlighted_units.contains(&unit.id);
                let is_focused_on_net = matches!(
                    &nav.selection,
                    Selection::Net {
                        focused_unit: Some(uid),
                        ..
                    } if uid == &unit.id
                );
                let is_hovered = hovered_unit == Some(unit.id.as_str());
                let dimmed = dim_others && !is_on_active_net;

                let (min_x, min_y, max_x, max_y) = unit.body_bounds();
                let body_rect = Rect::from_min_max(
                    doc_to_screen(&view, min_x, min_y),
                    doc_to_screen(&view, max_x, max_y),
                );

                // Selection / Net-connected halo ring
                if is_selected_comp || is_on_active_net || is_hovered {
                    let halo_color = if is_selected_comp || is_focused_on_net {
                        Color32::from_rgb(255, 206, 72)
                    } else if is_on_active_net {
                        active_net
                            .as_deref()
                            .and_then(|n| circuit.nets.get(n))
                            .map(|n| net_highlight_color(n.kind))
                            .unwrap_or(Color32::from_rgb(64, 245, 255))
                    } else {
                        Color32::from_rgb(160, 200, 255)
                    };
                    let pad = (7.0 * zoom).clamp(3.0, 12.0);
                    let halo = body_rect.expand(pad);
                    shapes.push(Shape::rect_filled(
                        halo,
                        CornerRadius::same(6),
                        halo_color.gamma_multiply(if is_selected_comp || is_focused_on_net {
                            0.22
                        } else {
                            0.14
                        }),
                    ));
                    shapes.push(Shape::rect_stroke(
                        halo,
                        CornerRadius::same(6),
                        Stroke::new(
                            if is_selected_comp || is_focused_on_net {
                                2.2
                            } else {
                                1.6
                            },
                            halo_color,
                        ),
                        StrokeKind::Outside,
                    ));
                }

                // Symbol body colors
                let (stroke_color, fill_color) = if is_selected_comp {
                    (
                        Color32::from_rgb(255, 224, 120),
                        Color32::from_rgb(56, 48, 28),
                    )
                } else if is_on_active_net {
                    (
                        Color32::from_rgb(210, 250, 255),
                        Color32::from_rgb(26, 52, 66),
                    )
                } else if dimmed {
                    (
                        Color32::from_rgb(82, 92, 108),
                        Color32::from_rgb(22, 26, 34),
                    )
                } else {
                    (
                        Color32::from_rgb(206, 220, 240),
                        Color32::from_rgb(30, 38, 52),
                    )
                };

                let stroke_w = (1.8 * zoom).clamp(1.0, 3.2);
                push_symbol_shapes(
                    &mut shapes,
                    unit.symbol,
                    body_rect,
                    stroke_color,
                    fill_color,
                    stroke_w,
                );

                // Pins & leads
                for pin in &unit.pins {
                    let (bx, by) = unit.pin_body_pos(pin);
                    let (px, py) = unit.pin_pos(pin);
                    let p_body = doc_to_screen(&view, bx, by);
                    let p_tip = doc_to_screen(&view, px, py);

                    let pin_on_active_net = active_net.is_some()
                        && pin.net.as_deref() == active_net.as_deref();

                    let pin_color = if pin_on_active_net {
                        active_net
                            .as_deref()
                            .and_then(|n| circuit.nets.get(n))
                            .map(|n| net_highlight_color(n.kind))
                            .unwrap_or(Color32::from_rgb(64, 245, 255))
                    } else if dimmed {
                        Color32::from_rgb(76, 86, 102)
                    } else {
                        Color32::from_rgb(164, 182, 206)
                    };

                    shapes.push(Shape::line_segment(
                        [p_body, p_tip],
                        Stroke::new(
                            if pin_on_active_net {
                                (2.8 * zoom).clamp(1.8, 4.5)
                            } else {
                                (1.5 * zoom).clamp(0.9, 2.5)
                            },
                            pin_color,
                        ),
                    ));
                    shapes.push(Shape::circle_filled(
                        p_tip,
                        if pin_on_active_net {
                            (4.2 * zoom).clamp(2.5, 7.0)
                        } else {
                            (2.4 * zoom).clamp(1.2, 4.0)
                        },
                        pin_color,
                    ));

                    // Draw clickable power/ground rail flags
                    if let Some(ref pnet) = pin.net {
                        if let Some(net_obj) = circuit.nets.get(pnet) {
                            if net_obj.kind != NetKind::Signal {
                                let flag_color = if pin_on_active_net {
                                    net_highlight_color(net_obj.kind)
                                } else if dimmed {
                                    net_kind_color(net_obj.kind).gamma_multiply(0.3)
                                } else {
                                    net_kind_color(net_obj.kind)
                                };
                                let hit = push_power_flag_shapes(
                                    &mut shapes,
                                    pnet,
                                    p_tip,
                                    pin.side,
                                    zoom,
                                    flag_color,
                                    pin_on_active_net,
                                );
                                power_flag_hits.push((hit, pnet.clone()));

                                if (zoom > 0.55 || pin_on_active_net) && pnet != "GND" {
                                    let text_pos = match pin.side {
                                        PinSide::Top => Pos2::new(hit.center().x, hit.top() - 4.0),
                                        PinSide::Bottom => {
                                            Pos2::new(hit.center().x, hit.bottom() + 4.0)
                                        }
                                        _ => Pos2::new(hit.center().x, hit.top() - 4.0),
                                    };
                                    shapes.push(text_shape(
                                        ui,
                                        text_pos,
                                        Align2::CENTER_CENTER,
                                        pnet,
                                        FontId::monospace((9.0 * zoom).clamp(7.5, 12.0)),
                                        flag_color,
                                    ));
                                }
                            }
                        }
                    }

                    // Pin number/name when zoomed in
                    if zoom > 0.85 {
                        let label_pos = Pos2::new((p_body.x + p_tip.x) * 0.5, (p_body.y + p_tip.y) * 0.5 - 7.0 * zoom);
                        shapes.push(text_shape(
                            ui,
                            label_pos,
                            Align2::CENTER_CENTER,
                            &pin.number,
                            FontId::monospace((8.5 * zoom).clamp(7.0, 11.0)),
                            if dimmed {
                                Color32::from_rgb(76, 86, 102)
                            } else {
                                Color32::from_rgb(138, 158, 184)
                            },
                        ));
                    }
                }

                // RefDes + Value labels
                if zoom > 0.32 || is_selected_comp || is_on_active_net {
                    let ref_color = if is_selected_comp {
                        Color32::from_rgb(255, 224, 120)
                    } else if is_on_active_net {
                        Color32::from_rgb(230, 252, 255)
                    } else if dimmed {
                        Color32::from_rgb(90, 100, 116)
                    } else {
                        Color32::from_rgb(228, 236, 248)
                    };
                    let ref_font = FontId::monospace((11.5 * zoom).clamp(8.5, 15.0));
                    shapes.push(text_shape(
                        ui,
                        Pos2::new(body_rect.center().x, body_rect.top() - (10.0 * zoom).clamp(6.0, 16.0)),
                        Align2::CENTER_BOTTOM,
                        &unit.unit_label,
                        ref_font,
                        ref_color,
                    ));

                    if zoom > 0.52 {
                        if let Some(comp) = circuit.components.get(&unit.component_ref) {
                            let val_color = if dimmed {
                                Color32::from_rgb(74, 84, 98)
                            } else {
                                Color32::from_rgb(148, 174, 204)
                            };
                            shapes.push(text_shape(
                                ui,
                                Pos2::new(
                                    body_rect.center().x,
                                    body_rect.bottom() + (8.0 * zoom).clamp(5.0, 14.0),
                                ),
                                Align2::CENTER_TOP,
                                &comp.bom.value,
                                FontId::proportional((10.0 * zoom).clamp(7.5, 13.0)),
                                val_color,
                            ));
                        }
                    }
                }
            }

            // Submit all schematic vector shapes into Canvas's picture slot
            space.paint_picture(ui.ctx(), shapes);

            // --- Hit testing for hover & click ---
            let pointer_pos = response.hover_pos();
            nav.hover = pointer_pos.and_then(|pos| {
                hit_test(circuit, &view, pos, &power_flag_hits)
            });

            // Cancel smooth camera glide if user scrolls or drags
            if response.hovered() && ui.input(|i| i.smooth_scroll_delta.length_sq() > 0.0) {
                nav.camera_target = None;
            }

            // Drag to pan (primary drag or middle drag)
            if response.drag_started_by(egui::PointerButton::Primary)
                || response.drag_started_by(egui::PointerButton::Middle)
            {
                if let Some(pos) = response.interact_pointer_pos() {
                    *panning = Some(pos);
                    nav.camera_target = None;
                }
            }
            if let Some(last) = *panning {
                if response.dragged() {
                    if let Some(curr) = response.interact_pointer_pos() {
                        pan_delta = Some(curr - last);
                        *panning = Some(curr);
                    }
                } else {
                    *panning = None;
                }
            }

            // Click to select Component or trace Net
            if response.clicked_by(egui::PointerButton::Primary) {
                if let Some(pos) = response.interact_pointer_pos() {
                    match hit_test(circuit, &view, pos, &power_flag_hits) {
                        Some(HoverTarget::Unit { unit_id, refdes }) => {
                            nav.selection = Selection::Component {
                                refdes,
                                unit_id: Some(unit_id),
                            };
                        }
                        Some(HoverTarget::Net { net_name }) => {
                            nav.selection = Selection::Net {
                                net_name,
                                focused_unit: None,
                            };
                        }
                        None => {
                            nav.selection = Selection::None;
                        }
                    }
                }
            }

            // Cursor feedback
            if panning.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if nav.hover.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        });

    // Apply accumulated pan delta outside `Canvas::show` (borrow-splitting `canvas.view`)
    if let Some(delta) = pan_delta {
        let z = canvas.view.zoom.max(0.05);
        canvas.view.center.x -= f64::from(delta.x) / z;
        canvas.view.center.y -= f64::from(delta.y) / z;
    }
}

fn longest_segment(segs: &[WireSegment]) -> Option<&WireSegment> {
    segs.iter().max_by(|a, b| {
        let la = (a.x2 - a.x1).hypot(a.y2 - a.y1);
        let lb = (b.x2 - b.x1).hypot(b.y2 - b.y1);
        la.total_cmp(&lb)
    })
}

fn hit_test(
    circuit: &Circuit,
    view: &CanvasView,
    screen_pos: Pos2,
    power_flag_hits: &[(Rect, String)],
) -> Option<HoverTarget> {
    // 1. Power/ground flags (small explicit click targets)
    for (rect, net_name) in power_flag_hits {
        if rect.expand(4.0).contains(screen_pos) {
            return Some(HoverTarget::Net {
                net_name: net_name.clone(),
            });
        }
    }

    // 2. Unit symbol bodies
    for unit in &circuit.units {
        if unit_screen_rect(unit, view).expand(6.0).contains(screen_pos) {
            return Some(HoverTarget::Unit {
                unit_id: unit.id.clone(),
                refdes: unit.component_ref.clone(),
            });
        }
    }

    // 3. Signal net wire segments (within 8 px in screen space)
    let mut best_net: Option<(f32, &str)> = None;
    for (net_name, net) in &circuit.nets {
        for seg in &net.segments {
            let a = doc_to_screen(view, seg.x1, seg.y1);
            let b = doc_to_screen(view, seg.x2, seg.y2);
            let d = dist_point_to_segment(screen_pos, a, b);
            if d <= 8.5 && best_net.is_none_or(|(best_d, _)| d < best_d) {
                best_net = Some((d, net_name.as_str()));
            }
        }
    }
    if let Some((_, net_name)) = best_net {
        return Some(HoverTarget::Net {
            net_name: net_name.to_owned(),
        });
    }

    None
}

fn unit_screen_rect(unit: &Unit, view: &CanvasView) -> Rect {
    let (min_x, min_y, max_x, max_y) = unit.body_bounds();
    Rect::from_min_max(
        doc_to_screen(view, min_x, min_y),
        doc_to_screen(view, max_x, max_y),
    )
}
