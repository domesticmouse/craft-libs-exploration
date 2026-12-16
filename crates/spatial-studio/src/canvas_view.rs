use circuit_core::model::{
    Circuit, ErcSeverity, LayerId, PinSide, SchematicLabelKind, SymbolKind, Unit,
};
use craft_behavior::kurbo::{Point, Size};
use craft_behavior::CanvasView;
use craft_review::comments::ThreadId;
use craft_review::ui::{CommentPin, CommentPins};
use craft_ui::canvas::{Canvas, NavigationOptions, ViewRequest, ViewTarget, canvas_space};
use craft_ui::contract::{Bind, ShowContainer as _};
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, Vec2};

/// Active drag target on the Schematic canvas.
#[derive(Clone, Debug, PartialEq)]
pub enum CanvasDrag {
    Unit {
        unit_id: String,
        grab_offset: Vec2,
    },
    Label {
        label_id: String,
        grab_offset: Vec2,
    },
    Pan {
        last_screen: Pos2,
    },
}

/// Interactive state for the spatial canvas.
pub struct CanvasState {
    pub view: CanvasView,
    pub queued: Vec<ViewRequest>,
    pub drag: Option<CanvasDrag>,
    pub show_grid: bool,
    pub snap_to_grid: bool,
    pub add_pin_mode: bool,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            view: CanvasView::new(Rect::NOTHING, Point::new(700.0, 420.0), 1.0),
            queued: Vec::new(),
            drag: None,
            show_grid: true,
            snap_to_grid: true,
            add_pin_mode: false,
        }
    }
}

fn doc_to_screen(view: &CanvasView, x: f32, y: f32) -> Pos2 {
    view.to_screen(Point::new(f64::from(x), f64::from(y)))
}

fn screen_to_doc(view: &CanvasView, pos: Pos2) -> (f32, f32) {
    let p = view.to_doc(pos);
    (p.x as f32, p.y as f32)
}

fn snap(v: f32, enabled: bool) -> f32 {
    if enabled {
        (v / 10.0).round() * 10.0
    } else {
        v
    }
}

