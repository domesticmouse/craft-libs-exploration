use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Side of a symbol body where a Pin exits on the Schematic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinSide {
    Left,
    Right,
    Top,
    Bottom,
}

/// Visual symbol shape for a Unit on the Schematic canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymbolKind {
    Jack,
    Resistor,
    Capacitor,
    ElectrolyticCap,
    Potentiometer,
    OpAmp,
    PowerUnit,
    Diode,
    DualDiode,
    TransistorNpn,
    Led,
    PowerHeader,
}

/// Electrical classification of a Net for visual styling and filtering.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetKind {
    Signal,
    PowerPos,
    PowerNeg,
    Ground,
}

/// Sourcing and manufacturing attributes attached to a Component.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BomMetadata {
    pub value: String,
    pub footprint: String,
    pub lcsc: String,
    pub mpn: String,
    pub dnp: bool,
    pub silkscreen_label: String,
    pub notes: String,
}

/// A numbered/named electrical terminal on a Unit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub number: String,
    pub name: String,
    pub side: PinSide,
    /// Offset along the side in schematic document units.
    pub offset: f32,
    pub net: Option<String>,
    pub is_power: bool,
}

/// One independent electrical section of a Component placed on the Schematic.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unit {
    pub id: String,
    pub component_ref: String,
    pub unit_label: String,
    pub block_id: String,
    pub symbol: SymbolKind,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub pins: Vec<Pin>,
}

impl Unit {
    /// Document-space tip of a pin lead (where wires or power flags attach).
    pub fn pin_pos(&self, pin: &Pin) -> (f32, f32) {
        let half_w = self.width * 0.5;
        let half_h = self.height * 0.5;
        let lead = 18.0;
        match pin.side {
            PinSide::Left => (self.x - half_w - lead, self.y + pin.offset),
            PinSide::Right => (self.x + half_w + lead, self.y + pin.offset),
            PinSide::Top => (self.x + pin.offset, self.y - half_h - lead),
            PinSide::Bottom => (self.x + pin.offset, self.y + half_h + lead),
        }
    }

    /// Document-space anchor where the pin lead meets the symbol body.
    pub fn pin_body_pos(&self, pin: &Pin) -> (f32, f32) {
        let half_w = self.width * 0.5;
        let half_h = self.height * 0.5;
        match pin.side {
            PinSide::Left => (self.x - half_w, self.y + pin.offset),
            PinSide::Right => (self.x + half_w, self.y + pin.offset),
            PinSide::Top => (self.x + pin.offset, self.y - half_h),
            PinSide::Bottom => (self.x + pin.offset, self.y + half_h),
        }
    }

    /// Bounding box of the symbol body in document space: `(min_x, min_y, max_x, max_y)`.
    pub fn body_bounds(&self) -> (f32, f32, f32, f32) {
        let hw = self.width * 0.5;
        let hh = self.height * 0.5;
        (self.x - hw, self.y - hh, self.x + hw, self.y + hh)
    }
}

/// A single physical electronic part in the Circuit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
    pub refdes: String,
    pub description: String,
    pub role: String,
    pub block_id: String,
    pub bom: BomMetadata,
}

/// A named logical grouping of Components and Nets representing a circuit stage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FunctionalBlock {
    pub id: String,
    pub hotkey: u8,
    pub short_name: String,
    pub name: String,
    pub subtitle: String,
    pub accent_rgb: [u8; 3],
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl FunctionalBlock {
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.width * 0.5, self.y + self.height * 0.5)
    }
}

/// A single routed orthogonal wire segment in document coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WireSegment {
    pub x1: f32,
    pub y1: f32,
    pub x2: f32,
    pub y2: f32,
}

/// A named electrical connection tying together Pins across a Circuit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Net {
    pub name: String,
    pub kind: NetKind,
    pub description: String,
    /// Optional explicit orthogonal wire segments for clean schematic routing.
    /// Power rails use local stubs + power flags unless explicit segments are provided.
    pub segments: Vec<WireSegment>,
    /// Junction dot locations `(x, y)` in document space.
    pub junctions: Vec<(f32, f32)>,
}

/// A pin endpoint participating in a Net.
#[derive(Clone, Debug, PartialEq)]
pub struct NetEndpoint {
    pub unit_id: String,
    pub component_ref: String,
    pub unit_label: String,
    pub block_id: String,
    pub pin_number: String,
    pub pin_name: String,
    pub pos: (f32, f32),
}

/// Complete electronic Circuit model for the RTS Schematic Navigator.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Circuit {
    pub name: String,
    pub revision: String,
    pub sheet_width: f32,
    pub sheet_height: f32,
    pub blocks: Vec<FunctionalBlock>,
    pub components: BTreeMap<String, Component>,
    pub units: Vec<Unit>,
    pub nets: BTreeMap<String, Net>,
}

