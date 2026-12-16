use egui::{Color32, CornerRadius, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};
use rts_circuit::model::{PinSide, SymbolKind};

/// Append vector shapes for a schematic symbol inside `rect` (screen coordinates).
/// Used both on the main interactive canvas and in the RTS Unit Card portrait!
pub fn push_symbol_shapes(
    shapes: &mut Vec<Shape>,
    kind: SymbolKind,
    rect: Rect,
    stroke_color: Color32,
    fill_color: Color32,
    stroke_w: f32,
) {
    let stroke = Stroke::new(stroke_w, stroke_color);
    let c = rect.center();
    let w = rect.width();
    let h = rect.height();

    match kind {
        SymbolKind::OpAmp => {
            let pts = vec![
                Pos2::new(rect.left(), rect.top()),
                Pos2::new(rect.right(), c.y),
                Pos2::new(rect.left(), rect.bottom()),
            ];
            shapes.push(Shape::convex_polygon(pts, fill_color, stroke));
        }
        SymbolKind::Resistor => {
            let horizontal = w >= h;
            let body = if horizontal {
                Rect::from_center_size(c, Vec2::new(w * 0.92, h * 0.72))
            } else {
                Rect::from_center_size(c, Vec2::new(w * 0.72, h * 0.92))
            };
            shapes.push(Shape::rect_filled(body, CornerRadius::same(2), fill_color));
            // Classic zigzag inside resistor bounds
            let segs = 6usize;
            let mut pts = Vec::with_capacity(segs + 2);
            if horizontal {
                pts.push(Pos2::new(rect.left(), c.y));
                let step = w / (segs as f32 + 1.0);
                let amp = h * 0.34;
                for i in 0..segs {
                    let x = rect.left() + step * (i as f32 + 1.0);
                    let y = if i % 2 == 0 { c.y - amp } else { c.y + amp };
                    pts.push(Pos2::new(x, y));
                }
                pts.push(Pos2::new(rect.right(), c.y));
            } else {
                pts.push(Pos2::new(c.x, rect.top()));
                let step = h / (segs as f32 + 1.0);
                let amp = w * 0.34;
                for i in 0..segs {
                    let y = rect.top() + step * (i as f32 + 1.0);
                    let x = if i % 2 == 0 { c.x - amp } else { c.x + amp };
                    pts.push(Pos2::new(x, y));
                }
                pts.push(Pos2::new(c.x, rect.bottom()));
            }
            shapes.push(Shape::line(pts, stroke));
        }
        SymbolKind::Capacitor => {
            let horizontal = w >= h;
            if horizontal {
                let gap = (w * 0.16).max(3.0);
                let x_l = c.x - gap * 0.5;
                let x_r = c.x + gap * 0.5;
                shapes.push(Shape::line_segment(
                    [Pos2::new(rect.left(), c.y), Pos2::new(x_l, c.y)],
                    stroke,
                ));
                shapes.push(Shape::line_segment(
                    [Pos2::new(x_r, c.y), Pos2::new(rect.right(), c.y)],
                    stroke,
                ));
                shapes.push(Shape::line_segment(
                    [Pos2::new(x_l, rect.top() + 2.0), Pos2::new(x_l, rect.bottom() - 2.0)],
                    Stroke::new(stroke_w * 1.4, stroke_color),
                ));
                shapes.push(Shape::line_segment(
                    [Pos2::new(x_r, rect.top() + 2.0), Pos2::new(x_r, rect.bottom() - 2.0)],
                    Stroke::new(stroke_w * 1.4, stroke_color),
                ));
            } else {
                let gap = (h * 0.16).max(3.0);
                let y_t = c.y - gap * 0.5;
                let y_b = c.y + gap * 0.5;
                shapes.push(Shape::line_segment(
                    [Pos2::new(c.x, rect.top()), Pos2::new(c.x, y_t)],
                    stroke,
                ));
                shapes.push(Shape::line_segment(
                    [Pos2::new(c.x, y_b), Pos2::new(c.x, rect.bottom())],
                    stroke,
                ));
                shapes.push(Shape::line_segment(
                    [Pos2::new(rect.left() + 2.0, y_t), Pos2::new(rect.right() - 2.0, y_t)],
                    Stroke::new(stroke_w * 1.4, stroke_color),
                ));
                shapes.push(Shape::line_segment(
                    [Pos2::new(rect.left() + 2.0, y_b), Pos2::new(rect.right() - 2.0, y_b)],
                    Stroke::new(stroke_w * 1.4, stroke_color),
                ));
            }
        }
        SymbolKind::ElectrolyticCap => {
            let gap = (h * 0.18).max(3.5);
            let y_t = c.y - gap * 0.5;
            let y_b = c.y + gap * 0.5;
            shapes.push(Shape::line_segment(
                [Pos2::new(c.x, rect.top()), Pos2::new(c.x, y_t)],
                stroke,
            ));
            shapes.push(Shape::line_segment(
                [Pos2::new(c.x, y_b), Pos2::new(c.x, rect.bottom())],
                stroke,
            ));
            // Flat + plate
            shapes.push(Shape::line_segment(
                [Pos2::new(rect.left() + 2.0, y_t), Pos2::new(rect.right() - 2.0, y_t)],
                Stroke::new(stroke_w * 1.6, stroke_color),
            ));
            // Curved/thick - plate
            let bar = Rect::from_min_max(
                Pos2::new(rect.left() + 3.0, y_b),
                Pos2::new(rect.right() - 3.0, y_b + (stroke_w * 2.2).max(3.0)),
            );
            shapes.push(Shape::rect_filled(bar, CornerRadius::same(1), stroke_color));
            // Plus sign
            let px = rect.right() - w * 0.2;
            let py = rect.top() + h * 0.22;
            let ps = (w * 0.11).clamp(2.5, 6.0);
            shapes.push(Shape::line_segment(
                [Pos2::new(px - ps, py), Pos2::new(px + ps, py)],
                Stroke::new((stroke_w * 0.9).max(1.0), stroke_color),
            ));
            shapes.push(Shape::line_segment(
                [Pos2::new(px, py - ps), Pos2::new(px, py + ps)],
                Stroke::new((stroke_w * 0.9).max(1.0), stroke_color),
            ));
        }
        SymbolKind::Potentiometer => {
            shapes.push(Shape::rect_filled(rect, CornerRadius::same(4), fill_color));
            shapes.push(Shape::rect_stroke(
                rect,
                CornerRadius::same(4),
                stroke,
                StrokeKind::Inside,
            ));
            let r = w.min(h) * 0.30;
            shapes.push(Shape::circle_stroke(c, r, stroke));
            shapes.push(Shape::line_segment(
                [c, Pos2::new(c.x + r * 0.72, c.y - r * 0.72)],
                Stroke::new(stroke_w * 1.2, stroke_color),
            ));
        }
        SymbolKind::Jack => {
            shapes.push(Shape::rect_filled(rect, CornerRadius::same(5), fill_color));
            shapes.push(Shape::rect_stroke(
                rect,
                CornerRadius::same(5),
                stroke,
                StrokeKind::Inside,
            ));
            let r = (w.min(h) * 0.26).max(3.0);
            shapes.push(Shape::circle_stroke(c, r, stroke));
            shapes.push(Shape::circle_filled(c, r * 0.42, stroke_color));
        }
        SymbolKind::Diode => {
            let tri = vec![
                Pos2::new(rect.left() + w * 0.18, rect.top() + h * 0.14),
                Pos2::new(rect.left() + w * 0.18, rect.bottom() - h * 0.14),
                Pos2::new(rect.right() - w * 0.22, c.y),
            ];
            shapes.push(Shape::convex_polygon(tri, fill_color, stroke));
            let bar_x = rect.right() - w * 0.20;
            shapes.push(Shape::line_segment(
                [Pos2::new(bar_x, rect.top() + h * 0.12), Pos2::new(bar_x, rect.bottom() - h * 0.12)],
                Stroke::new(stroke_w * 1.5, stroke_color),
            ));
            shapes.push(Shape::line_segment(
                [Pos2::new(rect.left(), c.y), Pos2::new(rect.left() + w * 0.18, c.y)],
                stroke,
            ));
            shapes.push(Shape::line_segment(
                [Pos2::new(bar_x, c.y), Pos2::new(rect.right(), c.y)],
                stroke,
            ));
        }
        SymbolKind::DualDiode => {
            shapes.push(Shape::rect_filled(rect, CornerRadius::same(4), fill_color));
            shapes.push(Shape::rect_stroke(
                rect,
                CornerRadius::same(4),
                stroke,
                StrokeKind::Inside,
            ));
            // Two small triangles side-by-side
            let mid_l = rect.left() + w * 0.46;
            let tri1 = vec![
                Pos2::new(rect.left() + w * 0.14, rect.top() + h * 0.22),
                Pos2::new(rect.left() + w * 0.14, rect.bottom() - h * 0.22),
                Pos2::new(mid_l, c.y),
            ];
            let tri2 = vec![
                Pos2::new(rect.left() + w * 0.54, rect.top() + h * 0.22),
                Pos2::new(rect.left() + w * 0.54, rect.bottom() - h * 0.22),
                Pos2::new(rect.right() - w * 0.14, c.y),
            ];
            shapes.push(Shape::convex_polygon(tri1, fill_color, stroke));
            shapes.push(Shape::convex_polygon(tri2, fill_color, stroke));
        }
        SymbolKind::TransistorNpn => {
            let r = w.min(h) * 0.46;
            shapes.push(Shape::circle_filled(c, r, fill_color));
            shapes.push(Shape::circle_stroke(c, r, stroke));
            let base_x = c.x - r * 0.30;
            // Base bar
            shapes.push(Shape::line_segment(
                [Pos2::new(base_x, c.y - r * 0.48), Pos2::new(base_x, c.y + r * 0.48)],
                Stroke::new(stroke_w * 1.5, stroke_color),
            ));
            // Base lead
            shapes.push(Shape::line_segment(
                [Pos2::new(rect.left(), c.y), Pos2::new(base_x, c.y)],
                stroke,
            ));
            // Collector
            shapes.push(Shape::line_segment(
                [Pos2::new(base_x, c.y - r * 0.22), Pos2::new(c.x + r * 0.42, rect.top())],
                stroke,
            ));
            // Emitter
            shapes.push(Shape::line_segment(
                [Pos2::new(base_x, c.y + r * 0.22), Pos2::new(c.x + r * 0.42, rect.bottom())],
                stroke,
            ));
        }
        SymbolKind::Led => {
            let r = w.min(h) * 0.42;
            shapes.push(Shape::circle_filled(c, r, fill_color));
            shapes.push(Shape::circle_stroke(c, r, stroke));
            // Downward diode triangle
            let tri = vec![
                Pos2::new(c.x - r * 0.45, c.y - r * 0.35),
                Pos2::new(c.x + r * 0.45, c.y - r * 0.35),
                Pos2::new(c.x, c.y + r * 0.38),
            ];
            shapes.push(Shape::convex_polygon(tri, stroke_color.gamma_multiply(0.3), stroke));
            shapes.push(Shape::line_segment(
                [Pos2::new(c.x - r * 0.45, c.y + r * 0.40), Pos2::new(c.x + r * 0.45, c.y + r * 0.40)],
                Stroke::new(stroke_w * 1.4, stroke_color),
            ));
        }
        SymbolKind::PowerUnit => {
            shapes.push(Shape::rect_filled(rect, CornerRadius::same(4), fill_color));
            shapes.push(Shape::rect_stroke(
                rect,
                CornerRadius::same(4),
                stroke,
                StrokeKind::Inside,
            ));
            let inner = rect.shrink(w.min(h) * 0.16);
            shapes.push(Shape::rect_stroke(
                inner,
                CornerRadius::same(2),
                Stroke::new((stroke_w * 0.7).max(0.8), stroke_color.gamma_multiply(0.6)),
                StrokeKind::Inside,
            ));
        }
        SymbolKind::PowerHeader => {
            shapes.push(Shape::rect_filled(rect, CornerRadius::same(4), fill_color));
            shapes.push(Shape::rect_stroke(
                rect,
                CornerRadius::same(4),
                stroke,
                StrokeKind::Inside,
            ));
            // 2x5 pin dots inside header
            let dx = w * 0.22;
            let dy = h * 0.15;
            for row in -2..=2 {
                for col in [-1.0_f32, 1.0_f32] {
                    let p = Pos2::new(c.x + col * dx, c.y + row as f32 * dy);
                    shapes.push(Shape::circle_filled(p, (stroke_w * 1.3).max(2.0), stroke_color));
                }
            }
        }
    }
}

