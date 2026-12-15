# Changelog

All notable changes to **GeoForge Studio** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-12-15

### Added
- **Zero-Copy Offline Database Engine (`geo-db`):** Native memory-mapped readers for GeoForge V3 Columnar (`GFR4`/`GFR6`/`GFC3`/`GFI3`), MaxMind `.mmdb`, IP2Location `.bin` (DB1–DB26), and auto-detected CSV/TSV/CIDR files.
- **Universal Configurable API Engine (`geo-api`):** Data-driven HTTP provider builder supporting Path/Query/Header/Bearer/Basic auth, native `/batch`, per-API proxy, JSONPath response mapping, 6 built-in presets, and Cloudflare DoH domain/URL resolution.
- **Database Hub & Weekly Auto-Updater (`geo-updater`):** GitHub Releases integration for `NetForgeDev/GeoForge` (Global & Iran V3) with selective modular column extraction, streaming download progress, safe atomic swap, plus DB-IP Lite, sapics CSV, and IP2Location LITE.
- **Reverse Lookup & Firewall Rule Generator (`geo-exporter`):** Instant CSR index & CSV reverse lookup exporting to MikroTik, Nginx, iptables, nftables, Sing-box Rule-Set JSON, CSV, JSON, and plain CIDR lists.
- **Cross-Platform Studio UI (`apps/studio`):** Single-codebase Tauri v2 + Svelte 5 + Tailwind v4 app for Windows, Linux, macOS, and Android with 5 themes (Midnight, True OLED, Nordic, Emerald, Daylight), English/Persian (LTR/RTL) UI with Vazirmatn + optional IRANSans override, Portable & Installed modes, silent startup update badge, and About view.

[1.0.0]: https://github.com/NetForgeDev/GeoForge-Studio/releases/tag/v1.0.0