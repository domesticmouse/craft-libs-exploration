use circuit_core::model::{
    CircuitDoc, Component, ComponentKind, ErcIssue, ErcSeverity, SelectionTarget,
};
use craft_behavior::CanvasView;
use craft_behavior::kurbo::{Point, Size};
use craft_ui::canvas::{Canvas, NavigationOptions, ViewRequest, ViewTarget, canvas_space};
use craft_ui::contract::{Bind, ShowContainer as _};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui};
use std::collections::{HashMap, HashSet};

pub const DOC_WIDTH: f64 = 1420.0;
pub const DOC_HEIGHT: f64 = 430.0;

#[derive(Clone, Debug)]
pub struct DragState {
    pub refdes: String,
    pub offset_doc: (f32, f32),
    pub current_pos: (f32, f32),
    pub moved: bool,
}

pub struct SchematicCanvasState {
    pub view: CanvasView,
    pub queued: Vec<ViewRequest>,
    pub drag: Option<DragState>,
}

impl Default for SchematicCanvasState {
    fn default() -> Self {
        Self {
            view: CanvasView::new(
                Rect::NOTHING,
                Point::new(DOC_WIDTH * 0.5, DOC_HEIGHT * 0.5),
                1.0,
            ),
            queued: Vec::new(),
            drag: None,
        }
    }
}

pub enum CanvasAction {
    Select(SelectionTarget),
    CommitMove { refdes: String, x: f32, y: f32 },
}

