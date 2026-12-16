# `storytold/craft-libs` Crate Catalog, UI Stack, and macOS Build Ergonomics

- **Source repository:** `https://github.com/storytold/craft-libs`
- **Inspected commit:** `9f723494b581aa14a977c41a0904df217d4e47b0` (shallow clone of `main`)
- **Workspace metadata (`Cargo.toml`):** 262 member crates under `crates/*`, Rust edition `2024`, Cargo resolver `3`, MSRV `rust-version = "1.95"`, version `0.1.0`, license `MIT OR Apache-2.0`.

---

## Executive Summary

1. **Scale & structure:** `storytold/craft-libs` is a 262-crate Rust monorepo supplying the shared UI framework, platform adapters, GPU abstractions, AI/automation contracts, and clean-room file-format/media codecs for the Craft App Suite. External apps are intended to consume it via the single `craft` facade crate (`crates/craft`) with per-crate feature flags.
2. **macOS UI / rendering / windowing stack:** `craft-ui` is a 6-crate layered design system built on a **storytold fork of `egui 0.37` + `eframe` (`wgpu` backend → Metal on macOS) + a storytold fork of `winit 0.30`**. Native macOS integration (`craft-platform`, `craft-window`, `craft-appkit`, `craft-menu`, `craft-quit`, `craft-dialogs`, `craft-tablet`) uses modern safe-wrapped **`objc2` 0.6 / `objc2-app-kit` 0.3 / `objc2-core-graphics` 0.3 / `objc2-foundation` 0.3**, `muda` (native menu bar), `rfd` + AppKit sheets (non-blocking file dialogs), `arboard` + `NSPasteboard` (clipboard), and `notify` 9 (FSEvents).
3. **Critical external-consumption ergonomics:** Because Cargo **ignores `[patch.crates-io]` in dependencies**, any external workspace consuming `craft` / `craft-ui` **must** replicate `[patch.crates-io]` entries in its own root `Cargo.toml` for the `storytold/egui` fork, the `storytold/winit` fork, and `vendor/skrifa` (plus other `vendor/*` crates if pulling in `craft-pdf` or `craft-pathops`). `README.md`'s "v0.1.0 / five crates / egui 0.36" section is stale relative to `main`.
4. **macOS system dependencies:** Nearly everything is pure Rust + standard Apple system frameworks (Xcode Command Line Tools suffices). The only notable non-Rust/system requirements on macOS are CUPS CLI tools (`lp`/`lpstat`/`lpoptions`, built into macOS) for `craft-print`, and a C++ compiler for `craft-font-subset` (`harfbuzz-subset-sys`, native-only).
5. **Maturity & WASM:** The UI framework (`craft-ui-*`), platform services (`craft-platform`, `craft-window`, `craft-settings`, `craft-atomic`, `craft-print`), and clean-room format/codec crates are heavily tested (hundreds of unit/hostile-input tests or thousands of `#[trial]`/`#[story]` suite checks) with `unsafe_code = "forbid"` workspace-wide (6 narrow FFI/bench exceptions). By contrast, `craft-ai` (marked `Status: **spec**` in its README, early implementation), `craft-cloud` (trait-only contract), `craft-indd` (17-line facade), and `wasm32` real-device WebGPU in `craft-gpu-wgpu` are early/incomplete. Overall WASM-friendliness is high: 91 crates carry `wasm32` cfgs and CI checks `craft-ui`, `craft-settings`, `craft-ai-core`, and multiple format/render crates on `wasm32-unknown-unknown`.

---

## 1. UI, Rendering, and Windowing Stack on macOS

### 1.1 `craft-ui` Layered Architecture

Per `docs/craft-framework.md` (§3.1–3.2, §4.1) and `crates/ui/Cargo.toml`, the UI stack is strictly tiered so lower layers have no `egui` dependency and higher layers re-export lower ones:

