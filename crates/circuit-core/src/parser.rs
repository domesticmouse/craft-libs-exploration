use crate::model::{
    CircuitDoc, Component, ComponentKind, ErcIssue, ErcSeverity, FunctionalBlock, Net, ParseError,
    PinRef,
};
use std::collections::{HashMap, HashSet};

pub struct ParseResult {
    pub doc: CircuitDoc,
    pub errors: Vec<ParseError>,
}

/// Parse a declarative `.ckt` circuit source into a `CircuitDoc` with 1-based line numbers.
pub fn parse_circuit(source: &str) -> ParseResult {
    let mut doc = CircuitDoc {
        name: "UntitledCircuit".to_string(),
        rev: "0.1".to_string(),
        ..Default::default()
    };
    let mut errors = Vec::new();

    for (idx, raw_line) in source.lines().enumerate() {
        let line_no = idx + 1;
        let line = strip_comment(raw_line).trim();
        if line.is_empty() {
            continue;
        }

        let tokens = match tokenize(line) {
            Ok(t) => t,
            Err(msg) => {
                errors.push(ParseError { line: line_no, message: msg });
                continue;
            }
        };
        if tokens.is_empty() {
            continue;
        }

        match tokens[0].as_str() {
            "circuit" => {
                if tokens.len() >= 2 {
                    doc.name = tokens[1].clone();
                } else {
                    errors.push(ParseError {
                        line: line_no,
                        message: "expected circuit name".to_string(),
                    });
                }
                if let Some(pos) = tokens.iter().position(|t| t == "rev")
                    && let Some(rev) = tokens.get(pos + 1)
                {
                    doc.rev = rev.clone();
                }
            }
            "block" => {
                if tokens.len() < 2 {
                    errors.push(ParseError {
                        line: line_no,
                        message: "expected block name".to_string(),
                    });
                    continue;
                }
                let name = tokens[1].clone();
                let (x, y, w, h) = parse_rect_hint(line).unwrap_or((40.0, 40.0, 280.0, 280.0));
                doc.blocks.push(FunctionalBlock { name, x, y, w, h, line: line_no });
            }
            "part" | "unit" => {
                let is_unit = tokens[0] == "unit";
                if tokens.len() < 3 {
                    errors.push(ParseError {
                        line: line_no,
                        message: format!("expected `{} <REF> \"<VALUE>\" ...`", tokens[0]),
                    });
                    continue;
                }
                let refdes = tokens[1].clone();
                let value = tokens[2].clone();
                let mut block = String::new();
                let mut footprint = String::new();
                let mut lcsc = String::new();
                let mut silk = refdes.clone();
                let mut dnp = false;

                for tok in &tokens[3..] {
                    if let Some((k, v)) = tok.split_once('=') {
                        let v = v.trim_matches('"').to_string();
                        match k {
                            "block" => block = v,
                            "fp" | "footprint" => footprint = v,
                            "lcsc" => lcsc = v,
                            "silk" => silk = v,
                            "dnp" => dnp = v == "true" || v == "1",
                            _ => {}
                        }
                    }
                }

                let (x, y) = parse_pos_hint(line).unwrap_or_else(|| {
                    let n = doc.components.len() as f32;
                    (120.0 + (n % 6.0) * 180.0, 140.0 + (n / 6.0).floor() * 140.0)
                });
                let kind = ComponentKind::infer(&refdes, &value, is_unit);

                doc.components.push(Component {
                    refdes,
                    value,
                    is_unit,
                    kind,
                    block,
                    footprint,
                    lcsc,
                    silk,
                    dnp,
                    x,
                    y,
                    line: line_no,
                });
            }
            "net" | "rail" => {
                let is_rail = tokens[0] == "rail";
                if tokens.len() < 3 {
                    errors.push(ParseError {
                        line: line_no,
                        message: format!("expected `{} <NAME> <REF.PIN> ...`", tokens[0]),
                    });
                    continue;
                }
                let name = tokens[1].clone();
                let mut pins = Vec::new();
                for tok in &tokens[2..] {
                    if tok == "->" || tok == "," {
                        continue;
                    }
                    if let Some((r, p)) = tok.split_once('.') {
                        if !r.is_empty() && !p.is_empty() {
                            pins.push(PinRef { refdes: r.to_string(), pin: p.to_string() });
                        } else {
                            errors.push(ParseError {
                                line: line_no,
                                message: format!("malformed pin reference `{tok}`"),
                            });
                        }
                    } else {
                        errors.push(ParseError {
                            line: line_no,
                            message: format!("expected `<REF>.<PIN>`, got `{tok}`"),
                        });
                    }
                }
                doc.nets.push(Net { name, pins, is_rail, line: line_no });
            }
            other => {
                errors.push(ParseError {
                    line: line_no,
                    message: format!("unknown statement `{other}`"),
                });
            }
        }
    }

    ParseResult { doc, errors }
}

fn strip_comment(line: &str) -> &str {
    let mut in_quotes = false;
    for (i, ch) in line.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => return &line[..i],
            _ => {}
        }
    }
    line
}

