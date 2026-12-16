use circuit_core::model::{Circuit, ErcDiagnostic, ErcSeverity, SymbolKind, Unit};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};

/// Read-only auto-fit Schematic Preview pane with click-to-cross-probe back to the BOM table.
pub fn show_schematic_preview(ui: &mut Ui, circuit: &mut Circuit, erc: &[ErcDiagnostic]) {
    let rect = ui.available_rect_before_wrap();
    if rect.width() < 20.0 || rect.height() < 20.0 {
        return;
    }

    let response = ui.allocate_rect(rect, Sense::click());
    let painter = ui.painter_at(rect);

    // Background
    painter.rect_filled(rect, 4.0, Color32::from_rgb(18, 21, 27));

    // Compute uniform scale to fit the 1400x840 sheet inside `rect` with padding.
    let pad = 16.0;
    let avail_w = (rect.width() - pad * 2.0).max(10.0);
    let avail_h = (rect.height() - pad * 2.0).max(10.0);
    let scale = (avail_w / circuit.sheet_width)
        .min(avail_h / circuit.sheet_height)
        .max(0.1);
    let offset = pos2(
        rect.min.x + (rect.width() - circuit.sheet_width * scale) * 0.5,
        rect.min.y + (rect.height() - circuit.sheet_height * scale) * 0.5,
    );
    let to_screen = |x: f32, y: f32| pos2(offset.x + x * scale, offset.y + y * scale);

    // Subtle sheet border
    let sheet_rect = Rect::from_min_max(
        to_screen(0.0, 0.0),
        to_screen(circuit.sheet_width, circuit.sheet_height),
    );
    painter.rect_stroke(
        sheet_rect,
        3.0,
        Stroke::new(1.0, Color32::from_rgb(48, 56, 70)),
        egui::StrokeKind::Inside,
    );

    // 1. Functional Block frames
    for block in &circuit.blocks {
        let b_rect = Rect::from_min_max(
            to_screen(block.x, block.y),
            to_screen(block.x + block.width, block.y + block.height),
        );
        let is_filtered = circuit.workbench.filter_block.as_deref() == Some(block.id.as_str());
        let fill = if is_filtered {
            Color32::from_rgba_unmultiplied(64, 130, 210, 28)
        } else {
            Color32::from_rgba_unmultiplied(36, 44, 58, 45)
        };
        let stroke_col = if is_filtered {
            Color32::from_rgb(110, 175, 250)
        } else {
            Color32::from_rgb(65, 76, 94)
        };
        painter.rect_filled(b_rect, 4.0, fill);
        painter.rect_stroke(
            b_rect,
            4.0,
            Stroke::new(if is_filtered { 1.6 } else { 1.0 }, stroke_col),
            egui::StrokeKind::Inside,
        );
        painter.text(
            b_rect.min + vec2(6.0, 4.0),
            Align2::LEFT_TOP,
            &block.name,
            FontId::proportional((11.5 * scale).clamp(8.0, 12.5)),
            Color32::from_rgb(155, 170, 192),
        );
    }

    // 2. Manhattan signal wires (skip power rails to keep preview readable; draw power stubs on pins)
    for net in &circuit.nets {
        if net.is_power {
            continue;
        }
        let mut endpoints: Vec<Pos2> = Vec::new();
        for unit in &circuit.units {
            for pin in &unit.pins {
                if pin.net.as_deref() == Some(net.name.as_str()) {
                    let (px, py) = unit.pin_pos(pin);
                    endpoints.push(to_screen(px, py));
                }
            }
        }
        if endpoints.len() < 2 {
            continue;
        }
        let highlighted = circuit.highlighted_net.as_deref() == Some(net.name.as_str());
        let base_col = Color32::from_rgb(net.color[0], net.color[1], net.color[2]);
        let col = if highlighted {
            Color32::from_rgb(255, 225, 110)
        } else if circuit.highlighted_net.is_some() {
            Color32::from_rgba_unmultiplied(base_col.r(), base_col.g(), base_col.b(), 110)
        } else {
            base_col
        };
        let width = if highlighted { 2.4 } else { 1.2 };
        for pair in endpoints.windows(2) {
            let a = pair[0];
            let b = pair[1];
            let mid = pos2((a.x + b.x) * 0.5, a.y);
            let mid2 = pos2(mid.x, b.y);
            painter.line_segment([a, mid], Stroke::new(width, col));
            painter.line_segment([mid, mid2], Stroke::new(width, col));
            painter.line_segment([mid2, b], Stroke::new(width, col));
        }
    }

    // 3. Units + pins + ERC markers (with click hit-test to cross-probe into BOM)
    let mut clicked_comp: Option<(String, String)> = None;
    let pointer_click = response.clicked().then(|| response.interact_pointer_pos()).flatten();

    for unit in &circuit.units {
        let u_min = to_screen(unit.x - unit.width * 0.5, unit.y - unit.height * 0.5);
        let u_max = to_screen(unit.x + unit.width * 0.5, unit.y + unit.height * 0.5);
        let u_rect = Rect::from_min_max(u_min, u_max);

        if let Some(pos) = pointer_click
            && u_rect.expand(6.0).contains(pos)
        {
            clicked_comp = Some((unit.component_ref.clone(), unit.id.clone()));
        }

        let is_selected = circuit.workbench.selected_component.as_deref()
            == Some(unit.component_ref.as_str())
            || circuit.selected_unit.as_deref() == Some(unit.id.as_str());

        let has_error = erc.iter().any(|d| {
            d.severity == ErcSeverity::Error
                && (d.unit_id.as_deref() == Some(unit.id.as_str())
                    || d.component_ref.as_deref() == Some(unit.component_ref.as_str()))
        });
        let has_warning = erc.iter().any(|d| {
            d.severity == ErcSeverity::Warning
                && (d.unit_id.as_deref() == Some(unit.id.as_str())
                    || d.component_ref.as_deref() == Some(unit.component_ref.as_str()))
        });

        let fill = if is_selected {
            Color32::from_rgb(52, 92, 148)
        } else {
            match unit.symbol {
                SymbolKind::OpAmp | SymbolKind::PowerUnit => Color32::from_rgb(44, 52, 70),
                SymbolKind::Jack | SymbolKind::Potentiometer => Color32::from_rgb(56, 46, 66),
                _ => Color32::from_rgb(38, 46, 58),
            }
        };
        let stroke = if is_selected {
            Stroke::new(2.2, Color32::from_rgb(130, 200, 255))
        } else if has_error {
            Stroke::new(1.8, Color32::from_rgb(245, 95, 95))
        } else if has_warning {
            Stroke::new(1.5, Color32::from_rgb(240, 185, 70))
        } else {
            Stroke::new(1.0, Color32::from_rgb(130, 145, 165))
        };

        draw_unit_shape(&painter, unit, u_rect, fill, stroke);

        // Pin leads
        for pin in &unit.pins {
            let (bx, by) = unit.pin_body_pos(pin);
            let (px, py) = unit.pin_pos(pin);
            let p_body = to_screen(bx, by);
            let p_tip = to_screen(px, py);
            let pin_col = if pin.net.is_none() {
                Color32::from_rgb(245, 90, 90)
            } else if pin.is_power {
                Color32::from_rgb(215, 130, 110)
            } else {
                Color32::from_rgb(165, 178, 196)
            };
            painter.line_segment([p_body, p_tip], Stroke::new(1.1, pin_col));
            if pin.net.is_none() {
                painter.circle_filled(p_tip, 3.5, Color32::from_rgb(245, 85, 85));
            }
        }

        // RefDes label
        painter.text(
            u_rect.center(),
            Align2::CENTER_CENTER,
            &unit.unit_label,
            FontId::monospace((11.0 * scale).clamp(8.0, 12.0)),
            Color32::from_rgb(235, 240, 248),
        );

        // ERC badge dot on corner
        if has_error || has_warning {
            let badge_col = if has_error {
                Color32::from_rgb(240, 80, 80)
            } else {
                Color32::from_rgb(240, 185, 65)
            };
            painter.circle_filled(pos2(u_rect.max.x, u_rect.min.y), 4.0, badge_col);
        }
    }

    if let Some((refdes, unit_id)) = clicked_comp {
        circuit.workbench.selected_component = Some(refdes);
        circuit.selected_unit = Some(unit_id);
    }

    // Subtle read-only legend at bottom-left
    painter.text(
        pos2(rect.min.x + 8.0, rect.max.y - 6.0),
        Align2::LEFT_BOTTOM,
        "Read-only schematic preview • Click any symbol to select in BOM",
        FontId::proportional(10.5),
        Color32::from_rgb(125, 138, 158),
    );
}

fn draw_unit_shape(
    painter: &egui::Painter,
    unit: &Unit,
    rect: Rect,
    fill: Color32,
    stroke: Stroke,
) {
    match unit.symbol {
        SymbolKind::OpAmp => {
            let pts = vec![
                rect.left_top(),
                pos2(rect.right(), rect.center().y),
                rect.left_bottom(),
            ];
            painter.add(egui::Shape::convex_polygon(pts, fill, stroke));
        }
        _ => {
            painter.rect_filled(rect, 3.0, fill);
            painter.rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);
        }
    }
}