| Tier / Layer | Crate(s) | Role |
|---|---|---|
| **Tier 3 — Facade** | `craft` | Single external dependency (`craft::ui`, `craft::color_ui`, etc.); always enables `craft-theme`, `craft-i18n`, `craft-host`, `craft-behavior`. |
| **Tier 2 — Families** | `craft-color-ui`, `craft-draw`, `craft-imaging`, `craft-layers`, `craft-browse`, `craft-text`, `craft-font-manager`, `craft-pages`, `craft-review`, `craft-table`, `craft-timeline` | Domain feature crates: egui-free core at crate root, egui UI behind the `ui` feature. Families cannot depend on each other's `ui` except `craft-color-ui` (`crates/craft/tests/families.rs`). |
| **Tier 1 — UI Library** | `craft-ui` (facade) → `craft-ui-shell`, `craft-ui-patterns`, `craft-ui-canvas`, `craft-ui-panels`, `craft-ui-widgets`, `craft-ui-contract`, `craft-ui-macros` | Shared design system on `egui 0.37`: runtime/style/fonts/AccessKit/memoization (`contract`), controls (`widgets`), docking/dialogs/rails (`panels`), canvas/rulers/tools (`canvas`), ready-made dialogs/preferences (`patterns`), app shell/title bar/`eframe` entry point (`shell`). |
| **Tier 0 — Egui-free Core** | `craft-behavior`, `craft-theme`, `craft-host`, `craft-i18n`, `craft-settings`, `craft-keymap`, etc. | Pure state machines, design tokens, and service traits (`Host::of(ui)`). |

### 1.2 Rendering & Windowing Pipeline on macOS

- **Immediate-mode UI & App Runner:** Forked **`egui 0.37`** and **`eframe 0.37`** (`crates/ui-shell/Cargo.toml` enables `eframe` with `features = ["wgpu", "x11", "wayland", "default_fonts"]` behind `craft-ui-shell/app`).
  - The storytold `egui` fork (`https://github.com/storytold/egui.git`, rev `2bb73d8a200c75634e547460124e6ed1b280547f`) carries ~28 framework patches including `RootViewportMode::Windowless` (logical hidden root for multi-document windows), IME preedit/reset fixes, AccessKit parent/focus hooks, OpenType features in `epaint`, `pass_mark`/`replay_pass_records` for `MemoView`, and `Event::SystemTheme` (`docs/craft-framework.md` §3.7, `crates/craft/src/egui_fork.rs`).
- **GPU Rendering:** **`wgpu 30`** (`Cargo.toml` line 312), targeting **Metal** on macOS via `eframe`'s `wgpu` backend and `craft-gpu-device`/`craft-gpu-wgpu` (`native-metal` feature). Render-path apps can either share `eframe`'s `(Device, Queue)` via `WgpuContext::with_device` or open a separate offscreen device (`docs/gpu-backends.md`).
- **Windowing:** Forked **`winit 0.30`** (`https://github.com/storytold/winit.git`, rev `60d49bec0ab21a0f085dd0f89587771d42fdeda4`), adding `with_tool_window` and X11 `with_skip_taskbar` required by the forked `egui-winit` (`crates/craft/src/egui_fork.rs`).
- **Accessibility & Fonts:** `accesskit 0.25` (`crates/ui-contract/Cargo.toml`); `skrifa` (patched to `vendor/skrifa`) + `fontique` (CoreText on macOS) + `harfrust` for shaping (`crates/font-catalog/Cargo.toml`).

### 1.3 macOS Native Integration (`craft-platform` & Sibling Adapters)

Rather than scattering `unsafe` FFI across crates, the workspace enforces `unsafe_code = "forbid"` (`Cargo.toml` line 315) and isolates macOS `unsafe` Objective-C/CoreGraphics calls in **`craft-appkit`** (`crates/appkit/Cargo.toml`):

