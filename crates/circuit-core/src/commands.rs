use crate::model::{Effect, ErcSeverity, SelectionTarget, StudioState};
use crate::parser::{render_kicad_netlist, update_part_attr_in_source, update_part_pos_in_source};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CommandSpec {
    pub method: &'static str,
    pub effect: Effect,
    pub description: &'static str,
}

pub const COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        method: "circuit.summary",
        effect: Effect::ReadOnly,
        description: "Return circuit metadata, counts, selection, sync source, and file path",
    },
    CommandSpec {
        method: "circuit.read_source",
        effect: Effect::ReadOnly,
        description: "Return the current declarative .ckt source text",
    },
    CommandSpec {
        method: "circuit.erc",
        effect: Effect::ReadOnly,
        description: "Return current parse errors and ERC diagnostics with line numbers",
    },
    CommandSpec {
        method: "circuit.netlist_preview",
        effect: Effect::ReadOnly,
        description: "Return stub KiCad .net S-expression preview",
    },
    CommandSpec {
        method: "circuit.select",
        effect: Effect::Edits,
        description: "Cross-probe select a component, pin, net, or source line",
    },
    CommandSpec {
        method: "circuit.move_part",
        effect: Effect::Files,
        description: "Surgically update @pos(x, y) for a part in the .ckt file on disk",
    },
    CommandSpec {
        method: "circuit.set_attr",
        effect: Effect::Files,
        description: "Surgically update an attribute (fp, lcsc, silk, block) on a part on disk",
    },
    CommandSpec {
        method: "circuit.reload",
        effect: Effect::ReadOnly,
        description: "Reload the .ckt file from disk immediately",
    },
];

pub struct DispatchResult {
    pub payload: Result<Value, String>,
    pub wrote_disk: bool,
    pub log_note: Option<String>,
}

