# `craft-ai-core` and AI / Tool / MCP / CLI Patterns in `craft-libs`

> **Ticket:** `domesticmouse/craft-libs-exploration#3`
> **Date:** 2026-12-16
> **Primary sources inspected:**
> - [`storytold/craft-libs`](https://github.com/storytold/craft-libs) @ `9f723494b581aa14a977c41a0904df217d4e47b0`
> - [`storytold/craft-ai-integrations`](https://github.com/storytold/craft-ai-integrations) @ `145a4f1c9c6bdee4dc08fea5b7f8396ca11940f3`
> - [`storytold/craft-launcher`](https://github.com/storytold/craft-launcher) @ `fe43da6c1ec1a2764950ec71c8e3f89f563206a1`
> - [`storytold/wordcraft`](https://github.com/storytold/wordcraft) (`docs/mcp.md`)

---

## Executive Summary

`craft-ai-core` (`storytold/craft-libs/crates/ai-core`) is a **pure, zero-I/O, synchronous, `wasm32-unknown-unknown`-safe data model and contract** for suite-wide AI across the Craft apps. It deliberately contains no HTTP client, no async runtime, no keychain access, and no UI widgets; instead it defines validated IDs, capabilities, typed inputs/payloads, model specs, declarative tool roles (`Role`), layered bindings, endpoint locality checks, per-capability/per-kind consent (`Disclosure` + `ConsentLedger`), a synchronous submit/poll/cancel `Provider` trait with monotonic `JobState`/`Event` snapshots, append-only two-phase JSONL history (`HistoryRecord`), versioned shared store JSON (`StoreFile`), and data-only declarative provider specs (`Spec`).

The native desktop runtime (`craft-ai-native`, `craft-ai-client`, `craft-ai-egui`, provider adapters, and `craft-ai-mcp`) currently lives in a separate repo, **`storytold/craft-ai-integrations`** (whose local `craft-ai-core` copy is slightly ahead of `craft-libs`—see [Divergence](#divergence-craft-libs-vs-craft-ai-integrations)). Meanwhile, `storytold/craft-libs` ships a complete sibling stack for **agent/CLI/MCP integration** (`craft-mcp-server`, `craft-mcp`, `craft-jsonrpc`, `craft-control`, `craft-control-protocol`, `craft-automation`, `craft-ipc`) plus a simpler standalone text-only AI crate (`craft-ai`). Existing Craft apps wire AI agents via a **stdio MCP CLI (`<app>-cli mcp`) talking over an authenticated loopback TCP `ControlChannel`** to the running desktop window, gated by an explicit user switch and strict filesystem roots.

---

## 1. `craft-ai-core`: Abstractions, Data Models, and Contracts

Source: `storytold/craft-libs` @ `9f723494b581aa14a977c41a0904df217d4e47b0`, `crates/ai-core/`.

### 1.1 Crate Invariants & Dependencies
- **Dependencies (`crates/ai-core/Cargo.toml`):** `serde`, `serde_json`, `chrono` (std-only; compiles for `wasm32-unknown-unknown`, checked in CI).
- **Safety lints (`crates/ai-core/src/lib.rs:32`):** `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]`; workspace `#![forbid(unsafe_code)]`.
- **No secrets in the model:** Connections hold only `SecretRef` locators. `SecretString` (`src/secret.rs`) omits `Serialize`/`Deserialize` (making accidental serialization a compile error), redacts `Debug`/`Display`, and exposes the raw string only via `.expose()`. `secret::redact(text, secrets)` performs non-recursive, span-merging redaction for provider errors.

### 1.2 Identifiers & Open Enums (`src/ids.rs`, `src/capability.rs`)
- **`validated_string!` newtypes (`src/ids.rs:69-213`):** `ConnectionId`, `ModelId`, `RoleId`, `AppId`, `JobId`, `SecretRef`. Validated on both `new()` and `Deserialize` (non-empty, `MAX_ID_LEN = 128`, ASCII alphanumeric + `- _ . : /`).
- **`open_enum!` (`src/ids.rs:126-179`):** Well-known variants plus `Other(String)` validated as tokens (no `.`), serialized as plain strings so unknown values survive round trips without a library release.
- **`Modality` & `CapabilityId` (`src/capability.rs`):** `Modality` (`Text`, `Image`, `Video`, `Audio`, `Document`, `Tabular`, `Vector`, `Mesh`, `Other`). `CapabilityId` enforces `<modality>.<task>` with 22 `WELL_KNOWN` entries (e.g., `text.complete`, `text.embed`, `image.inpaint`, `image.segment`, `audio.transcribe`, `video.generate`, `document.ocr`, `mesh.generate`).

### 1.3 Models, Capabilities, & Presets (`src/model.rs`, `src/picks.rs`)
- **`InputRole` (`src/model.rs:15-25`):** Open enum: `Prompt`, `System`, `Source`, `Mask`, `Reference`, `Context`, `Other`.
- **`Features` (`src/model.rs:29-39`):** `{ streaming: bool, tools: bool, structured_output: bool }`.
- **`CapabilitySpec` (`src/model.rs:43-57`):** `{ capability: CapabilityId, accepts: BTreeMap<InputRole, u32>, requires: Vec<InputRole>, max_outputs: u32, features: Features }`.
- **`ModelInfo` (`src/model.rs:114-136`):** `{ id: ModelId, label: String, capabilities: Vec<CapabilitySpec>, pricing: Option<Pricing>, released: Option<u64>, tags: Vec<String>, local_file: Option<String> }`. `Pricing` uses integer millionths of USD (`input_micros_per_mtok`, `output_micros_per_mtok`, `per_image_micros`) to avoid floats.
- **`picks` (`src/picks.rs`):** Ranks candidate models across 6 `Pick` presets: curated (`Recommended`, `BestResult`, `Fastest`, `MostPopular` via `Catalog` / `catalog.json`, which ships empty by default) and computed (`LowestCost`, `Newest`).

### 1.4 Connections, Endpoints, & Form Drafts (`src/endpoint.rs`, `src/connection.rs`, `src/draft.rs`)
- **`Endpoint::parse` (`src/endpoint.rs:28-79`):** Strict security parser—only `http://` and `https://`, rejects user-info (`@` tricks like `http://127.0.0.1@evil.example/`), rejects plain `http://` unless host is literal `localhost`, `127.0.0.0/8`, or `::1` (no DNS). `fingerprint()` returns `scheme://host[:port]` for consent binding.
- **`Connection` (`src/connection.rs:74-101`):**
  - `id: ConnectionId`, `label: String`, `provider: String` (e.g., `"openai"`, `"bfl"`, `"ollama"`, `"declarative"`), `endpoint: Option<String>`, `locality: Locality::{Local, Remote}`, `auth: Auth::{None, ApiKey { secret }, Subscription { route, secret }}`, `billing: Billing::{Free, Metered, SubscriptionAllowance, Unknown}`, `models: Vec<ModelInfo>`, `enabled: bool`, `key_header: Option<String>`.
  - `Connection::validate()` enforces that `Locality::Local` matches a loopback endpoint (or no endpoint with `Auth::None`), preventing a mislabeled remote connection from bypassing consent.
  - `check_key_header()` blocks transport/reserved headers (`authorization`, `host`, `cookie`, `proxy-*`, `sec-*`, etc.).
- **`ConnectionDraft` & `PRESETS` (`src/draft.rs`):** Pure UI form model shared by launcher and app fallback dialogs; derives `Locality` from the parsed endpoint, validates API keys (single-line printable ASCII), and tracks endpoint provenance on model probe results. Built-in `PRESETS` include `openai`, `openrouter`, `bfl`, `seedance`, `vertex-express`, `artcraft-omni`, `ollama`, and custom.

### 1.5 Roles (Tools), Bindings, & Shared Store (`src/role.rs`, `src/store.rs`, `docs/ai-shared-layer.md`)
- **`Role` (`src/role.rs:21-31`):** A declarative tool contract—**not installed code** (`docs/ai-shared-layer.md:13`): `{ id: RoleId, label: String, capability: CapabilityId, inputs: Vec<InputRole> }`.
- **`Binding` (`src/role.rs:35-42`):** `{ role: RoleId, connection: ConnectionId, model: ModelId }`.
- **Layered resolution (`src/role.rs:122-142`):** `resolve(role, layers, connections)` searches most-specific layer first (app override -> suite default) and verifies connection existence, `enabled`, model existence, capability match, accepted inputs, and required inputs. **Crucial safety invariant:** a broken override returns `Err(ResolveError::...)` and **never silently falls through** to another connection (`src/role.rs:7-9, 198-203`). `fits()` and `eligible()` power model pickers.
- **`StoreFile` (`src/store.rs:37-52`):** Versioned JSON document (`SCHEMA_VERSION = 1`, `MAX_STORE_BYTES = 1 MiB`) shared by launcher and apps:
  - `schema_version: u32` (rejects `0` or `> SCHEMA_VERSION` before full parse; tolerant of unknown fields within v1)
  - `connections: Vec<Connection>`
  - `defaults: Vec<Binding>`
  - `apps: BTreeMap<AppId, AppSettings>` (each holding `overrides: Vec<Binding>`)
  - `custom_tools: Vec<Role>` (max 64 tools, 1–8 unique inputs each; `check_tool` prevents an app from reinterpreting a shared `RoleId`'s capability or input set).

### 1.6 Payloads & Requests (`src/payload.rs`, `src/request.rs`)
- **`Payload` (`src/payload.rs:108-126`):** Tagged enum (`#[serde(tag = "type", rename_all = "snake_case")]`):
  - `Text { text: String }` (default cap 4 MiB)
  - `Inline { media_type: MediaType, data: Vec<u8> }` (base64-serialized, default cap 32 MiB)
  - `Handle(PayloadHandle { uri, media_type, size_bytes })` for large media streamed by adapters.
- **`Request` (`src/request.rs:32-47`):** `{ capability: CapabilityId, inputs: Vec<Input>, params: Map<String, Value>, outputs: u32, stream: bool }`. `params` is capped at `MAX_PARAMS_BYTES = 64 KiB`.
- **`Request::validate(&self, spec: &CapabilitySpec, limits: &Limits)` (`src/request.rs:89-124`):** Pre-flight checks capability match, payload limits, per-role input counts (`accepts`), missing `requires`, `outputs <= max_outputs`, and `stream => spec.features.streaming`, returning `AiError` (`Unsupported` or `InvalidRequest`) before any network call or consent prompt.

### 1.7 Jobs, Streaming, Errors, `Provider` Trait, & Conformance (`src/job.rs`, `src/provider.rs`, `src/error.rs`, `src/conformance.rs`, `src/mock.rs`)
- **`Provider` trait (`src/provider.rs:18-36`):** Synchronous, `Send + Sync`, runtime-agnostic:
  - `models(&self) -> Result<Vec<ModelInfo>, AiError>` (also doubles as connection test)
  - `estimate(&self, model: &ModelId, request: &Request) -> Result<Option<CostEstimate>, AiError>` (default `Ok(None)`)
  - `submit(&self, model: &ModelId, request: &Request) -> Result<JobId, AiError>`
  - `poll(&self, job: &JobId) -> Result<JobSnapshot, AiError>`
  - `cancel(&self, job: &JobId) -> Result<(), AiError>` (idempotent)
- **Poll-based streaming & job lifecycle (`src/job.rs`):**
  - `JobState`: `Queued`, `Running { percent: Option<u8> }`, and terminal states `Succeeded`, `Failed { error: AiError }`, `Cancelled`. `JobState::can_become()` enforces monotonic progress and immutable terminal states.
  - `JobSnapshot { state: JobState, events: Vec<Event>, usage: Option<Usage> }`. Events are drained incrementally per poll (never repeated):
    - `Event::TextDelta { text }`
    - `Event::ToolCall { name, arguments }` (JSON string)
    - `Event::Output(Output { payload, label })`
    - `Event::Notice { message }`
  - `Usage { input_units, output_units, cost_micros, currency }` and `CostEstimate { micros, currency, billing }`.
- **`AiError` (`src/error.rs`):** `{ kind: ErrorKind, message: String, retry_after_secs: Option<u64> }`. `ErrorKind` has 10 actionable variants: `Unsupported`, `InvalidRequest`, `Auth`, `RateLimited`, `Quota`, `Network`, `Provider`, `Cancelled`, `ConsentRequired`, `Internal`. `is_retryable()` is true only for `RateLimited | Network`.
- **Conformance & Mocks (`src/conformance.rs`, `src/mock.rs`):** `MockProvider` plus reusable contract tests (`run_lifecycle`, `run_lifecycle_paced`, `run_cancel`, `run_cancel_paced`, `run_rejects`, `run_unknown_job`) that every adapter runs against scripted servers.

### 1.8 Consent (`src/consent.rs`)
- **`Disclosure::for_request(app, connection, request)`:** Summarizes `app`, `connection`, `capability`, `locality`, `destination` (`Endpoint::fingerprint()`), `items: Vec<DisclosureItem { role, kind: PayloadKind, bytes }>` (kinds & sizes only, never payload contents), and `param_names` (keys only, never values; non-empty `param_names` adds `PayloadKind::Text` to `kinds()`).
- **`ConsentLedger`:** Holds `records: Vec<ConsentRecord>` scoped to `(app, connection, destination, capability, kinds, expires_at)`.
  - `needs_consent(disclosure, now_unix_secs)`: always `false` for `Locality::Local`; for remote, checks every `PayloadKind` in the disclosure is covered by an unexpired record.
  - `grant()` / `grant_until(d, expires_at)`: updates expiry per `PayloadKind` independently so renewing text consent never extends an expired image permission (`src/consent.rs:225-233`).
  - `revoke(app, connection)`: clears all records for that app + connection.

### 1.9 History (`src/history.rs`)
- **Append-only two-phase JSONL (`HISTORY_SCHEMA = 1`):** `HistoryRecord::Start(StartRecord)` on submit and `HistoryRecord::End(EndRecord)` on terminal state, joined by a `run` ID so multiple Craft apps can safely append concurrently.
- **`merge(records, skipped) -> HistoryLog`:** Joins start/end lines newest-first; a start without an end renders as unfinished.
- **Privacy guarantees:** Never stores secrets, media bytes, or raw error messages (only `Outcome::Failed { kind: ErrorKind }`). Prompts are omitted unless opted in and clipped to `MAX_PROMPT_CHARS = 2000`. `history::report` groups entries by day/month and formats ISO/CSV exports via `chrono`.

### 1.10 Declarative Provider Specs (`src/spec.rs`, `docs/ai-declarative-adapter.md`)
- Pure data JSON (`SPEC_VERSION = 1`, `MAX_SPEC_BYTES = 32 KiB`, `#[serde(deny_unknown_fields)]`) describing non-OpenAI HTTP providers (`request_response` or `queue` submit/poll/cancel flows) with `SpecAuth::{Bearer, Header, None}`, RFC 6901 JSON pointers (`ExtractAs::{Base64, Url, Text}`), and closed string-leaf substitutions (`{prompt}`, `{model}`, `{job_id}`).
- Deliberately excludes scripts, conditionals, streaming SSE, multipart uploads, request signing, and webhooks. Validated wasm-side in `craft-ai-core`; executed natively by `craft-ai-declarative` in `craft-ai-integrations`.

### 1.11 Divergence: `craft-libs` vs `craft-ai-integrations`
Per `storytold/craft-ai-integrations/docs/CORE-SYNC.md` (`145a4f1c9c6bdee4dc08fea5b7f8396ca11940f3`), `craft-ai-integrations` carries a local copy of `craft-ai-core` that is ahead of `storytold/craft-libs` in three areas (and uses `time` instead of `chrono`):
1. `ConsentTerm` (`ThisTime`, `OneHour`, `OneDay`, `UntilRevoked`) and `ConsentLedger::agree` in `consent_term.rs`.
2. `StoreFile::model_folders` for shared local model directories.
3. `jpeg::MAX_XMP_FRAGMENTS` safety check.

`use-in-your-app.md` explicitly warns **not to mix `craft-ai-core` from `craft-libs` with `craft-ai-client` from `craft-ai-integrations`**—pin all `craft-ai-*` crates to one revision of `craft-ai-integrations` until upstream sync completes.

---

## 2. Sibling AI, MCP, JSON-RPC, Control, Automation, and IPC Crates in `craft-libs`

Source: `storytold/craft-libs` @ `9f723494b581aa14a977c41a0904df217d4e47b0`.

| Crate | Path | Targets | Purpose & Key Public API |
| --- | --- | --- | --- |
| **`craft-ai`** | `crates/ai` | Native + partial wasm (`probe::MachineCaps`, `registry`, `translate`) | Simpler **text-in/text-out** AI crate for document translation/rewriting (`Provider::{name, complete, test, is_local}`, `OpenAiCompat` via `ureq`, optional `local` feature using `candle` GGUF, `probe::MachineCaps`, permissive-license `registry::MODELS`, resumable SHA-256 `fetch`, protected-span `translate`). Separate from `craft-ai-core`. |
| **`craft-jsonrpc`** | `crates/jsonrpc` | All | Transport-independent bounded JSON-RPC 2.0 server envelopes (`Limits` default 64 MiB / 4096 batch, `parse_json`, `process`, `process_with(&mut Handler)`, `read_line`/`skip_line`, `integer_ids_only` & `allow_null_ids` for MCP). |
| **`craft-mcp`** | `crates/mcp` | All | Transport-independent MCP lifecycle & envelopes: `Session` (`Policy::{Compatible, Strict}`, `SUPPORTED_PROTOCOL_VERSIONS = ["2025-06-18", "2025-03-26", "2024-11-05"]`, `accepts_batches`), `tool_call`, `tool_list`, `text_tool_result`, `page`, `resource_*`, `prompt_*`, `completion_*`, and **`roots::Roots`** (pre-FS lexical + canonical path confinement to read/write roots). |
| **`craft-mcp-server`** | `crates/mcp-server` | Native (stdio) | Batteries-included newline-delimited stdio MCP server: `Server<T: Tools>`, `Tools` trait (`instructions`, `list`, `call`, optional `resources`, `resource_templates`, `read_resource`, `prompts`, `get_prompt`, `complete`), `Info`, `Options`, `schema::{Effect::{ReadOnly, Edits, Replaces, Files}, tool, object, string, check_arguments}`, `content::{Contents, text_result, image_result}`. |
| **`craft-control-protocol`** | `crates/control-protocol` | All (`new_token` native) | Authenticated JSON-lines framing for local control services: 64-hex constant-time token auth (`valid_token`, `tokens_match`, `new_token`), `read_bounded_line`, `serve_lines`, `serve_tcp` (5s `TOKEN_WAIT` first-request deadline + idle timeout), `request_line`, `reply_result`, `ok_reply`/`error_reply`. |
| **`craft-control`** | `crates/control` | Core all; `server`/`client`/`agents` native | Shared loopback control channel: `auth`, `server`, `client`, `ControlRequest`/`ControlResponse`, `DocumentWatch`, `Cancel`/`Ticket`, `Effect`, and **`agents`** (`AgentSettings`, `AgentSwitch` watching launcher flag, `Connection` file `agent-connection.json`, CLI `Live`/`LiveConfig`/`Route` client). |
| **`craft-automation`** | `crates/automation` | `actions`/`AgentSettings` all; control/UI desktop | Full app automation & agent link host: `actions` (record/playback), re-exports `craft_control::agents` + `AgentLink` + `ui::agents::AgentsPage`, `args::ControlOptions` (`--control`, `--control-token`, `--control-token-file` + `<APP>_CONTROL_*` env), `security::ServerHandshake` (challenge auth), `ControlChannel` (UI-thread request drain), `synthetic` UI input injection, `access` tree `ui.find`, `screenshot`, `profiler`/`trace`. |
| **`craft-ipc`** | `crates/ipc` | Native only (`interprocess`) | App-to-app local IPC (Unix domain sockets `0600` in `0700` dir / Windows named pipes / opt-in loopback TCP), 64-hex token + peer UID auth, per-user discovery records with `flock` liveness, `launch::resolve` + `trust::check_executable`, `FrameFetcher` bulk transfer + LRU cache. |

---

## 3. How Existing Craft Apps & Tools Wire These Layers

### 3.1 Desktop AI Runtime (`craft-ai-integrations` & `craft-launcher`)
- **Adoption flow (`storytold/craft-ai-integrations/docs/adopting/use-in-your-app.md`):**
  1. App creates one `AiClient::standard(AppId::new("...")?)` (or higher-level `AppTools::standard("...")`), backed by `craft-ai-native`'s locked atomic `SharedStore` (`StoreFile`), layered key store (env -> OS keychain -> optional encrypted file), and `ProviderFactory`.
  2. App declares or picks a `Role` (from `craft-ai-features::builtin()` or `ToolDesk::register_tool()`).
  3. UI calls `client.status(&role)` (or `AppTools::report()`) when opening a menu/panel—never every frame—and renders `RoleStatus::Ready` vs `Unavailable { reason }`.
  4. On invocation: build `Request` -> `client.plan(&role, request)` (validates & builds `Disclosure` + `CostEstimate`, sends nothing, reads no key) -> if `plan.needs_consent(&saved)`, show disclosure + `ConsentTerm::ALL` (`craft-ai-egui` optional widgets) -> `client.start(&plan, &ledger)` on a worker thread -> poll `job.poll()` until `snapshot.state.is_terminal()` (or `AppTools::run()` / `Job::wait()`).
  5. `craft-ai-client` automatically logs `StartRecord`/`EndRecord` to the shared JSONL history.
- **Launcher integration (`storytold/craft-launcher` @ `fe43da6c`, `crates/native/src/ai_connections.rs`):** Reads `StoreFile` strictly read-only (`craft_ai_core::StoreFile` + `Endpoint::parse`) to display configured connections and per-app overrides without touching secrets or network.
- **Current maturity (`storytold/craft-ai-integrations/docs/STATUS.md`):**
  - Runtime is **in-process** (each app links `craft-ai-client` and provider crates directly; a shared AI daemon over IPC has been discussed but has no wire format yet).
  - Provider adapters (`openai`, `bfl`, `gemini`, `seedance`, `vertex`, `artcraft`, `comfyui`, `declarative`) are tested primarily against scripted localhost servers; only SAM 3 (local ComfyUI) and two `live-runs.jsonl` entries (OpenAI 429, ArtCraft Omni image) have live runs.
  - **macOS caveat:** CI runs on Linux and Windows; macOS and the macOS keychain are explicitly listed under *"Not verified"* in `STATUS.md`.

### 3.2 CLI / MCP-to-Desktop Wiring (`craft-mcp-server` + `craft-automation` / `craft-control`)
Used across `wordcraft`, `designcraft`, `gridcraft`, `deckcraft`, `pdfcraft`, `soundcraft`, and `craft-anything` (confirmed via `gh search code "craft-mcp-server" --owner storytold` and `storytold/wordcraft/docs/mcp.md`):
1. **Desktop app hosts a loopback `ControlChannel`** (`craft-automation` / `craft-control`), disabled by default until the user toggles **Agents › Let AI agents use this window** (physical click/key only; disabling cuts off agents immediately).
2. **Discovery & Auth:** The app writes an owner-only `agent-control.token` and `agent-connection.json` in its settings directory (`AgentLink`). Clients authenticate with `ServerHandshake` (challenge-response so the window proves token possession first).
3. **Companion CLI (`<app>-cli mcp`) speaks MCP over stdio** using `craft-mcp-server::Server<T: Tools>`:
   - Requires explicit `--automation-read-root` and `--automation-write-root` (`craft_mcp::roots::Roots`).
   - Reads `agent-connection.json` before each tool call (survives app restarts/port changes). Routes to the live window only if the CLI roots match the window's configured agent folders; otherwise runs headless.
   - Exposes app commands (and, per `craft-ai/README.md:132-134`, `ai.*` commands) uniformly through the same command table used by UI, control channel, and MCP.
4. **Suite-wide MCP Gateway (`craft-ai-mcp` in `craft-ai-integrations`):** Aggregates per-app `<app>-cli mcp --live` servers behind `craft-ai-agents` allowlists (tested against `photocraft-cli` on Windows).

---

## 4. Pairing `craft-ai-core` with an MCP Server / CLI Layer in a Personal macOS Tool

For a personal macOS tool built on `craft-libs` that combines local/cloud AI with a CLI + MCP server (and optionally a GUI):

1. **Choose the right `craft-ai-core` source upfront:**
   - If you only need the **pure contract** (models, roles, requests, consent, history, `Provider` trait) and will write your own thin HTTP/CLI adapters, `storytold/craft-libs`'s `craft-ai-core` is self-contained, zero-I/O, and dependency-light.
   - If you want the **ready-made `AiClient`, `SharedStore`, and provider adapters**, pin `craft-ai-core` + `craft-ai-client` + adapters from **`storytold/craft-ai-integrations`** at one commit (do not mix with `craft-libs`'s `craft-ai-core`), and plan to smoke-test macOS Keychain behavior yourself since `craft-ai-integrations` CI does not run on macOS.
2. **Pair `craft-mcp-server` + `craft-mcp::roots::Roots` for the MCP layer:**
   - Implement `craft_mcp_server::Tools` in your CLI binary (`mytool mcp`). `craft-mcp-server` gives you stdio JSON-RPC 2.0 framing, `2025-06-18` lifecycle negotiation, schema argument validation (`check_arguments`), `Effect` annotations (`ReadOnly`/`Edits`/`Replaces`/`Files`), and text/image results with zero async runtime required.
   - Wrap file-touching tool args in `craft_mcp::roots::Roots` to enforce read/write directory boundaries.
3. **Bridge synchronous `Provider` jobs to MCP/CLI cleanly:**
   - Because `craft_ai_core::Provider` is synchronous (`submit`/`poll`/`cancel`) and `craft_mcp_server::Server` is synchronous stdio, a CLI/MCP tool call can drive a job directly on a worker thread (or via `Job::wait` / bounded poll loop) while honoring a timeout and calling `cancel()` on abort—no Tokio required unless your own transport needs it.
   - Map `craft_ai_core::Disclosure` + `ConsentLedger` to CLI/MCP policy: local (`Locality::Local`) calls run immediately; remote calls require either a pre-granted `ConsentLedger` entry (e.g., granted interactively via `mytool consent grant` or a GUI prompt) or fail cleanly with `ErrorKind::ConsentRequired` serialized as an MCP `text_result(..., true)` explaining what would be sent.
4. **Optional live-window control via `craft-control` / `craft-automation`:**
   - If the macOS tool also has an egui/native window, follow the WordCraft pattern: host `craft-automation`'s `ControlChannel` + `AgentLink` in the window, and have `mytool mcp` / `mytool <cmd>` discover `agent-connection.json` to drive the live window or fall back to headless execution.
5. **Auditability out of the box:**
   - Writing `craft_ai_core::history::HistoryRecord` (`Start`/`End`) JSONL lines from both the GUI and CLI/MCP processes gives you concurrent-safe, secret-free, cost-tracked execution history across both surfaces.
