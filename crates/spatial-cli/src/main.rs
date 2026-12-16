use circuit_core::commands::{COMMANDS, dispatch_command};
use circuit_core::fixture::envelope_follower_fixture;
use circuit_core::read_control_endpoint;
use craft_automation::client::ControlClient;
use serde_json::{Value, json};
use std::time::Instant;

fn usage() {
    eprintln!(
        "spatial-cli — Companion CLI for Prototype 1 (Spatial Schematic Canvas & Review Studio)\n\
         \n\
         USAGE:\n\
           spatial-cli [--headless] [--json] <method> [json-params]\n\
           spatial-cli list-commands\n\
         \n\
         EXAMPLES:\n\
           spatial-cli circuit.summary\n\
           spatial-cli erc.run\n\
           spatial-cli schematic.highlight_net '{{\"net\":\"SLEW_NODE\"}}'\n\
           spatial-cli schematic.move_unit '{{\"unit_id\":\"U1D\",\"x\":260,\"y\":590}}'\n\
           spatial-cli net.connect_pin '{{\"unit_id\":\"U1D\",\"pin\":\"13\",\"net\":\"ENV_OUT\"}}'\n\
           spatial-cli component.update_bom '{{\"refdes\":\"RV2\",\"footprint\":\"Potentiometer_THT:Potentiometer_Alpha_RD901F-40-00D_Single_Vertical\"}}'\n\
           spatial-cli review.add_pin '{{\"author\":\"Antigravity\",\"x\":660,\"y\":210,\"text\":\"Check U1B slew rate\"}}'\n\
           spatial-cli handoff.preview_netlist\n"
    );
}

fn main() {
    let mut headless = false;
    let mut positional: Vec<String> = Vec::new();

    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--headless" => headless = true,
            "--json" => {} // JSON is always emitted
            "-h" | "--help" => {
                usage();
                return;
            }
            _ => positional.push(arg),
        }
    }

    let Some(method) = positional.first().map(String::as_str) else {
        usage();
        std::process::exit(2);
    };

    if method == "list-commands" {
        let list: Vec<Value> = COMMANDS
            .iter()
            .map(|c| json!({ "method": c.method, "effect": c.effect, "summary": c.summary }))
            .collect();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({ "ok": true, "commands": list }))
                .unwrap_or_default()
        );
        return;
    }

    let params: Value = match positional.get(1) {
        Some(raw) => match serde_json::from_str(raw) {
            Ok(v) => v,
            Err(err) => {
                eprintln!(
                    "{}",
                    json!({ "ok": false, "error": format!("invalid JSON params: {err}") })
                );
                std::process::exit(2);
            }
        },
        None => json!({}),
    };

    let started = Instant::now();

    if !headless && let Some(endpoint) = read_control_endpoint() {
        match ControlClient::connect_challenged(endpoint.addr, &endpoint.token) {
            Ok(mut client) => match client.call(method, params.clone()) {
                Ok(result) => {
                    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "ok": true,
                            "mode": "live",
                            "addr": endpoint.addr.to_string(),
                            "elapsed_ms": (elapsed_ms * 100.0).round() / 100.0,
                            "result": result,
                        }))
                        .unwrap_or_default()
                    );
                    return;
                }
                Err(err) => {
                    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
                    eprintln!(
                        "{}",
                        serde_json::to_string_pretty(&json!({
                            "ok": false,
                            "mode": "live",
                            "elapsed_ms": (elapsed_ms * 100.0).round() / 100.0,
                            "error": err,
                        }))
                        .unwrap_or_default()
                    );
                    std::process::exit(1);
                }
            },
            Err(_) => {
                // Live GUI not reachable (stale discovery file); fall back to headless below.
            }
        }
    }

    // Headless fallback: run directly against the in-memory fixture in `circuit-core`.
    let mut circuit = envelope_follower_fixture();
    match dispatch_command(&mut circuit, method, &params) {
        Ok(result) => {
            let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "ok": true,
                    "mode": "headless",
                    "elapsed_ms": (elapsed_ms * 100.0).round() / 100.0,
                    "result": result,
                }))
                .unwrap_or_default()
            );
        }
        Err(err) => {
            let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
            eprintln!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "ok": false,
                    "mode": "headless",
                    "elapsed_ms": (elapsed_ms * 100.0).round() / 100.0,
                    "error": err,
                }))
                .unwrap_or_default()
            );
            std::process::exit(1);
        }
    }
}
