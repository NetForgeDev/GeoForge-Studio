use std::collections::HashMap;
use std::fs::File;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};
use std::time::Instant;

use async_trait::async_trait;
use geo_core::{
    is_datacenter_isp, iso_to_flag, normalize_ip, summarize_v4_range, summarize_v6_range, GeoError,
    GeoProvider, GeoRecord, IpRange, IpType, ProviderCapabilities, ProviderKind, ProviderMeta,
    ReverseField, ReverseGeoProvider, ReverseIpVersion, ReverseOutput, ReverseQuery, ReverseResult,
};
use memmap2::Mmap;
use serde::Deserialize;

const HEADER_LEN: usize = 16;

#[derive(Debug, Deserialize)]
struct DictFile {
    #[serde(default)]
    countries: Vec<[String; 4]>,
    #[serde(default)]
    asns: Vec<String>,
    #[serde(default)]
    states: Vec<String>,
}

struct MmapRanges {
    mmap: Mmap,
    count: usize,
    is_v6: bool,
}

impl MmapRanges {
    fn open(path: &Path, is_v6: bool) -> Result<Option<Self>, GeoError> {
        if !path.exists() {
            return Ok(None);
        }
        let file = File::open(path)?;
        // SAFETY: Database files are opened read-only and replaced atomically on updates.
        let mmap = unsafe { Mmap::map(&file)? };
        let expected_magic = if is_v6 { b"GFR6" } else { b"GFR4" };
        if mmap.len() < HEADER_LEN || &mmap[0..4] != expected_magic {
            return Err(GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: format!("invalid header magic (expected {:?})", expected_magic),
            });
        }
        let count = read_u32_le(&mmap, 8) as usize;
        let entry_size = if is_v6 { 16 } else { 4 };
        let required = count
            .checked_mul(entry_size)
            .and_then(|n| HEADER_LEN.checked_add(n))
            .ok_or_else(|| GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: "range table size overflow".into(),
            })?;
        if mmap.len() < required {
            return Err(GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: "truncated range table".into(),
            });
        }
        Ok(Some(Self { mmap, count, is_v6 }))
    }

    #[inline]
    fn start_v4(&self, idx: usize) -> u32 {
        read_u32_le(&self.mmap, HEADER_LEN + idx * 4)
    }

    #[inline]
    fn start_v6(&self, idx: usize) -> u128 {
        let off = HEADER_LEN + idx * 16;
        let hi = read_u64_le(&self.mmap, off);
        let lo = read_u64_le(&self.mmap, off + 8);
        ((hi as u128) << 64) | (lo as u128)
    }

    fn bsearch_v4(&self, target: u32) -> Option<usize> {
        debug_assert!(!self.is_v6);
        if self.count == 0 {
            return None;
        }
        let (mut low, mut high) = (0usize, self.count - 1);
        let mut ans = None;
        while low <= high {
            let mid = low + ((high - low) >> 1);
            if self.start_v4(mid) <= target {
                ans = Some(mid);
                low = mid + 1;
            } else if mid == 0 {
                break;
            } else {
                high = mid - 1;
            }
        }
        ans
    }

    fn bsearch_v6(&self, target: u128) -> Option<usize> {
        debug_assert!(self.is_v6);
        if self.count == 0 {
            return None;
        }
        let (mut low, mut high) = (0usize, self.count - 1);
        let mut ans = None;
        while low <= high {
            let mid = low + ((high - low) >> 1);
            if self.start_v6(mid) <= target {
                ans = Some(mid);
                low = mid + 1;
            } else if mid == 0 {
                break;
            } else {
                high = mid - 1;
            }
        }
        ans
    }
}

struct MmapColumn {
    mmap: Mmap,
    width: usize,
    count: usize,
}

impl MmapColumn {
    fn open(path: &Path) -> Result<Option<Self>, GeoError> {
        if !path.exists() {
            return Ok(None);
        }
        let file = File::open(path)?;
        // SAFETY: Database files are opened read-only and replaced atomically on updates.
        let mmap = unsafe { Mmap::map(&file)? };
        if mmap.len() < HEADER_LEN || &mmap[0..4] != b"GFC3" {
            return Err(GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: "invalid GFC3 column magic".into(),
            });
        }
        let width = read_u32_le(&mmap, 4) as usize;
        let count = read_u32_le(&mmap, 8) as usize;
        if !(1..=4).contains(&width) {
            return Err(GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: format!("unsupported column width {width}"),
            });
        }
        let required = count
            .checked_mul(width)
            .and_then(|n| HEADER_LEN.checked_add(n))
            .ok_or_else(|| GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: "column size overflow".into(),
            })?;
        if mmap.len() < required {
            return Err(GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: "truncated column data".into(),
            });
        }
        Ok(Some(Self { mmap, width, count }))
    }

    #[inline]
    fn get(&self, row_idx: usize) -> usize {
        if row_idx >= self.count {
            return 0;
        }
        let off = HEADER_LEN + row_idx * self.width;
        let b = &self.mmap[off..off + self.width];
        match self.width {
            1 => b[0] as usize,
            2 => u16::from_le_bytes([b[0], b[1]]) as usize,
            3 => (b[0] as usize) | ((b[1] as usize) << 8) | ((b[2] as usize) << 16),
            4 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize,
            _ => 0,
        }
    }
}