fn tokenize(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut paren_depth = 0usize;

    for ch in line.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                // Keep quotes around key="value" values until split_once, or strip standalone quotes
                if !cur.is_empty() && cur.contains('=') {
                    cur.push(ch);
                }
            }
            '(' if !in_quotes => {
                paren_depth += 1;
                cur.push(ch);
            }
            ')' if !in_quotes => {
                paren_depth = paren_depth.saturating_sub(1);
                cur.push(ch);
            }
            c if c.is_whitespace() && !in_quotes && paren_depth == 0 => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if in_quotes {
        return Err("unterminated string literal".to_string());
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    Ok(out)
}

fn parse_pos_hint(line: &str) -> Option<(f32, f32)> {
    let start = line.find("@pos(")?;
    let rest = &line[start + 5..];
    let end = rest.find(')')?;
    let inner = &rest[..end];
    let mut parts = inner.split(',').map(|s| s.trim().parse::<f32>().ok());
    let x = parts.next()??;
    let y = parts.next()??;
    Some((x, y))
}

fn parse_rect_hint(line: &str) -> Option<(f32, f32, f32, f32)> {
    let start = line.find("@rect(")?;
    let rest = &line[start + 6..];
    let end = rest.find(')')?;
    let inner = &rest[..end];
    let mut parts = inner.split(',').map(|s| s.trim().parse::<f32>().ok());
    let x = parts.next()??;
    let y = parts.next()??;
    let w = parts.next()??;
    let h = parts.next()??;
    Some((x, y, w, h))
}

/// Surgically update `@pos(x, y)` on the line defining `refdes`, preserving all comments and formatting.
pub fn update_part_pos_in_source(source: &str, refdes: &str, x: f32, y: f32) -> Option<String> {
    let rx = x.round() as i32;
    let ry = y.round() as i32;
    let new_hint = format!("@pos({rx}, {ry})");
    let mut changed = false;
    let mut lines: Vec<String> = Vec::new();

    for line in source.lines() {
        if line_defines_part(line, refdes) {
            changed = true;
            if let Some(start) = line.find("@pos(") {
                if let Some(rel_end) = line[start..].find(')') {
                    let end = start + rel_end + 1;
                    let mut updated = String::with_capacity(line.len() + 8);
                    updated.push_str(&line[..start]);
                    updated.push_str(&new_hint);
                    updated.push_str(&line[end..]);
                    lines.push(updated);
                    continue;
                }
            }
            lines.push(format!("{line} {new_hint}"));
        } else {
            lines.push(line.to_string());
        }
    }

    if !changed {
        return None;
    }
    let mut out = lines.join("\n");
    if source.ends_with('\n') {
        out.push('\n');
    }
    Some(out)
}

/// Surgically update a `key="value"` attribute (e.g. `fp`, `lcsc`, `silk`, `block`) on a part/unit line.
pub fn update_part_attr_in_source(
    source: &str,
    refdes: &str,
    attr: &str,
    new_value: &str,
) -> Option<String> {
    let mut changed = false;
    let mut lines: Vec<String> = Vec::new();

    for line in source.lines() {
        if line_defines_part(line, refdes) {
            changed = true;
            let key_prefix = format!("{attr}=\"");
            if let Some(start) = line.find(&key_prefix) {
                let val_start = start + key_prefix.len();
                if let Some(rel_end) = line[val_start..].find('"') {
                    let end = val_start + rel_end + 1;
                    let mut updated = String::with_capacity(line.len() + new_value.len());
                    updated.push_str(&line[..val_start]);
                    updated.push_str(new_value);
                    updated.push('"');
                    updated.push_str(&line[end..]);
                    lines.push(updated);
                    continue;
                }
            }
            // Insert before @pos(...) if present, else append
            let inserted = format!("{attr}=\"{new_value}\"");
            if let Some(pos_idx) = line.find("@pos(") {
                let mut updated = String::with_capacity(line.len() + inserted.len() + 2);
                updated.push_str(line[..pos_idx].trim_end());
                updated.push(' ');
                updated.push_str(&inserted);
                updated.push(' ');
                updated.push_str(&line[pos_idx..]);
                lines.push(updated);
            } else {
                lines.push(format!("{line} {inserted}"));
            }
        } else {
            lines.push(line.to_string());
        }
    }

    if !changed {
        return None;
    }
    let mut out = lines.join("\n");
    if source.ends_with('\n') {
        out.push('\n');
    }
    Some(out)
}

fn line_defines_part(line: &str, refdes: &str) -> bool {
    let trimmed = line.trim_start();
    let rest = if let Some(r) = trimmed.strip_prefix("part ") {
        r
    } else if let Some(r) = trimmed.strip_prefix("unit ") {
        r
    } else {
        return false;
    };
    let tok = rest.trim_start().split_whitespace().next().unwrap_or("");
    tok.eq_ignore_ascii_case(refdes)
}