| Crate | macOS Backend / Frameworks Used | Responsibility |
|---|---|---|
| `craft-appkit` | `objc2 0.6.4`, `block2 0.6.2`, `objc2-app-kit 0.3.2`, `objc2-core-graphics 0.3.2`, `objc2-foundation 0.3.2` | Safe wrappers for `NSMenu` tracking observers, `NSSavePanel`, CoreGraphics display list/pixel capture, and local `NSEvent` pen-tablet monitor. Only macOS crate with `allow(unsafe_code)`. |
| `craft-platform` | `objc2-app-kit`, `objc2-foundation`, `objc2-core-graphics`, `objc2-core-foundation`, `core-graphics 0.23`, `arboard 3.7`, `notify 9` (FSEvents), `trash 5.4` (`NSFileManager`), `fmv-macos-events =0.1.0`, `sysinfo =0.39.6` | Feature-gated lifecycle services: `appearance` (reduced-motion polling via `NSWorkspace`), `clipboard-system` (`arboard` + `NSPasteboard` RTF/SVG/PDF/PNG), `screen` (color picker capture), `pointer` (cursor warp), `apple-events`, `watch-events` (FSEvents), `trash`, `diagnostics`, `autosave`, `logs`, `session`, `open::FileIntake`. |
| `craft-window` | `muda 0.21.2`, `objc2*`, `craft-appkit` (behind `appkit` feature) | Window frame/titlebar policy, `NSWindow.movable`, monitor/screen queries, `CGEventSourceKeyState`, native macOS menu bar backend (`native_menu`). |
| `craft-menu` | Uses `craft-window/appkit` + `craft-quit/ui` | macOS menu bar layout (app menu, Window, Help, system-key clashes) and key-equivalent feedback to `egui`. |
| `craft-quit` | `dispatch2 0.3.1`, `objc2`, `objc2-app-kit` | Native macOS quit via `-[NSApplication terminate:]` and unsaved-document `CloseGuard`. |
| `craft-dialogs` | `rfd 0.17.2`, `block2`, `objc2*`, `craft-appkit` | Non-blocking event-loop file dialogs: free-standing `NSOpenPanel` and `NSSavePanel` modal sheets with Format menu. |
| `craft-tablet` | `craft-appkit` | Pen pressure, tilt, barrel rotation, and eraser via local `NSEvent` monitor. |
| `craft-print` | macOS CUPS CLI (`lpstat`, `lpoptions`, `lp`, optional `ipptool`), `craft-plist` | PDF spooling via stdin with macOS-specific `AP_D_InputSlot=` tray handling (`crates/print/README.md`). |

---

## 2. External Consumption & macOS Build Ergonomics

### 2.1 How External Cargo Projects Consume `craft-libs`

- **Git-only distribution:** Crates are **not** published to crates.io (`README.md`, `docs/versioning.md`). Consumers depend on them via Git `rev` (or `tag`) pins.
- **Recommended dependency pattern (`crates/craft/README.md`, `docs/craft-framework.md` §2.2):** Depend on the single `craft` facade crate pinned to one `rev` merged on `main`, enabling only the needed features:
  ```toml
  [workspace.dependencies]
  craft = { git = "https://github.com/storytold/craft-libs", rev = "9f723494b581aa14a977c41a0904df217d4e47b0" }

  # In an app crate's Cargo.toml:
  [dependencies]
  craft = { workspace = true, features = ["ui", "ui-app", "platform-appearance", "settings"] }
  ```
- **Direct crate dependencies** (e.g., `craft-ai-core = { git = "https://github.com/storytold/craft-libs", rev = "..." }`) also work for standalone Tier-0 / format crates, provided **every** `craft-*` dependency in the dependency graph uses the **exact same `rev`** to avoid duplicate crate instances and incompatible types (`docs/versioning.md`).
- **Note on stale `README.md` release snippet:** Root `README.md` lines 23–35 still reference `tag = "v0.1.0"`, "All five crates", and "egui 0.36". On `main` (`9f723494`), the workspace has grown to 262 crates and uses forked `egui 0.37` + `winit 0.30`. Prefer pinning a `main` `rev` rather than `v0.1.0`.

