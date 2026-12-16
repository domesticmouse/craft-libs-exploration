use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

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
    Potentiometer,
    OpAmp,
    PowerUnit,
    DualDiode,
}

/// Sourcing and manufacturing attributes attached to a Component.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BomMetadata {
    pub value: String,
    pub footprint: String,
    pub lcsc: String,
    #[serde(default)]
    pub tayda: String,
    pub mpn: String,
    pub dnp: bool,
    pub silkscreen_label: String,
}

/// A numbered/named electrical terminal on a Unit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pin {
    pub number: String,
    pub name: String,
    pub side: PinSide,
    /// Offset along the side in schematic units (-1.0..=1.0 or explicit pixel offset).
    pub offset: f32,
    pub net: Option<String>,
    pub is_power: bool,
}

/// Text placed on a Schematic for human readability (distinct from PCB silkscreen).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SchematicLabel {
    pub id: String,
    pub text: String,
    /// Offset from the parent Unit's origin in schematic document units.
    pub offset_x: f32,
    pub offset_y: f32,
    pub kind: SchematicLabelKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SchematicLabelKind {
    RefDes,
    Value,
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
    pub labels: Vec<SchematicLabel>,
}

impl Unit {
    /// Compute the document-space position of a pin on this unit.
    pub fn pin_pos(&self, pin: &Pin) -> (f32, f32) {
        let half_w = self.width * 0.5;
        let half_h = self.height * 0.5;
        let lead = 16.0;
        match pin.side {
            PinSide::Left => (self.x - half_w - lead, self.y + pin.offset),
            PinSide::Right => (self.x + half_w + lead, self.y + pin.offset),
            PinSide::Top => (self.x + pin.offset, self.y - half_h - lead),
            PinSide::Bottom => (self.x + pin.offset, self.y + half_h + lead),
        }
    }

    /// Compute the anchor point where the pin lead meets the symbol body.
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
}

/// A single physical electronic part in the Circuit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Component {
    pub refdes: String,
    pub description: String,
    pub block_id: String,
    pub bom: BomMetadata,
}

/// A named logical grouping of Components and Nets representing a circuit stage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FunctionalBlock {
    pub id: String,
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// A named electrical connection tying together Pins across the Circuit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Net {
    pub name: String,
    pub is_power: bool,
    pub color: [u8; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErcSeverity {
    Error,
    Warning,
}

/// Electrical Rules Check diagnostic.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErcDiagnostic {
    pub code: String,
    pub severity: ErcSeverity,
    pub message: String,
    pub unit_id: Option<String>,
    pub component_ref: Option<String>,
    pub pin_number: Option<String>,
}

/// A single message in a Review Pin thread.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewMessage {
    pub author: String,
    pub text: String,
}

/// A positioned audit marker attached to a Component, Pin, Net, or coordinate on the Schematic.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewPin {
    pub id: u64,
    pub author: String,
    pub color: [u8; 3],
    pub x: f32,
    pub y: f32,
    pub target_ref: Option<String>,
    pub resolved: bool,
    pub unread: bool,
    pub messages: Vec<ReviewMessage>,
}

/// Visibility layers toggled via `craft-layers`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerId {
    BlockFrames,
    Symbols,
    SignalNets,
    PowerRails,
    SchematicLabels,
    ReviewPins,
    ErcBadges,
}

impl LayerId {
    pub const ALL: [LayerId; 7] = [
        LayerId::ReviewPins,
        LayerId::ErcBadges,
        LayerId::SchematicLabels,
        LayerId::Symbols,
        LayerId::SignalNets,
        LayerId::PowerRails,
        LayerId::BlockFrames,
    ];

    pub fn name(self) -> &'static str {
        match self {
            LayerId::BlockFrames => "Block Frames",
            LayerId::Symbols => "Component Symbols",
            LayerId::SignalNets => "Signal Nets & Wires",
            LayerId::PowerRails => "Power Rails (+12V/-12V/GND)",
            LayerId::SchematicLabels => "Schematic Labels",
            LayerId::ReviewPins => "Review Pins",
            LayerId::ErcBadges => "ERC Fault Badges",
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            LayerId::BlockFrames => "block_frames",
            LayerId::Symbols => "symbols",
            LayerId::SignalNets => "signal_nets",
            LayerId::PowerRails => "power_rails",
            LayerId::SchematicLabels => "schematic_labels",
            LayerId::ReviewPins => "review_pins",
            LayerId::ErcBadges => "erc_badges",
        }
    }

    pub fn from_slug(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.slug() == s)
    }
}

/// Live filter/selection state for the Structured Workbench GUI, controllable via CLI.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkbenchState {
    pub selected_component: Option<String>,
    pub filter_block: Option<String>,
    pub filter_text: String,
    pub filter_erc_only: bool,
    pub active_center_tab: String,
    pub active_right_tab: String,
}

/// Complete in-memory state of the Circuit and Workbench view selections.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Circuit {
    pub name: String,
    pub sheet_width: f32,
    pub sheet_height: f32,
    pub blocks: Vec<FunctionalBlock>,
    pub components: Vec<Component>,
    pub units: Vec<Unit>,
    pub nets: Vec<Net>,
    pub review_pins: Vec<ReviewPin>,
    pub layer_visibility: BTreeMap<String, bool>,
    pub selected_unit: Option<String>,
    pub highlighted_net: Option<String>,
    pub open_review_pin: Option<u64>,
    pub next_review_id: u64,
    #[serde(default)]
    pub workbench: WorkbenchState,
}

