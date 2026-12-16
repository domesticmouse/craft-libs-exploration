// THROWAWAY PROTOTYPE — Ticket #7: Companion CLI for Structured Netlist, BOM & ERC Workbench
// Lives on branch `prototype/structured-workbench`; do not merge to `main`.

use circuit_core::commands::{COMMANDS, dispatch_command};
use circuit_core::fixture::envelope_follower_fixture;
use circuit_core::read_control_endpoint;
use craft_automation::client::ControlClient;
use serde_json::{Value, json};
use std::time::Instant;

fn usage() {
    eprintln!(
        "workbench-cli — Companion CLI for Prototype #2 (Structured Netlist, BOM & ERC Workbench)\n\
         \n\
         USAGE:\n\
           workbench-cli [--headless] [--json] <method> [json-params]\n\
           workbench-cli list-commands\n\
         \n\
         EXAMPLES:\n\
           workbench-cli circuit.summary\n\
           workbench-cli erc.run\n\
           workbench-cli workbench.select_component '{{\"refdes\":\"RV2\"}}'\n\
           workbench-cli workbench.set_filter '{{\"erc_only\":true}}'\n\
           workbench-cli workbench.set_filter '{{\"block_id\":\"precision_rectifier\",\"erc_only\":false}}'\n\
           workbench-cli workbench.set_tab '{{\"center\":\"nets\",\"right\":\"catalog\"}}'\n\
           workbench-cli catalog.list\n\
           workbench-cli catalog.assign '{{\"refdes\":\"D1\",\"entry_id\":301}}'\n\
           workbench-cli component.update_bom '{{\"refdes\":\"RV2\",\"footprint\":\"Potentiometer_THT:Potentiometer_Alpha_RD901F-40-00D_Single_Vertical\"}}'\n\
           workbench-cli net.connect_pin '{{\"unit_id\":\"U1D\",\"pin\":\"13\",\"net\":\"ENV_OUT\"}}'\n\
           workbench-cli handoff.preview_netlist\n"
    );
}

fn main() {
    let mut headless = false;
    let mut positional: Vec<String> = Vec::new();

    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--headless" => headless = true,
            "--json" => {}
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
                // Live GUI not reachable; fall back to headless below.
            }
        }
    }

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
