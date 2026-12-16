---
name: craft-libs-automation
description: >-
  Wire craft-automation's authenticated loopback ControlChannel into a craft-libs GUI
  and drive it from a companion CLI or craft-mcp-server with headless fallback. Use when
  hosting serve_with/ControlChannel in a ShellApp, connecting via ControlClient,
  implementing dual-mode live/headless CLIs, or layering craft-mcp-server.
---

# Loopback `ControlChannel`, Companion CLI, and MCP in `craft-libs`

Pattern for exposing a uniform, `Effect`-tagged command surface across a `craft-libs` GUI, companion `<app>-cli`, and optional `craft-mcp-server`.

## Prerequisites & Tool Audit

Before compiling or testing a `craft-libs` workspace, confirm Rust (`>= 1.95`) and Cargo are installed and on `PATH`:

```sh
rustc --version
cargo --version
```

- **Rust & Cargo (`rustup`)**: Requires **Rust >= 1.95** (Edition 2024, Cargo resolver 3). If missing or older, install or update via `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh` (or `rustup update stable`).
- **Shell configuration**: Add `export PATH="$HOME/.cargo/bin:$PATH"` (or `source "$HOME/.cargo/env"`) to `~/.zshrc` (macOS/zsh) or `~/.bashrc` (bash), reload with `source ~/.zshrc`, and re-verify `rustc --version`.
- **Workspace setup**: See [`craft-libs-app`](../craft-libs-app/SKILL.md) for the required `[patch.crates-io]` `egui`/`winit` fork pins.

## 1. Crate Split

Keep three cleanly separated crates:
1. **`<app>-core`** (egui-free, wasm-safe): Domain model + uniform `dispatch_command(&mut State, method, &Value) -> Result<Value, String>` table where every command carries an `Effect` (`ReadOnly`, `Edits`, `Replaces`, `Files`).
2. **`<app>`** (macOS GUI): Depends on `craft-automation` with `features = ["ui"]`; hosts the loopback `ControlChannel` and drains requests on the UI thread.
3. **`<app>-cli`**: Depends on `craft-automation` (default features, no `ui`) + `<app>-core`; routes to the live GUI when running and falls back to headless `<app>-core` execution when closed.

## 2. Hosting `ControlChannel` in `ShellApp`

Start the loopback TCP server in `MyApp::new(ctx: &egui::Context)` using `WindowHost::of(ctx)`:

```rust
use craft_automation::control::{ControlChannel, Reply};
use craft_automation::server::{Listening, ServeOptions, serve_with};
use craft_ui::runtime::windows::WindowHost;
use std::net::TcpListener;

let listener = TcpListener::bind(("127.0.0.1", 0))?;
let token = generate_64_hex_token();
let host = WindowHost::of(ctx);
let (rx, listening): (_, Listening) = serve_with(listener, token.clone(), host, ServeOptions::default())?;
let addr = listening.addr; // public field, not a method!
let channel = ControlChannel::new(rx);
```

- **Keep `listening: Listening` alive** on the app struct; dropping it stops the accept loop.
- **Discovery file**: Write `{ "addr", "token", "pid" }` to a known path atomically (write to a temp file created with `OpenOptionsExt::mode(0o600)` on Unix, then rename into place so the token is never briefly world-readable or partially written), and remove it in `Drop` and in `ShellApp::close_requested` **only when returning `CloseDecision::Close`**.
- **Drain in `ShellApp::logic(ctx)`** (not `ui()`, so it runs even when minimized/unfocused):

```rust
fn logic(&mut self, ctx: &egui::Context) {
    let Some(channel) = self.control_channel.as_mut() else { return };
    let mut handled = false;
    while let Some(req) = channel.next_request() {
        let result = dispatch_command(&mut self.model, &req.method, &req.params);
        // Signature: settle(req, outcome, document: Option<DocumentId>, settle_ms: f64)
        channel.settle(req, Reply::from_result(result), None, 0.0);
        handled = true;
    }
    if handled {
        ctx.request_repaint();
    }
}
```

- **Coordinating with `craft-platform::watch::FileWatch`**: When a live `ControlChannel` command mutates a watched file on disk (`Effect::Files`), call `watch.known_now(doc_key, &path)` right after settling so FSEvents does not double-reload the CLI's own write. Conversely, `--headless` CLI writes bypass `ControlChannel` and are picked up automatically by the GUI's `FileWatch`.

`serve_with` calls `host.repaint_in(ViewportId::ROOT, -1.0)` on every incoming request, waking the macOS event loop immediately (typical CLI-to-GUI round-trip is **3–12 ms**).

## 3. Companion CLI with Challenge-Response Auth & Headless Fallback

Use `ControlClient::connect_challenged` (uses `ServerHandshake` so the token is never sent to a stale process that reused the port):

```rust
use craft_automation::client::ControlClient;

if !headless && let Some(ep) = read_control_endpoint() {
    if let Ok(mut client) = ControlClient::connect_challenged(ep.addr, &ep.token) {
        let res = client.call(method, params);
        // print JSON with "mode": "live"
        return;
    }
}
// Stale discovery file or --headless: run directly against <app>-core
let res = dispatch_command(&mut state, method, &params);
```

- Always emit machine-readable JSON (`--json` or default JSON) including `"mode": "live" | "headless"` and `"elapsed_ms"` so agents and humans can verify routing and latency.

## 4. Graduating to MCP (`craft-mcp-server`)

When adding `<app>-cli mcp`:
- Implement `craft_mcp_server::Tools` over the **exact same** `<app>-core` command table (mapping `Effect` directly to `craft_mcp_server::schema::Effect`).
- Wrap any file-touching arguments in `craft_mcp::roots::Roots` to confine reads/writes to the active workspace root.
- Read the discovery file per tool call so the MCP server survives GUI restarts and port changes.
- Verify both live and headless paths: run `<app>-cli --headless <cmd>` (expect `< 1 ms`) and `<app>-cli <cmd>` with the GUI open (expect `"mode": "live"` and immediate GUI repaint).