### 2.2 Mandatory `[patch.crates-io]` Boilerplate for External Workspaces

**Critical ergonomic gotcha:** Cargo ignores `[patch.crates-io]` in transitive dependencies. Any external workspace using `craft-ui` / `craft` (with `ui`) **must** add the matching patches to its own root `Cargo.toml` (`crates/craft/README.md`, `crates/craft/src/egui_fork.rs`, root `Cargo.toml` lines 328–354):

```toml
[patch.crates-io]
# Required for any crate pulling in craft-ui / egui (must match craft::egui_fork::{GIT, REV}):
ecolor = { git = "https://github.com/storytold/egui.git", rev = "2bb73d8a200c75634e547460124e6ed1b280547f" }
emath = { git = "https://github.com/storytold/egui.git", rev = "2bb73d8a200c75634e547460124e6ed1b280547f" }
epaint = { git = "https://github.com/storytold/egui.git", rev = "2bb73d8a200c75634e547460124e6ed1b280547f" }
epaint_default_fonts = { git = "https://github.com/storytold/egui.git", rev = "2bb73d8a200c75634e547460124e6ed1b280547f" }
egui = { git = "https://github.com/storytold/egui.git", rev = "2bb73d8a200c75634e547460124e6ed1b280547f" }
egui-winit = { git = "https://github.com/storytold/egui.git", rev = "2bb73d8a200c75634e547460124e6ed1b280547f" }
egui-wgpu = { git = "https://github.com/storytold/egui.git", rev = "2bb73d8a200c75634e547460124e6ed1b280547f" }
egui_glow = { git = "https://github.com/storytold/egui.git", rev = "2bb73d8a200c75634e547460124e6ed1b280547f" }
egui_kittest = { git = "https://github.com/storytold/egui.git", rev = "2bb73d8a200c75634e547460124e6ed1b280547f" }
eframe = { git = "https://github.com/storytold/egui.git", rev = "2bb73d8a200c75634e547460124e6ed1b280547f" }

# Required alongside the egui fork (must match craft::egui_fork::{WINIT_GIT, WINIT_REV}):
winit = { git = "https://github.com/storytold/winit.git", rev = "60d49bec0ab21a0f085dd0f89587771d42fdeda4" }

# Recommended/required to prevent epaint skrifa hinter hang on unhinted tall narrow glyphs:
skrifa = { git = "https://github.com/storytold/craft-libs.git", rev = "9f723494b581aa14a977c41a0904df217d4e47b0" }
```

- `craft::egui_fork::check_lockfile(lock_toml)` is provided specifically so consuming apps can verify in CI/xtask that every `egui` and `winit` package in `Cargo.lock` resolves to the exact fork revisions.
- If consuming `craft-pdf` or `craft-pathops`, note that `craft-libs` also patches `krilla`, `hayro`, `hayro-interpret`, `hayro-syntax`, `hayro-jbig2`, `hayro-cmap`, `hayro-postscript`, `linesweeper`, `vello_common`, `vello_cpu`, and `kurbo` to `vendor/*` (`Cargo.toml` lines 328–341).
- **Dev-profile overrides (`Cargo.toml` lines 356–370):** Consumers using `craft-audio` (32-bit FLAC decoding) need `[profile.dev.package.symphonia-bundle-flac] overflow-checks = false`; consumers testing `craft-affinity` need `opt-level = 1` (prevents 2 MiB stack overflow); `craft-video` recommends `opt-level = 3` for debug codec speed.

### 2.3 Rust Toolchain & macOS System Dependencies

