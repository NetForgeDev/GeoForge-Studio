use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::time::Instant;

use async_trait::async_trait;
use geo_core::{
    is_datacenter_isp, iso_to_flag, normalize_ip, summarize_v4_range, summarize_v6_range, GeoError,
    GeoProvider, GeoRecord, IpRange, IpType, ProviderCapabilities, ProviderKind, ProviderMeta,
    ReverseField, ReverseGeoProvider, ReverseIpVersion, ReverseOutput, ReverseQuery, ReverseResult,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CsvSchema {
    #[serde(default = "default_delimiter")]
    pub delimiter: char,
    pub has_header: Option<bool>,
    pub cidr_col: Option<usize>,
    pub start_ip_col: Option<usize>,
    pub end_ip_col: Option<usize>,
    pub country_code_col: Option<usize>,
    pub country_col: Option<usize>,
    pub region_col: Option<usize>,
    pub city_col: Option<usize>,
    pub lat_col: Option<usize>,
    pub lon_col: Option<usize>,
    pub timezone_col: Option<usize>,
    pub asn_col: Option<usize>,
    pub isp_col: Option<usize>,
}

fn default_delimiter() -> char {
    ','
}

impl Default for CsvSchema {
    fn default() -> Self {
        Self {
            delimiter: default_delimiter(),
            has_header: None,
            cidr_col: None,
            start_ip_col: None,
            end_ip_col: None,
            country_code_col: None,
            country_col: None,
            region_col: None,
            city_col: None,
            lat_col: None,
            lon_col: None,
            timezone_col: None,
            asn_col: None,
            isp_col: None,
        }
    }
}

struct StringPool {
    items: Vec<String>,
    map: HashMap<String, u32>,
}

impl StringPool {
    fn new() -> Self {
        Self {
            items: vec![String::new()],
            map: HashMap::new(),
        }
    }

    fn intern(&mut self, value: Option<String>) -> u32 {
        let Some(s) = value else { return 0 };
        if s.is_empty() {
            return 0;
        }
        if let Some(&id) = self.map.get(&s) {
            return id;
        }
        let Ok(id) = u32::try_from(self.items.len()) else {
            return 0;
        };
        self.map.insert(s.clone(), id);
        self.items.push(s);
        id
    }

    fn into_items(self) -> Vec<String> {
        self.items
    }
}

#[inline]
fn pool_str(strings: &[String], id: u32) -> Option<&str> {
    (id != 0)
        .then(|| strings.get(id as usize).map(String::as_str))
        .flatten()
}

#[derive(Debug, Clone, Copy)]
struct CsvPayload {
    country_code: u32,
    country: u32,
    region: u32,
    city: u32,
    lat: Option<f64>,
    lon: Option<f64>,
    timezone: u32,
    asn: u32,
    isp: u32,
}

#[derive(Debug, Clone)]
struct V4Entry {
    start: u32,
    end: u32,
    max_end: u32,
    data: CsvPayload,
}

#[derive(Debug, Clone)]
struct V6Entry {
    start: u128,
    end: u128,
    max_end: u128,
    data: CsvPayload,
}

/// Universal CSV / TSV / CIDR offline database reader with forward & reverse lookup.
pub struct CsvDb {
    id: String,
    name: String,
    path: PathBuf,
    strings: Vec<String>,
    v4: Vec<V4Entry>,
    v6: Vec<V6Entry>,
}

impl CsvDb {
    pub fn open(
        id: impl Into<String>,
        name: impl Into<String>,
        path: impl AsRef<Path>,
        schema: Option<CsvSchema>,
    ) -> Result<Self, GeoError> {
        let path = path.as_ref().to_path_buf();
        let file = File::open(&path)?;
        let reader = BufReader::new(file);
        let mut lines = reader.lines();

        let mut first_line = String::new();
        for l in lines.by_ref() {
            let line = l?;
            let trimmed = line.trim();
            if !trimmed.is_empty() && !trimmed.starts_with('#') {
                first_line = trimmed.to_string();
                break;
            }
        }
        if first_line.is_empty() {
            return Err(GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: "empty CSV file".into(),
            });
        }

        let mut cfg = schema.unwrap_or_else(|| {
            let mut s = CsvSchema::default();
            if path.extension().and_then(|e| e.to_str()) == Some("tsv") {
                s.delimiter = '\t';
            }
            s
        });

        let first_cols = split_csv_line(&first_line, cfg.delimiter);
        let first_is_header = cfg
            .has_header
            .unwrap_or_else(|| looks_like_header(&first_cols));
        if cfg.cidr_col.is_none() && cfg.start_ip_col.is_none() {
            if first_is_header {
                infer_from_header(&first_cols, &mut cfg);
            } else {
                infer_headerless(&first_cols, &mut cfg);
            }
        }

        let mut pool = StringPool::new();
        let mut v4 = Vec::new();
        let mut v6 = Vec::new();

        if !first_is_header {
            parse_row(&first_cols, &cfg, &mut pool, &mut v4, &mut v6);
        }
        for line in lines {
            let line = line?;
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let cols = split_csv_line(trimmed, cfg.delimiter);
            parse_row(&cols, &cfg, &mut pool, &mut v4, &mut v6);
        }

        if v4.is_empty() && v6.is_empty() {
            return Err(GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: "no valid IP ranges or CIDRs parsed from CSV".into(),
            });
        }

        v4.sort_unstable_by_key(|e| (e.start, std::cmp::Reverse(e.end)));
        let mut running_v4 = 0u32;
        for e in &mut v4 {
            running_v4 = running_v4.max(e.end);
            e.max_end = running_v4;
        }

        v6.sort_unstable_by_key(|e| (e.start, std::cmp::Reverse(e.end)));
        let mut running_v6 = 0u128;
        for e in &mut v6 {
            running_v6 = running_v6.max(e.end);
            e.max_end = running_v6;
        }

        Ok(Self {
            id: id.into(),
            name: name.into(),
            path,
            strings: pool.into_items(),
            v4,
            v6,
        })
    }

    pub fn lookup_sync(&self, query: &str) -> Result<GeoRecord, GeoError> {
        let started = Instant::now();
        let addr = normalize_ip(query).ok_or_else(|| GeoError::InvalidIp(query.to_string()))?;

        let (ip_type, data) = match addr {
            IpAddr::V4(v4) => {
                let target = u32::from(v4);
                let mut i = self.v4.partition_point(|e| e.start <= target);
                let mut best: Option<&V4Entry> = None;
                while i > 0 {
                    i -= 1;
                    let e = &self.v4[i];
                    if e.max_end < target {
                        break;
                    }
                    if target <= e.end {
                        let width = e.end - e.start;
                        if best.map(|b| width < (b.end - b.start)).unwrap_or(true) {
                            best = Some(e);
                        }
                    }
                }
                let entry = best.ok_or_else(|| GeoError::NotFound(addr.to_string()))?;
                (IpType::IPv4, &entry.data)
            }
            IpAddr::V6(v6) => {
                let target = u128::from(v6);
                let mut i = self.v6.partition_point(|e| e.start <= target);
                let mut best: Option<&V6Entry> = None;
                while i > 0 {
                    i -= 1;
                    let e = &self.v6[i];
                    if e.max_end < target {
                        break;
                    }
                    if target <= e.end {
                        let width = e.end - e.start;
                        if best.map(|b| width < (b.end - b.start)).unwrap_or(true) {
                            best = Some(e);
                        }
                    }
                }
                let entry = best.ok_or_else(|| GeoError::NotFound(addr.to_string()))?;
                (IpType::IPv6, &entry.data)
            }
        };

        let mut rec = GeoRecord::empty_success(
            &self.id,
            addr.to_string(),
            query.trim().to_string(),
            ip_type,
        );
        let cc = pool_str(&self.strings, data.country_code);
        let isp = pool_str(&self.strings, data.isp);
        rec.country_code = cc.map(ToString::to_string);
        rec.country = pool_str(&self.strings, data.country).map(ToString::to_string);
        rec.flag = cc.map(iso_to_flag);
        rec.region = pool_str(&self.strings, data.region).map(ToString::to_string);
        rec.city = pool_str(&self.strings, data.city).map(ToString::to_string);
        rec.latitude = data.lat;
        rec.longitude = data.lon;
        rec.timezone = pool_str(&self.strings, data.timezone).map(ToString::to_string);
        rec.asn = pool_str(&self.strings, data.asn).map(ToString::to_string);
        rec.isp = isp.map(ToString::to_string);
        rec.is_datacenter = isp.map(is_datacenter_isp);
        rec.latency_us = Some(started.elapsed().as_micros() as u64);
        Ok(rec)
    }
}

