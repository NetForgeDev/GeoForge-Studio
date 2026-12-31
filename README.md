<div align="center">
  <img src="apps/studio/app-icon.svg" alt="GeoForge Studio Logo" width="104" height="104" />
  <h1>GeoForge Studio</h1>
  <p><strong>Cross-Platform Zero-Copy GeoIP Studio for Windows, Linux, macOS &amp; Android — Unified Offline Database Engine, Universal Configurable APIs, Firewall Rule Generator &amp; Automated Weekly Database Hub.</strong></p>

  <p>
    <a href="README.md"><strong>🇬🇧 English</strong></a> ·
    <a href="README.fa.md">🇮🇷 فارسی (Persian)</a>
  </p>

  <p>
    <img src="https://img.shields.io/badge/Version-v1.3.6-0284c7?style=flat-square" alt="Version" />
    <img src="https://img.shields.io/badge/Rust-Zero--Copy%20Mmap-orange?style=flat-square&logo=rust" alt="Rust" />
    <img src="https://img.shields.io/badge/Tauri-v2%20Desktop%20%2B%20Android-24C8DB?style=flat-square&logo=tauri" alt="Tauri v2" />
    <img src="https://img.shields.io/badge/Svelte-5%20%2B%20Tailwind%20v4-FF3E00?style=flat-square&logo=svelte" alt="Svelte 5" />
    <img src="https://img.shields.io/badge/License-Custom%20Source--Available-64748b?style=flat-square" alt="License" />
  </p>
</div>

---

## ✨ Highlights

- **Zero-Copy Offline Engine (`geo-db`):**
  - Native **GeoForge V3 Columnar** (`GFR4`/`GFR6`/`GFC3`/`GFI3`) memory-mapped reader with microsecond lookups and instant **Reverse Lookup** (`*.idx.bin`).
  - **MaxMind MMDB (`.mmdb`)** support (GeoLite2, GeoIP2, DB-IP MMDB, IPinfo MMDB).
  - Pure-Rust **IP2Location (`.bin`)** reader (DB1–DB26, IPv4 & IPv6).
  - Universal **CSV / TSV / CIDR** reader (auto-detects headers and headerless formats like `sapics/ip-location-db`) with Reverse Lookup support.
- **Universal Configurable API Engine (`geo-api`):**
  - Connect to **any** GeoIP HTTP API via URL templates (`{ip}`, `{token}`), `GET`/`POST`, Path/Query/Header/Bearer/Basic auth, per-API proxy, native `/batch`, and custom **JSONPath field mapping**.
  - Built-in presets: **ipwho.is**, **IP-API.com**, **IPinfo.io**, **IPGeolocation.io**, and **MaxMind GeoIP2 Web** (plus a one-click **+ GeoForge Worker** template in the APIs tab).
  - Built-in **Multi-Protocol DNS Engine** (**System Direct**, **Plain UDP/TCP**, **DoT TLS 853**, and **DoH RFC 8484 / JSON**) with optional Global Proxy routing, IPv4/IPv6 record priority, and live DNS tester so offline databases can query hostnames and full URLs seamlessly.
- **Side-by-Side Comparison & Bulk Processing:**
  - Query multiple offline DBs and online APIs in parallel with microsecond/millisecond latency benchmarking.
  - Bulk lookup with automatic IP/domain extraction from logs and one-click CSV/JSON export.
- **Reverse Lookup & Firewall Rule Generator (`geo-exporter`):**
  - Export country, ASN, ISP, region, timezone, or city IP ranges/CIDRs directly into **MikroTik Address-List**, **Nginx (`allow`/`deny`)**, **iptables/ip6tables**, **nftables**, **Sing-box Rule-Set JSON**, CSV, or JSON.
- **Built-in Local HTTP API Server (Desktop):**
  - Serve loaded offline databases to local apps or your entire LAN (`127.0.0.1` / `0.0.0.0`) with GeoForge-compatible endpoints (`GET /<ip>`, `POST /batch`, `GET /reverse`, `GET /health`), optional API token, CORS, auto-start, and live telemetry.
- **Database Hub & Weekly Auto-Updater (`geo-updater`):**
  - One-click version check & streaming download for **`NetForgeDev/GeoForge`** weekly V3 releases (Global & Iran) with **Selective Modular Extraction** (skip City or `*.idx.bin` to save disk space).
  - Built-in support for **DB-IP Lite**, **sapics/ip-location-db**, and **IP2Location LITE**.
- **Polished Cross-Platform UX:**
  - **5 Curated Themes:** Midnight, **True OLED (`#000000`)**, Nordic, Emerald, and Daylight.
  - **Crisp Bilingual Typography & Flags:** Bundled offline **Inter** (LTR) + **Vazirmatn** (RTL) open-source fonts (SIL OFL-1.1) and exact 4:3 offline SVG country flags (`flag-icons`).
  - **Portable & Installed Modes:** Drop an empty `portable.flag` beside the desktop binary to keep all settings & databases inside a self-contained `data/` folder.
  - **Non-Intrusive App Update Badge:** Optional silent check on startup showing a minimal header indicator when a newer release exists.

---

## 📥 Installation Guide (Per Platform)