struct MmapReverseIndex {
    mmap: Mmap,
    num_ids: usize,
    spans_base: usize,
}

impl MmapReverseIndex {
    fn open(path: &Path) -> Result<Option<Self>, GeoError> {
        if !path.exists() {
            return Ok(None);
        }
        let file = File::open(path)?;
        // SAFETY: Database files are opened read-only and replaced atomically on updates.
        let mmap = unsafe { Mmap::map(&file)? };
        if mmap.len() < HEADER_LEN || &mmap[0..4] != b"GFI3" {
            return Err(GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: "invalid GFI3 reverse index magic".into(),
            });
        }
        let num_ids = read_u32_le(&mmap, 4) as usize;
        let num_spans = read_u32_le(&mmap, 8) as usize;
        let spans_base = num_ids
            .checked_mul(8)
            .and_then(|n| HEADER_LEN.checked_add(n))
            .ok_or_else(|| GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: "reverse index directory size overflow".into(),
            })?;
        let required = num_spans
            .checked_mul(8)
            .and_then(|n| spans_base.checked_add(n))
            .ok_or_else(|| GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: "reverse index spans size overflow".into(),
            })?;
        if mmap.len() < required {
            return Err(GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: "truncated reverse index".into(),
            });
        }
        Ok(Some(Self {
            mmap,
            num_ids,
            spans_base,
        }))
    }

    fn collect_spans(&self, ids: &[usize], mut emit: impl FnMut(usize, usize) -> bool) {
        for &cid in ids {
            if cid == 0 || cid >= self.num_ids {
                continue;
            }
            let dir_off = HEADER_LEN + cid * 8;
            let span_off = read_u32_le(&self.mmap, dir_off) as usize;
            let span_cnt = read_u32_le(&self.mmap, dir_off + 4) as usize;
            for k in 0..span_cnt {
                let Some(s_off) = span_off
                    .checked_add(k)
                    .and_then(|idx| idx.checked_mul(8))
                    .and_then(|n| self.spans_base.checked_add(n))
                else {
                    break;
                };
                if s_off + 8 > self.mmap.len() {
                    break;
                }
                let r0 = read_u32_le(&self.mmap, s_off) as usize;
                let r1 = read_u32_le(&self.mmap, s_off + 4) as usize;
                if !emit(r0, r1) {
                    return;
                }
            }
        }
    }
}

/// Zero-copy memory-mapped reader for GeoForge V3 Columnar directory bundles.
pub struct GeoForgeV3Db {
    id: String,
    name: String,
    dir: PathBuf,
    countries: Vec<[String; 4]>,
    asns: Vec<String>,
    states: Vec<String>,
    cities: Option<Vec<String>>,
    single_tz: HashMap<String, String>,
    build_meta: Option<serde_json::Value>,

    v4_ranges: Option<MmapRanges>,
    v6_ranges: Option<MmapRanges>,
    v4_country: Option<MmapColumn>,
    v6_country: Option<MmapColumn>,
    v4_asn: Option<MmapColumn>,
    v6_asn: Option<MmapColumn>,
    v4_state: Option<MmapColumn>,
    v4_city_ranges: Option<MmapRanges>,
    v6_city_ranges: Option<MmapRanges>,
    v4_city: Option<MmapColumn>,
    v6_city: Option<MmapColumn>,

    v4_country_idx: Option<MmapReverseIndex>,
    v6_country_idx: Option<MmapReverseIndex>,
    v4_asn_idx: Option<MmapReverseIndex>,
    v6_asn_idx: Option<MmapReverseIndex>,
    v4_state_idx: Option<MmapReverseIndex>,
    v4_city_idx: Option<MmapReverseIndex>,
    v6_city_idx: Option<MmapReverseIndex>,
}

