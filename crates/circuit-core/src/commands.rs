use crate::catalog::default_catalog;
use crate::model::{Circuit, LayerId, ReviewMessage, ReviewPin};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Effect annotation matching `craft-mcp-server::schema::Effect` / Decision #4.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    ReadOnly,
    Edits,
    Replaces,
    Files,
}

#[derive(Clone, Copy, Debug)]
pub struct CommandSpec {
    pub method: &'static str,
    pub effect: Effect,
    pub summary: &'static str,
}

/// Uniform command registry shared by GUI, loopback `ControlChannel`, and `<app>-cli`.
pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec { method: "circuit.summary", effect: Effect::ReadOnly, summary: "Overview of Circuit, blocks, ERC counts, and active focus" },
    CommandSpec { method: "circuit.list_components", effect: Effect::ReadOnly, summary: "List Components with BOM Metadata" },
    CommandSpec { method: "circuit.list_units", effect: Effect::ReadOnly, summary: "List placed Units, Pins, and Schematic Labels" },
    CommandSpec { method: "circuit.list_nets", effect: Effect::ReadOnly, summary: "List Nets and their connected Pins" },
    CommandSpec { method: "erc.run", effect: Effect::ReadOnly, summary: "Run live ERC checks" },
    CommandSpec { method: "schematic.move_unit", effect: Effect::Edits, summary: "Move a Unit to (x, y) on the Schematic" },
    CommandSpec { method: "schematic.move_label", effect: Effect::Edits, summary: "Move a Schematic Label offset (offset_x, offset_y)" },
    CommandSpec { method: "schematic.highlight_net", effect: Effect::ReadOnly, summary: "Highlight a Net on the canvas (or null to clear)" },
    CommandSpec { method: "schematic.select_unit", effect: Effect::ReadOnly, summary: "Select a Unit on the canvas (or null to clear)" },
    CommandSpec { method: "component.update_bom", effect: Effect::Edits, summary: "Update BOM Metadata fields on a Component" },
    CommandSpec { method: "net.connect_pin", effect: Effect::Edits, summary: "Connect a (unit_id, pin_number) to a Net" },
    CommandSpec { method: "review.list", effect: Effect::ReadOnly, summary: "List all Review Pins" },
    CommandSpec { method: "review.add_pin", effect: Effect::Edits, summary: "Add a Review Pin at (x, y) with author and text" },
    CommandSpec { method: "review.resolve_pin", effect: Effect::Edits, summary: "Set resolved status of a Review Pin" },
    CommandSpec { method: "layers.list", effect: Effect::ReadOnly, summary: "List Schematic layers and visibility" },
    CommandSpec { method: "layers.set_visible", effect: Effect::Edits, summary: "Toggle visibility of a Schematic layer" },
    CommandSpec { method: "workbench.select_component", effect: Effect::ReadOnly, summary: "Select a Component by refdes in the BOM table and Schematic Preview" },
    CommandSpec { method: "workbench.set_filter", effect: Effect::ReadOnly, summary: "Filter the BOM table by block_id, text query, and/or erc_only" },
    CommandSpec { method: "workbench.set_tab", effect: Effect::ReadOnly, summary: "Switch active center (bom|nets|netlist) or right (schematic|catalog) tab" },
    CommandSpec { method: "catalog.list", effect: Effect::ReadOnly, summary: "List stubbed symbol/footprint catalog entries" },
    CommandSpec { method: "catalog.assign", effect: Effect::Edits, summary: "Assign a catalog entry's footprint/LCSC/Tayda/MPN to a Component" },
    CommandSpec { method: "handoff.preview_netlist", effect: Effect::ReadOnly, summary: "Generate stub KiCad .net S-expression preview" },
];