/// Toy ERC engine for the prototype fixture.
pub fn run_erc(doc: &CircuitDoc) -> Vec<ErcIssue> {
    let mut issues = Vec::new();
    let mut connected_pins: HashSet<(String, String)> = HashSet::new();
    let comp_map: HashMap<String, &Component> = doc
        .components
        .iter()
        .map(|c| (c.refdes.to_uppercase(), c))
        .collect();

    // 1. Validate nets & record connected pins
    for net in &doc.nets {
        if net.pins.len() < 2 && !net.is_rail {
            issues.push(ErcIssue {
                code: "ERC-NET-SINGLE".to_string(),
                severity: ErcSeverity::Warning,
                message: format!("Net `{}` has only {} pin(s)", net.name, net.pins.len()),
                refdes: net.pins.first().map(|p| p.refdes.clone()),
                pin: net.pins.first().map(|p| p.pin.clone()),
                net: Some(net.name.clone()),
                line: net.line,
            });
        }
        for pin_ref in &net.pins {
            let key_ref = pin_ref.refdes.to_uppercase();
            let key_pin = pin_ref.pin.to_uppercase();
            if let Some(comp) = comp_map.get(&key_ref) {
                if comp.pin_pos(&pin_ref.pin).is_none() {
                    issues.push(ErcIssue {
                        code: "ERC-PIN-UNKNOWN".to_string(),
                        severity: ErcSeverity::Error,
                        message: format!(
                            "Net `{}` references unknown pin `{}.{}`",
                            net.name, pin_ref.refdes, pin_ref.pin
                        ),
                        refdes: Some(comp.refdes.clone()),
                        pin: Some(pin_ref.pin.clone()),
                        net: Some(net.name.clone()),
                        line: net.line,
                    });
                } else {
                    connected_pins.insert((key_ref, key_pin));
                }
            } else {
                issues.push(ErcIssue {
                    code: "ERC-REF-UNKNOWN".to_string(),
                    severity: ErcSeverity::Error,
                    message: format!(
                        "Net `{}` references undefined component `{}`",
                        net.name, pin_ref.refdes
                    ),
                    refdes: Some(pin_ref.refdes.clone()),
                    pin: Some(pin_ref.pin.clone()),
                    net: Some(net.name.clone()),
                    line: net.line,
                });
            }
        }
    }

    // 2. Validate component BOM metadata & unconnected pins
    for comp in &doc.components {
        if !comp.dnp && comp.footprint.trim().is_empty() {
            issues.push(ErcIssue {
                code: "ERC-NO-FP".to_string(),
                severity: ErcSeverity::Error,
                message: format!("Component `{}` ({}) is missing a footprint", comp.refdes, comp.value),
                refdes: Some(comp.refdes.clone()),
                pin: None,
                net: None,
                line: comp.line,
            });
        }
        if !comp.dnp && comp.lcsc.trim().is_empty() {
            issues.push(ErcIssue {
                code: "ERC-NO-LCSC".to_string(),
                severity: ErcSeverity::Warning,
                message: format!("Component `{}` has no LCSC part number", comp.refdes),
                refdes: Some(comp.refdes.clone()),
                pin: None,
                net: None,
                line: comp.line,
            });
        }
        for pin in comp.kind.pins() {
            let key = (comp.refdes.to_uppercase(), pin.name.to_uppercase());
            if !connected_pins.contains(&key) {
                issues.push(ErcIssue {
                    code: "ERC-PIN-FLOATING".to_string(),
                    severity: ErcSeverity::Error,
                    message: format!(
                        "Unconnected pin `{}.{}` on {} ({})",
                        comp.refdes, pin.name, comp.value, comp.block
                    ),
                    refdes: Some(comp.refdes.clone()),
                    pin: Some(pin.name.to_string()),
                    net: None,
                    line: comp.line,
                });
            }
        }
    }

    issues
}

/// Generate a stub KiCad 10 `.net` S-expression preview directly from the parsed `CircuitDoc`.
pub fn render_kicad_netlist(doc: &CircuitDoc) -> String {
    let mut out = String::new();
    out.push_str("(export (version \"E\")\n");
    out.push_str(&format!(
        "  (design (source \"{}.ckt\") (rev \"{}\"))\n",
        doc.name, doc.rev
    ));
    out.push_str("  (components\n");
    for c in &doc.components {
        out.push_str(&format!(
            "    (comp (ref \"{}\") (value \"{}\")\n",
            c.refdes, c.value
        ));
        out.push_str(&format!("      (footprint \"{}\")\n", c.footprint));
        if !c.lcsc.is_empty() {
            out.push_str(&format!(
                "      (property (name \"LCSC\") (value \"{}\"))\n",
                c.lcsc
            ));
        }
        out.push_str(&format!(
            "      (property (name \"Block\") (value \"{}\"))\n",
            c.block
        ));
        out.push_str("    )\n");
    }
    out.push_str("  )\n");
    out.push_str("  (nets\n");
    for (idx, net) in doc.nets.iter().enumerate() {
        out.push_str(&format!(
            "    (net (code \"{}\") (name \"{}\")\n",
            idx + 1,
            net.name
        ));
        for pin in &net.pins {
            out.push_str(&format!(
                "      (node (ref \"{}\") (pin \"{}\"))\n",
                pin.refdes, pin.pin
            ));
        }
        out.push_str("    )\n");
    }
    out.push_str("  )\n");
    out.push_str(")\n");
    out
}