- **Rust version & edition:** Requires **Rust ≥ 1.95** (`rust-version = "1.95"`), **Edition 2024**, and **Cargo resolver 3** (`Cargo.toml` lines 2, 8, 10). (Verified local toolchain: `rustc 1.100.0` / `cargo 1.100.0`.)
- **macOS system dependencies:**
  - **UI / Windowing / GPU / Platform:** Zero Homebrew/pkg-config libraries needed on macOS. Only **Xcode Command Line Tools** (for Apple SDK frameworks: AppKit, CoreGraphics, CoreFoundation, CoreText, Metal, Foundation) is required. Notice `.github/workflows/workspace.yml` installs `mesa-vulkan-drivers libvulkan1` on Linux, and **no extra packages** on `macos-latest`.
  - **Printing (`craft-print`):** Uses macOS's built-in CUPS CLI tools (`lpstat`, `lpoptions`, `lp`, optional `ipptool`).
  - **Font subsetting (`craft-font-subset`):** Pulls in `harfbuzz-subset-sys` (from `storytold/harfbuzz`), which compiles HarfBuzz C++ with the host C++ compiler (Clang from Xcode CLT on macOS) and is native-only.
  - **Optional build-time asset inputs:** `craft-fonts-build` (`CRAFT_FONTS_DIR`), `craft-i18n-build` / `craft-proof` (`CRAFT_I18N_DIR`) are optional; crates build cleanly without them.
  - **Pure-Rust `build.rs` crates:** Only 6 crates in the entire workspace have a `build.rs` (`craft-dwg`, `craft-font-manager`, `craft-i18n`, `craft-material-graph`, `craft-proof`, `craft-ui-contract`), and none of them invoke `pkg-config` or `bindgen` on macOS.

---

## 3. Complete Crate Catalog (All 262 Crates)

Every directory under `crates/` at commit `9f723494` is categorized below.

### 3.1 Facade & Core UI Framework (15 crates)
- **Facade:** `craft`
- **UI Library (7):** `craft-ui`, `craft-ui-contract`, `craft-ui-widgets`, `craft-ui-panels`, `craft-ui-canvas`, `craft-ui-patterns`, `craft-ui-shell`
- **UI Support & Design System (7):** `craft-ui-macros`, `craft-behavior`, `craft-theme`, `craft-theme-store`, `craft-theme-editor`, `craft-host`, `craft-tracked`

### 3.2 Platform, Windowing, App Lifecycle & Web Bridges (20 crates)
- **Cross-platform lifecycle (15):** `craft-platform`, `craft-window`, `craft-menu`, `craft-quit`, `craft-dialogs`, `craft-settings`, `craft-atomic`, `craft-keymap`, `craft-tablet`, `craft-flags`, `craft-update`, `craft-nightly`, `craft-suite-account`, `craft-docpath`, `craft-naming`
- **OS-specific `unsafe` FFI wrappers (3):** `craft-appkit` (macOS), `craft-win32` (Windows), `craft-wayland` (Linux)
- **Web host bridges (2):** `craft-web-api`, `craft-web-host`
*(Note: `craft-font-os-windows` is listed under Fonts below.)*

### 3.3 GPU & Rendering Infrastructure (8 crates)
- `craft-gpu`, `craft-gpu-device`, `craft-gpu-wgpu`, `craft-gpu-null`, `craft-gpu-providers`, `craft-gpu-yuv`, `craft-frame`, `craft-preview-policy`

### 3.4 AI, Automation, Control Channel & MCP (10 crates)
- **AI & Speech:** `craft-ai-core`, `craft-ai`, `craft-asr`
- **Automation & Control:** `craft-automation`, `craft-control`, `craft-control-protocol`, `craft-ipc`, `craft-jsonrpc`, `craft-mcp`, `craft-mcp-server`

### 3.5 Domain UI Families & Cloud Contracts (14 crates)
- **Domain UI families (11):** `craft-browse`, `craft-cloud-ui`, `craft-color-ui`, `craft-draw`, `craft-font-manager`, `craft-imaging`, `craft-layers`, `craft-pages`, `craft-review`, `craft-table`, `craft-timeline`
- **Cloud & e-sign contracts / local backend (3):** `craft-cloud`, `craft-cloud-local`, `craft-esign`