/// Render the interactive `craft-ui-canvas` Schematic and `craft-review` CommentPins.
pub fn show_schematic_canvas(ui: &mut Ui, circuit: &mut Circuit, state: &mut CanvasState) {
    let doc_size = Size::new(f64::from(circuit.sheet_width), f64::from(circuit.sheet_height));
    let queued = std::mem::take(&mut state.queued);

    let mut nav = NavigationOptions::default();
    nav.overscroll = true;
    let mut pan_delta: Option<Vec2> = None;
    let show_grid = state.show_grid;
    let snap_to_grid = state.snap_to_grid;
    let drag = &mut state.drag;
    let add_pin_mode = &mut state.add_pin_mode;

    Canvas::new("Schematic Canvas")
        .view(Bind::bound(&mut state.view))
        .document(ViewTarget::from(doc_size))
        .queued(&queued)
        .navigation(nav)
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

            // Allocate interactive layer over the canvas for hit-testing symbols, labels, wires, and Shift/Space-pan.
            let response = ui.allocate_rect(canvas_rect, Sense::click_and_drag());
            let painter = ui.painter_at(canvas_rect);

            // 1. Sheet background + subtle grid
            let sheet_min = doc_to_screen(&view, 0.0, 0.0);
            let sheet_max = doc_to_screen(&view, circuit.sheet_width, circuit.sheet_height);
            let sheet_rect = Rect::from_min_max(sheet_min, sheet_max);
            painter.rect_filled(sheet_rect, CornerRadius::same(4), Color32::from_rgb(20, 23, 29));
            painter.rect_stroke(
                sheet_rect,
                CornerRadius::same(4),
                Stroke::new(1.5, Color32::from_rgb(60, 68, 82)),
                StrokeKind::Outside,
            );

            if show_grid && zoom >= 0.45 {
                let step = if zoom < 0.75 { 40.0 } else { 20.0 };
                let grid_color = Color32::from_rgba_unmultiplied(90, 102, 124, 34);
                let mut x = step;
                while x < circuit.sheet_width {
                    let a = doc_to_screen(&view, x, 0.0);
                    let b = doc_to_screen(&view, x, circuit.sheet_height);
                    painter.line_segment([a, b], Stroke::new(1.0, grid_color));
                    x += step;
                }
                let mut y = step;
                while y < circuit.sheet_height {
                    let a = doc_to_screen(&view, 0.0, y);
                    let b = doc_to_screen(&view, circuit.sheet_width, y);
                    painter.line_segment([a, b], Stroke::new(1.0, grid_color));
                    y += step;
                }
            }

            // 2. Functional Block frames
            if circuit.is_layer_visible(LayerId::BlockFrames) {
                for block in &circuit.blocks {
                    let min = doc_to_screen(&view, block.x, block.y);
                    let max = doc_to_screen(&view, block.x + block.width, block.y + block.height);
                    let rect = Rect::from_min_max(min, max);
                    painter.rect_filled(
                        rect,
                        CornerRadius::same(6),
                        Color32::from_rgba_unmultiplied(34, 42, 56, 70),
                    );
                    painter.rect_stroke(
                        rect,
                        CornerRadius::same(6),
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(98, 120, 155, 110)),
                        StrokeKind::Inside,
                    );
                    painter.text(
                        Pos2::new(min.x + 10.0 * zoom.clamp(0.6, 1.4), min.y + 8.0 * zoom.clamp(0.6, 1.4)),
                        Align2::LEFT_TOP,
                        &block.name,
                        FontId::proportional((13.0 * zoom).clamp(9.0, 18.0)),
                        Color32::from_rgb(156, 174, 204),
                    );
                }
            }

            // 3. Signal Nets & Power Rails (orthogonal Manhattan segments)
            let wire_segments = collect_net_segments(circuit, &view);
            for seg in &wire_segments {
                let visible = if seg.is_power {
                    circuit.is_layer_visible(LayerId::PowerRails)
                } else {
                    circuit.is_layer_visible(LayerId::SignalNets)
                };
                if !visible {
                    continue;
                }
                let highlighted = circuit.highlighted_net.as_deref() == Some(seg.net_name.as_str());
                let dimmed = circuit.highlighted_net.is_some() && !highlighted;
                let base = Color32::from_rgb(seg.color[0], seg.color[1], seg.color[2]);
                let color = if highlighted {
                    Color32::from_rgb(255, 224, 102)
                } else if dimmed {
                    Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 60)
                } else {
                    base
                };
                let width = if highlighted {
                    (3.4 * zoom).clamp(2.0, 6.0)
                } else {
                    (1.8 * zoom).clamp(1.0, 3.5)
                };
                for w in seg.points.windows(2) {
                    painter.line_segment([w[0], w[1]], Stroke::new(width, color));
                }
                if highlighted && seg.points.len() >= 2 {
                    let mid = seg.points[seg.points.len() / 2];
                    painter.text(
                        Pos2::new(mid.x, mid.y - 8.0),
                        Align2::CENTER_BOTTOM,
                        &seg.net_name,
                        FontId::monospace((11.0 * zoom).clamp(9.0, 15.0)),
                        Color32::from_rgb(255, 232, 138),
                    );
                }
            }

            // 4. Component / Unit symbols
            let erc = circuit.run_erc();
            if circuit.is_layer_visible(LayerId::Symbols) {
                for unit in &circuit.units {
                    let selected = circuit.selected_unit.as_deref() == Some(unit.id.as_str());
                    paint_unit(&painter, &view, unit, selected, circuit.highlighted_net.as_deref());
                }
            }

            // 5. Independently draggable Schematic Labels
            if circuit.is_layer_visible(LayerId::SchematicLabels) {
                for unit in &circuit.units {
                    let selected = circuit.selected_unit.as_deref() == Some(unit.id.as_str());
                    for lbl in &unit.labels {
                        let pos = doc_to_screen(&view, unit.x + lbl.offset_x, unit.y + lbl.offset_y);
                        let color = match lbl.kind {
                            SchematicLabelKind::RefDes => {
                                if selected {
                                    Color32::from_rgb(255, 230, 130)
                                } else {
                                    Color32::from_rgb(228, 235, 246)
                                }
                            }
                            SchematicLabelKind::Value => Color32::from_rgb(154, 178, 208),
                        };
                        let font = match lbl.kind {
                            SchematicLabelKind::RefDes => FontId::monospace((12.0 * zoom).clamp(8.0, 18.0)),
                            SchematicLabelKind::Value => FontId::proportional((10.5 * zoom).clamp(7.5, 15.0)),
                        };
                        painter.text(pos, Align2::CENTER_CENTER, &lbl.text, font, color);
                    }
                }
            }

            // 6. ERC fault badges
            if circuit.is_layer_visible(LayerId::ErcBadges) {
                for diag in &erc {
                    let Some(uid) = diag.unit_id.as_deref() else { continue };
                    let Some(unit) = circuit.unit(uid) else { continue };
                    let (dx, dy) = if let Some(pin_no) = diag.pin_number.as_deref()
                        && let Some(pin) = unit.pins.iter().find(|p| p.number == pin_no)
                    {
                        unit.pin_pos(pin)
                    } else {
                        (unit.x + unit.width * 0.5, unit.y - unit.height * 0.5)
                    };
                    let p = doc_to_screen(&view, dx, dy);
                    let badge_color = match diag.severity {
                        ErcSeverity::Error => Color32::from_rgb(239, 83, 80),
                        ErcSeverity::Warning => Color32::from_rgb(255, 179, 0),
                    };
                    let r = (7.5 * zoom).clamp(5.0, 12.0);
                    painter.circle_filled(p, r, badge_color);
                    painter.circle_stroke(p, r + 2.0, Stroke::new(1.5, Color32::WHITE));
                    painter.text(
                        p,
                        Align2::CENTER_CENTER,
                        "!",
                        FontId::monospace((10.0 * zoom).clamp(8.0, 14.0)),
                        Color32::BLACK,
                    );
                }
            }

            // 7. Pointer interaction: add review pin, drag labels, drag units, click net/unit
            if let Some(delta) = handle_canvas_interaction(
                ui,
                &response,
                circuit,
                drag,
                add_pin_mode,
                snap_to_grid,
                &view,
                &wire_segments,
            ) {
                pan_delta = Some(delta);
            }

            // 8. Real `craft-review` CommentPins overlay
            if circuit.is_layer_visible(LayerId::ReviewPins) {
                let pin_models: Vec<CommentPin<'_>> = circuit
                    .review_pins
                    .iter()
                    .map(|p| {
                        let screen = doc_to_screen(&view, p.x, p.y);
                        let first_text = p
                            .messages
                            .first()
                            .map(|m| m.text.as_str())
                            .unwrap_or("Review pin");
                        CommentPin::new(ThreadId(p.id), screen, &p.author, first_text, p.color)
                            .unread(p.unread)
                            .resolved(p.resolved)
                    })
                    .collect();

                let open_id = circuit.open_review_pin.map(ThreadId);
                let out = CommentPins::new("Review Pins", &pin_models, "Brett")
                    .open(open_id)
                    .show(ui);

                if let Some(opened) = out.opened {
                    circuit.open_review_pin = Some(opened.0);
                    if let Some(pin) = circuit.review_pins.iter_mut().find(|p| p.id == opened.0) {
                        pin.unread = false;
                        if let Some(ref target) = pin.target_ref {
                            circuit.selected_unit = Some(target.clone());
                        }
                    }
                }
                if out.closed.is_some() {
                    circuit.open_review_pin = None;
                }
                if let Some(moved) = out.moved {
                    let (nx, ny) = screen_to_doc(&view, moved.to);
                    if let Some(pin) = circuit.review_pins.iter_mut().find(|p| p.id == moved.thread.0) {
                        pin.x = nx;
                        pin.y = ny;
                    }
                }
            }
        });

    if let Some(delta) = pan_delta {
        let z = state.view.zoom.max(0.05);
        state.view.center.x -= f64::from(delta.x) / z;
        state.view.center.y -= f64::from(delta.y) / z;
    }
}