Download the latest release package for your platform from the **[GitHub Releases](https://github.com/NetForgeDev/GeoForge-Studio/releases)** page:

### 🪟 Windows (10 / 11 — 64-bit)
- **Installer (`.msi` or `.exe`):** Run the installer normally. Settings and databases are stored in `%APPDATA%\com.netforgedev.geoforgestudio`.
- **Portable (`*-windows-x64-portable.zip`):** Extract the ZIP anywhere (including a USB drive) and run `GeoForge Studio.exe`. Because `portable.flag` is included beside the `.exe`, all settings and databases stay cleanly inside a local `data/` folder.
- *SmartScreen Note:* Because open-source builds are unsigned, Windows SmartScreen may show a warning on first launch — click **More info → Run anyway**.

### 🍎 macOS (Apple Silicon & Intel)
- Download the `.dmg` matching your CPU (`aarch64` for Apple Silicon M1–M4, `x86_64` for Intel), open it, and drag **GeoForge Studio** into **Applications**.
- *Gatekeeper Note:* Because the app is not notarized with a paid Apple Developer certificate, macOS may say the app is damaged or cannot be verified on first launch. Run this once in Terminal:
  ```bash
  xattr -cr "/Applications/GeoForge Studio.app"
  ```

### 🐧 Linux
- **AppImage (Recommended — Universal):**
  ```bash
  chmod +x GeoForge-Studio_*.AppImage
  ./GeoForge-Studio_*.AppImage
  ```
- **Ubuntu / Debian (`.deb`):**
  ```bash
  sudo apt install ./geo-studio_*.deb
  ```
- **Fedora / RHEL (`.rpm`):**
  ```bash
  sudo dnf install ./geo-studio-*.rpm
  ```

### 🤖 Android (arm64)
1. Download `GeoForge-Studio-*-android-arm64.apk` from Releases.
2. Enable **Install unknown apps** for your browser or file manager in Android Settings.
3. Tap the `.apk` to install and launch **GeoForge Studio**. All databases are stored cleanly inside the app's private storage without needing external storage permissions.

---

## 🧭 Quick-Start Tutorial

1. **Download Your First Offline Database:**
   - Open the **Databases** tab → under **Database Hub**, click **Modular Columns** on **GeoForge Global (V3)** (or **GeoForge Iran**) to pick which modules to keep (e.g. uncheck `City` or `Reverse CSR` to save disk space), then click **Download / Update**.
   - You can also load any local GeoForge V3 folder or `.mmdb` / `.bin` / `.csv` file via **Add GeoForge V3 Folder** or **Add File**.
2. **Compare Offline & Online Sources Side-by-Side:**
   - Open the **Lookup** tab, select 2+ sources (e.g., **GeoForge Global V3** + **ipwho.is**), enter an IP (`8.8.8.8`), IPv6 (`2001:4860:4860::8888`), or domain (`github.com`), and click **Lookup** to compare fields and latency (`µs` vs `ms`).
3. **Generate Firewall Rules (Reverse Lookup):**
   - Open **Reverse & Rules**, choose your GeoForge V3 (or CSV) database, select **Country** (`IR`) or **ASN** (`AS15169`), check **Summarize as CIDR**, click **Find Ranges**, and switch the export dropdown between **MikroTik**, **Nginx**, **iptables**, **nftables**, and **Sing-box**.
4. **Configure Any Custom HTTP API:**
   - Open the **APIs** tab → select a preset or click **+ GeoForge Worker** or click **New Custom API**, configure the URL template (`{ip}`, `{token}`), authentication mode, optional `/batch` endpoint, and JSONPath field mapping, then click **Live Test** and **Save Profile**.

---

## 🏗️ Workspace Architecture

```text
GeoForge-Studio/
├── crates/
│   ├── geo-core/       # Domain models, traits, IP/CIDR summarizer
│   ├── geo-db/         # Zero-copy GeoForge V3, MMDB, IP2Location, CSV readers
│   ├── geo-api/        # Configurable HTTP API engine, presets & DoH resolver
│   ├── geo-updater/    # GitHub Releases updater & selective modular ZIP/GZ extractor
│   └── geo-exporter/   # MikroTik, Nginx, iptables, nftables, Sing-box, CSV/JSON exporters
└── apps/
    └── studio/         # Tauri v2 (Desktop + Android) + Svelte 5 + Tailwind v4 UI
```

---

## 💻 Local Development

```bash
# Run Rust core unit tests
cargo test --workspace --exclude geo-studio

# Install frontend dependencies & generate all platform icons
pnpm --dir apps/studio install
pnpm --dir apps/studio tauri icon app-icon.svg

# Typecheck Svelte & TypeScript
pnpm --dir apps/studio check

# Start desktop dev app
pnpm --dir apps/studio tauri dev

# Build desktop release installer
pnpm --dir apps/studio tauri build

# Build Android APK (requires Android SDK/NDK)
pnpm --dir apps/studio tauri android init
pnpm --dir apps/studio tauri android build --apk
```

---

## 🚀 Releasing via Annotated Git Tags

GeoForge Studio follows **Semantic Versioning 2.0.0** and **Keep a Changelog**. Push an annotated tag from your terminal and GitHub Actions automatically uses your tag message inside a standardized Release template, builds installers + Windows Portable ZIP + Android APK, and attaches `SHA256SUMS.txt`:

```bash
git tag -a v1.0.0 -m "### Added
- Initial stable release of GeoForge Studio
- Zero-copy GeoForge V3, MMDB, IP2Location & CSV engine
- 5 curated themes (including True OLED) & 5 open-source fonts"

git push origin v1.0.0
```

---

## 📜 License & Attribution

- **Software:** Copyright © 2026 **NetForgeDev**. Released under the **GeoForge Studio Source-Available License** — free for personal and internal use; redistribution, rebranding, commercial resale, or publishing on any app store is prohibited without prior written permission. See [LICENSE](LICENSE).
- **Fonts & Icons:** Open-source typography (`Inter` and `Vazirmatn` — SIL OFL-1.1) and country flags (`flag-icons` — MIT).
- **Databases:** Weekly V3 binaries powered by [NetForgeDev/GeoForge](https://github.com/NetForgeDev/GeoForge). Third-party databases (MaxMind GeoLite2, DB-IP Lite, IP2Location LITE, sapics) remain governed by their respective licenses.