### 3.6 Text, Fonts, i18n & Proofing (12 crates)
- **Text & Proofing:** `craft-text`, `craft-proof`, `craft-i18n`, `craft-i18n-build`, `craft-codepage`
- **Fonts:** `craft-font-catalog`, `craft-font-features`, `craft-font-store`, `craft-font-subset`, `craft-fonts-build`, `craft-font-os-windows`, `craft-shx`

### 3.7 Color, Imaging, Photo & Camera RAW (28 crates)
- **Color & Develop (11):** `craft-cms`, `craft-color`, `craft-color-transform`, `craft-crop-geom`, `craft-crs`, `craft-develop`, `craft-develop-model`, `craft-gainmap`, `craft-metadata`, `craft-palette`, `craft-scopes`
- **Raster Codecs & Containers (15):** `craft-dds`, `craft-dpx`, `craft-exr`, `craft-gif`, `craft-hdr`, `craft-heif`, `craft-image-codecs`, `craft-jpeg`, `craft-jxl`, `craft-png`, `craft-raster-codecs`, `craft-tga`, `craft-texture`, `craft-tiff`, `craft-webp`
- **Camera RAW (2):** `craft-raw`, `craft-crw`

### 3.8 Vector, CAD, 2D Geometry, 3D & Materials (26 crates)
- **2D Vector Kernel & Drawing (10):** `craft-geom`, `craft-pathops`, `craft-trace`, `craft-ease`, `craft-nest`, `craft-svg`, `craft-svg-paths`, `craft-vectordrawable`, `craft-metafile`, `craft-lottie`
- **CAD & Plotters / Cutters (6):** `craft-dxf`, `craft-dwg`, `craft-gcode`, `craft-plotter`, `craft-embroidery`, `craft-silhouette-studio`
- **3D, Materials & PBR (10):** `craft-mesh`, `craft-mesh-ops`, `craft-raster3d`, `craft-pbr`, `craft-material-graph`, `craft-materialx`, `craft-mcmat`, `craft-sbs`, `craft-prc`, `craft-usd`

### 3.9 Audio, Video & Media Containers (12 crates)
- **Audio & Music:** `craft-audio`, `craft-audio-dsp`, `craft-midi`, `craft-sf2`, `craft-score`
- **Video, Containers & Captions:** `craft-video`, `craft-media`, `craft-media-catalog`, `craft-media-source`, `craft-time`, `craft-captions`, `craft-y4m`

### 3.10 Print, PDF, PostScript & Prepress (9 crates)
- `craft-pdf`, `craft-ps`, `craft-eps`, `craft-prepress`, `craft-print`, `craft-press-print`, `craft-ipp`, `craft-xfa`, `craft-xfdf`

### 3.11 Office, Document, Web & Publishing Formats (33 crates)
- **Document Models (5):** `craft-flow`, `craft-wordmodel`, `craft-sheet`, `craft-math`, `craft-shared-vec`
- **OOXML / Legacy Office / ODF (13):** `craft-opc`, `craft-offcrypto`, `craft-cfb`, `craft-drawingml`, `craft-docx`, `craft-doc-binary`, `craft-pptx`, `craft-ppt-binary`, `craft-xlsx`, `craft-xls`, `craft-odf`, `craft-ods`, `craft-rtf`
- **Publishing, Markup & Data (15):** `craft-epub`, `craft-idml`, `craft-indd`, `craft-html`, `craft-markdown`, `craft-latex`, `craft-xml`, `craft-csv`, `craft-jsonc`, `craft-plist`, `craft-sqlite`, `craft-format`, `craft-document-bundle`, `craft-file-formats`, `craft-file-import`

