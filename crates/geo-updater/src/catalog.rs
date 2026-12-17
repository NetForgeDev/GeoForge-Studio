use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DbSourceKind {
    GitHubRelease {
        repo: String,
        asset_name: String,
    },
    DirectUrl {
        url: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DbArchiveFormat {
    GeoForgeV3Zip,
    ZipSingleFile,
    GzipSingleFile,
    RawFile,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbCatalogEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub source: DbSourceKind,
    pub format: DbArchiveFormat,
    /// Relative folder (for GeoForge V3) or filename (for single-file DBs) inside app databases dir.
    pub target_name: String,
    pub requires_token: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token_hint: Option<String>,
    pub supports_modular_select: bool,
}

/// Lets users choose which modular GeoForge V3 columns/indexes to extract from the weekly ZIP.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeoForgeModuleSelection {
    pub ipv4: bool,
    pub ipv6: bool,
    pub country: bool,
    pub asn: bool,
    pub state: bool,
    pub city: bool,
    pub reverse_indexes: bool,
}

impl Default for GeoForgeModuleSelection {
    fn default() -> Self {
        Self {
            ipv4: true,
            ipv6: true,
            country: true,
            asn: true,
            state: true,
            city: true,
            reverse_indexes: true,
        }
    }
}

/// Decides whether a file inside a GeoForge V3 ZIP matches the user's module selection.
pub fn should_extract_geoforge_entry(file_name: &str, sel: &GeoForgeModuleSelection) -> bool {
    let base = file_name.rsplit('/').next().unwrap_or(file_name);
    if base.is_empty() {
        return false;
    }
    if matches!(base, "dict.json" | "meta.json") || base.starts_with("BUILD_INFO") {
        return true;
    }
    if base == "cities.json" {
        return sel.city;
    }

    let is_v4 = base.starts_with("v4-");
    let is_v6 = base.starts_with("v6-");
    if is_v4 && !sel.ipv4 {
        return false;
    }
    if is_v6 && !sel.ipv6 {
        return false;
    }

    let is_idx = base.ends_with(".idx.bin");
    if is_idx && !sel.reverse_indexes {
        return false;
    }

    if base.contains("-city") {
        return sel.city;
    }
    if base.contains("-country") {
        return sel.country;
    }
    if base.contains("-asn") {
        return sel.asn;
    }
    if base.contains("-state") {
        return sel.state;
    }
    if base.ends_with("-ranges.bin") {
        return sel.country || sel.asn || sel.state;
    }
    true
}

pub fn default_catalog() -> Vec<DbCatalogEntry> {
    let (year, month) = current_year_month_utc();
    let ym = format!("{year:04}-{month:02}");

    vec![
        DbCatalogEntry {
            id: "geoforge-global-v3".into(),
            name: "GeoForge Global (IPv4 + IPv6)".into(),
            description: "Weekly NetForgeDev/GeoForge modular binary database with Country, ASN, State, City, and Reverse CSR indexes.".into(),
            source: DbSourceKind::GitHubRelease {
                repo: "NetForgeDev/GeoForge".into(),
                asset_name: "GeoForge.Global-IPv4_IPv6.zip".into(),
            },
            format: DbArchiveFormat::GeoForgeV3Zip,
            target_name: "geoforge-global".into(),
            requires_token: false,
            token_hint: None,
            supports_modular_select: true,
        },
        DbCatalogEntry {
            id: "geoforge-iran-v3".into(),
            name: "GeoForge Iran (IPv4 + IPv6)".into(),
            description: "Compact weekly Iran-focused NetForgeDev/GeoForge modular database with Country, ASN, State, City, and Reverse CSR indexes.".into(),
            source: DbSourceKind::GitHubRelease {
                repo: "NetForgeDev/GeoForge".into(),
                asset_name: "GeoForge.Iran-IPv4_IPv6.zip".into(),
            },
            format: DbArchiveFormat::GeoForgeV3Zip,
            target_name: "geoforge-iran".into(),
            requires_token: false,
            token_hint: None,
            supports_modular_select: true,
        },
        DbCatalogEntry {
            id: "dbip-country-lite".into(),
            name: "DB-IP Country Lite (MMDB)".into(),
            description: "Free monthly IPv4+IPv6 country geolocation MMDB from DB-IP (CC BY 4.0).".into(),
            source: DbSourceKind::DirectUrl {
                url: format!("https://download.db-ip.com/free/dbip-country-lite-{ym}.mmdb.gz"),
            },
            format: DbArchiveFormat::GzipSingleFile,
            target_name: "dbip-country-lite.mmdb".into(),
            requires_token: false,
            token_hint: None,
            supports_modular_select: false,
        },
        DbCatalogEntry {
            id: "dbip-city-lite".into(),
            name: "DB-IP City Lite (MMDB)".into(),
            description: "Free monthly IPv4+IPv6 city geolocation MMDB from DB-IP (CC BY 4.0).".into(),
            source: DbSourceKind::DirectUrl {
                url: format!("https://download.db-ip.com/free/dbip-city-lite-{ym}.mmdb.gz"),
            },
            format: DbArchiveFormat::GzipSingleFile,
            target_name: "dbip-city-lite.mmdb".into(),
            requires_token: false,
            token_hint: None,
            supports_modular_select: false,
        },
        DbCatalogEntry {
            id: "dbip-asn-lite".into(),
            name: "DB-IP ASN Lite (MMDB)".into(),
            description: "Free monthly IPv4+IPv6 ASN/ISP MMDB from DB-IP (CC BY 4.0).".into(),
            source: DbSourceKind::DirectUrl {
                url: format!("https://download.db-ip.com/free/dbip-asn-lite-{ym}.mmdb.gz"),
            },
            format: DbArchiveFormat::GzipSingleFile,
            target_name: "dbip-asn-lite.mmdb".into(),
            requires_token: false,
            token_hint: None,
            supports_modular_select: false,
        },
        DbCatalogEntry {
            id: "sapics-country-v4".into(),
            name: "sapics GeoLite2 Country IPv4 (CSV)".into(),
            description: "Lightweight headerless IPv4 country CSV from sapics/ip-location-db (supports reverse lookup).".into(),
            source: DbSourceKind::DirectUrl {
                url: "https://raw.githubusercontent.com/sapics/ip-location-db/main/geolite2-country/geolite2-country-ipv4.csv".into(),
            },
            format: DbArchiveFormat::RawFile,
            target_name: "sapics-country-ipv4.csv".into(),
            requires_token: false,
            token_hint: None,
            supports_modular_select: false,
        },
        DbCatalogEntry {
            id: "ip2location-lite-db3".into(),
            name: "IP2Location LITE DB3 (BIN)".into(),
            description: "Country + Region + City binary DB from IP2Location (requires free IP2Location download token).".into(),
            source: DbSourceKind::DirectUrl {
                url: "https://www.ip2location.com/download/?token={token}&file=DB3LITEBINIPV6".into(),
            },
            format: DbArchiveFormat::ZipSingleFile,
            target_name: "ip2location-lite-db3.bin".into(),
            requires_token: true,
            token_hint: Some("IP2Location LITE download token".into()),
            supports_modular_select: false,
        },
    ]
}

fn current_year_month_utc() -> (i32, u32) {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year as i32, m as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_geoforge_modules_accurately() {
        let light = GeoForgeModuleSelection {
            ipv4: true,
            ipv6: false,
            country: true,
            asn: true,
            state: false,
            city: false,
            reverse_indexes: false,
        };
        assert!(should_extract_geoforge_entry("dict.json", &light));
        assert!(should_extract_geoforge_entry("v4-ranges.bin", &light));
        assert!(should_extract_geoforge_entry("v4-country.bin", &light));
        assert!(should_extract_geoforge_entry("v4-asn.bin", &light));
        assert!(!should_extract_geoforge_entry("v6-ranges.bin", &light));
        assert!(!should_extract_geoforge_entry("v4-state.bin", &light));
        assert!(!should_extract_geoforge_entry("v4-city-ranges.bin", &light));
        assert!(!should_extract_geoforge_entry("cities.json", &light));
        assert!(!should_extract_geoforge_entry("v4-country.idx.bin", &light));
    }
}