impl GeoForgeV3Db {
    pub fn open(
        id: impl Into<String>,
        name: impl Into<String>,
        dir: impl AsRef<Path>,
    ) -> Result<Self, GeoError> {
        let dir = dir.as_ref().to_path_buf();
        if !dir.is_dir() {
            return Err(GeoError::InvalidDatabase {
                path: dir.display().to_string(),
                reason: "database path is not a directory".into(),
            });
        }

        let mut countries = vec![["".into(), "Unknown".into(), "".into(), "".into()]];
        let mut asns = vec!["0\tUnknown".into()];
        let mut states = vec!["||".into()];

        let dict_path = dir.join("dict.json");
        if dict_path.exists() {
            let raw = std::fs::read_to_string(&dict_path)?;
            let parsed: DictFile =
                serde_json::from_str(&raw).map_err(|e| GeoError::Json(e.to_string()))?;
            if !parsed.countries.is_empty() {
                countries = parsed.countries;
            }
            if !parsed.asns.is_empty() {
                asns = parsed.asns;
            }
            if !parsed.states.is_empty() {
                states = parsed.states;
            }
        }

        let cities_path = dir.join("cities.json");
        let cities = if cities_path.exists() {
            let raw = std::fs::read_to_string(&cities_path)?;
            Some(serde_json::from_str(&raw).map_err(|e| GeoError::Json(e.to_string()))?)
        } else {
            None
        };

        let meta_path = dir.join("meta.json");
        let build_meta = if meta_path.exists() {
            std::fs::read_to_string(&meta_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
        } else {
            None
        };

        let single_tz = compute_single_tz(&states);

        let v4_ranges = MmapRanges::open(&dir.join("v4-ranges.bin"), false)?;
        let v6_ranges = MmapRanges::open(&dir.join("v6-ranges.bin"), true)?;
        let v4_city_ranges = MmapRanges::open(&dir.join("v4-city-ranges.bin"), false)?;
        let v6_city_ranges = MmapRanges::open(&dir.join("v6-city-ranges.bin"), true)?;

        if v4_ranges.is_none()
            && v6_ranges.is_none()
            && v4_city_ranges.is_none()
            && v6_city_ranges.is_none()
        {
            return Err(GeoError::InvalidDatabase {
                path: dir.display().to_string(),
                reason: "no GeoForge V3 range files found in directory".into(),
            });
        }

        Ok(Self {
            id: id.into(),
            name: name.into(),
            v4_country: MmapColumn::open(&dir.join("v4-country.bin"))?,
            v6_country: MmapColumn::open(&dir.join("v6-country.bin"))?,
            v4_asn: MmapColumn::open(&dir.join("v4-asn.bin"))?,
            v6_asn: MmapColumn::open(&dir.join("v6-asn.bin"))?,
            v4_state: MmapColumn::open(&dir.join("v4-state.bin"))?,
            v4_city: MmapColumn::open(&dir.join("v4-city.bin"))?,
            v6_city: MmapColumn::open(&dir.join("v6-city.bin"))?,
            v4_country_idx: MmapReverseIndex::open(&dir.join("v4-country.idx.bin"))?,
            v6_country_idx: MmapReverseIndex::open(&dir.join("v6-country.idx.bin"))?,
            v4_asn_idx: MmapReverseIndex::open(&dir.join("v4-asn.idx.bin"))?,
            v6_asn_idx: MmapReverseIndex::open(&dir.join("v6-asn.idx.bin"))?,
            v4_state_idx: MmapReverseIndex::open(&dir.join("v4-state.idx.bin"))?,
            v4_city_idx: MmapReverseIndex::open(&dir.join("v4-city.idx.bin"))?,
            v6_city_idx: MmapReverseIndex::open(&dir.join("v6-city.idx.bin"))?,
            dir,
            countries,
            asns,
            states,
            cities,
            single_tz,
            build_meta,
            v4_ranges,
            v6_ranges,
            v4_city_ranges,
            v6_city_ranges,
        })
    }

    pub fn build_meta(&self) -> Option<&serde_json::Value> {
        self.build_meta.as_ref()
    }

    pub fn lookup_sync(&self, query: &str) -> Result<GeoRecord, GeoError> {
        let started = Instant::now();
        let addr = normalize_ip(query).ok_or_else(|| GeoError::InvalidIp(query.to_string()))?;

        let (ip_type, row_idx, city_row_idx, country_col, asn_col, state_col, city_col) = match addr
        {
            IpAddr::V4(v4) => {
                let target = u32::from(v4);
                (
                    IpType::IPv4,
                    self.v4_ranges.as_ref().and_then(|r| r.bsearch_v4(target)),
                    self.v4_city_ranges
                        .as_ref()
                        .and_then(|r| r.bsearch_v4(target)),
                    self.v4_country.as_ref(),
                    self.v4_asn.as_ref(),
                    self.v4_state.as_ref(),
                    self.v4_city.as_ref(),
                )
            }
            IpAddr::V6(v6) => {
                let target = u128::from(v6);
                (
                    IpType::IPv6,
                    self.v6_ranges.as_ref().and_then(|r| r.bsearch_v6(target)),
                    self.v6_city_ranges
                        .as_ref()
                        .and_then(|r| r.bsearch_v6(target)),
                    self.v6_country.as_ref(),
                    self.v6_asn.as_ref(),
                    None,
                    self.v6_city.as_ref(),
                )
            }
        };

        let c_cid = match (country_col, row_idx) {
            (Some(col), Some(idx)) => col.get(idx),
            _ => 0,
        };
        let a_cid = match (asn_col, row_idx) {
            (Some(col), Some(idx)) => col.get(idx),
            _ => 0,
        };
        let s_cid = match (state_col, row_idx) {
            (Some(col), Some(idx)) => col.get(idx),
            _ => 0,
        };
        let has_city = self.cities.is_some() && city_col.is_some();
        let city_cid = match (has_city, city_col, city_row_idx) {
            (true, Some(col), Some(idx)) => col.get(idx),
            _ => 0,
        };

        if c_cid == 0 && a_cid == 0 && s_cid == 0 && city_cid == 0 {
            return Err(GeoError::NotFound(addr.to_string()));
        }

        let mut rec = GeoRecord::empty_success(
            &self.id,
            addr.to_string(),
            query.trim().to_string(),
            ip_type,
        );
        let mut iso = String::new();

        if country_col.is_some() {
            if let Some(c) = self.countries.get(c_cid).filter(|_| c_cid > 0) {
                iso = c[0].clone();
                rec.country_code = non_empty(&c[0]);
                rec.country = non_empty(&c[1]);
                rec.continent_code = non_empty(&c[2]);
                rec.continent = non_empty(&c[3]);
                rec.flag = Some(iso_to_flag(&iso));
            } else {
                rec.flag = Some("🌐".to_string());
            }
        }

        let mut region = None;
        let mut tz = None;
        if state_col.is_some() {
            if let Some(row) = self.states.get(s_cid).filter(|_| s_cid > 0) {
                let mut parts = row.split('|');
                let _ = parts.next();
                region = parts.next().and_then(non_empty);
                tz = parts.next().and_then(non_empty);
            }
        }

        if has_city {
            if let Some(row) = self
                .cities
                .as_ref()
                .and_then(|c| c.get(city_cid))
                .filter(|_| city_cid > 0)
            {
                let parts: Vec<&str> = row.split('|').collect();
                if country_col.is_none() {
                    if let Some(code) = parts.first().and_then(|s| non_empty(s)) {
                        iso = code.clone();
                        rec.country_code = Some(code);
                        rec.flag = Some(iso_to_flag(&iso));
                    }
                }
                if let Some(r) = parts.get(1).and_then(|s| non_empty(s)) {
                    region = Some(r);
                }
                rec.city = parts.get(2).and_then(|s| non_empty(s));
                rec.latitude = parts.get(3).and_then(|s| s.parse::<f64>().ok());
                rec.longitude = parts.get(4).and_then(|s| s.parse::<f64>().ok());
                if let Some(t) = parts.get(5).and_then(|s| non_empty(s)) {
                    tz = Some(t);
                }
            }
            if country_col.is_none() && rec.flag.is_none() {
                rec.flag = Some("🌐".to_string());
            }
        }

        rec.region = region;
        rec.timezone = tz.or_else(|| self.single_tz.get(&iso).cloned());

        if asn_col.is_some() {
            if let Some(row) = self.asns.get(a_cid).filter(|_| a_cid > 0) {
                let (num, org) = row.split_once('\t').unwrap_or((row.as_str(), ""));
                if !num.is_empty() && num != "0" {
                    rec.asn = Some(format!("AS{num}"));
                }
                if !org.is_empty() && org != "Unknown" {
                    rec.is_datacenter = Some(is_datacenter_isp(org));
                    rec.isp = Some(org.to_string());
                }
            }
        }

        rec.latency_us = Some(started.elapsed().as_micros() as u64);
        Ok(rec)
    }

    fn resolve_reverse_ids(
        &self,
        field: ReverseField,
        q_lower: &str,
    ) -> Result<Vec<usize>, GeoError> {
        let ids = match field {
            ReverseField::Country => self
                .countries
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(_, c)| {
                    c[0].eq_ignore_ascii_case(q_lower) || c[1].to_lowercase() == q_lower
                })
                .map(|(i, _)| i)
                .collect(),
            ReverseField::Asn => {
                let q_num = q_lower.trim_start_matches("as");
                self.asns
                    .iter()
                    .enumerate()
                    .skip(1)
                    .filter(|(_, row)| {
                        row.split_once('\t')
                            .map(|(n, _)| n.eq_ignore_ascii_case(q_num))
                            .unwrap_or(false)
                    })
                    .map(|(i, _)| i)
                    .collect()
            }
            ReverseField::Isp => self
                .asns
                .iter()
                .enumerate()
                .skip(1)
                .filter(|(_, row)| row.to_lowercase().contains(q_lower))
                .map(|(i, _)| i)
                .collect(),
            ReverseField::State | ReverseField::Timezone => {
                let pos = if matches!(field, ReverseField::Timezone) {
                    2
                } else {
                    1
                };
                self.states
                    .iter()
                    .enumerate()
                    .skip(1)
                    .filter(|(_, row)| {
                        row.split('|')
                            .nth(pos)
                            .map(|v| v.to_lowercase().contains(q_lower))
                            .unwrap_or(false)
                    })
                    .map(|(i, _)| i)
                    .collect()
            }
            ReverseField::City => {
                let cities = self.cities.as_ref().ok_or_else(|| {
                    GeoError::Unsupported("cities.json module not installed".into())
                })?;
                cities
                    .iter()
                    .enumerate()
                    .skip(1)
                    .filter(|(_, row)| {
                        row.split('|')
                            .nth(2)
                            .map(|v| v.to_lowercase().contains(q_lower))
                            .unwrap_or(false)
                    })
                    .map(|(i, _)| i)
                    .collect()
            }
        };
        Ok(ids)
    }