### 3.12 Third-Party Creative App & Native Craft Suite Formats (32 crates)
- **Third-party creative formats (17):** `craft-aaf`, `craft-aep`, `craft-affinity`, `craft-avid-media-composer`, `craft-cdr`, `craft-fig`, `craft-figma-rest`, `craft-kiwi`, `craft-kra`, `craft-ora`, `craft-pdn`, `craft-penpot`, `craft-prproj`, `craft-psd`, `craft-sketch`, `craft-xcf`, `craft-xfl`
- **Native Craft app envelopes/formats (15):** `craft-anicraft-format`, `craft-deckcraft-format`, `craft-designcraft-format`, `craft-doc`, `craft-ecproj-format`, `craft-fcproj-format`, `craft-figcraft-format`, `craft-gridcraft-format`, `craft-pcraft-bundle`, `craft-pcraft-format`, `craft-scraft-format`, `craft-stencilcraft-document`, `craft-stencilcraft-format`, `craft-tcraft`, `craft-vectorcraft-format`

### 3.13 Mail, Calendars, Crypto, Protocols, Archives & Binary Inspection (32 crates)
- **Mail / PIM / Crypto (13):** `craft-assuan`, `craft-ber`, `craft-dav`, `craft-ews`, `craft-ical`, `craft-jmap`, `craft-mime`, `craft-openpgp`, `craft-pkcs7`, `craft-proto`, `craft-pst`, `craft-smime`, `craft-vcard`
- **Archives & Compression (5):** `craft-gzip`, `craft-snappy`, `craft-stream-codecs`, `craft-tar`, `craft-zip`
- **Binary / Web / Network Inspection (14):** `craft-android-res`, `craft-dex`, `craft-elf`, `craft-evm`, `craft-har`, `craft-http-url`, `craft-java-class`, `craft-macho`, `craft-pcap`, `craft-pe`, `craft-sniff`, `craft-sourcemap`, `craft-ssip`, `craft-wasm`

### 3.14 Tooling, Benchmarks & Test Harnesses (11 crates — not shipped in apps)
- `craft-ui-gallery`, `story-render`, `craft-ui-bench`, `craft-ui-test-kit`, `craft-design-lint`, `craft-testkit`, `craft-media-testkit`, `craft-plate-test`, `craft-render-parity`, `craft-xtask`, `feature-root`

---

## 4. Maturity Assessment: Mature vs. Experimental / Early

All crates share workspace version `0.1.0`, and `CHANGELOG.md` (`## Unreleased`) documents active breaking changes ahead of `0.2.0`, so **every crate is still pre-1.0** with API churn possible on `main`. Within that baseline, clear maturity tiers emerge from primary-source signals (LOC, test suites, hostile-input sweeps, CI coverage, and README status):

### Mature / Production-Hardened (within Craft Suite)
- **UI Framework (`craft-ui-*`, `craft-behavior`, `craft-theme`, `craft-host`):** Massive, battle-tested implementation (`craft-ui-contract` ~146k LOC / 1,390 `#[trial]` checks; `craft-ui-widgets` ~70k LOC / 1,894 `#[trial]` checks & 718 stories; `craft-ui-shell` ~9.3k LOC / 242 trials & 67 stories). Enforced by `craft-design-lint`, AccessKit checks, snapshot testing, and `egui_kittest`.
- **Platform & Persistence (`craft-platform`, `craft-window`, `craft-dialogs`, `craft-menu`, `craft-quit`, `craft-settings`, `craft-atomic`, `craft-print`):** Deep OS-specific edge-case handling (macOS `F_FULLFSYNC`, CUPS `AP_D_InputSlot=`, non-blocking sheet lifecycle, FSEvents + digest check), cross-platform CI on Linux/macOS/Windows.
- **Clean-Room Format, Codec & Vector Crates:** Many crates carry 400–1,000+ tests plus hostile-input truncation/fuzz sweeps (`craft-testkit::hostile`), e.g. `craft-image-codecs` (1,013 tests), `craft-docx` (862), `craft-video` (788), `craft-psd` (747), `craft-raw` (687), `craft-odf` (608), `craft-audio` (593), `craft-pdf` (554), `craft-pathops` (523), `craft-media` (496), `craft-trace` (415). Zero `todo!()` macros appear in any crate's `src/`.

