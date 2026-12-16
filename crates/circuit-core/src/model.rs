use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Effect classification for uniform command / MCP dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    ReadOnly,
    Edits,
    Replaces,
    Files,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentKind {
    Jack,
    Resistor,
    Capacitor,
    Potentiometer,
    DiodeDual,
    OpAmpUnit,
    PowerRail,
}

impl ComponentKind {
    pub fn pins(self) -> &'static [PinDef] {
        match self {
            ComponentKind::Jack => &[
                PinDef { name: "T", dx: 36.0, dy: -12.0 },
                PinDef { name: "S", dx: 36.0, dy: 12.0 },
                PinDef { name: "TN", dx: 36.0, dy: 0.0 },
            ],
            ComponentKind::Resistor => &[
                PinDef { name: "1", dx: -32.0, dy: 0.0 },
                PinDef { name: "2", dx: 32.0, dy: 0.0 },
            ],
            ComponentKind::Capacitor => &[
                PinDef { name: "1", dx: -26.0, dy: 0.0 },
                PinDef { name: "2", dx: 26.0, dy: 0.0 },
            ],
            ComponentKind::Potentiometer => &[
                PinDef { name: "1", dx: -30.0, dy: -14.0 },
                PinDef { name: "2", dx: 30.0, dy: 0.0 },
                PinDef { name: "3", dx: -30.0, dy: 14.0 },
            ],
            ComponentKind::DiodeDual => &[
                PinDef { name: "1", dx: -28.0, dy: -12.0 },
                PinDef { name: "2", dx: -28.0, dy: 12.0 },
                PinDef { name: "3", dx: 28.0, dy: 0.0 },
            ],
            ComponentKind::OpAmpUnit => &[
                PinDef { name: "+", dx: -34.0, dy: -14.0 },
                PinDef { name: "-", dx: -34.0, dy: 14.0 },
                PinDef { name: "OUT", dx: 34.0, dy: 0.0 },
            ],
            ComponentKind::PowerRail => &[PinDef { name: "1", dx: 0.0, dy: 14.0 }],
        }
    }

    pub fn infer(refdes: &str, value: &str, is_unit: bool) -> Self {
        if is_unit || refdes.starts_with('U') {
            return ComponentKind::OpAmpUnit;
        }
        if refdes.starts_with("RV") {
            return ComponentKind::Potentiometer;
        }
        if refdes.starts_with('R') {
            return ComponentKind::Resistor;
        }
        if refdes.starts_with('C') {
            return ComponentKind::Capacitor;
        }
        if refdes.starts_with('D') {
            return ComponentKind::DiodeDual;
        }
        if refdes.starts_with('J') {
            return ComponentKind::Jack;
        }
        if value.contains("12V") || value == "GND" {
            return ComponentKind::PowerRail;
        }
        ComponentKind::Resistor
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PinDef {
    pub name: &'static str,
    pub dx: f32,
    pub dy: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FunctionalBlock {
    pub name: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Component {
    pub refdes: String,
    pub value: String,
    pub is_unit: bool,
    pub kind: ComponentKind,
    pub block: String,
    pub footprint: String,
    pub lcsc: String,
    pub silk: String,
    pub dnp: bool,
    pub x: f32,
    pub y: f32,
    pub line: usize,
}

impl Component {
    pub fn pin_pos(&self, pin_name: &str) -> Option<(f32, f32)> {
        self.kind
            .pins()
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(pin_name))
            .map(|p| (self.x + p.dx, self.y + p.dy))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinRef {
    pub refdes: String,
    pub pin: String,
}

impl PinRef {
    pub fn display(&self) -> String {
        format!("{}.{}", self.refdes, self.pin)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Net {
    pub name: String,
    pub pins: Vec<PinRef>,
    pub is_rail: bool,
    pub line: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParseError {
    pub line: usize,
    pub message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErcSeverity {
    Error,
    Warning,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErcIssue {
    pub code: String,
    pub severity: ErcSeverity,
    pub message: String,
    pub refdes: Option<String>,
    pub pin: Option<String>,
    pub net: Option<String>,
    pub line: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CircuitDoc {
    pub name: String,
    pub rev: String,
    pub blocks: Vec<FunctionalBlock>,
    pub components: Vec<Component>,
    pub nets: Vec<Net>,
}

impl CircuitDoc {
    pub fn component(&self, refdes: &str) -> Option<&Component> {
        self.components
            .iter()
            .find(|c| c.refdes.eq_ignore_ascii_case(refdes))
    }

    pub fn net(&self, name: &str) -> Option<&Net> {
        self.nets.iter().find(|n| n.name.eq_ignore_ascii_case(name))
    }

    pub fn line_for_selection(&self, target: &SelectionTarget) -> Option<usize> {
        match target {
            SelectionTarget::None => None,
            SelectionTarget::Component(refdes) => self.component(refdes).map(|c| c.line),
            SelectionTarget::Pin { refdes, .. } => self.component(refdes).map(|c| c.line),
            SelectionTarget::Net(name) => self.net(name).map(|n| n.line),
            SelectionTarget::Line(line) => Some(*line),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum SelectionTarget {
    #[default]
    None,
    Component(String),
    Pin {
        refdes: String,
        pin: String,
    },
    Net(String),
    Line(usize),
}

/// Core studio state shared by the GUI and headless CLI.
#[derive(Clone, Debug)]
pub struct StudioState {
    pub file_path: PathBuf,
    pub source: String,
    pub doc: CircuitDoc,
    pub parse_errors: Vec<ParseError>,
    pub erc_issues: Vec<ErcIssue>,
    pub selection: SelectionTarget,
    pub revision: u64,
    pub last_sync_source: String,
}

impl StudioState {
    pub fn from_source(file_path: PathBuf, source: String, sync_source: &str) -> Self {
        let mut state = Self {
            file_path,
            source: String::new(),
            doc: CircuitDoc::default(),
            parse_errors: Vec::new(),
            erc_issues: Vec::new(),
            selection: SelectionTarget::None,
            revision: 0,
            last_sync_source: sync_source.to_string(),
        };
        state.apply_source(source, sync_source);
        state
    }

    pub fn apply_source(&mut self, source: String, sync_source: &str) {
        let parsed = crate::parser::parse_circuit(&source);
        self.source = source;
        self.parse_errors = parsed.errors;
        // Keep the last valid circuit on screen if the new source is completely empty/unparseable,
        // otherwise update to the freshly parsed circuit.
        if !parsed.doc.components.is_empty() || self.doc.components.is_empty() {
            self.doc = parsed.doc;
        }
        self.erc_issues = crate::parser::run_erc(&self.doc);
        self.revision = self.revision.wrapping_add(1);
        self.last_sync_source = sync_source.to_string();
    }
}