pub fn show_schematic_canvas(
    ui: &mut Ui,
    state: &mut SchematicCanvasState,
    doc: &CircuitDoc,
    erc_issues: &[ErcIssue],
    selection: &SelectionTarget,
) -> Option<CanvasAction> {
    let mut action: Option<CanvasAction> = None;
    let doc_size = Size::new(DOC_WIDTH, DOC_HEIGHT);
    let queued = std::mem::take(&mut state.queued);
    let mut nav = NavigationOptions::default();
    nav.overscroll = true;

    let mut drag = state.drag.take();

    // Build quick ERC lookup per refdes and per (refdes, pin)
    let mut comp_erc: HashMap<String, ErcSeverity> = HashMap::new();
    let mut pin_erc: HashSet<(String, String)> = HashSet::new();
    for issue in erc_issues {
        if let Some(r) = &issue.refdes {
            let key = r.to_uppercase();
            comp_erc
                .entry(key.clone())
                .and_modify(|s| {
                    if issue.severity == ErcSeverity::Error {
                        *s = ErcSeverity::Error;
                    }
                })
                .or_insert(issue.severity);
            if let Some(p) = &issue.pin {
                pin_erc.insert((key, p.to_uppercase()));
            }
        }
    }

    // Effective component positions (applying live drag preview)
    let effective_pos = |c: &Component, drag: &Option<DragState>| -> (f32, f32) {
        if let Some(d) = drag
            && d.refdes.eq_ignore_ascii_case(&c.refdes)
        {
            return d.current_pos;
        }
        (c.x, c.y)
    };

    Canvas::new("Live Schematic Canvas")
        .view(Bind::bound(&mut state.view))
        .document(ViewTarget::from(doc_size))
        .queued(&queued)
        .navigation(nav)
        .show(ui, |ui, body| {
            let Some(space) = canvas_space(&body.env) else {
                return;
            };
            let view = space.view;
            let canvas_rect = view.rect;
            if !canvas_rect.is_positive()
                || !canvas_rect.min.x.is_finite()
                || !canvas_rect.min.y.is_finite()
                || !canvas_rect.max.x.is_finite()
                || !canvas_rect.max.y.is_finite()
            {
                return;
            }

            let scale = view.zoom as f32;
            let to_screen = |x: f32, y: f32| -> Pos2 {
                view.to_screen(Point::new(f64::from(x), f64::from(y)))
            };

            // Interaction overlay over the canvas rect
            let resp = ui.allocate_rect(canvas_rect, Sense::click_and_drag());
            let pointer_pos = ui.input(|i| i.pointer.interact_pos());

            // Handle drag start / update / commit
            if resp.drag_started_by(egui::PointerButton::Primary)
                && let Some(ptr) = pointer_pos
            {
                let doc_pt = view.to_doc(ptr);
                let (dx, dy) = (doc_pt.x as f32, doc_pt.y as f32);
                if let Some(hit) = hit_test_component(doc, dx, dy) {
                    drag = Some(DragState {
                        refdes: hit.refdes.clone(),
                        offset_doc: (hit.x - dx, hit.y - dy),
                        current_pos: (hit.x, hit.y),
                        moved: false,
                    });
                    action = Some(CanvasAction::Select(SelectionTarget::Component(
                        hit.refdes.clone(),
                    )));
                }
            }

            if let Some(d) = drag.as_mut() {
                if resp.dragged_by(egui::PointerButton::Primary)
                    && let Some(ptr) = pointer_pos
                {
                    let doc_pt = view.to_doc(ptr);
                    let nx = ((doc_pt.x as f32 + d.offset_doc.0) / 5.0).round() * 5.0;
                    let ny = ((doc_pt.y as f32 + d.offset_doc.1) / 5.0).round() * 5.0;
                    if (nx - d.current_pos.0).abs() > 0.1 || (ny - d.current_pos.1).abs() > 0.1 {
                        d.current_pos = (nx.clamp(40.0, DOC_WIDTH as f32 - 40.0), ny.clamp(40.0, DOC_HEIGHT as f32 - 40.0));
                        d.moved = true;
                    }
                }
                if resp.drag_stopped() {
                    let finished = drag.take();
                    if let Some(f) = finished
                        && f.moved
                    {
                        action = Some(CanvasAction::CommitMove {
                            refdes: f.refdes,
                            x: f.current_pos.0,
                            y: f.current_pos.1,
                        });
                    }
                }
            } else if resp.clicked_by(egui::PointerButton::Primary)
                && let Some(ptr) = resp.interact_pointer_pos()
            {
                let doc_pt = view.to_doc(ptr);
                let (dx, dy) = (doc_pt.x as f32, doc_pt.y as f32);
                // 1. Check pin hit first (precise cross-probing)
                if let Some((refdes, pin)) = hit_test_pin(doc, dx, dy) {
                    action = Some(CanvasAction::Select(SelectionTarget::Pin { refdes, pin }));
                } else if let Some(hit) = hit_test_component(doc, dx, dy) {
                    action = Some(CanvasAction::Select(SelectionTarget::Component(
                        hit.refdes.clone(),
                    )));
                } else if let Some(net_name) = hit_test_net(doc, dx, dy) {
                    action = Some(CanvasAction::Select(SelectionTarget::Net(net_name)));
                } else {
                    action = Some(CanvasAction::Select(SelectionTarget::None));
                }
            }

            // Build shapes for space.paint_picture
            let mut shapes: Vec<Shape> = Vec::with_capacity(256);

            // 1. Sheet background + subtle grid
            let sheet_min = to_screen(0.0, 0.0);
            let sheet_max = to_screen(DOC_WIDTH as f32, DOC_HEIGHT as f32);
            let sheet_rect = Rect::from_min_max(sheet_min, sheet_max);
            shapes.push(Shape::rect_filled(
                sheet_rect,
                6.0,
                Color32::from_rgb(18, 22, 28),
            ));
            shapes.push(Shape::rect_stroke(
                sheet_rect,
                6.0,
                Stroke::new(1.5, Color32::from_rgb(56, 66, 82)),
                StrokeKind::Inside,
            ));

            // Title block in top-left of sheet
            shapes.push(text_shape(
                ui,
                to_screen(18.0, 14.0),
                Align2::LEFT_TOP,
                format!("{}  (rev {})  —  drag symbols to write @pos() back to .ckt", doc.name, doc.rev),
                FontId::proportional((12.5 * scale).clamp(9.0, 18.0)),
                Color32::from_rgb(150, 168, 192),
            ));

            // 2. Functional Blocks
            for blk in &doc.blocks {
                let r = Rect::from_min_max(
                    to_screen(blk.x, blk.y),
                    to_screen(blk.x + blk.w, blk.y + blk.h),
                );
                shapes.push(Shape::rect_filled(
                    r,
                    6.0,
                    Color32::from_rgba_unmultiplied(36, 46, 62, 70),
                ));
                shapes.push(Shape::rect_stroke(
                    r,
                    6.0,
                    Stroke::new(1.0, Color32::from_rgb(72, 92, 118)),
                    StrokeKind::Inside,
                ));
                shapes.push(text_shape(
                    ui,
                    to_screen(blk.x + 10.0, blk.y + 8.0),
                    Align2::LEFT_TOP,
                    &blk.name,
                    FontId::proportional((11.5 * scale).clamp(8.5, 16.0)),
                    Color32::from_rgb(138, 174, 218),
                ));
            }

            // 3. Nets (wires between connected pins)
            let selected_net = match selection {
                SelectionTarget::Net(n) => Some(n.as_str()),
                _ => None,
            };
            let selected_line = match selection {
                SelectionTarget::Line(l) => Some(*l),
                _ => None,
            };

            for net in &doc.nets {
                let is_selected = selected_net.is_some_and(|n| n.eq_ignore_ascii_case(&net.name))
                    || selected_line == Some(net.line);

                // Resolve pin coordinates
                let mut pts: Vec<(f32, f32)> = Vec::new();
                for pr in &net.pins {
                    if let Some(c) = doc.component(&pr.refdes) {
                        let (cx, cy) = effective_pos(c, &drag);
                        if let Some(pdef) = c
                            .kind
                            .pins()
                            .iter()
                            .find(|p| p.name.eq_ignore_ascii_case(&pr.pin))
                        {
                            pts.push((cx + pdef.dx, cy + pdef.dy));
                        }
                    }
                }

                if net.is_rail {
                    // Draw compact rail flags at each pin instead of spaghetti lines across the sheet
                    let rail_color = if is_selected {
                        Color32::from_rgb(255, 224, 102)
                    } else if net.name.contains("+12") {
                        Color32::from_rgb(235, 108, 108)
                    } else if net.name.contains("-12") {
                        Color32::from_rgb(110, 168, 254)
                    } else {
                        Color32::from_rgb(130, 196, 146)
                    };
                    for &(px, py) in &pts {
                        let p0 = to_screen(px, py);
                        let p1 = to_screen(px, py + 14.0);
                        shapes.push(Shape::line_segment([p0, p1], Stroke::new(1.5, rail_color)));
                        shapes.push(text_shape(
                            ui,
                            to_screen(px, py + 17.0),
                            Align2::CENTER_TOP,
                            &net.name,
                            FontId::monospace((9.5 * scale).clamp(7.5, 13.0)),
                            rail_color,
                        ));
                    }
                    continue;
                }

                let wire_color = if is_selected {
                    Color32::from_rgb(255, 214, 70)
                } else {
                    Color32::from_rgb(92, 188, 140)
                };
                let stroke = Stroke::new(if is_selected { 2.8 } else { 1.6 }, wire_color);

                for pair in pts.windows(2) {
                    let (x0, y0) = pair[0];
                    let (x1, y1) = pair[1];
                    let mid_x = (x0 + x1) * 0.5;
                    let a = to_screen(x0, y0);
                    let b = to_screen(mid_x, y0);
                    let c = to_screen(mid_x, y1);
                    let d = to_screen(x1, y1);
                    shapes.push(Shape::line_segment([a, b], stroke));
                    shapes.push(Shape::line_segment([b, c], stroke));
                    shapes.push(Shape::line_segment([c, d], stroke));
                }

                if let (Some(&first), Some(&last)) = (pts.first(), pts.last()) {
                    let mid = ((first.0 + last.0) * 0.5, (first.1 + last.1) * 0.5 - 8.0);
                    shapes.push(text_shape(
                        ui,
                        to_screen(mid.0, mid.1),
                        Align2::CENTER_BOTTOM,
                        &net.name,
                        FontId::monospace((9.5 * scale).clamp(7.5, 13.0)),
                        if is_selected {
                            Color32::from_rgb(255, 224, 102)
                        } else {
                            Color32::from_rgb(122, 198, 162)
                        },
                    ));
                }
            }

            // 4. Components & Units
            for comp in &doc.components {
                let (cx, cy) = effective_pos(comp, &drag);
                let is_selected = match selection {
                    SelectionTarget::Component(r) => r.eq_ignore_ascii_case(&comp.refdes),
                    SelectionTarget::Pin { refdes, .. } => refdes.eq_ignore_ascii_case(&comp.refdes),
                    SelectionTarget::Line(l) => *l == comp.line,
                    _ => false,
                };
                let is_dragging = drag
                    .as_ref()
                    .is_some_and(|d| d.refdes.eq_ignore_ascii_case(&comp.refdes));
                let erc_sev = comp_erc.get(&comp.refdes.to_uppercase()).copied();

                let body_stroke_color = if is_dragging {
                    Color32::from_rgb(120, 220, 255)
                } else if is_selected {
                    Color32::from_rgb(255, 214, 70)
                } else if erc_sev == Some(ErcSeverity::Error) {
                    Color32::from_rgb(245, 92, 92)
                } else if erc_sev == Some(ErcSeverity::Warning) {
                    Color32::from_rgb(245, 178, 72)
                } else {
                    Color32::from_rgb(198, 214, 232)
                };
                let fill_color = if is_selected {
                    Color32::from_rgb(46, 56, 74)
                } else {
                    Color32::from_rgb(28, 36, 48)
                };
                let stroke = Stroke::new(if is_selected || is_dragging { 2.4 } else { 1.5 }, body_stroke_color);

                match comp.kind {
                    ComponentKind::OpAmpUnit => {
                        let pts = vec![
                            to_screen(cx - 28.0, cy - 24.0),
                            to_screen(cx - 28.0, cy + 24.0),
                            to_screen(cx + 28.0, cy),
                        ];
                        shapes.push(Shape::convex_polygon(pts, fill_color, stroke));
                    }
                    ComponentKind::Resistor => {
                        let r = Rect::from_min_max(
                            to_screen(cx - 24.0, cy - 10.0),
                            to_screen(cx + 24.0, cy + 10.0),
                        );
                        shapes.push(Shape::rect_filled(r, 2.0, fill_color));
                        shapes.push(Shape::rect_stroke(r, 2.0, stroke, StrokeKind::Inside));
                    }
                    ComponentKind::Capacitor => {
                        let p1 = to_screen(cx - 6.0, cy - 14.0);
                        let p2 = to_screen(cx - 6.0, cy + 14.0);
                        let p3 = to_screen(cx + 6.0, cy - 14.0);
                        let p4 = to_screen(cx + 6.0, cy + 14.0);
                        shapes.push(Shape::line_segment([p1, p2], stroke));
                        shapes.push(Shape::line_segment([p3, p4], stroke));
                        shapes.push(Shape::line_segment(
                            [to_screen(cx - 26.0, cy), to_screen(cx - 6.0, cy)],
                            stroke,
                        ));
                        shapes.push(Shape::line_segment(
                            [to_screen(cx + 6.0, cy), to_screen(cx + 26.0, cy)],
                            stroke,
                        ));
                    }
                    _ => {
                        let r = Rect::from_min_max(
                            to_screen(cx - 26.0, cy - 18.0),
                            to_screen(cx + 26.0, cy + 18.0),
                        );
                        shapes.push(Shape::rect_filled(r, 4.0, fill_color));
                        shapes.push(Shape::rect_stroke(r, 4.0, stroke, StrokeKind::Inside));
                    }
                }

                // Reference & value labels
                shapes.push(text_shape(
                    ui,
                    to_screen(cx, cy - 26.0),
                    Align2::CENTER_BOTTOM,
                    format!("{}  {}", comp.refdes, comp.value),
                    FontId::monospace((10.5 * scale).clamp(8.0, 14.0)),
                    if is_selected {
                        Color32::from_rgb(255, 224, 102)
                    } else {
                        Color32::from_rgb(228, 234, 242)
                    },
                ));

                // ERC badge if component has an error
                if let Some(sev) = erc_sev {
                    let badge_pos = to_screen(cx + 26.0, cy - 22.0);
                    let badge_col = if sev == ErcSeverity::Error {
                        Color32::from_rgb(235, 72, 72)
                    } else {
                        Color32::from_rgb(235, 168, 52)
                    };
                    shapes.push(Shape::circle_filled(badge_pos, (6.5 * scale).clamp(4.0, 9.0), badge_col));
                    shapes.push(text_shape(
                        ui,
                        badge_pos,
                        Align2::CENTER_CENTER,
                        "!",
                        FontId::proportional((9.5 * scale).clamp(7.0, 13.0)),
                        Color32::WHITE,
                    ));
                }

                // Pins
                for pin in comp.kind.pins() {
                    let p_screen = to_screen(cx + pin.dx, cy + pin.dy);
                    let pin_selected = matches!(
                        selection,
                        SelectionTarget::Pin { refdes, pin: sp }
                            if refdes.eq_ignore_ascii_case(&comp.refdes)
                                && sp.eq_ignore_ascii_case(pin.name)
                    );
                    let has_pin_erc =
                        pin_erc.contains(&(comp.refdes.to_uppercase(), pin.name.to_uppercase()));

                    let pin_color = if pin_selected {
                        Color32::from_rgb(255, 224, 102)
                    } else if has_pin_erc {
                        Color32::from_rgb(255, 86, 86)
                    } else {
                        Color32::from_rgb(138, 196, 248)
                    };
                    let radius = if pin_selected || has_pin_erc {
                        (4.8 * scale).clamp(3.0, 7.0)
                    } else {
                        (3.2 * scale).clamp(2.0, 5.0)
                    };
                    shapes.push(Shape::circle_filled(p_screen, radius, pin_color));
                    shapes.push(text_shape(
                        ui,
                        to_screen(cx + pin.dx, cy + pin.dy - 6.0),
                        Align2::CENTER_BOTTOM,
                        pin.name,
                        FontId::monospace((8.5 * scale).clamp(6.5, 11.5)),
                        Color32::from_rgb(168, 184, 204),
                    ));
                }
            }

            space.paint_picture(ui.ctx(), shapes);
        });

    state.drag = drag;
    action
}