    fn read_reverse_v4(
        ranges: Option<&MmapRanges>,
        index: Option<&MmapReverseIndex>,
        ids: &[usize],
        as_cidr: bool,
        limit: usize,
    ) -> ReverseOutput {
        let (Some(ranges), Some(index)) = (ranges, index) else {
            return empty_reverse_output(as_cidr);
        };
        if ids.is_empty() || limit == 0 {
            return empty_reverse_output(as_cidr);
        }

        if as_cidr {
            let mut cidrs = Vec::new();
            index.collect_spans(ids, |r0, r1| {
                if r0 >= ranges.count || r1 >= ranges.count || r0 > r1 {
                    return true;
                }
                let s = ranges.start_v4(r0);
                let e = if r1 + 1 < ranges.count {
                    ranges.start_v4(r1 + 1).saturating_sub(1)
                } else {
                    u32::MAX
                };
                let remaining = limit.saturating_sub(cidrs.len());
                cidrs.extend(summarize_v4_range(s, e, remaining));
                cidrs.len() < limit
            });
            ReverseOutput::Cidrs(cidrs)
        } else {
            let mut out = Vec::new();
            index.collect_spans(ids, |r0, r1| {
                if r0 >= ranges.count || r1 >= ranges.count || r0 > r1 {
                    return true;
                }
                let s = ranges.start_v4(r0);
                let e = if r1 + 1 < ranges.count {
                    ranges.start_v4(r1 + 1).saturating_sub(1)
                } else {
                    u32::MAX
                };
                out.push(IpRange {
                    start: Ipv4Addr::from(s).to_string(),
                    end: Ipv4Addr::from(e).to_string(),
                });
                out.len() < limit
            });
            ReverseOutput::Ranges(out)
        }
    }

