# Changelog

All notable changes to **GeoForge Studio** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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