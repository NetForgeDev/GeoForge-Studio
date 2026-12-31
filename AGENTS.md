# GeoForge-Studio — Agent Guide

Cross-platform GeoIP studio (Windows, Linux, macOS, Android) built with **Rust + Tauri v2 + Svelte 5 + Tailwind CSS v4**.

## Commands
Run from repository root:
- Check workspace: `cargo check --workspace`
- Run unit tests: `cargo test --workspace`
- Lint Rust: `cargo clippy --workspace --all-targets -- -D warnings`
- Format Rust: `cargo fmt --all -- --check`
- Install frontend deps: `pnpm --dir apps/studio install`
- Generate platform icons: `pnpm --dir apps/studio tauri icon app-icon.svg`
- Desktop dev: `pnpm --dir apps/studio tauri dev`
- Desktop build: `pnpm --dir apps/studio tauri build`
- Android init (once): `pnpm --dir apps/studio tauri android init`
- Android dev / build: `pnpm --dir apps/studio tauri android dev` / `pnpm --dir apps/studio tauri android build`

## Workspace Architecture & Boundaries
- `crates/geo-core`: Pure, platform-agnostic domain types (`GeoRecord`, `ReverseQuery`, `ReverseResult`), IP/CIDR utilities, and `GeoProvider` / `ReverseGeoProvider` traits. **Never** add `tauri` or OS-specific dependencies here.
- `crates/geo-db`: Zero-copy offline database readers (`GeoForgeV3Db`, `MmdbReader`, `Ip2LocationDb`, `CsvDb`) unified behind `OfflineDb::open_auto`.
- `crates/geo-exporter`: Export reverse-lookup IP sets and lookup records to CIDR/Range lists, CSV, JSON, MikroTik, Nginx, iptables, nftables, and Sing-box rule-sets.
- `crates/geo-api`: Data-driven configurable HTTP GeoIP API client (`reqwest 0.12` with `rustls-tls` — never OpenSSL), 5 built-in presets (+ one-click GeoForge Worker template in the UI), and multi-protocol pure-Rust DNS resolver (`System`, `UDP`, `TCP`, `DoT` via `tokio-rustls` + `ring`, and `DoH` RFC 8484 + JSON) with proxy toggle and IPv4/IPv6 priority.
- `crates/geo-updater`: GitHub Releases version checker, built-in DB catalog (GeoForge Global/Iran V3, DB-IP Lite, sapics CSV, MaxMind, IP2Location), streaming downloader with progress callbacks, and selective modular ZIP/GZ extraction with safe staging swap.
- `apps/studio`: Tauri v2 shell (`src-tauri`, lib `geo_studio_lib`) + Svelte 5 / Tailwind v4 UI (`src/`). Gate desktop-only features behind `#[cfg(desktop)]` so Android builds stay green. On desktop, placing `portable.flag` (or a `data/` directory) beside the executable activates Portable Mode (`<exe_dir>/data/`); otherwise data lives under Tauri `app_data_dir()`.

## GeoForge V3 Binary Format Invariants
All multi-byte integers are **little-endian**. Every binary file starts with a 16-byte header (`<4s3I`):
- **Ranges (`GFR4` / `GFR6`):** `(magic, version, count, reserved)`.
  - `GFR4`: `count * 4` bytes (`u32` start IP).
  - `GFR6`: `count * 16` bytes — **two little-endian `u64` words `(hi, lo)`**, decoded as `((hi as u128) << 64) | (lo as u128)`. Do **not** decode as raw `u128::from_le_bytes`.
- **Columns (`GFC3`):** `(magic, width, count, reserved)` where `width ∈ {1, 2, 3, 4}` bytes per row index. Optional modules may be absent; omit/null their fields cleanly instead of failing.
- **Reverse CSR Index (`GFI3`):** `(magic, num_ids, num_spans, reserved)`. Directory at offset `16` (`num_ids * 8` bytes of `(offset: u32, count: u32)`), spans at `16 + num_ids * 8` (`(r0: u32, r1: u32)` inclusive range indices).

## Conventions
- Keep files modular and focused (~150–400 lines); avoid dead/speculative code.
- Use explicit `GeoError` variants; never silently swallow I/O or binary format errors.
- Keep `AGENTS.md` updated whenever workspace crates, commands, or invariants change.
- Versioning follows SemVer 2.0.0 (`Cargo.toml`, `apps/studio/package.json`, `apps/studio/src-tauri/tauri.conf.json` must stay synchronized).
- In-app self-updater (`apps/studio/src-tauri/src/updater.rs`) checks `NetForgeDev/GeoForge-Studio` releases, strictly verifies `SHA256SUMS.txt` (fail-closed if missing or mismatched), auto-replaces & restarts on Windows Portable and Linux AppImage, launches native installers on Windows Installed / Linux `.deb`/`.rpm` / macOS `.dmg`, and links direct APK on Android.
- UI supports 5 CSS-variable themes (`midnight`, `oled`, `nord`, `emerald`, `light`) via `data-theme`, bundled offline `Inter Variable` (LTR) + `Vazirmatn Variable` (RTL) typography, offline SVG country flags (`flag-icons`), centered zero-flash startup (`backgroundColor: "#020617"`, avoiding `visible: false` + `rAF` WebView2 occlusion hangs), and desktop single-instance lock (`tauri-plugin-single-instance`).
- External URLs (OpenStreetMap, GitHub, release links) must open via `openExternalUrl()` (`@tauri-apps/plugin-opener`), not plain `<a target="_blank">`.
- Clipboard reads/writes go through `readClipboardText()` / `writeClipboardText()`: on Android, `read_clipboard_text` uses `window.with_webview().jni_handle()` calling `ClipData.Item.coerceToText()` (with HTML fallback) because `tauri-plugin-clipboard-manager` rejects `text/html`/rich clips with `"Clipboard content reader not implemented"`.
- Mobile swipe navigation in `App.svelte` must stay RTL-aware (`(dx < 0 ? 1 : -1) * (lang === "fa" ? -1 : 1)`) and walk all ancestor elements up to `<main>` checking `getComputedStyle(el).overflowX` (`auto`/`scroll` with `scrollWidth > clientWidth`) so horizontally scrollable table wrappers (`BatchView`/`LookupView`) and code blocks never trigger tab switches.
- Desktop-only Local HTTP API Server lives in `apps/studio/src-tauri/src/local_server.rs` (`#[cfg(desktop)]`, `axum 0.8`), uses `clean_single_query`, enforces non-empty tokens when `require_token` is enabled, awaits graceful shutdown on restart, prefers reverse-capable DBs for `/reverse`, and must never be referenced outside `#[cfg(desktop)]` so Android builds stay green.
- Tauri commands are modularized under `apps/studio/src-tauri/src/commands/{lookup,databases,apis,system}.rs` with shared lookup/batch logic in `service.rs`.
- `AppState::new_pending()` is always registered via `.manage()` directly on `tauri::Builder` (never lazily inside `.setup()`) and populated via `ensure_initialized()`, preventing Android WebView startup race conditions.
- Inline SVGs rendered multiple times in the DOM (such as `BrandLogo.svelte`) must use unique per-instance `<defs>` IDs so hidden responsive containers (`md:flex`) never break gradient `url(#...)` references on mobile/Android.
- Software license is Custom Source-Available (`LICENSE`, referenced via `license-file = "LICENSE"` in `Cargo.toml`).