fn hit_test_pin(doc: &CircuitDoc, x: f32, y: f32) -> Option<(String, String)> {
    for c in &doc.components {
        for p in c.kind.pins() {
            let dx = (c.x + p.dx) - x;
            let dy = (c.y + p.dy) - y;
            if dx * dx + dy * dy <= 10.0 * 10.0 {
                return Some((c.refdes.clone(), p.name.to_string()));
            }
        }
    }
    None
}

fn hit_test_component(doc: &CircuitDoc, x: f32, y: f32) -> Option<&Component> {
    doc.components
        .iter()
        .find(|c| (x - c.x).abs() <= 32.0 && (y - c.y).abs() <= 26.0)
}

fn hit_test_net(doc: &CircuitDoc, x: f32, y: f32) -> Option<String> {
    for net in &doc.nets {
        if net.is_rail {
            continue;
        }
        let mut pts = Vec::new();
        for pr in &net.pins {
            if let Some(c) = doc.component(&pr.refdes)
                && let Some(pos) = c.pin_pos(&pr.pin)
            {
                pts.push(pos);
            }
        }
        for pair in pts.windows(2) {
            let (x0, y0) = pair[0];
            let (x1, y1) = pair[1];
            let mid_x = (x0 + x1) * 0.5;
            if dist_to_segment(x, y, x0, y0, mid_x, y0) < 8.0
                || dist_to_segment(x, y, mid_x, y0, mid_x, y1) < 8.0
                || dist_to_segment(x, y, mid_x, y1, x1, y1) < 8.0
            {
                return Some(net.name.clone());
            }
        }
    }
    None
}

fn dist_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let len_sq = vx * vx + vy * vy;
    if len_sq < 1e-4 {
        return ((px - ax).powi(2) + (py - ay).powi(2)).sqrt();
    }
    let t = (((px - ax) * vx + (py - ay) * vy) / len_sq).clamp(0.0, 1.0);
    let cx = ax + t * vx;
    let cy = ay + t * vy;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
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