/// Execute a command against `Circuit`. Returns a JSON result payload or an error string.
pub fn dispatch_command(circuit: &mut Circuit, method: &str, params: &Value) -> Result<Value, String> {
    match method {
        "circuit.commands" => Ok(json!({
            "commands": COMMANDS.iter().map(|c| json!({
                "method": c.method,
                "effect": c.effect,
                "summary": c.summary,
            })).collect::<Vec<_>>()
        })),

        "circuit.summary" => {
            let erc = circuit.run_erc();
            Ok(json!({
                "name": circuit.name,
                "blocks": circuit.blocks.len(),
                "components": circuit.components.len(),
                "units": circuit.units.len(),
                "nets": circuit.nets.len(),
                "review_pins": circuit.review_pins.len(),
                "erc_count": erc.len(),
                "selected_unit": circuit.selected_unit,
                "highlighted_net": circuit.highlighted_net,
            }))
        }

        "circuit.list_components" => Ok(json!({ "components": circuit.components })),
        "circuit.list_units" => Ok(json!({ "units": circuit.units })),

        "circuit.list_nets" => {
            let nets: Vec<Value> = circuit
                .nets
                .iter()
                .map(|net| {
                    let pins: Vec<String> = circuit
                        .units
                        .iter()
                        .flat_map(|u| {
                            u.pins.iter().filter_map(move |p| {
                                if p.net.as_deref() == Some(net.name.as_str()) {
                                    Some(format!("{}.{}({})", u.id, p.number, p.name))
                                } else {
                                    None
                                }
                            })
                        })
                        .collect();
                    json!({
                        "name": net.name,
                        "is_power": net.is_power,
                        "pins": pins,
                    })
                })
                .collect();
            Ok(json!({ "nets": nets }))
        }

        "erc.run" => {
            let diagnostics = circuit.run_erc();
            Ok(json!({ "count": diagnostics.len(), "diagnostics": diagnostics }))
        }

        "schematic.move_unit" => {
            let unit_id = req_str(params, "unit_id")?;
            let x = req_f32(params, "x")?;
            let y = req_f32(params, "y")?;
            let unit = circuit
                .unit_mut(unit_id)
                .ok_or_else(|| format!("unknown unit '{unit_id}'"))?;
            unit.x = x;
            unit.y = y;
            circuit.selected_unit = Some(unit_id.to_owned());
            Ok(json!({ "unit_id": unit_id, "x": x, "y": y }))
        }

        "schematic.move_label" => {
            let label_id = req_str(params, "label_id")?;
            let offset_x = req_f32(params, "offset_x")?;
            let offset_y = req_f32(params, "offset_y")?;
            for unit in &mut circuit.units {
                if let Some(lbl) = unit.labels.iter_mut().find(|l| l.id == label_id) {
                    lbl.offset_x = offset_x;
                    lbl.offset_y = offset_y;
                    return Ok(json!({ "label_id": label_id, "offset_x": offset_x, "offset_y": offset_y }));
                }
            }
            Err(format!("unknown label '{label_id}'"))
        }

        "schematic.highlight_net" => {
            let net = params.get("net").and_then(Value::as_str).map(str::to_owned);
            if let Some(ref name) = net
                && !circuit.nets.iter().any(|n| n.name == *name)
            {
                return Err(format!("unknown net '{name}'"));
            }
            circuit.highlighted_net = net.clone();
            Ok(json!({ "highlighted_net": net }))
        }

        "schematic.select_unit" => {
            let unit_id = params.get("unit_id").and_then(Value::as_str).map(str::to_owned);
            if let Some(ref id) = unit_id
                && circuit.unit(id).is_none()
            {
                return Err(format!("unknown unit '{id}'"));
            }
            circuit.selected_unit = unit_id.clone();
            Ok(json!({ "selected_unit": unit_id }))
        }

        "component.update_bom" => {
            let refdes = req_str(params, "refdes")?;
            let comp = circuit
                .component_mut(refdes)
                .ok_or_else(|| format!("unknown component '{refdes}'"))?;
            if let Some(v) = params.get("value").and_then(Value::as_str) {
                comp.bom.value = v.to_owned();
            }
            if let Some(v) = params.get("footprint").and_then(Value::as_str) {
                comp.bom.footprint = v.to_owned();
            }
            if let Some(v) = params.get("lcsc").and_then(Value::as_str) {
                comp.bom.lcsc = v.to_owned();
            }
            if let Some(v) = params.get("tayda").and_then(Value::as_str) {
                comp.bom.tayda = v.to_owned();
            }
            if let Some(v) = params.get("mpn").and_then(Value::as_str) {
                comp.bom.mpn = v.to_owned();
            }
            if let Some(v) = params.get("silkscreen_label").and_then(Value::as_str) {
                comp.bom.silkscreen_label = v.to_owned();
            }
            if let Some(v) = params.get("dnp").and_then(Value::as_bool) {
                comp.bom.dnp = v;
            }
            let updated = comp.clone();
            Ok(json!({ "component": updated, "erc_count": circuit.run_erc().len() }))
        }

        "net.connect_pin" => {
            let unit_id = req_str(params, "unit_id")?;
            let pin_number = req_str(params, "pin")?;
            let net_name = req_str(params, "net")?;
            if !circuit.nets.iter().any(|n| n.name == net_name) {
                return Err(format!("unknown net '{net_name}'"));
            }
            let unit = circuit
                .unit_mut(unit_id)
                .ok_or_else(|| format!("unknown unit '{unit_id}'"))?;
            let pin = unit
                .pins
                .iter_mut()
                .find(|p| p.number == pin_number)
                .ok_or_else(|| format!("unknown pin '{pin_number}' on '{unit_id}'"))?;
            pin.net = Some(net_name.to_owned());
            circuit.highlighted_net = Some(net_name.to_owned());
            Ok(json!({
                "unit_id": unit_id,
                "pin": pin_number,
                "net": net_name,
                "erc_count": circuit.run_erc().len(),
            }))
        }

        "review.list" => Ok(json!({ "review_pins": circuit.review_pins })),

        "review.add_pin" => {
            let author = params.get("author").and_then(Value::as_str).unwrap_or("Antigravity");
            let text = req_str(params, "text")?;
            let x = req_f32(params, "x")?;
            let y = req_f32(params, "y")?;
            let target_ref = params.get("target_ref").and_then(Value::as_str).map(str::to_owned);
            let id = circuit.next_review_id;
            circuit.next_review_id += 1;
            let pin = ReviewPin {
                id,
                author: author.to_owned(),
                color: if author.eq_ignore_ascii_case("brett") {
                    [245, 166, 35]
                } else {
                    [110, 168, 254]
                },
                x,
                y,
                target_ref,
                resolved: false,
                unread: true,
                messages: vec![ReviewMessage {
                    author: author.to_owned(),
                    text: text.to_owned(),
                }],
            };
            circuit.review_pins.push(pin.clone());
            circuit.open_review_pin = Some(id);
            Ok(json!({ "review_pin": pin }))
        }

        "review.resolve_pin" => {
            let id = params
                .get("id")
                .and_then(Value::as_u64)
                .ok_or_else(|| "missing integer param 'id'".to_owned())?;
            let resolved = params.get("resolved").and_then(Value::as_bool).unwrap_or(true);
            let pin = circuit
                .review_pins
                .iter_mut()
                .find(|p| p.id == id)
                .ok_or_else(|| format!("unknown review pin id {id}"))?;
            pin.resolved = resolved;
            pin.unread = false;
            Ok(json!({ "id": id, "resolved": resolved }))
        }

        "layers.list" => {
            let layers: Vec<Value> = LayerId::ALL
                .iter()
                .map(|l| {
                    json!({
                        "slug": l.slug(),
                        "name": l.name(),
                        "visible": circuit.is_layer_visible(*l),
                    })
                })
                .collect();
            Ok(json!({ "layers": layers }))
        }

        "layers.set_visible" => {
            let slug = req_str(params, "layer")?;
            let visible = params
                .get("visible")
                .and_then(Value::as_bool)
                .ok_or_else(|| "missing bool param 'visible'".to_owned())?;
            let layer = LayerId::from_slug(slug)
                .ok_or_else(|| format!("unknown layer '{slug}'"))?;
            circuit.set_layer_visible(layer, visible);
            Ok(json!({ "layer": slug, "visible": visible }))
        }

        "workbench.select_component" => {
            let refdes = params.get("refdes").and_then(Value::as_str);
            if let Some(r) = refdes {
                if !circuit.components.iter().any(|c| c.refdes == r) {
                    return Err(format!("unknown component '{r}'"));
                }
                circuit.workbench.selected_component = Some(r.to_owned());
                if let Some(unit) = circuit.units.iter().find(|u| u.component_ref == r) {
                    circuit.selected_unit = Some(unit.id.clone());
                }
            } else {
                circuit.workbench.selected_component = None;
            }
            Ok(json!({
                "selected_component": circuit.workbench.selected_component,
                "selected_unit": circuit.selected_unit,
            }))
        }

        "workbench.set_filter" => {
            if let Some(block) = params.get("block_id") {
                circuit.workbench.filter_block = block.as_str().filter(|s| !s.is_empty()).map(str::to_owned);
            }
            if let Some(text) = params.get("text").and_then(Value::as_str) {
                circuit.workbench.filter_text = text.to_owned();
            }
            if let Some(erc_only) = params.get("erc_only").and_then(Value::as_bool) {
                circuit.workbench.filter_erc_only = erc_only;
            }
            Ok(json!({ "workbench": circuit.workbench }))
        }

        "workbench.set_tab" => {
            if let Some(center) = params.get("center").and_then(Value::as_str) {
                circuit.workbench.active_center_tab = center.to_owned();
            }
            if let Some(right) = params.get("right").and_then(Value::as_str) {
                circuit.workbench.active_right_tab = right.to_owned();
            }
            Ok(json!({ "workbench": circuit.workbench }))
        }

        "catalog.list" => {
            let (categories, entries) = default_catalog();
            Ok(json!({ "categories": categories, "entries": entries }))
        }

        "catalog.assign" => {
            let refdes = req_str(params, "refdes")?;
            let entry_id = params
                .get("entry_id")
                .and_then(Value::as_u64)
                .ok_or_else(|| "missing integer param 'entry_id'".to_owned())? as u32;
            let (_, entries) = default_catalog();
            let entry = entries
                .into_iter()
                .find(|e| e.id == entry_id)
                .ok_or_else(|| format!("unknown catalog entry_id {entry_id}"))?;
            let comp = circuit
                .component_mut(refdes)
                .ok_or_else(|| format!("unknown component '{refdes}'"))?;
            comp.bom.footprint = entry.footprint.clone();
            if !entry.lcsc.is_empty() {
                comp.bom.lcsc = entry.lcsc.clone();
            }
            if !entry.tayda.is_empty() {
                comp.bom.tayda = entry.tayda.clone();
            }
            comp.bom.mpn = entry.mpn.clone();
            let updated = comp.clone();
            circuit.workbench.selected_component = Some(refdes.to_owned());
            Ok(json!({ "component": updated, "assigned_entry": entry.name, "erc_count": circuit.run_erc().len() }))
        }

        "handoff.preview_netlist" => Ok(json!({
            "format": "kicad_net_stub",
            "netlist": circuit.render_stub_netlist(),
        })),

        _ => Err(format!("unknown method '{method}'")),
    }
}

fn req_str<'a>(params: &'a Value, key: &str) -> Result<&'a str, String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing string param '{key}'"))
}

fn req_f32(params: &Value, key: &str) -> Result<f32, String> {
    params
        .get(key)
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .ok_or_else(|| format!("missing numeric param '{key}'"))
}
