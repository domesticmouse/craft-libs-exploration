use circuit_core::model::{
    Circuit, ErcSeverity, LayerId, PinSide, SchematicLabelKind, SymbolKind, Unit,
};
use craft_behavior::CanvasView;
use craft_behavior::kurbo::{Point, Size};
use craft_review::comments::ThreadId;
use craft_review::ui::{CommentPin, CommentPins};
use craft_ui::canvas::{Canvas, NavigationOptions, ViewRequest, ViewTarget, canvas_space};
use craft_ui::contract::{Bind, ShowContainer as _};
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};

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

fn text_shape(
    ui: &Ui,
    pos: Pos2,
    anchor: Align2,
    text: impl Into<String>,
    font_id: FontId,
    color: Color32,
) -> Shape {
    let galley = ui.fonts_mut(|f| f.layout_no_wrap(text.into(), font_id, color));
    let rect = anchor.anchor_size(pos, galley.size());
    Shape::galley(rect.min, galley, color)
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

            // Allocate interactive layer over the canvas for hit-testing symbols, labels, wires, and panning.
            let response = ui.allocate_rect(canvas_rect, Sense::click_and_drag());

            // Collect all schematic vector shapes and submit via `space.paint_picture(...)` so `Canvas`
            // draws them in its picture slot ABOVE its background surface and UNDERNEATH `CommentPins`.
            let mut shapes: Vec<Shape> = Vec::with_capacity(512);

            // 1. Schematic sheet background, border, and dot/line grid
            let sheet_min = doc_to_screen(&view, 0.0, 0.0);
            let sheet_max = doc_to_screen(&view, circuit.sheet_width, circuit.sheet_height);
            let sheet_rect = Rect::from_min_max(sheet_min, sheet_max);
            shapes.push(Shape::rect_filled(
                sheet_rect,
                CornerRadius::same(4),
                Color32::from_rgb(20, 24, 31),
            ));
            shapes.push(Shape::rect_stroke(
                sheet_rect,
                CornerRadius::same(4),
                Stroke::new(1.5, Color32::from_rgb(74, 86, 108)),
                StrokeKind::Outside,
            ));

            // Title block in bottom-right of schematic sheet
            let tb_min = doc_to_screen(&view, circuit.sheet_width - 330.0, circuit.sheet_height - 54.0);
            let tb_max = doc_to_screen(&view, circuit.sheet_width - 12.0, circuit.sheet_height - 12.0);
            let tb_rect = Rect::from_min_max(tb_min, tb_max);
            shapes.push(Shape::rect_stroke(
                tb_rect,
                CornerRadius::ZERO,
                Stroke::new(1.0, Color32::from_rgb(80, 94, 118)),
                StrokeKind::Inside,
            ));
            shapes.push(text_shape(
                ui,
                Pos2::new(tb_min.x + 8.0 * zoom.clamp(0.6, 1.4), tb_min.y + 8.0 * zoom.clamp(0.6, 1.4)),
                Align2::LEFT_TOP,
                &circuit.name,
                FontId::monospace((11.5 * zoom).clamp(7.5, 16.0)),
                Color32::from_rgb(198, 212, 232),
            ));
            shapes.push(text_shape(
                ui,
                Pos2::new(tb_min.x + 8.0 * zoom.clamp(0.6, 1.4), tb_max.y - 8.0 * zoom.clamp(0.6, 1.4)),
                Align2::LEFT_BOTTOM,
                "SHEET 1/1  |  EURORACK +/-12V  |  PROTOTYPE 1",
                FontId::monospace((9.0 * zoom).clamp(6.5, 13.0)),
                Color32::from_rgb(122, 138, 165),
            ));

            if show_grid && zoom >= 0.4 {
                let step = if zoom < 0.75 { 40.0 } else { 20.0 };
                let grid_color = Color32::from_rgba_unmultiplied(96, 112, 140, 32);
                let mut x = step;
                while x < circuit.sheet_width {
                    shapes.push(Shape::line_segment(
                        [doc_to_screen(&view, x, 0.0), doc_to_screen(&view, x, circuit.sheet_height)],
                        Stroke::new(1.0, grid_color),
                    ));
                    x += step;
                }
                let mut y = step;
                while y < circuit.sheet_height {
                    shapes.push(Shape::line_segment(
                        [doc_to_screen(&view, 0.0, y), doc_to_screen(&view, circuit.sheet_width, y)],
                        Stroke::new(1.0, grid_color),
                    ));
                    y += step;
                }
            }

            // 2. Functional Block frames
            if circuit.is_layer_visible(LayerId::BlockFrames) {
                for block in &circuit.blocks {
                    let min = doc_to_screen(&view, block.x, block.y);
                    let max = doc_to_screen(&view, block.x + block.width, block.y + block.height);
                    let rect = Rect::from_min_max(min, max);
                    shapes.push(Shape::rect_filled(
                        rect,
                        CornerRadius::same(6),
                        Color32::from_rgba_unmultiplied(32, 42, 58, 65),
                    ));
                    shapes.push(Shape::rect_stroke(
                        rect,
                        CornerRadius::same(6),
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(95, 122, 162, 120)),
                        StrokeKind::Inside,
                    ));
                    shapes.push(text_shape(
                        ui,
                        Pos2::new(min.x + 10.0 * zoom.clamp(0.6, 1.4), min.y + 8.0 * zoom.clamp(0.6, 1.4)),
                        Align2::LEFT_TOP,
                        &block.name,
                        FontId::proportional((13.0 * zoom).clamp(9.0, 18.0)),
                        Color32::from_rgb(162, 184, 218),
                    ));
                }
            }

            // 3. Signal Nets (orthogonal Manhattan wires; power rails render as clean schematic power/GND flags!)
            let wire_segments = collect_signal_net_segments(circuit, &view);
            if circuit.is_layer_visible(LayerId::SignalNets) {
                for seg in &wire_segments {
                    let highlighted =
                        circuit.highlighted_net.as_deref() == Some(seg.net_name.as_str());
                    let dimmed = circuit.highlighted_net.is_some() && !highlighted;
                    let base = Color32::from_rgb(seg.color[0], seg.color[1], seg.color[2]);
                    let color = if highlighted {
                        Color32::from_rgb(255, 224, 102)
                    } else if dimmed {
                        Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 65)
                    } else {
                        base
                    };
                    let width = if highlighted {
                        (3.2 * zoom).clamp(2.0, 5.5)
                    } else {
                        (1.8 * zoom).clamp(1.1, 3.2)
                    };
                    for w in seg.points.windows(2) {
                        shapes.push(Shape::line_segment([w[0], w[1]], Stroke::new(width, color)));
                    }
                    // Junction dot at bends when highlighted or on multi-pin nets
                    if highlighted && seg.points.len() >= 2 {
                        let mid = seg.points[seg.points.len() / 2];
                        shapes.push(text_shape(
                            ui,
                            Pos2::new(mid.x, mid.y - 7.0),
                            Align2::CENTER_BOTTOM,
                            &seg.net_name,
                            FontId::monospace((11.0 * zoom).clamp(8.5, 15.0)),
                            Color32::from_rgb(255, 232, 138),
                        ));
                    }
                }
            }

            // 4. Component / Unit schematic symbols + Power Rail flags
            let erc = circuit.run_erc();
            if circuit.is_layer_visible(LayerId::Symbols) {
                let show_power = circuit.is_layer_visible(LayerId::PowerRails);
                for unit in &circuit.units {
                    let selected = circuit.selected_unit.as_deref() == Some(unit.id.as_str());
                    paint_unit(
                        ui,
                        &mut shapes,
                        &view,
                        unit,
                        selected,
                        circuit.highlighted_net.as_deref(),
                        show_power,
                    );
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
                                    Color32::from_rgb(232, 238, 248)
                                }
                            }
                            SchematicLabelKind::Value => Color32::from_rgb(148, 178, 212),
                        };
                        let font = match lbl.kind {
                            SchematicLabelKind::RefDes => {
                                FontId::monospace((12.0 * zoom).clamp(8.0, 18.0))
                            }
                            SchematicLabelKind::Value => {
                                FontId::proportional((10.5 * zoom).clamp(7.5, 15.0))
                            }
                        };
                        shapes.push(text_shape(ui, pos, Align2::CENTER_CENTER, &lbl.text, font, color));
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
                    shapes.push(Shape::circle_filled(p, r, badge_color));
                    shapes.push(Shape::circle_stroke(p, r + 1.8, Stroke::new(1.5, Color32::WHITE)));
                    shapes.push(text_shape(
                        ui,
                        p,
                        Align2::CENTER_CENTER,
                        "!",
                        FontId::monospace((10.0 * zoom).clamp(8.0, 14.0)),
                        Color32::BLACK,
                    ));
                }
            }

            // Submit all schematic shapes to `Canvas`'s reserved picture slot!
            space.paint_picture(ui.ctx(), shapes);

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
    color: [u8; 3],
    points: Vec<Pos2>,
}