    fn read_reverse_v6(
        ranges: Option<&MmapRanges>,
        index: Option<&MmapReverseIndex>,
        ids: &[usize],
        as_cidr: bool,
        limit: usize,
    ) -> ReverseOutput {
        let (Some(ranges), Some(index)) = (ranges, index) else {
            return empty_reverse_output(as_cidr);
        };
        if ids.is_empty() || limit == 0 {
            return empty_reverse_output(as_cidr);
        }

        if as_cidr {
            let mut cidrs = Vec::new();
            index.collect_spans(ids, |r0, r1| {
                if r0 >= ranges.count || r1 >= ranges.count || r0 > r1 {
                    return true;
                }
                let s = ranges.start_v6(r0);
                let e = if r1 + 1 < ranges.count {
                    ranges.start_v6(r1 + 1).saturating_sub(1)
                } else {
                    u128::MAX
                };
                let remaining = limit.saturating_sub(cidrs.len());
                cidrs.extend(summarize_v6_range(s, e, remaining));
                cidrs.len() < limit
            });
            ReverseOutput::Cidrs(cidrs)
        } else {
            let mut out = Vec::new();
            index.collect_spans(ids, |r0, r1| {
                if r0 >= ranges.count || r1 >= ranges.count || r0 > r1 {
                    return true;
                }
                let s = ranges.start_v6(r0);
                let e = if r1 + 1 < ranges.count {
                    ranges.start_v6(r1 + 1).saturating_sub(1)
                } else {
                    u128::MAX
                };
                out.push(IpRange {
                    start: Ipv6Addr::from(s).to_string(),
                    end: Ipv6Addr::from(e).to_string(),
                });
                out.len() < limit
            });
            ReverseOutput::Ranges(out)
        }
    }
}

