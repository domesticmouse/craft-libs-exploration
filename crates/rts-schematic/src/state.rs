use rts_circuit::model::{Circuit, NetKind};
use std::collections::BTreeSet;

/// What is currently selected in the RTS Schematic Navigator.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Selection {
    #[default]
    None,
    /// A physical Component (`refdes`) and optionally the specific `Unit` clicked.
    Component {
        refdes: String,
        unit_id: Option<String>,
    },
    /// A Net (`net_name`) with all connected pins, wires, and components highlighted.
    Net {
        net_name: String,
        /// Optional component focused on the camera while keeping this Net highlighted.
        focused_unit: Option<String>,
    },
}

/// What the cursor is currently hovering over in the schematic canvas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HoverTarget {
    Unit {
        unit_id: String,
        refdes: String,
    },
    Net {
        net_name: String,
    },
}

/// Smooth RTS camera glide target in document coordinates.
#[derive(Clone, Copy, Debug)]
pub struct CameraTarget {
    pub center_x: f64,
    pub center_y: f64,
    pub zoom: Option<f64>,
}

/// Shared UI state across the main canvas, top bar, and bottom RTS HUD.
pub struct NavigatorState {
    pub selection: Selection,
    pub hover: Option<HoverTarget>,
    pub camera_target: Option<CameraTarget>,
    pub dim_unconnected_on_net: bool,
    pub show_grid: bool,
    pub show_net_labels: bool,
}

impl Default for NavigatorState {
    fn default() -> Self {
        Self {
            selection: Selection::None,
            hover: None,
            camera_target: None,
            dim_unconnected_on_net: true,
            show_grid: true,
            show_net_labels: true,
        }
    }
}

impl NavigatorState {
    pub fn active_net(&self) -> Option<&str> {
        match &self.selection {
            Selection::Net { net_name, .. } => Some(net_name.as_str()),
            _ => None,
        }
    }

    pub fn selected_component(&self) -> Option<&str> {
        match &self.selection {
            Selection::Component { refdes, .. } => Some(refdes.as_str()),
            _ => None,
        }
    }

    pub fn highlighted_units(&self, circuit: &Circuit) -> BTreeSet<String> {
        match &self.selection {
            Selection::Net { net_name, .. } => circuit.units_on_net(net_name),
            Selection::Component { refdes, .. } => circuit
                .units_for_component(refdes)
                .into_iter()
                .map(|u| u.id.clone())
                .collect(),
            Selection::None => BTreeSet::new(),
        }
    }

    pub fn focus_point(&mut self, x: f32, y: f32, zoom: Option<f64>) {
        self.camera_target = Some(CameraTarget {
            center_x: f64::from(x),
            center_y: f64::from(y),
            zoom,
        });
    }

    pub fn focus_block(&mut self, circuit: &Circuit, block_id: &str, viewport_size: egui::Vec2) {
        if let Some(block) = circuit.blocks.iter().find(|b| b.id == block_id) {
            let (cx, cy) = block.center();
            let zoom = if viewport_size.x > 10.0 && viewport_size.y > 10.0 {
                let zx = f64::from(viewport_size.x) / f64::from(block.width + 80.0);
                let zy = f64::from(viewport_size.y) / f64::from(block.height + 80.0);
                Some(zx.min(zy).clamp(0.45, 2.2))
            } else {
                Some(1.0)
            };
            self.focus_point(cx, cy, zoom);
        }
    }

    pub fn focus_unit(&mut self, circuit: &Circuit, unit_id: &str, min_zoom: f64) {
        if let Some(unit) = circuit.units.iter().find(|u| u.id == unit_id) {
            self.focus_point(unit.x, unit.y, Some(min_zoom));
        }
    }
}

/// Canonical accent color for a Net kind.
pub fn net_kind_color(kind: NetKind) -> egui::Color32 {
    match kind {
        NetKind::Signal => egui::Color32::from_rgb(82, 224, 152),
        NetKind::PowerPos => egui::Color32::from_rgb(245, 102, 102),
        NetKind::PowerNeg => egui::Color32::from_rgb(106, 172, 255),
        NetKind::Ground => egui::Color32::from_rgb(168, 184, 206),
    }
}

/// Bright highlight color when a Net is actively traced.
pub fn net_highlight_color(kind: NetKind) -> egui::Color32 {
    match kind {
        NetKind::Signal => egui::Color32::from_rgb(64, 245, 255),
        NetKind::PowerPos => egui::Color32::from_rgb(255, 118, 92),
        NetKind::PowerNeg => egui::Color32::from_rgb(112, 196, 255),
        NetKind::Ground => egui::Color32::from_rgb(255, 214, 92),
    }
}
