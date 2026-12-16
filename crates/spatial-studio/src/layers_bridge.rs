use circuit_core::model::{Circuit, LayerId};
use craft_behavior::{EditEvent, SelectionChange};
use craft_layers::ui::panel::{LayerColumn, LayersEvent};
use craft_layers::ui::tree::{
    LayerInfo, LayerKind, LayerPart, LayerProperties, LayerRowKey, LayerSelection, LayerTree,
    SubRowGroup, SubRows,
};
use craft_theme::LabelColor;
use craft_ui::contract::{Entry, PlainData};
use std::collections::BTreeMap;

/// Plain-data layer key wrapping `LayerId` for `craft_layers::ui::tree::LayerTree`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PlainData)]
pub struct SchematicLayerKey(pub u8);

impl SchematicLayerKey {
    pub fn from_layer(layer: LayerId) -> Self {
        let idx = LayerId::ALL
            .iter()
            .position(|&l| l == layer)
            .unwrap_or(0) as u8;
        Self(idx)
    }

    pub fn to_layer(self) -> LayerId {
        LayerId::ALL.get(self.0 as usize).copied().unwrap_or(LayerId::Symbols)
    }
}

/// Read-only projection of `Circuit`'s schematic layers for `craft-layers`'s `LayersPanel`.
#[derive(Clone, Debug, PartialEq, PlainData)]
pub struct SchematicLayerTree {
    visibility: BTreeMap<u8, bool>,
    active: Option<SchematicLayerKey>,
}

impl SchematicLayerTree {
    pub fn from_circuit(circuit: &Circuit, active: Option<SchematicLayerKey>) -> Self {
        let mut visibility = BTreeMap::new();
        for layer in LayerId::ALL {
            let key = SchematicLayerKey::from_layer(layer);
            visibility.insert(key.0, circuit.is_layer_visible(layer));
        }
        Self { visibility, active }
    }

    fn label_color(layer: LayerId) -> Option<LabelColor> {
        match layer {
            LayerId::ReviewPins => Some(LabelColor::Blue),
            LayerId::ErcBadges => Some(LabelColor::Red),
            LayerId::SchematicLabels => Some(LabelColor::Yellow),
            LayerId::Symbols => Some(LabelColor::Green),
            LayerId::SignalNets => Some(LabelColor::Violet),
            LayerId::PowerRails => Some(LabelColor::Orange),
            LayerId::BlockFrames => Some(LabelColor::Gray),
        }
    }
}

impl LayerTree for SchematicLayerTree {
    type Id = SchematicLayerKey;

    fn children(&self, parent: Option<&Self::Id>) -> Vec<Self::Id> {
        if parent.is_some() {
            return Vec::new();
        }
        LayerId::ALL
            .iter()
            .copied()
            .map(SchematicLayerKey::from_layer)
            .collect()
    }

    fn parent(&self, _id: &Self::Id) -> Option<Self::Id> {
        None
    }

    fn is_open(&self, _id: &Self::Id) -> bool {
        false
    }

    fn effects_open(&self, _id: &Self::Id) -> bool {
        false
    }

    fn info(&self, id: &Self::Id) -> LayerInfo {
        let layer = id.to_layer();
        let visible = self.visibility.get(&id.0).copied().unwrap_or(true);
        let mut info = LayerInfo::new(layer.name(), LayerKind::Shape);
        info.visible = visible;
        info.dimmed = !visible;
        info.label = Self::label_color(layer);
        info.renamable = false;
        info.thumbnail = false;
        info
    }

    fn selection(&self) -> LayerSelection<Self::Id> {
        match self.active {
            Some(id) => LayerSelection::new(vec![id], Some(id), LayerPart::Pixels),
            None => LayerSelection::new(Vec::new(), None, LayerPart::Pixels),
        }
    }

    fn sub_rows(&self, _id: &Self::Id, _group: SubRowGroup) -> Option<SubRows> {
        None
    }

    fn properties(&self) -> Option<LayerProperties> {
        None
    }

    fn blend_modes(&self, _group: bool, _current: &str) -> Vec<Entry<String>> {
        Vec::new()
    }
}

/// Apply `craft-layers` panel events back onto `Circuit` and active layer state.
pub fn apply_layer_events(
    circuit: &mut Circuit,
    active: &mut Option<SchematicLayerKey>,
    events: Vec<LayersEvent<SchematicLayerKey>>,
) -> bool {
    let mut changed = false;
    for event in events {
        match event {
            LayersEvent::Toggle(toggle) if toggle.column == LayerColumn::Visibility => {
                let value = match toggle.edit {
                    EditEvent::Set { after, .. }
                    | EditEvent::Commit { after, .. } => after,
                    EditEvent::Update { value, .. } => value,
                    _ => continue,
                };
                for row in toggle.rows {
                    if let LayerRowKey::Layer(key) = row {
                        circuit.set_layer_visible(key.to_layer(), value);
                        changed = true;
                    }
                }
            }
            LayersEvent::ShowOnly(LayerRowKey::Layer(key)) => {
                let target = key.to_layer();
                let others_visible = LayerId::ALL
                    .iter()
                    .filter(|&&l| l != target)
                    .any(|&l| circuit.is_layer_visible(l));
                for l in LayerId::ALL {
                    let vis = if others_visible { l == target } else { true };
                    circuit.set_layer_visible(l, vis);
                }
                changed = true;
            }
            LayersEvent::Select(sel) => {
                match sel.change {
                    SelectionChange::Set(ids) => {
                        *active = ids.last().copied();
                        changed = true;
                    }
                    SelectionChange::Toggle(id) => {
                        *active = Some(id);
                        changed = true;
                    }
                    SelectionChange::Clear => {
                        *active = None;
                        changed = true;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    changed
}