#[async_trait]
impl GeoProvider for GeoForgeV3Db {
    fn id(&self) -> &str {
        &self.id
    }

    fn metadata(&self) -> ProviderMeta {
        let version = self
            .build_meta
            .as_ref()
            .and_then(|m| m.get("built_at").or_else(|| m.get("version")))
            .and_then(|v| v.as_str())
            .map(ToString::to_string);

        let has_reverse = self.v4_country_idx.is_some()
            || self.v6_country_idx.is_some()
            || self.v4_asn_idx.is_some()
            || self.v6_asn_idx.is_some()
            || self.v4_state_idx.is_some()
            || self.v4_city_idx.is_some()
            || self.v6_city_idx.is_some();

        ProviderMeta {
            id: self.id.clone(),
            name: self.name.clone(),
            kind: ProviderKind::GeoForgeV3,
            capabilities: ProviderCapabilities {
                ipv4: self.v4_ranges.is_some() || self.v4_city_ranges.is_some(),
                ipv6: self.v6_ranges.is_some() || self.v6_city_ranges.is_some(),
                country: self.v4_country.is_some() || self.v6_country.is_some(),
                asn: self.v4_asn.is_some() || self.v6_asn.is_some(),
                state: self.v4_state.is_some(),
                city: self.cities.is_some() && (self.v4_city.is_some() || self.v6_city.is_some()),
                reverse: has_reverse,
                batch: true,
            },
            version,
            location: Some(self.dir.display().to_string()),
        }
    }

    async fn lookup(&self, query: &str) -> Result<GeoRecord, GeoError> {
        self.lookup_sync(query)
    }
}