#[async_trait]
impl GeoProvider for CsvDb {
    fn id(&self) -> &str {
        &self.id
    }

    fn metadata(&self) -> ProviderMeta {
        let (mut has_country, mut has_asn, mut has_state, mut has_city) =
            (false, false, false, false);
        for d in self
            .v4
            .iter()
            .map(|e| &e.data)
            .chain(self.v6.iter().map(|e| &e.data))
        {
            has_country |= d.country_code != 0 || d.country != 0;
            has_asn |= d.asn != 0 || d.isp != 0;
            has_state |= d.region != 0;
            has_city |= d.city != 0;
            if has_country && has_asn && has_state && has_city {
                break;
            }
        }
        ProviderMeta {
            id: self.id.clone(),
            name: self.name.clone(),
            kind: ProviderKind::Csv,
            capabilities: ProviderCapabilities {
                ipv4: !self.v4.is_empty(),
                ipv6: !self.v6.is_empty(),
                country: has_country,
                asn: has_asn,
                state: has_state,
                city: has_city,
                reverse: true,
                batch: true,
            },
            version: Some(format!("{} v4 / {} v6 rows", self.v4.len(), self.v6.len())),
            location: Some(self.path.display().to_string()),
        }
    }

    async fn lookup(&self, query: &str) -> Result<GeoRecord, GeoError> {
        self.lookup_sync(query)
    }
}