fn collect_signal_net_segments(circuit: &Circuit, view: &CanvasView) -> Vec<WireSegment> {
    let mut out = Vec::new();
    for net in &circuit.nets {
        if net.is_power {
            continue;
        }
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
                color: net.color,
                points: pts,
            });
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn paint_unit(
    ui: &Ui,
    shapes: &mut Vec<Shape>,
    view: &CanvasView,
    unit: &Unit,
    selected: bool,
    highlighted_net: Option<&str>,
    show_power_flags: bool,
) {
    let zoom = view.zoom as f32;
    let min = doc_to_screen(view, unit.x - unit.width * 0.5, unit.y - unit.height * 0.5);
    let max = doc_to_screen(view, unit.x + unit.width * 0.5, unit.y + unit.height * 0.5);
    let rect = Rect::from_min_max(min, max);

    let fill = if selected {
        Color32::from_rgb(48, 66, 94)
    } else {
        Color32::from_rgb(30, 38, 52)
    };
    let stroke_color = if selected {
        Color32::from_rgb(255, 213, 79)
    } else {
        Color32::from_rgb(212, 168, 112) // classic KiCad warm-amber symbol stroke
    };
    let stroke = Stroke::new(if selected { 2.4 } else { 1.7 }, stroke_color);

    // Subtle selection halo
    if selected {
        shapes.push(Shape::rect_stroke(
            rect.expand(5.0 * zoom.clamp(0.6, 1.4)),
            CornerRadius::same(4),
            Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 213, 79, 140)),
            StrokeKind::Outside,
        ));
    }

    match unit.symbol {
        SymbolKind::OpAmp => {
            let pts = vec![
                rect.left_top(),
                rect.left_bottom(),
                Pos2::new(rect.right(), rect.center().y),
            ];
            shapes.push(Shape::convex_polygon(pts, fill, stroke));
            shapes.push(text_shape(
                ui,
                Pos2::new(rect.left() + 8.0 * zoom, rect.center().y - 14.0 * zoom),
                Align2::LEFT_CENTER,
                "+",
                FontId::monospace((12.0 * zoom).clamp(8.0, 16.0)),
                Color32::from_rgb(210, 228, 248),
            ));
            shapes.push(text_shape(
                ui,
                Pos2::new(rect.left() + 8.0 * zoom, rect.center().y + 14.0 * zoom),
                Align2::LEFT_CENTER,
                "-",
                FontId::monospace((12.0 * zoom).clamp(8.0, 16.0)),
                Color32::from_rgb(210, 228, 248),
            ));
        }
        SymbolKind::Resistor => {
            // Classic schematic zigzag resistor (horizontal or vertical based on pin orientation)
            let vertical = unit.pins.first().is_some_and(|p| matches!(p.side, PinSide::Top | PinSide::Bottom));
            let c = rect.center();
            if vertical {
                let h = rect.height() * 0.5;
                let w = 8.0 * zoom;
                let pts = vec![
                    Pos2::new(c.x, rect.top()),
                    Pos2::new(c.x + w, c.y - h * 0.65),
                    Pos2::new(c.x - w, c.y - h * 0.35),
                    Pos2::new(c.x + w, c.y),
                    Pos2::new(c.x - w, c.y + h * 0.35),
                    Pos2::new(c.x + w, c.y + h * 0.65),
                    Pos2::new(c.x, rect.bottom()),
                ];
                shapes.push(Shape::line(pts, stroke));
            } else {
                let w = rect.width() * 0.5;
                let h = 8.0 * zoom;
                let pts = vec![
                    Pos2::new(rect.left(), c.y),
                    Pos2::new(c.x - w * 0.65, c.y - h),
                    Pos2::new(c.x - w * 0.35, c.y + h),
                    Pos2::new(c.x, c.y - h),
                    Pos2::new(c.x + w * 0.35, c.y + h),
                    Pos2::new(c.x + w * 0.65, c.y - h),
                    Pos2::new(rect.right(), c.y),
                ];
                shapes.push(Shape::line(pts, stroke));
            }
        }
        SymbolKind::Capacitor => {
            let vertical = unit.pins.first().is_some_and(|p| matches!(p.side, PinSide::Top | PinSide::Bottom));
            let c = rect.center();
            let gap = 4.5 * zoom;
            let plate = 14.0 * zoom;
            if vertical {
                shapes.push(Shape::line_segment([Pos2::new(c.x, rect.top()), Pos2::new(c.x, c.y - gap)], stroke));
                shapes.push(Shape::line_segment([Pos2::new(c.x, c.y + gap), Pos2::new(c.x, rect.bottom())], stroke));
                shapes.push(Shape::line_segment([Pos2::new(c.x - plate, c.y - gap), Pos2::new(c.x + plate, c.y - gap)], Stroke::new(2.4, stroke_color)));
                shapes.push(Shape::line_segment([Pos2::new(c.x - plate, c.y + gap), Pos2::new(c.x + plate, c.y + gap)], Stroke::new(2.4, stroke_color)));
            } else {
                shapes.push(Shape::line_segment([Pos2::new(rect.left(), c.y), Pos2::new(c.x - gap, c.y)], stroke));
                shapes.push(Shape::line_segment([Pos2::new(c.x + gap, c.y), Pos2::new(rect.right(), c.y)], stroke));
                shapes.push(Shape::line_segment([Pos2::new(c.x - gap, c.y - plate), Pos2::new(c.x - gap, c.y + plate)], Stroke::new(2.4, stroke_color)));
                shapes.push(Shape::line_segment([Pos2::new(c.x + gap, c.y - plate), Pos2::new(c.x + gap, c.y + plate)], Stroke::new(2.4, stroke_color)));
            }
        }
        SymbolKind::Potentiometer => {
            let c = rect.center();
            let w = rect.width() * 0.5;
            let h = 8.0 * zoom;
            let pts = vec![
                Pos2::new(rect.left(), c.y),
                Pos2::new(c.x - w * 0.6, c.y - h),
                Pos2::new(c.x - w * 0.25, c.y + h),
                Pos2::new(c.x + w * 0.1, c.y - h),
                Pos2::new(c.x + w * 0.45, c.y + h),
                Pos2::new(rect.right(), c.y),
            ];
            shapes.push(Shape::line(pts, stroke));
            // Wiper arrow from bottom
            let tip = Pos2::new(c.x, c.y + h * 0.8);
            shapes.push(Shape::line_segment([Pos2::new(c.x, rect.bottom()), tip], stroke));
            shapes.push(Shape::line_segment([tip, Pos2::new(tip.x - 4.0 * zoom, tip.y + 6.0 * zoom)], stroke));
            shapes.push(Shape::line_segment([tip, Pos2::new(tip.x + 4.0 * zoom, tip.y + 6.0 * zoom)], stroke));
        }
        SymbolKind::DualDiode => {
            shapes.push(Shape::rect_filled(rect, CornerRadius::same(3), fill));
            shapes.push(Shape::rect_stroke(rect, CornerRadius::same(3), stroke, StrokeKind::Inside));
            let c = rect.center();
            let d = 9.0 * zoom;
            for dx in [-11.0 * zoom, 11.0 * zoom] {
                let cx = c.x + dx;
                let tri = vec![
                    Pos2::new(cx - d * 0.6, c.y - d * 0.7),
                    Pos2::new(cx - d * 0.6, c.y + d * 0.7),
                    Pos2::new(cx + d * 0.6, c.y),
                ];
                shapes.push(Shape::convex_polygon(tri, Color32::TRANSPARENT, stroke));
                shapes.push(Shape::line_segment(
                    [Pos2::new(cx + d * 0.6, c.y - d * 0.7), Pos2::new(cx + d * 0.6, c.y + d * 0.7)],
                    stroke,
                ));
            }
        }
        SymbolKind::Jack => {
            shapes.push(Shape::rect_filled(rect, CornerRadius::same(5), fill));
            shapes.push(Shape::rect_stroke(rect, CornerRadius::same(5), stroke, StrokeKind::Inside));
            shapes.push(Shape::circle_stroke(rect.center(), (9.5 * zoom).clamp(4.0, 14.0), stroke));
            shapes.push(Shape::circle_filled(rect.center(), (3.0 * zoom).clamp(1.5, 5.0), stroke_color));
        }
        SymbolKind::PowerUnit => {
            shapes.push(Shape::rect_filled(rect, CornerRadius::same(3), fill));
            shapes.push(Shape::rect_stroke(rect, CornerRadius::same(3), stroke, StrokeKind::Inside));
            shapes.push(text_shape(
                ui,
                rect.center(),
                Align2::CENTER_CENTER,
                "V+ / V-",
                FontId::monospace((10.5 * zoom).clamp(7.0, 14.0)),
                Color32::from_rgb(200, 215, 235),
            ));
        }
    }

    // Draw pins, pin numbers, and power/GND schematic flags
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
            Color32::from_rgb(175, 198, 224)
        };
        shapes.push(Shape::line_segment(
            [body_s, pin_s],
            Stroke::new((1.6 * zoom).clamp(1.0, 3.0), pin_color),
        ));
        shapes.push(Shape::circle_filled(pin_s, (3.0 * zoom).clamp(2.0, 5.0), pin_color));

        // Power / GND schematic flags at power pins
        if show_power_flags && let Some(net_name) = pin.net.as_deref() {
            let is_power_rail = matches!(net_name, "+12V" | "-12V" | "GND");
            if is_power_rail {
                let flag_color = if is_hl {
                    Color32::from_rgb(255, 224, 102)
                } else {
                    match net_name {
                        "+12V" => Color32::from_rgb(235, 87, 87),
                        "-12V" => Color32::from_rgb(86, 156, 214),
                        _ => Color32::from_rgb(130, 190, 130),
                    }
                };
                let flag_stroke = Stroke::new((1.8 * zoom).clamp(1.1, 3.0), flag_color);
                if net_name == "GND" {
                    let down = Pos2::new(pin_s.x, pin_s.y + 10.0 * zoom);
                    shapes.push(Shape::line_segment([pin_s, down], flag_stroke));
                    shapes.push(Shape::line_segment(
                        [Pos2::new(down.x - 9.0 * zoom, down.y), Pos2::new(down.x + 9.0 * zoom, down.y)],
                        flag_stroke,
                    ));
                    shapes.push(Shape::line_segment(
                        [Pos2::new(down.x - 6.0 * zoom, down.y + 4.0 * zoom), Pos2::new(down.x + 6.0 * zoom, down.y + 4.0 * zoom)],
                        flag_stroke,
                    ));
                    shapes.push(Shape::line_segment(
                        [Pos2::new(down.x - 3.0 * zoom, down.y + 8.0 * zoom), Pos2::new(down.x + 3.0 * zoom, down.y + 8.0 * zoom)],
                        flag_stroke,
                    ));
                } else {
                    let dir = if net_name == "+12V" { -1.0 } else { 1.0 };
                    let tip = Pos2::new(pin_s.x, pin_s.y + dir * 12.0 * zoom);
                    shapes.push(Shape::line_segment([pin_s, tip], flag_stroke));
                    shapes.push(Shape::line_segment(
                        [Pos2::new(tip.x - 7.0 * zoom, tip.y), Pos2::new(tip.x + 7.0 * zoom, tip.y)],
                        flag_stroke,
                    ));
                    shapes.push(text_shape(
                        ui,
                        Pos2::new(tip.x, tip.y + dir * 10.0 * zoom),
                        Align2::CENTER_CENTER,
                        net_name,
                        FontId::monospace((9.5 * zoom).clamp(7.0, 13.0)),
                        flag_color,
                    ));
                }
            }
        }

        if zoom >= 0.55 {
            let label_offset = match pin.side {
                PinSide::Left => Vec2::new(-6.0, -7.0),
                PinSide::Right => Vec2::new(6.0, -7.0),
                PinSide::Top => Vec2::new(8.0, -4.0),
                PinSide::Bottom => Vec2::new(8.0, 6.0),
            };
            shapes.push(text_shape(
                ui,
                pin_s + label_offset,
                Align2::CENTER_CENTER,
                &pin.number,
                FontId::monospace((9.0 * zoom).clamp(7.0, 13.0)),
                Color32::from_rgb(142, 158, 180),
            ));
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
