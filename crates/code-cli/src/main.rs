// THROWAWAY PROTOTYPE — Ticket #8: Companion CLI for Circuit-as-Code Live Split-Pane Studio
// Routes over craft-automation's loopback ControlChannel when GUI is running,
// or falls back to headless circuit-core directly against the .ckt file on disk.

use circuit_core::commands::{dispatch_command, read_control_endpoint};
use circuit_core::{default_circuit_path, load_or_seed_state};
use craft_automation::client::ControlClient;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut headless = false;
    let mut file_override: Option<PathBuf> = None;
    let mut positional: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--headless" => headless = true,
            "--json" => {} // JSON is always emitted
            "--file" => {
                if let Some(p) = args.get(i + 1) {
                    file_override = Some(PathBuf::from(p));
                    i += 1;
                }
            }
            "-h" | "--help" => {
                print_usage();
                return;
            }
            other => positional.push(other.to_string()),
        }
        i += 1;
    }

    if positional.is_empty() {
        print_usage();
        return;
    }

    let (method, params) = match parse_command(&positional) {
        Ok(pair) => pair,
        Err(msg) => {
            eprintln!("error: {msg}");
            std::process::exit(2);
        }
    };

    let started = Instant::now();

    // Try live GUI via ControlChannel unless --headless was requested
    if !headless
        && let Some(ep) = read_control_endpoint()
        && let Ok(mut client) = ControlClient::connect_challenged(ep.addr, &ep.token)
    {
        match client.call(method, params) {
            Ok(data) => {
                let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "mode": "live",
                        "method": method,
                        "elapsed_ms": (elapsed_ms * 100.0).round() / 100.0,
                        "result": data,
                    }))
                    .unwrap()
                );
                return;
            }
            Err(err) => {
                eprintln!("live ControlChannel error: {err}");
                std::process::exit(1);
            }
        }
    }

    // Headless fallback directly against the .ckt file on disk
    let path = file_override.unwrap_or_else(default_circuit_path);
    let mut state = match load_or_seed_state(&path) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("failed to load {}: {err}", path.display());
            std::process::exit(1);
        }
    };
    let res = dispatch_command(&mut state, method, &params);
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    match res.payload {
        Ok(data) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "mode": "headless",
                    "method": method,
                    "elapsed_ms": (elapsed_ms * 100.0).round() / 100.0,
                    "result": data,
                }))
                .unwrap()
            );
        }
        Err(err) => {
            eprintln!("error: {err}");
            std::process::exit(1);
        }
    }
}

fn parse_command(pos: &[String]) -> Result<(&'static str, Value), String> {
    match pos[0].as_str() {
        "summary" => Ok(("circuit.summary", json!({}))),
        "source" => Ok(("circuit.read_source", json!({}))),
        "erc" => Ok(("circuit.erc", json!({}))),
        "netlist" => Ok(("circuit.netlist_preview", json!({}))),
        "reload" => Ok(("circuit.reload", json!({}))),
        "select" => {
            let target = pos.get(1).ok_or("usage: select <REF | REF.PIN | net:NAME | line:N>")?;
            if let Some(net) = target.strip_prefix("net:") {
                Ok(("circuit.select", json!({ "net": net })))
            } else if let Some(line) = target.strip_prefix("line:") {
                let n: u64 = line.parse().map_err(|_| "invalid line number")?;
                Ok(("circuit.select", json!({ "line": n })))
            } else if let Some((r, p)) = target.split_once('.') {
                Ok(("circuit.select", json!({ "component": r, "pin": p })))
            } else {
                Ok(("circuit.select", json!({ "component": target })))
            }
        }
        "move" => {
            let refdes = pos.get(1).ok_or("usage: move <REF> <X> <Y>")?;
            let x: f64 = pos.get(2).ok_or("missing X")?.parse().map_err(|_| "invalid X")?;
            let y: f64 = pos.get(3).ok_or("missing Y")?.parse().map_err(|_| "invalid Y")?;
            Ok(("circuit.move_part", json!({ "refdes": refdes, "x": x, "y": y })))
        }
        "set-attr" => {
            let refdes = pos.get(1).ok_or("usage: set-attr <REF> <ATTR> <VALUE>")?;
            let attr = pos.get(2).ok_or("missing ATTR (fp|lcsc|silk|block)")?;
            let value = pos.get(3).ok_or("missing VALUE")?;
            Ok((
                "circuit.set_attr",
                json!({ "refdes": refdes, "attr": attr, "value": value }),
            ))
        }
        other => Err(format!("unknown subcommand `{other}`")),
    }
}

fn print_usage() {
    eprintln!(
        "code-cli — Companion CLI for Circuit-as-Code Live Split-Pane Studio\n\
         \n\
         USAGE:\n\
           code-cli [--headless] [--file <path>] <command>\n\
         \n\
         COMMANDS:\n\
           summary                      Show circuit metadata, counts, and sync status\n\
           source                       Return the current .ckt source text\n\
           erc                          List parse errors and ERC issues with line numbers\n\
           netlist                      Generate stub KiCad .net S-expression preview\n\
           select <REF|REF.PIN|net:N>   Cross-probe highlight in the live GUI\n\
           move <REF> <X> <Y>           Update @pos(X, Y) for REF in the .ckt file\n\
           set-attr <REF> <ATTR> <VAL>  Update fp/lcsc/silk/block for REF in the .ckt file\n\
           reload                       Force reload from disk\n"
    );
}