impl ReverseGeoProvider for CsvDb {
    fn reverse_lookup(&self, query: &ReverseQuery) -> Result<ReverseResult, GeoError> {
        let started = Instant::now();
        let q = query.query.trim().to_lowercase();
        let want_v4 = matches!(
            query.ip_version,
            ReverseIpVersion::Both | ReverseIpVersion::V4
        );
        let want_v6 = matches!(
            query.ip_version,
            ReverseIpVersion::Both | ReverseIpVersion::V6
        );

        let ipv4 = if want_v4 {
            let matches = self
                .v4
                .iter()
                .filter(|e| payload_matches(&self.strings, &e.data, query.field, &q));
            if query.as_cidr {
                let mut cidrs = Vec::new();
                for e in matches {
                    let rem = query.limit.saturating_sub(cidrs.len());
                    if rem == 0 {
                        break;
                    }
                    cidrs.extend(summarize_v4_range(e.start, e.end, rem));
                }
                ReverseOutput::Cidrs(cidrs)
            } else {
                ReverseOutput::Ranges(
                    matches
                        .take(query.limit)
                        .map(|e| IpRange {
                            start: Ipv4Addr::from(e.start).to_string(),
                            end: Ipv4Addr::from(e.end).to_string(),
                        })
                        .collect(),
                )
            }
        } else if query.as_cidr {
            ReverseOutput::Cidrs(Vec::new())
        } else {
            ReverseOutput::Ranges(Vec::new())
        };

        let ipv6 = if want_v6 {
            let matches = self
                .v6
                .iter()
                .filter(|e| payload_matches(&self.strings, &e.data, query.field, &q));
            if query.as_cidr {
                let mut cidrs = Vec::new();
                for e in matches {
                    let rem = query.limit.saturating_sub(cidrs.len());
                    if rem == 0 {
                        break;
                    }
                    cidrs.extend(summarize_v6_range(e.start, e.end, rem));
                }
                ReverseOutput::Cidrs(cidrs)
            } else {
                ReverseOutput::Ranges(
                    matches
                        .take(query.limit)
                        .map(|e| IpRange {
                            start: Ipv6Addr::from(e.start).to_string(),
                            end: Ipv6Addr::from(e.end).to_string(),
                        })
                        .collect(),
                )
            }
        } else if query.as_cidr {
            ReverseOutput::Cidrs(Vec::new())
        } else {
            ReverseOutput::Ranges(Vec::new())
        };

        Ok(ReverseResult {
            success: true,
            source_id: self.id.clone(),
            field: query.field,
            query: query.query.clone(),
            ipv4_count: ipv4.len(),
            ipv6_count: ipv6.len(),
            ipv4,
            ipv6,
            latency_us: started.elapsed().as_micros() as u64,
        })
    }
}

