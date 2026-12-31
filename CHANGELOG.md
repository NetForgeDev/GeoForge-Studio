# Changelog

All notable changes to **GeoForge Studio** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.3.6] - 2026-12-31

### Added
- **Full Persian / English UI Coverage:** Localized remaining English labels across `Settings`, `About`, `APIs`, `Databases`, and `Local API` views.
- **DB-IP Lite Month-Rollover Fallback:** Automatic previous-month fallback when the current month's DB-IP archive returns HTTP 404 early in the month.
- **CSV Overlapping CIDR Support & String Interning:** `CsvDb` now resolves nested/overlapping ranges to the most specific match (via prefix `max_end`) and interns repeated strings in a compact `StringPool`, cutting heap allocations and RAM usage significantly.
- **Local API Target Normalization & Reverse DB Selection:** Integrated `clean_single_query` across Local HTTP API lookup/batch routes and ensured `/reverse` selects enabled reverse-capable databases automatically.

### Changed
- **Shared HTTP Client & Versioned User-Agent:** Extracted `geo_updater::build_http_client` reused across `github.rs`, `downloader.rs`, and `updater.rs`, with consistent `GeoForge-Studio/<version>` User-Agent headers.
- **Throttled Download Progress & Parallel Batch DNS:** Limited download progress IPC events to ~10 Hz / 1% steps, offloaded archive extraction/swap/open operations to `spawn_blocking`, and deduplicated concurrent DNS resolution (`buffer_unordered(8)`) in batch lookups.
- **GeoForge V3 Reverse Deduplication & Cleanup:** Unified `read_reverse_v4`/`read_reverse_v6` into `collect_reverse_output`, removed dead `doh_url` from `AppSettings` and dead `IRANSansX` `@font-face` rules, and changed `write_clipboard_text` return type to `Result<(), String>`.
- **CI & Release Hardening:** Added `cargo fmt --all -- --check`, `cargo check -p geo-studio`, and `--frozen-lockfile` to `ci.yml`; switched `release.yml` to SemVer tag validation, draft-first atomic publishing (waiting for both Desktop and Android before uploading `SHA256SUMS.txt` and publishing), deterministic APK selection, and fail-fast Android signing secrets.

### Fixed
- **Security:** Enforced non-empty API token in Local API when `require_token` is enabled, made in-app updater SHA-256 verification fail-closed, rejected unsafe executable extensions/`content://` paths in `write_text_file`, and sanitized firewall export tokens.
- **Core & DB Readers:** Fixed domain resolution before online HTTP API calls in Lookup/Batch, fixed IP2Location `ptr + 3` garbage country reads when `country_code` is `"-"`, added bounds/overflow checks in GeoForge V3 reverse indexes, fixed HTTP status checking in API `lookup_batch`, fixed DNS `#fragment`/DoH `/resolve`/`tx_id` checks and cached DoT `ClientConfig`, added multi-address STUN fallback and namespace-tolerant UPnP XML parsing, converted `Ranges` to valid CIDRs for Nginx/iptables/nftables/Sing-box/MikroTik IPv6 exports, and added `[` `]` + Persian punctuation delimiters to target extraction.
- **Frontend & UX:** Fixed `SettingsView` empty DNS preset reset and unsaved `proxy_remote_dns` during DNS tests, fixed `partial` settings persistence and `history_limit` clamping, fixed `App.svelte` toast timer cleanup and auto-update status counts, fixed `ApisView` new profile `id` sync and empty JSONPath mapping normalization, fixed stale provider selection in `BatchView`/`ReverseView`, sanitized export filenames, hid frozen download progress bars on failure, and added `localStorage` quota-pressure fallback for lookup history.

## [1.3.5] - 2026-12-17

### Changed
- **Cleaner Database Hub UI:** Hid the `Check Update` button on databases that are not yet installed (showing `Download` before installation and `Update` + `Check Update` afterward), removed the inaccurate hardcoded `(~130MB)` label next to `City`, enabled `City` by default for the compact `GeoForge Iran` bundle, and replaced raw internal `geo_forge_v3` / `V3` labels with clean user-facing `GeoForge DB` naming.

## [1.3.4] - 2026-12-17

### Fixed
- **Android / Mobile Horizontal Scroll vs. Swipe Navigation:** Updated touch-swipe detection in `App.svelte` to walk all ancestor containers up to `<main>` (checking `getComputedStyle(el).overflowX` and `scrollWidth > clientWidth`) and ignore active text selections, preventing accidental tab switches while horizontally scrolling Batch results tables, Lookup comparison tables, or code blocks.

## [1.3.3] - 2026-12-17

### Added
- **Mobile / Android Swipe Navigation:** Added RTL-aware horizontal swipe gestures between tabs (naturally reversing swipe direction in Persian RTL and walking ancestor containers so horizontally scrollable tables, code blocks, and editable inputs never trigger accidental tab switches).