### Experimental, Spec-Stage, or Thin / Partial
- **`craft-ai`:** `crates/ai/README.md` explicitly states `Status: **spec** — this file is the contract; implementation follows.` Source currently has ~1,502 LOC and 14 unit tests (early implementation, not yet battle-tested across apps).
- **`craft-ai-core`:** ~4,846 LOC and 18 tests — pure, I/O-free, wasm-safe data model and contract (`docs/ai-shared-layer.md`), stable as a schema but light on test volume compared to format crates.
- **`craft-cloud` / `craft-esign`:** `craft-cloud` is 473 LOC of vendor-neutral trait contracts with 0 unit tests (validated via `craft-cloud-local`, 942 LOC / 34 tests, and `craft-cloud-ui`, 8,343 LOC / 141 tests).
- **`craft-gpu-wgpu` / `craft-gpu-providers`:** Native `wgpu` backend is implemented and tested, but `docs/gpu-backends.md` notes that the render-path apps (FilmCraft, EffectCraft) have **not yet adopted** these crates and no provider dispatches a real WGSL job through `WgpuContext::new` yet; on `wasm32`, `WgpuContext` falls back to in-memory staging because async WebGPU worker initialization has not landed.
- **`craft-indd`:** 17-line thin facade over external git dep `storytold/indd-utils` (0 tests, no README).
- **`craft-svg-paths`:** 47-line compatibility re-export of `craft-svg` (former name).
- **`feature-root`:** 3-line internal workspace helper for local `tools/cl` feature unification; never built or shipped.

---

## 5. Passive Notes on WASM-Friendliness

`craft-libs` treats `wasm32-unknown-unknown` as a first-class architectural constraint, making future web builds viable with well-defined boundaries:

- **Broad WASM readiness:** 91 of 262 crates contain explicit `wasm32` cfgs. Every crate that touches monotonic time uses `web-time` instead of `std::time::Instant` (enforced by `craft-testkit::guards` because `Instant::now()` panics on `wasm32`).
- **CI-verified WASM crates:**
  - `.github/workflows/workspace.yml` (`wasm` job): `cargo check -p craft-ui -p craft-settings --all-features --locked --target wasm32-unknown-unknown`.
  - `.github/workflows/wasm-checks.yml`: `craft-ai-core`, `craft-ecproj-format`, `craft-font-store`, `craft-jpeg`, `craft-doc` (`--all-features`), `craft-pcraft-format`, `craft-vectorcraft-format`, and full headless `wasm-bindgen-test` execution for `craft-raster3d`.
- **Browser-specific crates & features:** `craft-web-api` (`window.<app>` command surface), `craft-web-host` (`?host=parent` / `data-host="page"` host messaging), `craft-platform/browser` (downloads and `rfd` file handles), `craft-quit` (`beforeunload` hook), and `craft-ui-shell` (`start_web`).
- **Explicitly native-only boundaries (marked in `crates/craft/Cargo.toml` or crate READMEs):**
  - `craft-dialogs` (`rfd` folder picker / native sheets)
  - `craft-font-subset` (HarfBuzz C++ build via `harfbuzz-subset-sys`)
  - `craft-update` (self-updater / downloads)
  - `craft-ipc` (local Unix sockets / Windows named pipes)
  - `craft-dwg` (`acadrust` excluded on `wasm32`)
  - `craft-appkit`, `craft-win32`, `craft-wayland`, `craft-font-os-windows` (OS FFI wrappers)
  - `craft-automation` server/profiler/trace (action playback works on wasm; loopback server is native-only)
  - `craft-settings` disk persistence and `craft-print` OS spoolers (compile on wasm32 as stubs/unsupported; UI panels still work)
  - `craft-gpu-wgpu` (compiles on `wasm32` without `wgpu` dependency; degrades to CPU staging until async WebGPU worker init lands).