impl Circuit {
    pub fn is_layer_visible(&self, layer: LayerId) -> bool {
        *self.layer_visibility.get(layer.slug()).unwrap_or(&true)
    }

    pub fn set_layer_visible(&mut self, layer: LayerId, visible: bool) {
        self.layer_visibility.insert(layer.slug().to_owned(), visible);
    }

    pub fn unit(&self, id: &str) -> Option<&Unit> {
        self.units.iter().find(|u| u.id == id)
    }

    pub fn unit_mut(&mut self, id: &str) -> Option<&mut Unit> {
        self.units.iter_mut().find(|u| u.id == id)
    }

    pub fn component(&self, refdes: &str) -> Option<&Component> {
        self.components.iter().find(|c| c.refdes == refdes)
    }

    pub fn component_mut(&mut self, refdes: &str) -> Option<&mut Component> {
        self.components.iter_mut().find(|c| c.refdes == refdes)
    }

    /// Run live toy ERC rules over the Circuit.
    pub fn run_erc(&self) -> Vec<ErcDiagnostic> {
        let mut diagnostics = Vec::new();

        // Rule 1: Unconnected pins on any unit
        for unit in &self.units {
            for pin in &unit.pins {
                if pin.net.is_none() {
                    diagnostics.push(ErcDiagnostic {
                        code: "ERC-001".into(),
                        severity: ErcSeverity::Error,
                        message: format!(
                            "Unconnected Pin: {} pin {} ({}) has no Net assigned",
                            unit.id, pin.number, pin.name
                        ),
                        unit_id: Some(unit.id.clone()),
                        component_ref: Some(unit.component_ref.clone()),
                        pin_number: Some(pin.number.clone()),
                    });
                }
            }
        }

        // Rule 2: Missing footprint or LCSC metadata on non-DNP components
        for comp in &self.components {
            if comp.bom.dnp {
                continue;
            }
            let first_unit = self
                .units
                .iter()
                .find(|u| u.component_ref == comp.refdes)
                .map(|u| u.id.clone());
            if comp.bom.footprint.trim().is_empty() {
                diagnostics.push(ErcDiagnostic {
                    code: "ERC-002".into(),
                    severity: ErcSeverity::Warning,
                    message: format!(
                        "Missing Footprint: {} ({}) has empty BOM footprint",
                        comp.refdes, comp.bom.value
                    ),
                    unit_id: first_unit.clone(),
                    component_ref: Some(comp.refdes.clone()),
                    pin_number: None,
                });
            }
            if comp.bom.lcsc.trim().is_empty() {
                diagnostics.push(ErcDiagnostic {
                    code: "ERC-003".into(),
                    severity: ErcSeverity::Warning,
                    message: format!(
                        "Missing LCSC Part #: {} ({}) has no LCSC sourcing code",
                        comp.refdes, comp.bom.value
                    ),
                    unit_id: first_unit,
                    component_ref: Some(comp.refdes.clone()),
                    pin_number: None,
                });
            }
        }

        // Rule 3: Single-pin dangling signal nets
        for net in &self.nets {
            if net.is_power {
                continue;
            }
            let pin_count: usize = self
                .units
                .iter()
                .flat_map(|u| u.pins.iter())
                .filter(|p| p.net.as_deref() == Some(net.name.as_str()))
                .count();
            if pin_count == 1 {
                diagnostics.push(ErcDiagnostic {
                    code: "ERC-004".into(),
                    severity: ErcSeverity::Warning,
                    message: format!("Single-Pin Net: '{}' connects to only 1 Pin", net.name),
                    unit_id: None,
                    component_ref: None,
                    pin_number: None,
                });
            }
        }

        diagnostics
    }

    /// Generate a stub KiCad 10 `.net` S-expression preview for KiCad Handoff evaluation.
    pub fn render_stub_netlist(&self) -> String {
        let mut out = String::new();
        out.push_str("(export (version \"E\")\n");
        out.push_str(&format!("  (design (source \"{}.kicad_sch\"))\n", self.name));
        out.push_str("  (components\n");
        for c in &self.components {
            out.push_str(&format!(
                "    (comp (ref \"{}\") (value \"{}\") (footprint \"{}\")\n      (property (name \"LCSC\") (value \"{}\"))\n      (property (name \"Silkscreen\") (value \"{}\")))\n",
                c.refdes, c.bom.value, c.bom.footprint, c.bom.lcsc, c.bom.silkscreen_label
            ));
        }
        out.push_str("  )\n  (nets\n");
        for (idx, net) in self.nets.iter().enumerate() {
            out.push_str(&format!("    (net (code \"{}\") (name \"{}\")", idx + 1, net.name));
            for unit in &self.units {
                for pin in &unit.pins {
                    if pin.net.as_deref() == Some(net.name.as_str()) {
                        out.push_str(&format!(
                            "\n      (node (ref \"{}\") (pin \"{}\") (pinfunction \"{}\"))",
                            unit.component_ref, pin.number, pin.name
                        ));
                    }
                }
            }
            out.push_str(")\n");
        }
        out.push_str("  )\n)\n");
        out
    }
}