### Fixed
- **Universal Android Clipboard Paste (Rich Text / HTML / Mixed Content):** Added direct Android JNI `ClipData.Item.coerceToText(context)` + HTML-strip fallback via `WebviewWindow::with_webview().jni_handle()`, resolving `"Clipboard content reader not implemented"` errors when pasting rich, styled, or messy mixed text copied from messengers or browsers.
- **Desktop Startup Window Visibility:** Removed `visible: false` + `requestAnimationFrame` reveal deadlock on Windows WebView2 (relying on native `backgroundColor: "#020617"` + `center: true` so the window always opens immediately without lingering invisibly in Task Manager).

## [1.3.2] - 2026-12-16

### Added
- **Minimal Clear Buttons:** Added inline clear (`X`) buttons across Lookup, Batch, Reverse Lookup, and API Live Test inputs (and locked LTR input containers so icons never overlap in RTL Persian mode).
- **Expandable Bulk Input:** Added `Expand` / `Compact` toggle and vertical resize support (`resize-y`) to the Batch Lookup textarea.

### Fixed
- **Android Clipboard Paste:** Installed `@tauri-apps/plugin-clipboard-manager` JS bindings and converted Rust clipboard fallbacks to `async fn` running on `app.run_on_main_thread` on mobile (ensuring Android `Looper` availability) and `spawn_blocking` on desktop, surfacing real diagnostic errors if clipboard access is blocked.
- **macOS CI DNS Blackout Mitigation:** Configured `1.1.1.1` / `8.8.8.8` DNS fallback on `macos-latest` runners prior to `rustup` toolchain installation to prevent `static.rust-lang.org` DNS lookup failures.

## [1.3.1] - 2026-12-15

### Fixed
- **Native Android & Cross-Platform Clipboard (`tauri-plugin-clipboard-manager`):** Replaced browser WebView `navigator.clipboard` calls with native OS clipboard commands (`read_clipboard_text` / `write_clipboard_text`), fixing Paste buttons and Copy Rules on Android WebView.

## [1.3.0] - 2026-12-15

### Added
- **Periodic Installed Database Update Checker & Optional Auto-Updater:** Configurable policy in Settings (`Notify Only` with minimal header badge, `Auto-Download & Update` preserving saved GeoForge V3 modules, or `Off`) with selectable check intervals (`Every Startup`, `6h`, `Daily`, `3 Days`, `Weekly`), plus a one-click **Check Installed Updates** button in Databases.

### Fixed
- **Android Startup `state not managed` Race Condition:** Registered `AppState::new_pending()` on `tauri::Builder` prior to WebView launch with idempotent `ensure_initialized()` in both `.setup()` and `get_studio_state()`, eliminating blank screens on Android startup.
- **Mobile Toast Alignment:** Centered mobile toast notifications symmetrically (`inset-x-4 mx-auto text-center`) above the bottom navigation bar while keeping corner alignment on desktop.

## [1.2.0] - 2026-12-15

### Added
- **Smart Universal Target Extractor (`geo-core`):** Extracts IPv4, IPv6, and domains from arbitrary messy text, proxy URIs (`vless://`, `trojan://`, `socks5://`), URLs with auth/ports/paths, `ip:port`, CIDRs, server logs, mixed Persian/English prose, and defanged IOCs (`8[.]8[.]8[.]8`, `hxxps://...`), while filtering out file extensions and version numbers. Used automatically in Lookup, Batch, and Local API.
- **Minimal Paste Buttons:** Added unobtrusive clipboard paste controls to Lookup, Batch, Reverse Lookup, and API Live Test inputs.
- **3-Layer "My IP" Detector:** One-click `My IP` button in Lookup that detects your public IP via local **Router UPnP IGD** (works even without external internet!), **RFC 5389 STUN** over UDP, optional custom domestic echo URL in Settings, and lightweight HTTP echo fallbacks.
- **Collapsible Source Selector in Lookup:** Displays only active sources by default with a compact `All Sources (N)` dropdown toggle.
- **Local GeoForge V3 `.zip` Import:** Desktop file picker now also accepts `.zip` GeoForge V3 archives directly.

### Changed
- **Backend DRY & SRP Refactor:** Split `commands.rs` into modular `commands/{lookup,databases,apis,system}.rs` and extracted shared `service.rs` batch/query logic reused by both UI commands and `local_server.rs`.
- **Clean Default API List:** Removed the unconfigured `GeoForge Worker API` placeholder from default presets and added a one-click `+ GeoForge Worker` template button in the APIs view.

### Fixed
- **Android SVG Logo Rendering:** Generated unique per-instance `<defs>` gradient IDs in `BrandLogo.svelte` so logos render with full colors in the Android header and About view (previously broken by hidden desktop sidebar SVG ID collision).
- **Android Databases View:** Replaced the unsupported Android folder picker button with clear guidance to download databases directly via the Database Hub.

## [1.1.0] - 2026-12-15

### Added
- **Built-in Local HTTP API Server (Desktop):** Powered by `axum`, exposing loaded offline databases and configured APIs over `127.0.0.1` or LAN (`0.0.0.0`) with full GeoForge-compatible endpoints (`GET /<ip>`, `POST /batch`, `GET /reverse`, `GET /providers`, `GET /health`), optional token auth, CORS, live request telemetry, auto-start, and ready-to-copy cURL/JS/Python/PHP snippets.
- **Instant Cached Lookup History & Configurable Limit:** Clicking a history item now restores saved lookup records instantaneously from memory without re-querying (with a dedicated refresh button for live re-lookup), plus configurable max history size (`10–2000`) in Settings.