/// Dispatch a uniform command against `StudioState`.
pub fn dispatch_command(state: &mut StudioState, method: &str, params: &Value) -> DispatchResult {
    match method {
        "circuit.summary" => {
            let errors = state
                .erc_issues
                .iter()
                .filter(|e| e.severity == ErcSeverity::Error)
                .count();
            let warnings = state
                .erc_issues
                .iter()
                .filter(|e| e.severity == ErcSeverity::Warning)
                .count();
            DispatchResult {
                payload: Ok(json!({
                    "name": state.doc.name,
                    "rev": state.doc.rev,
                    "file": state.file_path.display().to_string(),
                    "blocks": state.doc.blocks.len(),
                    "components": state.doc.components.len(),
                    "nets": state.doc.nets.len(),
                    "parse_errors": state.parse_errors.len(),
                    "erc_errors": errors,
                    "erc_warnings": warnings,
                    "selection": state.selection,
                    "revision": state.revision,
                    "last_sync_source": state.last_sync_source,
                })),
                wrote_disk: false,
                log_note: None,
            }
        }
        "circuit.read_source" => DispatchResult {
            payload: Ok(json!({
                "file": state.file_path.display().to_string(),
                "lines": state.source.lines().count(),
                "source": state.source,
            })),
            wrote_disk: false,
            log_note: None,
        },
        "circuit.erc" => DispatchResult {
            payload: Ok(json!({
                "parse_errors": state.parse_errors,
                "erc_issues": state.erc_issues,
            })),
            wrote_disk: false,
            log_note: None,
        },
        "circuit.netlist_preview" => DispatchResult {
            payload: Ok(json!({
                "netlist": render_kicad_netlist(&state.doc),
            })),
            wrote_disk: false,
            log_note: None,
        },
        "circuit.select" => {
            let target = if let Some(refdes) = params.get("component").and_then(Value::as_str) {
                if let Some(pin) = params.get("pin").and_then(Value::as_str) {
                    SelectionTarget::Pin {
                        refdes: refdes.to_string(),
                        pin: pin.to_string(),
                    }
                } else {
                    SelectionTarget::Component(refdes.to_string())
                }
            } else if let Some(net) = params.get("net").and_then(Value::as_str) {
                SelectionTarget::Net(net.to_string())
            } else if let Some(line) = params.get("line").and_then(Value::as_u64) {
                SelectionTarget::Line(line as usize)
            } else {
                SelectionTarget::None
            };
            let line = state.doc.line_for_selection(&target);
            state.selection = target.clone();
            DispatchResult {
                payload: Ok(json!({
                    "selection": target,
                    "line": line,
                })),
                wrote_disk: false,
                log_note: Some(format!("CLI select -> {target:?}")),
            }
        }
        "circuit.move_part" => {
            let Some(refdes) = params.get("refdes").and_then(Value::as_str) else {
                return DispatchResult {
                    payload: Err("missing required param `refdes`".to_string()),
                    wrote_disk: false,
                    log_note: None,
                };
            };
            let Some(x) = params.get("x").and_then(Value::as_f64) else {
                return DispatchResult {
                    payload: Err("missing required param `x`".to_string()),
                    wrote_disk: false,
                    log_note: None,
                };
            };
            let Some(y) = params.get("y").and_then(Value::as_f64) else {
                return DispatchResult {
                    payload: Err("missing required param `y`".to_string()),
                    wrote_disk: false,
                    log_note: None,
                };
            };
            let Some(updated) =
                update_part_pos_in_source(&state.source, refdes, x as f32, y as f32)
            else {
                return DispatchResult {
                    payload: Err(format!("component `{refdes}` not found in source")),
                    wrote_disk: false,
                    log_note: None,
                };
            };
            if let Err(err) = std::fs::write(&state.file_path, &updated) {
                return DispatchResult {
                    payload: Err(format!("failed to write {}: {err}", state.file_path.display())),
                    wrote_disk: false,
                    log_note: None,
                };
            }
            state.apply_source(updated, "CLI move_part");
            state.selection = SelectionTarget::Component(refdes.to_string());
            DispatchResult {
                payload: Ok(json!({
                    "refdes": refdes,
                    "x": x.round(),
                    "y": y.round(),
                    "file": state.file_path.display().to_string(),
                    "revision": state.revision,
                })),
                wrote_disk: true,
                log_note: Some(format!("CLI move_part {refdes} -> ({:.0}, {:.0})", x, y)),
            }
        }
        "circuit.set_attr" => {
            let Some(refdes) = params.get("refdes").and_then(Value::as_str) else {
                return DispatchResult {
                    payload: Err("missing required param `refdes`".to_string()),
                    wrote_disk: false,
                    log_note: None,
                };
            };
            let Some(attr) = params.get("attr").and_then(Value::as_str) else {
                return DispatchResult {
                    payload: Err("missing required param `attr`".to_string()),
                    wrote_disk: false,
                    log_note: None,
                };
            };
            let Some(value) = params.get("value").and_then(Value::as_str) else {
                return DispatchResult {
                    payload: Err("missing required param `value`".to_string()),
                    wrote_disk: false,
                    log_note: None,
                };
            };
            let Some(updated) = update_part_attr_in_source(&state.source, refdes, attr, value)
            else {
                return DispatchResult {
                    payload: Err(format!("component `{refdes}` not found in source")),
                    wrote_disk: false,
                    log_note: None,
                };
            };
            if let Err(err) = std::fs::write(&state.file_path, &updated) {
                return DispatchResult {
                    payload: Err(format!("failed to write {}: {err}", state.file_path.display())),
                    wrote_disk: false,
                    log_note: None,
                };
            }
            state.apply_source(updated, "CLI set_attr");
            state.selection = SelectionTarget::Component(refdes.to_string());
            DispatchResult {
                payload: Ok(json!({
                    "refdes": refdes,
                    "attr": attr,
                    "value": value,
                    "erc_errors": state.erc_issues.iter().filter(|e| e.severity == ErcSeverity::Error).count(),
                    "revision": state.revision,
                })),
                wrote_disk: true,
                log_note: Some(format!("CLI set_attr {refdes} {attr}=\"{value}\"")),
            }
        }
        "circuit.reload" => match std::fs::read_to_string(&state.file_path) {
            Ok(text) => {
                state.apply_source(text, "CLI reload");
                DispatchResult {
                    payload: Ok(json!({
                        "file": state.file_path.display().to_string(),
                        "revision": state.revision,
                        "components": state.doc.components.len(),
                        "erc_issues": state.erc_issues.len(),
                    })),
                    wrote_disk: false,
                    log_note: Some("CLI forced reload from disk".to_string()),
                }
            }
            Err(err) => DispatchResult {
                payload: Err(format!("failed to read {}: {err}", state.file_path.display())),
                wrote_disk: false,
                log_note: None,
            },
        },
        _ => DispatchResult {
            payload: Err(format!("unknown method `{method}`")),
            wrote_disk: false,
            log_note: None,
        },
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ControlEndpoint {
    pub addr: SocketAddr,
    pub token: String,
    pub pid: u32,
    pub file: String,
}

pub fn control_endpoint_path() -> PathBuf {
    std::env::temp_dir().join("craft-code-studio-control.json")
}

pub fn write_control_endpoint(ep: &ControlEndpoint) -> std::io::Result<()> {
    let path = control_endpoint_path();
    let json = serde_json::to_string_pretty(ep)?;
    std::fs::write(&path, json)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub fn read_control_endpoint() -> Option<ControlEndpoint> {
    let text = std::fs::read_to_string(control_endpoint_path()).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn remove_control_endpoint() {
    let _ = std::fs::remove_file(control_endpoint_path());
}