struct WireSegment {
    net_name: String,
    is_power: bool,
    color: [u8; 3],
    points: Vec<Pos2>,
}

fn collect_net_segments(circuit: &Circuit, view: &CanvasView) -> Vec<WireSegment> {
    let mut out = Vec::new();
    for net in &circuit.nets {
        let mut pin_pts: Vec<(f32, f32)> = Vec::new();
        for unit in &circuit.units {
            for pin in &unit.pins {
                if pin.net.as_deref() == Some(net.name.as_str()) {
                    pin_pts.push(unit.pin_pos(pin));
                }
            }
        }
        if pin_pts.len() < 2 {
            continue;
        }
        // Star/chain orthogonal routing: connect consecutive pins sorted by x for tidy Manhattan wires.
        pin_pts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        for pair in pin_pts.windows(2) {
            let (x1, y1) = pair[0];
            let (x2, y2) = pair[1];
            let mid_x = (x1 + x2) * 0.5;
            let pts = vec![
                doc_to_screen(view, x1, y1),
                doc_to_screen(view, mid_x, y1),
                doc_to_screen(view, mid_x, y2),
                doc_to_screen(view, x2, y2),
            ];
            out.push(WireSegment {
                net_name: net.name.clone(),
                is_power: net.is_power,
                color: net.color,
                points: pts,
            });
        }
    }
    out
}