impl ReverseGeoProvider for GeoForgeV3Db {
    fn reverse_lookup(&self, query: &ReverseQuery) -> Result<ReverseResult, GeoError> {
        let started = Instant::now();
        let q_lower = query.query.trim().to_lowercase();
        let ids = self.resolve_reverse_ids(query.field, &q_lower)?;

        let (v4_rng, v6_rng, v4_idx, v6_idx) = match query.field {
            ReverseField::Country => (
                self.v4_ranges.as_ref(),
                self.v6_ranges.as_ref(),
                self.v4_country_idx.as_ref(),
                self.v6_country_idx.as_ref(),
            ),
            ReverseField::Asn | ReverseField::Isp => (
                self.v4_ranges.as_ref(),
                self.v6_ranges.as_ref(),
                self.v4_asn_idx.as_ref(),
                self.v6_asn_idx.as_ref(),
            ),
            ReverseField::State | ReverseField::Timezone => (
                self.v4_ranges.as_ref(),
                None,
                self.v4_state_idx.as_ref(),
                None,
            ),
            ReverseField::City => (
                self.v4_city_ranges.as_ref(),
                self.v6_city_ranges.as_ref(),
                self.v4_city_idx.as_ref(),
                self.v6_city_idx.as_ref(),
            ),
        };

        let want_v4 = matches!(
            query.ip_version,
            ReverseIpVersion::Both | ReverseIpVersion::V4
        );
        let want_v6 = matches!(
            query.ip_version,
            ReverseIpVersion::Both | ReverseIpVersion::V6
        );

        let ipv4 = if want_v4 {
            Self::read_reverse_v4(v4_rng, v4_idx, &ids, query.as_cidr, query.limit)
        } else {
            empty_reverse_output(query.as_cidr)
        };
        let ipv6 = if want_v6 {
            Self::read_reverse_v6(v6_rng, v6_idx, &ids, query.as_cidr, query.limit)
        } else {
            empty_reverse_output(query.as_cidr)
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

fn empty_reverse_output(as_cidr: bool) -> ReverseOutput {
    if as_cidr {
        ReverseOutput::Cidrs(Vec::new())
    } else {
        ReverseOutput::Ranges(Vec::new())
    }
}

fn compute_single_tz(states: &[String]) -> HashMap<String, String> {
    let mut seen: HashMap<String, Option<String>> = HashMap::new();
    for row in states.iter().skip(1) {
        let mut parts = row.split('|');
        let (Some(iso), Some(_), Some(tz)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        if iso.is_empty() || tz.is_empty() {
            continue;
        }
        seen.entry(iso.to_string())
            .and_modify(|existing| {
                if existing.as_deref() != Some(tz) {
                    *existing = None;
                }
            })
            .or_insert_with(|| Some(tz.to_string()));
    }
    seen.into_iter()
        .filter_map(|(k, v)| v.map(|tz| (k, tz)))
        .collect()
}

#[inline]
fn non_empty(s: &str) -> Option<String> {
    if s.is_empty() {
        None
    } else {
        Some(s.to_string())
    }
}

#[inline]
fn read_u32_le(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

#[inline]
fn read_u64_le(buf: &[u8], off: usize) -> u64 {
    u64::from_le_bytes([
        buf[off],
        buf[off + 1],
        buf[off + 2],
        buf[off + 3],
        buf[off + 4],
        buf[off + 5],
        buf[off + 6],
        buf[off + 7],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::tempdir;

    fn write_header(buf: &mut Vec<u8>, magic: &[u8; 4], a: u32, b: u32, c: u32) {
        buf.extend_from_slice(magic);
        buf.extend_from_slice(&a.to_le_bytes());
        buf.extend_from_slice(&b.to_le_bytes());
        buf.extend_from_slice(&c.to_le_bytes());
    }

    fn write_fixture_db(dir: &Path) {
        std::fs::write(
            dir.join("dict.json"),
            r#"{
                "countries": [
                    ["", "Unknown", "", ""],
                    ["US", "United States", "NA", "North America"],
                    ["IR", "Iran", "AS", "Asia"]
                ],
                "asns": [
                    "0\tUnknown",
                    "15169\tGoogle LLC",
                    "58224\tIran Telecommunication Company"
                ],
                "states": [
                    "||",
                    "US|California|America/Los_Angeles",
                    "IR|Tehran|Asia/Tehran"
                ]
            }"#,
        )
        .unwrap();

        std::fs::write(
            dir.join("cities.json"),
            r#"["", "US|California|Mountain View|37.4056|-122.0775|America/Los_Angeles"]"#,
        )
        .unwrap();

        // v4-ranges.bin: [0.0.0.0, 5.200.0.0, 5.200.1.0, 8.8.8.0, 8.8.9.0]
        let v4_starts = [
            u32::from(Ipv4Addr::new(0, 0, 0, 0)),
            u32::from(Ipv4Addr::new(5, 200, 0, 0)),
            u32::from(Ipv4Addr::new(5, 200, 1, 0)),
            u32::from(Ipv4Addr::new(8, 8, 8, 0)),
            u32::from(Ipv4Addr::new(8, 8, 9, 0)),
        ];
        let mut buf = Vec::new();
        write_header(&mut buf, b"GFR4", 3, v4_starts.len() as u32, 0);
        for s in v4_starts {
            buf.extend_from_slice(&s.to_le_bytes());
        }
        std::fs::write(dir.join("v4-ranges.bin"), &buf).unwrap();

        // v4-country.bin (width 1): [0, 2(IR), 0, 1(US), 0]
        buf.clear();
        write_header(&mut buf, b"GFC3", 1, 5, 0);
        buf.extend_from_slice(&[0u8, 2, 0, 1, 0]);
        std::fs::write(dir.join("v4-country.bin"), &buf).unwrap();

        // v4-asn.bin (width 2): [0, 2(TCI), 0, 1(Google), 0]
        buf.clear();
        write_header(&mut buf, b"GFC3", 2, 5, 0);
        for v in [0u16, 2, 0, 1, 0] {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(dir.join("v4-asn.bin"), &buf).unwrap();

        // v4-state.bin (width 3): [0, 0, 0, 1(CA), 0] — IR has no row state so single_tz fallback applies!
        buf.clear();
        write_header(&mut buf, b"GFC3", 3, 5, 0);
        for v in [0u32, 0, 0, 1, 0] {
            let b = v.to_le_bytes();
            buf.extend_from_slice(&b[0..3]);
        }
        std::fs::write(dir.join("v4-state.bin"), &buf).unwrap();

        // v4-city-ranges.bin & v4-city.bin
        buf.clear();
        write_header(&mut buf, b"GFR4", 3, 2, 0);
        buf.extend_from_slice(&u32::from(Ipv4Addr::new(8, 8, 8, 0)).to_le_bytes());
        buf.extend_from_slice(&u32::from(Ipv4Addr::new(8, 8, 9, 0)).to_le_bytes());
        std::fs::write(dir.join("v4-city-ranges.bin"), &buf).unwrap();

        buf.clear();
        write_header(&mut buf, b"GFC3", 2, 2, 0);
        for v in [1u16, 0] {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(dir.join("v4-city.bin"), &buf).unwrap();

        // v4-country.idx.bin: num_ids = 3 (0: none, 1(US): span (3,3), 2(IR): span (1,1))
        buf.clear();
        write_header(&mut buf, b"GFI3", 3, 2, 0);
        for (off, cnt) in [(0u32, 0u32), (0, 1), (1, 1)] {
            buf.extend_from_slice(&off.to_le_bytes());
            buf.extend_from_slice(&cnt.to_le_bytes());
        }
        for (r0, r1) in [(3u32, 3u32), (1, 1)] {
            buf.extend_from_slice(&r0.to_le_bytes());
            buf.extend_from_slice(&r1.to_le_bytes());
        }
        std::fs::write(dir.join("v4-country.idx.bin"), &buf).unwrap();

        // v6-ranges.bin: [::, 2001:4860:4860::, 2001:4860:4861::]
        let v6_starts: [u128; 3] = [
            0,
            u128::from("2001:4860:4860::".parse::<Ipv6Addr>().unwrap()),
            u128::from("2001:4860:4861::".parse::<Ipv6Addr>().unwrap()),
        ];
        buf.clear();
        write_header(&mut buf, b"GFR6", 3, v6_starts.len() as u32, 0);
        for s in v6_starts {
            let hi = (s >> 64) as u64;
            let lo = s as u64;
            buf.extend_from_slice(&hi.to_le_bytes());
            buf.extend_from_slice(&lo.to_le_bytes());
        }
        let mut f = File::create(dir.join("v6-ranges.bin")).unwrap();
        f.write_all(&buf).unwrap();

        buf.clear();
        write_header(&mut buf, b"GFC3", 1, 3, 0);
        buf.extend_from_slice(&[0u8, 1, 0]);
        std::fs::write(dir.join("v6-country.bin"), &buf).unwrap();

        buf.clear();
        write_header(&mut buf, b"GFC3", 2, 3, 0);
        for v in [0u16, 1, 0] {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        std::fs::write(dir.join("v6-asn.bin"), &buf).unwrap();
    }

    #[tokio::test]
    async fn forward_lookup_ipv4_ipv6_and_mapped() {
        let dir = tempdir().unwrap();
        write_fixture_db(dir.path());
        let db = GeoForgeV3Db::open("gf-test", "GeoForge Test", dir.path()).unwrap();

        let us = db.lookup("::ffff:8.8.8.8").await.unwrap();
        assert_eq!(us.ip.as_deref(), Some("8.8.8.8"));
        assert_eq!(us.country_code.as_deref(), Some("US"));
        assert_eq!(us.city.as_deref(), Some("Mountain View"));
        assert_eq!(us.asn.as_deref(), Some("AS15169"));
        assert_eq!(us.is_datacenter, Some(true));
        assert_eq!(us.flag.as_deref(), Some("🇺🇸"));

        let ir = db.lookup("5.200.0.42").await.unwrap();
        assert_eq!(ir.country_code.as_deref(), Some("IR"));
        assert_eq!(ir.timezone.as_deref(), Some("Asia/Tehran"));
        assert_eq!(ir.is_datacenter, Some(false));

        let v6 = db.lookup("2001:4860:4860::8888").await.unwrap();
        assert_eq!(v6.ip_type, Some(IpType::IPv6));
        assert_eq!(v6.country_code.as_deref(), Some("US"));
        assert_eq!(v6.asn.as_deref(), Some("AS15169"));
    }

    #[test]
    fn reverse_lookup_ranges_and_cidrs() {
        let dir = tempdir().unwrap();
        write_fixture_db(dir.path());
        let db = GeoForgeV3Db::open("gf-test", "GeoForge Test", dir.path()).unwrap();

        let res_cidr = db
            .reverse_lookup(&ReverseQuery {
                field: ReverseField::Country,
                query: "IR".into(),
                ip_version: ReverseIpVersion::V4,
                as_cidr: true,
                limit: 100,
            })
            .unwrap();
        assert_eq!(res_cidr.ipv4_count, 1);
        assert_eq!(
            res_cidr.ipv4,
            ReverseOutput::Cidrs(vec!["5.200.0.0/24".into()])
        );

        let res_range = db
            .reverse_lookup(&ReverseQuery {
                field: ReverseField::Country,
                query: "United States".into(),
                ip_version: ReverseIpVersion::V4,
                as_cidr: false,
                limit: 100,
            })
            .unwrap();
        assert_eq!(
            res_range.ipv4,
            ReverseOutput::Ranges(vec![IpRange {
                start: "8.8.8.0".into(),
                end: "8.8.8.255".into(),
            }])
        );
    }
}
