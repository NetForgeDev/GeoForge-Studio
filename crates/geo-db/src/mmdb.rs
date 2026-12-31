use std::fs::File;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::Instant;

use async_trait::async_trait;
use geo_core::{
    is_datacenter_isp, iso_to_flag, normalize_ip, GeoError, GeoProvider, GeoRecord, IpType,
    ProviderCapabilities, ProviderKind, ProviderMeta,
};
use maxminddb::Reader;
use memmap2::Mmap;
use serde_json::Value;

/// Zero-copy MaxMind DB (`.mmdb`) reader supporting GeoLite2/GeoIP2, DB-IP MMDB, and IPinfo MMDB.
pub struct MmdbReader {
    id: String,
    name: String,
    path: PathBuf,
    reader: Reader<Mmap>,
}

impl MmdbReader {
    pub fn open(
        id: impl Into<String>,
        name: impl Into<String>,
        path: impl AsRef<Path>,
    ) -> Result<Self, GeoError> {
        let path = path.as_ref().to_path_buf();
        let file = File::open(&path)?;
        // SAFETY: MMDB files are opened read-only and swapped atomically on updates.
        let mmap = unsafe { Mmap::map(&file)? };
        let reader = Reader::from_source(mmap).map_err(|e| GeoError::InvalidDatabase {
            path: path.display().to_string(),
            reason: e.to_string(),
        })?;
        Ok(Self {
            id: id.into(),
            name: name.into(),
            path,
            reader,
        })
    }

    pub fn lookup_sync(&self, query: &str) -> Result<GeoRecord, GeoError> {
        let started = Instant::now();
        let addr = normalize_ip(query).ok_or_else(|| GeoError::InvalidIp(query.to_string()))?;
        let ip_type = match addr {
            IpAddr::V4(_) => IpType::IPv4,
            IpAddr::V6(_) => IpType::IPv6,
        };

        let result = self
            .reader
            .lookup(addr)
            .map_err(|e| GeoError::Provider(e.to_string()))?;
        if !result.has_data() {
            return Err(GeoError::NotFound(addr.to_string()));
        }

        let val: Value = result
            .decode::<Value>()
            .map_err(|e| GeoError::Provider(e.to_string()))?
            .ok_or_else(|| GeoError::NotFound(addr.to_string()))?;

        let mut rec = GeoRecord::empty_success(
            &self.id,
            addr.to_string(),
            query.trim().to_string(),
            ip_type,
        );

        // Country & Continent (MaxMind GeoIP2 / DB-IP nested format + IPinfo flat format fallback)
        rec.country_code = str_path(&val, &["country", "iso_code"])
            .or_else(|| str_path(&val, &["registered_country", "iso_code"]))
            .or_else(|| str_path(&val, &["country"]));
        rec.country = localized_name(&val, &["country", "names"])
            .or_else(|| localized_name(&val, &["registered_country", "names"]))
            .or_else(|| str_path(&val, &["country_name"]));
        rec.continent_code =
            str_path(&val, &["continent", "code"]).or_else(|| str_path(&val, &["continent"]));
        rec.continent = localized_name(&val, &["continent", "names"])
            .or_else(|| str_path(&val, &["continent_name"]));

        if let Some(ref iso) = rec.country_code {
            rec.flag = Some(iso_to_flag(iso));
        }

        // Subdivision / City / Location
        rec.region = val
            .get("subdivisions")
            .and_then(Value::as_array)
            .and_then(|arr| arr.first())
            .and_then(|s| localized_name(s, &["names"]))
            .or_else(|| str_path(&val, &["region"]));
        rec.city = localized_name(&val, &["city", "names"]).or_else(|| str_path(&val, &["city"]));
        rec.latitude = num_path(&val, &["location", "latitude"]);
        rec.longitude = num_path(&val, &["location", "longitude"]);
        rec.timezone =
            str_path(&val, &["location", "time_zone"]).or_else(|| str_path(&val, &["timezone"]));

        // ASN / ISP (GeoLite2-ASN, GeoIP2-ISP, IPinfo MMDB)
        rec.asn = val
            .get("autonomous_system_number")
            .and_then(Value::as_u64)
            .map(|n| format!("AS{n}"))
            .or_else(|| str_path(&val, &["asn"]));
        rec.isp = str_path(&val, &["autonomous_system_organization"])
            .or_else(|| str_path(&val, &["isp"]))
            .or_else(|| str_path(&val, &["organization"]))
            .or_else(|| str_path(&val, &["as_name"]))
            .or_else(|| str_path(&val, &["org"]));

        if let Some(ref isp) = rec.isp {
            rec.is_datacenter = Some(is_datacenter_isp(isp));
        }

        rec.latency_us = Some(started.elapsed().as_micros() as u64);
        Ok(rec)
    }
}

#[async_trait]
impl GeoProvider for MmdbReader {
    fn id(&self) -> &str {
        &self.id
    }

    fn metadata(&self) -> ProviderMeta {
        let meta = self.reader.metadata();
        let db_type = meta.database_type.to_ascii_lowercase();
        let is_asn = db_type.contains("asn") || db_type.contains("isp");
        let is_city = db_type.contains("city") || db_type.contains("enterprise");
        let is_country = is_city || db_type.contains("country") || !is_asn;

        ProviderMeta {
            id: self.id.clone(),
            name: self.name.clone(),
            kind: ProviderKind::MaxMindMmdb,
            capabilities: ProviderCapabilities {
                ipv4: true,
                ipv6: meta.ip_version >= 6,
                country: is_country,
                asn: is_asn || db_type.contains("ipinfo"),
                state: is_city,
                city: is_city,
                reverse: false,
                batch: true,
            },
            version: Some(format!(
                "{} (epoch {})",
                meta.database_type, meta.build_epoch
            )),
            location: Some(self.path.display().to_string()),
        }
    }

    async fn lookup(&self, query: &str) -> Result<GeoRecord, GeoError> {
        self.lookup_sync(query)
    }
}

fn walk<'a>(mut cur: &'a Value, path: &[&str]) -> Option<&'a Value> {
    for seg in path {
        cur = cur.get(*seg)?;
    }
    Some(cur)
}

fn str_path(val: &Value, path: &[&str]) -> Option<String> {
    let s = walk(val, path)?.as_str()?.trim();
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

fn num_path(val: &Value, path: &[&str]) -> Option<f64> {
    walk(val, path)?.as_f64()
}

fn localized_name(val: &Value, path: &[&str]) -> Option<String> {
    let names = walk(val, path)?.as_object()?;
    if let Some(en) = names
        .get("en")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        return Some(en.to_string());
    }
    names.values().find_map(|v| {
        v.as_str()
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
    })
}