### Fixed
- **Android Adaptive Icon:** Added dedicated full-bleed `app-icon-android.svg` inside the 66% adaptive safe zone with matching dark `#0b1120` launcher background.
- **Android Viewport, Header & APIs Layout:** Locked outer viewport (`fixed inset-0`) with `safe-area-inset` padding inside header/bottom-nav so the header never scrolls under Android's status bar, decluttered the mobile header so update badges fit comfortably, and added `min-w-0` guards in `ApisView` to eliminate horizontal overflow.
- **Android External Links:** Routed `openExternalUrl` through a dedicated Rust `OpenerExt` command so Release Page, OpenStreetMap, and GitHub links open reliably on Android and Desktop.

## [1.0.1] - 2026-12-15

### Added
- **Lookup History:** Automatically records recent lookups (up to 50 entries) with one-click re-query, individual removal, and confirmed clear-all.
- **Persistent Lookup Source Selection:** Selected providers in the Lookup tab now persist across tab switches and restarts.
- **Confirmation Modals:** Reusable confirmation dialog (`ConfirmModal`) for destructive actions including removing offline databases (with optional disk file deletion), deleting API profiles, and clearing lookup history.

### Fixed
- **External Links (`tauri-plugin-opener`):** Fixed OpenStreetMap, GitHub, and Release links not opening inside Tauri v2 desktop and Android WebViews.
- **Long Error Overflow:** Wrapped unbroken API error URLs cleanly inside Lookup cards (`min-w-0` + `overflow-wrap: anywhere`) so cards never overflow or cause horizontal scrolling.
- **GeoForge Modular Column Persistence & Clarity:** Saved selected V3 modules per database in `config.json`, auto-detected installed capabilities on disk, validated empty selections, and surfaced pending-change hints when modules differ from installed files.
- **Mobile / Android Bottom Navigation:** Shortened labels (`Reverse`, `DBs`) and locked all 7 bottom-bar items to single-line alignment (`grid-cols-7`, `whitespace-nowrap`).

## [1.0.0] - 2026-12-15

### Added
- **Zero-Copy Offline Database Engine (`geo-db`):** Native memory-mapped readers for GeoForge V3 Columnar (`GFR4`/`GFR6`/`GFC3`/`GFI3`), MaxMind `.mmdb`, IP2Location `.bin` (DB1–DB26), and auto-detected CSV/TSV/CIDR files.
- **Universal Configurable API Engine (`geo-api`):** Data-driven HTTP provider builder supporting Path/Query/Header/Bearer/Basic auth, native `/batch`, per-API proxy, JSONPath response mapping, 6 built-in presets, and Cloudflare DoH domain/URL resolution.
- **Database Hub & Weekly Auto-Updater (`geo-updater`):** GitHub Releases integration for `NetForgeDev/GeoForge` (Global & Iran V3) with selective modular column extraction, streaming download progress, safe atomic swap, plus DB-IP Lite, sapics CSV, and IP2Location LITE.
- **Reverse Lookup & Firewall Rule Generator (`geo-exporter`):** Instant CSR index & CSV reverse lookup exporting to MikroTik, Nginx, iptables, nftables, Sing-box Rule-Set JSON, CSV, JSON, and plain CIDR lists.
- **Cross-Platform Studio UI (`apps/studio`):** Single-codebase Tauri v2 + Svelte 5 + Tailwind v4 app for Windows, Linux, macOS, and Android with 5 themes (Midnight, True OLED, Nordic, Emerald, Daylight), English/Persian (LTR/RTL) UI with Vazirmatn + optional IRANSans override, Portable & Installed modes, silent startup update badge, and About view.

[1.0.0]: https://github.com/NetForgeDev/GeoForge-Studio/releases/tag/v1.0.0
[1.0.1]: https://github.com/NetForgeDev/GeoForge-Studio/releases/tag/v1.0.1
[1.1.0]: https://github.com/NetForgeDev/GeoForge-Studio/releases/tag/v1.1.0
[1.2.0]: https://github.com/NetForgeDev/GeoForge-Studio/releases/tag/v1.2.0
[1.3.0]: https://github.com/NetForgeDev/GeoForge-Studio/releases/tag/v1.3.0
[1.3.1]: https://github.com/NetForgeDev/GeoForge-Studio/releases/tag/v1.3.1
[1.3.2]: https://github.com/NetForgeDev/GeoForge-Studio/releases/tag/v1.3.2
[1.3.3]: https://github.com/NetForgeDev/GeoForge-Studio/releases/tag/v1.3.3
[1.3.4]: https://github.com/NetForgeDev/GeoForge-Studio/releases/tag/v1.3.4
[1.3.5]: https://github.com/NetForgeDev/GeoForge-Studio/releases/tag/v1.3.5
[1.3.6]: https://github.com/NetForgeDev/GeoForge-Studio/releases/tag/v1.3.6