fn paint_unit(
    painter: &egui::Painter,
    view: &CanvasView,
    unit: &Unit,
    selected: bool,
    highlighted_net: Option<&str>,
) {
    let zoom = view.zoom as f32;
    let min = doc_to_screen(view, unit.x - unit.width * 0.5, unit.y - unit.height * 0.5);
    let max = doc_to_screen(view, unit.x + unit.width * 0.5, unit.y + unit.height * 0.5);
    let rect = Rect::from_min_max(min, max);

    let fill = if selected {
        Color32::from_rgb(46, 62, 88)
    } else {
        Color32::from_rgb(31, 37, 48)
    };
    let stroke_color = if selected {
        Color32::from_rgb(255, 213, 79)
    } else {
        Color32::from_rgb(138, 162, 198)
    };
    let stroke = Stroke::new(if selected { 2.2 } else { 1.4 }, stroke_color);

    match unit.symbol {
        SymbolKind::OpAmp => {
            let pts = vec![
                rect.left_top(),
                rect.left_bottom(),
                Pos2::new(rect.right(), rect.center().y),
            ];
            painter.add(egui::Shape::convex_polygon(pts, fill, stroke));
            painter.text(
                Pos2::new(rect.left() + 8.0 * zoom, rect.center().y - 12.0 * zoom),
                Align2::LEFT_CENTER,
                "+",
                FontId::monospace((11.0 * zoom).clamp(7.0, 15.0)),
                Color32::from_rgb(180, 210, 240),
            );
            painter.text(
                Pos2::new(rect.left() + 8.0 * zoom, rect.center().y + 12.0 * zoom),
                Align2::LEFT_CENTER,
                "-",
                FontId::monospace((11.0 * zoom).clamp(7.0, 15.0)),
                Color32::from_rgb(180, 210, 240),
            );
        }
        SymbolKind::Capacitor => {
            painter.rect_filled(rect, CornerRadius::same(3), fill);
            painter.rect_stroke(rect, CornerRadius::same(3), stroke, StrokeKind::Inside);
            let cx = rect.center().x;
            let gap = 4.0 * zoom;
            painter.line_segment(
                [Pos2::new(cx - gap, rect.top() + 5.0 * zoom), Pos2::new(cx - gap, rect.bottom() - 5.0 * zoom)],
                Stroke::new(2.0, stroke_color),
            );
            painter.line_segment(
                [Pos2::new(cx + gap, rect.top() + 5.0 * zoom), Pos2::new(cx + gap, rect.bottom() - 5.0 * zoom)],
                Stroke::new(2.0, stroke_color),
            );
        }
        SymbolKind::DualDiode => {
            painter.rect_filled(rect, CornerRadius::same(4), fill);
            painter.rect_stroke(rect, CornerRadius::same(4), stroke, StrokeKind::Inside);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                ">|>|",
                FontId::monospace((11.0 * zoom).clamp(8.0, 16.0)),
                Color32::from_rgb(235, 195, 120),
            );
        }
        SymbolKind::Potentiometer => {
            painter.rect_filled(rect, CornerRadius::same(4), fill);
            painter.rect_stroke(rect, CornerRadius::same(4), stroke, StrokeKind::Inside);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "POT",
                FontId::monospace((10.0 * zoom).clamp(7.5, 14.0)),
                Color32::from_rgb(156, 220, 254),
            );
        }
        SymbolKind::Jack => {
            painter.rect_filled(rect, CornerRadius::same(6), fill);
            painter.rect_stroke(rect, CornerRadius::same(6), stroke, StrokeKind::Inside);
            painter.circle_stroke(rect.center(), (9.0 * zoom).clamp(4.0, 14.0), stroke);
        }
        SymbolKind::PowerUnit | SymbolKind::Resistor => {
            painter.rect_filled(rect, CornerRadius::same(3), fill);
            painter.rect_stroke(rect, CornerRadius::same(3), stroke, StrokeKind::Inside);
            let glyph = if unit.symbol == SymbolKind::PowerUnit { "PWR" } else { "RES" };
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                glyph,
                FontId::monospace((10.0 * zoom).clamp(7.0, 14.0)),
                Color32::from_rgb(165, 185, 210),
            );
        }
    }

    // Draw pins + pin numbers
    for pin in &unit.pins {
        let (bx, by) = unit.pin_body_pos(pin);
        let (px, py) = unit.pin_pos(pin);
        let body_s = doc_to_screen(view, bx, by);
        let pin_s = doc_to_screen(view, px, py);
        let is_hl = highlighted_net.is_some() && pin.net.as_deref() == highlighted_net;
        let pin_color = if pin.net.is_none() {
            Color32::from_rgb(244, 67, 54)
        } else if is_hl {
            Color32::from_rgb(255, 224, 102)
        } else {
            Color32::from_rgb(185, 200, 220)
        };
        painter.line_segment([body_s, pin_s], Stroke::new((1.6 * zoom).clamp(1.0, 3.0), pin_color));
        painter.circle_filled(pin_s, (3.2 * zoom).clamp(2.0, 5.5), pin_color);

        if zoom >= 0.6 {
            let label_offset = match pin.side {
                PinSide::Left => Vec2::new(-5.0, -7.0),
                PinSide::Right => Vec2::new(5.0, -7.0),
                PinSide::Top => Vec2::new(7.0, -4.0),
                PinSide::Bottom => Vec2::new(7.0, 6.0),
            };
            painter.text(
                pin_s + label_offset,
                Align2::CENTER_CENTER,
                &pin.number,
                FontId::monospace((9.0 * zoom).clamp(7.0, 13.0)),
                Color32::from_rgb(142, 158, 180),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_canvas_interaction(
    ui: &Ui,
    response: &egui::Response,
    circuit: &mut Circuit,
    drag: &mut Option<CanvasDrag>,
    add_pin_mode: &mut bool,
    snap_to_grid: bool,
    view: &CanvasView,
    wire_segments: &[WireSegment],
) -> Option<Vec2> {
    let pointer_pos = response.interact_pointer_pos();
    let mut pan_delta = None;

    // Add Review Pin mode on click
    if *add_pin_mode && response.clicked() && let Some(pos) = pointer_pos {
        let (dx, dy) = screen_to_doc(view, pos);
        let id = circuit.next_review_id;
        circuit.next_review_id += 1;
        circuit.review_pins.push(circuit_core::model::ReviewPin {
            id,
            author: "Brett".into(),
            color: [245, 166, 35],
            x: dx,
            y: dy,
            target_ref: circuit.selected_unit.clone(),
            resolved: false,
            unread: false,
            messages: vec![circuit_core::model::ReviewMessage {
                author: "Brett".into(),
                text: format!("New review note at ({:.0}, {:.0})", dx, dy),
            }],
        });
        circuit.open_review_pin = Some(id);
        *add_pin_mode = false;
        return None;
    }

    // Begin drag
    if response.drag_started() && let Some(pos) = pointer_pos {
        let space_held = ui.input(|i| i.key_down(egui::Key::Space));
        if space_held || ui.input(|i| i.pointer.middle_down()) {
            *drag = Some(CanvasDrag::Pan { last_screen: pos });
        } else if let Some((lbl_id, grab_offset)) = hit_test_label(circuit, view, pos) {
            *drag = Some(CanvasDrag::Label { label_id: lbl_id, grab_offset });
        } else if let Some((unit_id, grab_offset)) = hit_test_unit(circuit, view, pos) {
            circuit.selected_unit = Some(unit_id.clone());
            *drag = Some(CanvasDrag::Unit { unit_id, grab_offset });
        } else {
            // Drag on empty canvas pans smoothly too!
            *drag = Some(CanvasDrag::Pan { last_screen: pos });
        }
    }

    // Continue drag
    if response.dragged() && let Some(pos) = pointer_pos {
        match drag.clone() {
            Some(CanvasDrag::Unit { unit_id, grab_offset }) => {
                let (dx, dy) = screen_to_doc(view, pos);
                let max_x = circuit.sheet_width - 40.0;
                let max_y = circuit.sheet_height - 40.0;
                if let Some(u) = circuit.unit_mut(&unit_id) {
                    u.x = snap(dx - grab_offset.x, snap_to_grid).clamp(40.0, max_x);
                    u.y = snap(dy - grab_offset.y, snap_to_grid).clamp(40.0, max_y);
                }
            }
            Some(CanvasDrag::Label { label_id, grab_offset }) => {
                let (dx, dy) = screen_to_doc(view, pos);
                for u in &mut circuit.units {
                    if let Some(lbl) = u.labels.iter_mut().find(|l| l.id == label_id) {
                        lbl.offset_x = snap(dx - u.x - grab_offset.x, false);
                        lbl.offset_y = snap(dy - u.y - grab_offset.y, false);
                        break;
                    }
                }
            }
            Some(CanvasDrag::Pan { last_screen }) => {
                pan_delta = Some(pos - last_screen);
                *drag = Some(CanvasDrag::Pan { last_screen: pos });
            }
            None => {}
        }
    }

    if response.drag_stopped() {
        *drag = None;
    }

    // Click selection: pins -> wires -> units -> clear
    if response.clicked() && let Some(pos) = pointer_pos {
        if let Some(net_name) = hit_test_pin_net(circuit, view, pos) {
            circuit.highlighted_net = Some(net_name);
        } else if let Some((unit_id, _)) = hit_test_unit(circuit, view, pos) {
            circuit.selected_unit = Some(unit_id);
        } else if let Some(net_name) = hit_test_wire(wire_segments, pos) {
            circuit.highlighted_net = Some(net_name);
        } else {
            circuit.highlighted_net = None;
        }
    }

    pan_delta
}

fn hit_test_label(circuit: &Circuit, view: &CanvasView, screen_pos: Pos2) -> Option<(String, Vec2)> {
    if !circuit.is_layer_visible(LayerId::SchematicLabels) {
        return None;
    }
    let (dx, dy) = screen_to_doc(view, screen_pos);
    for u in &circuit.units {
        for lbl in &u.labels {
            let lx = u.x + lbl.offset_x;
            let ly = u.y + lbl.offset_y;
            let ls = doc_to_screen(view, lx, ly);
            let rect = Rect::from_center_size(ls, Vec2::new(56.0, 18.0));
            if rect.contains(screen_pos) {
                return Some((lbl.id.clone(), Vec2::new(dx - lx, dy - ly)));
            }
        }
    }
    None
}

fn hit_test_unit(circuit: &Circuit, view: &CanvasView, screen_pos: Pos2) -> Option<(String, Vec2)> {
    if !circuit.is_layer_visible(LayerId::Symbols) {
        return None;
    }
    let (dx, dy) = screen_to_doc(view, screen_pos);
    for u in circuit.units.iter().rev() {
        let min = doc_to_screen(view, u.x - u.width * 0.5, u.y - u.height * 0.5);
        let max = doc_to_screen(view, u.x + u.width * 0.5, u.y + u.height * 0.5);
        if Rect::from_min_max(min, max).contains(screen_pos) {
            return Some((u.id.clone(), Vec2::new(dx - u.x, dy - u.y)));
        }
    }
    None
}

fn hit_test_pin_net(circuit: &Circuit, view: &CanvasView, screen_pos: Pos2) -> Option<String> {
    for u in &circuit.units {
        for pin in &u.pins {
            let (px, py) = u.pin_pos(pin);
            let ps = doc_to_screen(view, px, py);
            if ps.distance(screen_pos) <= 10.0 {
                return pin.net.clone();
            }
        }
    }
    None
}

fn hit_test_wire(segments: &[WireSegment], screen_pos: Pos2) -> Option<String> {
    let mut best: Option<(f32, String)> = None;
    for seg in segments {
        for w in seg.points.windows(2) {
            let d = dist_to_segment(screen_pos, w[0], w[1]);
            if d <= 8.0 && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                best = Some((d, seg.net_name.clone()));
            }
        }
    }
    best.map(|(_, name)| name)
}

fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let len_sq = ab.length_sq();
    if len_sq < f32::EPSILON {
        return p.distance(a);
    }
    let t = ((p - a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let proj = a + ab * t;
    p.distance(proj)
}