/// Draw a schematic power/ground flag (`+12V`, `-12V`, `GND`) attached to a pin tip in screen space.
pub fn push_power_flag_shapes(
    shapes: &mut Vec<Shape>,
    net_name: &str,
    tip: Pos2,
    side: PinSide,
    zoom: f32,
    color: Color32,
    highlighted: bool,
) -> Rect {
    let stub = (14.0 * zoom).clamp(6.0, 26.0);
    let sw = if highlighted {
        (2.8 * zoom).clamp(2.0, 5.0)
    } else {
        (1.6 * zoom).clamp(1.0, 3.0)
    };
    let stroke = Stroke::new(sw, color);

    let end = match side {
        PinSide::Top => Pos2::new(tip.x, tip.y - stub),
        PinSide::Bottom => Pos2::new(tip.x, tip.y + stub),
        PinSide::Left => Pos2::new(tip.x - stub, tip.y),
        PinSide::Right => Pos2::new(tip.x + stub, tip.y),
    };

    if highlighted {
        shapes.push(Shape::circle_filled(
            end,
            (13.0 * zoom).clamp(6.0, 22.0),
            color.gamma_multiply(0.24),
        ));
    }

    shapes.push(Shape::line_segment([tip, end], stroke));

    if net_name == "GND" {
        // Classic 3-bar ground symbol
        let w1 = (11.0 * zoom).clamp(5.0, 18.0);
        let w2 = w1 * 0.65;
        let w3 = w1 * 0.30;
        let step = (4.0 * zoom).clamp(2.0, 7.0);
        let dir = if side == PinSide::Top { -1.0 } else { 1.0 };
        shapes.push(Shape::line_segment(
            [Pos2::new(end.x - w1, end.y), Pos2::new(end.x + w1, end.y)],
            Stroke::new(sw * 1.2, color),
        ));
        shapes.push(Shape::line_segment(
            [
                Pos2::new(end.x - w2, end.y + step * dir),
                Pos2::new(end.x + w2, end.y + step * dir),
            ],
            stroke,
        ));
        shapes.push(Shape::line_segment(
            [
                Pos2::new(end.x - w3, end.y + step * 2.0 * dir),
                Pos2::new(end.x + w3, end.y + step * 2.0 * dir),
            ],
            stroke,
        ));
        Rect::from_center_size(
            Pos2::new(end.x, end.y + step * dir),
            Vec2::new(w1 * 2.4, step * 4.0 + 10.0),
        )
    } else {
        // +12V / -12V rail bar
        let bar_w = (12.0 * zoom).clamp(6.0, 20.0);
        shapes.push(Shape::line_segment(
            [Pos2::new(end.x - bar_w, end.y), Pos2::new(end.x + bar_w, end.y)],
            Stroke::new(sw * 1.4, color),
        ));
        Rect::from_center_size(end, Vec2::new(bar_w * 2.6, (18.0 * zoom).clamp(12.0, 28.0)))
    }
}