fn payload_matches(strings: &[String], p: &CsvPayload, field: ReverseField, q: &str) -> bool {
    match field {
        ReverseField::Country => {
            pool_str(strings, p.country_code)
                .map(|v| v.eq_ignore_ascii_case(q))
                .unwrap_or(false)
                || pool_str(strings, p.country)
                    .map(|v| v.to_lowercase() == q)
                    .unwrap_or(false)
        }
        ReverseField::Asn => {
            let qn = q.trim_start_matches("as");
            pool_str(strings, p.asn)
                .map(|v| v.to_lowercase().trim_start_matches("as") == qn)
                .unwrap_or(false)
        }
        ReverseField::Isp => pool_str(strings, p.isp)
            .map(|v| v.to_lowercase().contains(q))
            .unwrap_or(false),
        ReverseField::State => pool_str(strings, p.region)
            .map(|v| v.to_lowercase().contains(q))
            .unwrap_or(false),
        ReverseField::Timezone => pool_str(strings, p.timezone)
            .map(|v| v.to_lowercase().contains(q))
            .unwrap_or(false),
        ReverseField::City => pool_str(strings, p.city)
            .map(|v| v.to_lowercase().contains(q))
            .unwrap_or(false),
    }
}

fn looks_like_header(cols: &[String]) -> bool {
    cols.first()
        .map(|c| {
            let l = c.trim().to_ascii_lowercase();
            matches!(
                l.as_str(),
                "ip" | "cidr"
                    | "network"
                    | "subnet"
                    | "ip_cidr"
                    | "start"
                    | "start_ip"
                    | "ip_from"
                    | "ip_start"
                    | "from"
            ) || l.contains("ip")
                || l.contains("cidr")
                || l.contains("network")
                || l.contains("start")
        })
        .unwrap_or(false)
}

fn infer_from_header(cols: &[String], cfg: &mut CsvSchema) {
    for (i, raw) in cols.iter().enumerate() {
        let name = raw.trim().to_ascii_lowercase();
        match name.as_str() {
            "cidr" | "network" | "subnet" | "ip_cidr" => cfg.cidr_col = Some(i),
            "start_ip" | "ip_from" | "ip_start" | "from" | "start" => cfg.start_ip_col = Some(i),
            "end_ip" | "ip_to" | "ip_end" | "to" | "end" => cfg.end_ip_col = Some(i),
            "country_code" | "country_iso" | "iso" | "iso_code" | "cc" => {
                cfg.country_code_col = Some(i)
            }
            "country" | "country_name" => cfg.country_col = Some(i),
            "region" | "state" | "stateprov" | "province" => cfg.region_col = Some(i),
            "city" | "city_name" => cfg.city_col = Some(i),
            "lat" | "latitude" => cfg.lat_col = Some(i),
            "lon" | "lng" | "longitude" => cfg.lon_col = Some(i),
            "tz" | "timezone" | "time_zone" => cfg.timezone_col = Some(i),
            "asn" | "as_number" => cfg.asn_col = Some(i),
            "isp" | "org" | "organization" | "as_org" | "as_name" => cfg.isp_col = Some(i),
            _ => {}
        }
    }
}