impl Circuit {
    /// Return all endpoints (`Unit` + `Pin`) connected to `net_name`.
    pub fn net_endpoints(&self, net_name: &str) -> Vec<NetEndpoint> {
        let mut out = Vec::new();
        for unit in &self.units {
            for pin in &unit.pins {
                if pin.net.as_deref() == Some(net_name) {
                    out.push(NetEndpoint {
                        unit_id: unit.id.clone(),
                        component_ref: unit.component_ref.clone(),
                        unit_label: unit.unit_label.clone(),
                        block_id: unit.block_id.clone(),
                        pin_number: pin.number.clone(),
                        pin_name: pin.name.clone(),
                        pos: unit.pin_pos(pin),
                    });
                }
            }
        }
        out
    }

    /// Return the set of distinct `component_ref`s connected to `net_name`.
    pub fn components_on_net(&self, net_name: &str) -> BTreeSet<String> {
        let mut refs = BTreeSet::new();
        for unit in &self.units {
            if unit
                .pins
                .iter()
                .any(|p| p.net.as_deref() == Some(net_name))
            {
                refs.insert(unit.component_ref.clone());
            }
        }
        refs
    }

    /// Return the set of distinct `unit_id`s connected to `net_name`.
    pub fn units_on_net(&self, net_name: &str) -> BTreeSet<String> {
        let mut ids = BTreeSet::new();
        for unit in &self.units {
            if unit
                .pins
                .iter()
                .any(|p| p.net.as_deref() == Some(net_name))
            {
                ids.insert(unit.id.clone());
            }
        }
        ids
    }

    /// Return all `Unit`s belonging to a given `component_ref`.
    pub fn units_for_component(&self, refdes: &str) -> Vec<&Unit> {
        self.units
            .iter()
            .filter(|u| u.component_ref == refdes)
            .collect()
    }

    /// Compute orthogonal wire segments for any signal net that does not have explicit segments.
    pub fn build_auto_routes(&mut self) {
        let net_names: Vec<String> = self.nets.keys().cloned().collect();
        for net_name in net_names {
            let kind = self.nets[&net_name].kind;
            if kind != NetKind::Signal {
                continue;
            }
            if !self.nets[&net_name].segments.is_empty() {
                continue;
            }
            let mut pts: Vec<(f32, f32)> = self
                .net_endpoints(&net_name)
                .into_iter()
                .map(|e| e.pos)
                .collect();
            if pts.len() < 2 {
                continue;
            }
            pts.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));

            let mut segments = Vec::new();
            let mut junctions = Vec::new();

            if pts.len() == 2 {
                let (x1, y1) = pts[0];
                let (x2, y2) = pts[1];
                if (y1 - y2).abs() < 1.0 || (x1 - x2).abs() < 1.0 {
                    segments.push(WireSegment { x1, y1, x2, y2 });
                } else {
                    let mid_x = ((x1 + x2) * 0.5 / 10.0).round() * 10.0;
                    segments.push(WireSegment {
                        x1,
                        y1,
                        x2: mid_x,
                        y2: y1,
                    });
                    segments.push(WireSegment {
                        x1: mid_x,
                        y1,
                        x2: mid_x,
                        y2,
                    });
                    segments.push(WireSegment {
                        x1: mid_x,
                        y1: y2,
                        x2,
                        y2,
                    });
                }
            } else {
                // Multi-pin signal net: route via a clean horizontal trunk at the median Y.
                let mut ys: Vec<f32> = pts.iter().map(|p| p.1).collect();
                ys.sort_by(|a, b| a.total_cmp(b));
                let trunk_y = (ys[ys.len() / 2] / 10.0).round() * 10.0;
                let min_x = pts.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
                let max_x = pts.iter().map(|p| p.0).fold(f32::NEG_INFINITY, f32::max);

                if (max_x - min_x).abs() > 1.0 {
                    segments.push(WireSegment {
                        x1: min_x,
                        y1: trunk_y,
                        x2: max_x,
                        y2: trunk_y,
                    });
                }
                for &(px, py) in &pts {
                    if (py - trunk_y).abs() > 1.0 {
                        segments.push(WireSegment {
                            x1: px,
                            y1: py,
                            x2: px,
                            y2: trunk_y,
                        });
                    }
                    if px > min_x + 1.0 && px < max_x - 1.0 {
                        junctions.push((px, trunk_y));
                    }
                }
            }

            if let Some(net) = self.nets.get_mut(&net_name) {
                net.segments = segments;
                net.junctions = junctions;
            }
        }
    }
}