fn infer_headerless(cols: &[String], cfg: &mut CsvSchema) {
    if cols.is_empty() {
        return;
    }
    if cols[0].contains('/') {
        cfg.cidr_col = Some(0);
        if cols.len() == 2 {
            cfg.country_code_col = Some(1);
        } else if cols.len() >= 3 && cols[1].chars().all(|c| c.is_ascii_digit()) {
            cfg.asn_col = Some(1);
            cfg.isp_col = Some(2);
        } else if cols.len() >= 3 {
            cfg.country_code_col = Some(1);
            cfg.country_col = Some(2);
        }
    } else if cols.len() >= 3 {
        cfg.start_ip_col = Some(0);
        cfg.end_ip_col = Some(1);
        if cols.len() == 3 {
            cfg.country_code_col = Some(2);
        } else if cols.len() == 4 && cols[2].chars().all(|c| c.is_ascii_digit()) {
            cfg.asn_col = Some(2);
            cfg.isp_col = Some(3);
        } else {
            cfg.country_code_col = Some(2);
            if cols.len() > 3 {
                cfg.country_col = Some(3);
            }
        }
    }
}

fn parse_row(
    cols: &[String],
    cfg: &CsvSchema,
    pool: &mut StringPool,
    v4: &mut Vec<V4Entry>,
    v6: &mut Vec<V6Entry>,
) {
    let data = CsvPayload {
        country_code: pool
            .intern(get_opt(cols, cfg.country_code_col).map(|s| s.to_ascii_uppercase())),
        country: pool.intern(get_opt(cols, cfg.country_col)),
        region: pool.intern(get_opt(cols, cfg.region_col)),
        city: pool.intern(get_opt(cols, cfg.city_col)),
        lat: get_opt(cols, cfg.lat_col).and_then(|s| s.parse().ok()),
        lon: get_opt(cols, cfg.lon_col).and_then(|s| s.parse().ok()),
        timezone: pool.intern(get_opt(cols, cfg.timezone_col)),
        asn: pool.intern(get_opt(cols, cfg.asn_col).map(|s| {
            if s.to_ascii_uppercase().starts_with("AS") {
                s.to_ascii_uppercase()
            } else {
                format!("AS{s}")
            }
        })),
        isp: pool.intern(get_opt(cols, cfg.isp_col)),
    };

    if let Some(ci) = cfg.cidr_col {
        if let Some(raw) = cols.get(ci) {
            if let Some((s, e)) = parse_cidr_v4(raw) {
                v4.push(V4Entry {
                    start: s,
                    end: e,
                    max_end: 0,
                    data,
                });
            } else if let Some((s, e)) = parse_cidr_v6(raw) {
                v6.push(V6Entry {
                    start: s,
                    end: e,
                    max_end: 0,
                    data,
                });
            }
        }
        return;
    }

    let (Some(si), Some(ei)) = (cfg.start_ip_col, cfg.end_ip_col) else {
        return;
    };
    let (Some(s_raw), Some(e_raw)) = (cols.get(si), cols.get(ei)) else {
        return;
    };

    if let (Some(s), Some(e)) = (parse_v4_or_int(s_raw), parse_v4_or_int(e_raw)) {
        if s <= e {
            v4.push(V4Entry {
                start: s,
                end: e,
                max_end: 0,
                data,
            });
        }
    } else if let (Ok(s), Ok(e)) = (s_raw.parse::<Ipv6Addr>(), e_raw.parse::<Ipv6Addr>()) {
        let (su, eu) = (u128::from(s), u128::from(e));
        if su <= eu {
            v6.push(V6Entry {
                start: su,
                end: eu,
                max_end: 0,
                data,
            });
        }
    }
}

fn get_opt(cols: &[String], idx: Option<usize>) -> Option<String> {
    let v = cols.get(idx?)?.trim();
    if v.is_empty() || v == "-" {
        None
    } else {
        Some(v.to_string())
    }
}

fn parse_v4_or_int(s: &str) -> Option<u32> {
    let t = s.trim();
    if let Ok(ip) = t.parse::<Ipv4Addr>() {
        return Some(u32::from(ip));
    }
    t.parse::<u32>().ok()
}

fn parse_cidr_v4(raw: &str) -> Option<(u32, u32)> {
    let (ip_str, pfx_str) = raw.trim().split_once('/')?;
    let ip: Ipv4Addr = ip_str.parse().ok()?;
    let pfx: u32 = pfx_str.parse().ok()?;
    if pfx > 32 {
        return None;
    }
    let mask = if pfx == 0 { 0 } else { !0u32 << (32 - pfx) };
    let start = u32::from(ip) & mask;
    let end = start | !mask;
    Some((start, end))
}

fn parse_cidr_v6(raw: &str) -> Option<(u128, u128)> {
    let (ip_str, pfx_str) = raw.trim().split_once('/')?;
    let ip: Ipv6Addr = ip_str.parse().ok()?;
    let pfx: u32 = pfx_str.parse().ok()?;
    if pfx > 128 {
        return None;
    }
    let mask = if pfx == 0 { 0 } else { !0u128 << (128 - pfx) };
    let start = u128::from(ip) & mask;
    let end = start | !mask;
    Some((start, end))
}

fn split_csv_line(line: &str, delim: char) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                cur.push('"');
                chars.next();
            } else {
                in_quotes = !in_quotes;
            }
        } else if c == delim && !in_quotes {
            fields.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    fields.push(cur.trim().to_string());
    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[tokio::test]
    async fn parses_header_cidr_and_headerless_csv() {
        let dir = tempdir().unwrap();
        let p = dir.path().join("sample.csv");
        std::fs::write(
            &p,
            "cidr,country_code,country,asn,isp\n\
             8.8.8.0/24,US,United States,15169,\"Google, LLC\"\n\
             5.200.0.0/16,IR,Iran,58224,TCI\n",
        )
        .unwrap();

        let db = CsvDb::open("csv-1", "Sample CSV", &p, None).unwrap();
        let r = db.lookup("8.8.8.4").await.unwrap();
        assert_eq!(r.country_code.as_deref(), Some("US"));
        assert_eq!(r.asn.as_deref(), Some("AS15169"));
        assert_eq!(r.isp.as_deref(), Some("Google, LLC"));

        let rev = db
            .reverse_lookup(&ReverseQuery {
                field: ReverseField::Country,
                query: "IR".into(),
                ip_version: ReverseIpVersion::V4,
                as_cidr: true,
                limit: 10,
            })
            .unwrap();
        assert_eq!(rev.ipv4, ReverseOutput::Cidrs(vec!["5.200.0.0/16".into()]));

        // Overlapping CIDR picks the most specific range and still matches the outer range
        let p_ov = dir.path().join("overlap.csv");
        std::fs::write(
            &p_ov,
            "cidr,country_code\n\
             1.0.0.0/8,US\n\
             1.1.1.0/24,AU\n",
        )
        .unwrap();
        let db_ov = CsvDb::open("csv-ov", "Overlap", &p_ov, None).unwrap();
        assert_eq!(
            db_ov
                .lookup("1.1.1.5")
                .await
                .unwrap()
                .country_code
                .as_deref(),
            Some("AU")
        );
        assert_eq!(
            db_ov
                .lookup("1.2.3.4")
                .await
                .unwrap()
                .country_code
                .as_deref(),
            Some("US")
        );

        // Headerless sapics-style range CSV
        let p2 = dir.path().join("sapics.csv");
        std::fs::write(&p2, "1.1.1.0,1.1.1.255,AU\n").unwrap();
        let db2 = CsvDb::open("csv-2", "Sapics", &p2, None).unwrap();
        assert_eq!(
            db2.lookup("1.1.1.1").await.unwrap().country_code.as_deref(),
            Some("AU")
        );
    }
}
