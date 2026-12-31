use std::fs::File;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::Instant;

use async_trait::async_trait;
use geo_core::{
    is_datacenter_isp, iso_to_flag, normalize_ip, GeoError, GeoProvider, GeoRecord, IpType,
    ProviderCapabilities, ProviderKind, ProviderMeta,
};
use memmap2::Mmap;

// 1-based column indices per IP2Location DB1..DB26 specification (index 0 unused).
const COUNTRY_POS: [usize; 27] = [
    0, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2,
];
const REGION_POS: [usize; 27] = [
    0, 0, 0, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
];
const CITY_POS: [usize; 27] = [
    0, 0, 0, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4, 4,
];
const ISP_POS: [usize; 27] = [
    0, 0, 3, 0, 5, 0, 7, 5, 7, 0, 8, 0, 9, 0, 9, 0, 9, 0, 9, 7, 9, 0, 9, 7, 9, 9, 9,
];
const LAT_POS: [usize; 27] = [
    0, 0, 0, 0, 0, 5, 5, 0, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5,
];
const LON_POS: [usize; 27] = [
    0, 0, 0, 0, 0, 6, 6, 0, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6,
];
const TZ_POS: [usize; 27] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 8, 0, 8, 7, 8, 0, 8, 8, 8, 7, 8, 8, 8, 8, 8,
];

/// Pure-Rust zero-copy reader for IP2Location `.BIN` files (DB1–DB26, IPv4 & IPv6).
pub struct Ip2LocationDb {
    id: String,
    name: String,
    path: PathBuf,
    mmap: Mmap,
    db_type: usize,
    db_column: usize,
    date_label: String,
    v4_count: usize,
    v4_base: usize,
    v6_count: usize,
    v6_base: usize,
}

impl Ip2LocationDb {
    pub fn open(
        id: impl Into<String>,
        name: impl Into<String>,
        path: impl AsRef<Path>,
    ) -> Result<Self, GeoError> {
        let path = path.as_ref().to_path_buf();
        let file = File::open(&path)?;
        // SAFETY: IP2Location BIN files are opened read-only and swapped atomically on updates.
        let mmap = unsafe { Mmap::map(&file)? };
        if mmap.len() < 64 {
            return Err(GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: "file smaller than 64-byte IP2Location header".into(),
            });
        }

        let db_type = mmap[0] as usize;
        let db_column = mmap[1] as usize;
        if !(1..=26).contains(&db_type) || db_column < 2 {
            return Err(GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: format!("invalid IP2Location header (type={db_type}, cols={db_column})"),
            });
        }

        let year = 2000u16 + mmap[2] as u16;
        let month = mmap[3];
        let day = mmap[4];
        let v4_count = read_u32_le(&mmap, 5) as usize;
        let v4_base = (read_u32_le(&mmap, 9) as usize).saturating_sub(1);
        let v6_count = read_u32_le(&mmap, 13) as usize;
        let v6_base = (read_u32_le(&mmap, 17) as usize).saturating_sub(1);

        let v4_row_len = db_column * 4;
        if v4_count > 0 && v4_base.saturating_add(v4_count.saturating_mul(v4_row_len)) > mmap.len()
        {
            return Err(GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: "truncated IPv4 table".into(),
            });
        }
        let v6_row_len = 16 + (db_column - 1) * 4;
        if v6_count > 0 && v6_base.saturating_add(v6_count.saturating_mul(v6_row_len)) > mmap.len()
        {
            return Err(GeoError::InvalidDatabase {
                path: path.display().to_string(),
                reason: "truncated IPv6 table".into(),
            });
        }

        Ok(Self {
            id: id.into(),
            name: name.into(),
            path,
            mmap,
            db_type,
            db_column,
            date_label: format!("DB{db_type} ({year:04}-{month:02}-{day:02})"),
            v4_count,
            v4_base,
            v6_count,
            v6_base,
        })
    }

    pub fn lookup_sync(&self, query: &str) -> Result<GeoRecord, GeoError> {
        let started = Instant::now();
        let addr = normalize_ip(query).ok_or_else(|| GeoError::InvalidIp(query.to_string()))?;

        let (ip_type, row_off, is_v6) = match addr {
            IpAddr::V4(v4) => {
                let off = self
                    .bsearch_v4(u32::from(v4))
                    .ok_or_else(|| GeoError::NotFound(addr.to_string()))?;
                (IpType::IPv4, off, false)
            }
            IpAddr::V6(v6) => {
                let off = self
                    .bsearch_v6(u128::from(v6))
                    .ok_or_else(|| GeoError::NotFound(addr.to_string()))?;
                (IpType::IPv6, off, true)
            }
        };

        let mut rec = GeoRecord::empty_success(
            &self.id,
            addr.to_string(),
            query.trim().to_string(),
            ip_type,
        );

        if let Some(col_off) = self.field_offset(row_off, COUNTRY_POS[self.db_type], is_v6) {
            let ptr = read_u32_le(&self.mmap, col_off) as usize;
            if let Some(iso) = self.read_str(ptr) {
                if iso.len() == 2 {
                    rec.country = self.read_str(ptr.saturating_add(3));
                }
                rec.flag = Some(iso_to_flag(&iso));
                rec.country_code = Some(iso);
            }
        }
        if let Some(col_off) = self.field_offset(row_off, REGION_POS[self.db_type], is_v6) {
            rec.region = self.read_str(read_u32_le(&self.mmap, col_off) as usize);
        }
        if let Some(col_off) = self.field_offset(row_off, CITY_POS[self.db_type], is_v6) {
            rec.city = self.read_str(read_u32_le(&self.mmap, col_off) as usize);
        }
        if let Some(col_off) = self.field_offset(row_off, LAT_POS[self.db_type], is_v6) {
            let v = read_f32_le(&self.mmap, col_off) as f64;
            if v != 0.0 {
                rec.latitude = Some((v * 10_000.0).round() / 10_000.0);
            }
        }
        if let Some(col_off) = self.field_offset(row_off, LON_POS[self.db_type], is_v6) {
            let v = read_f32_le(&self.mmap, col_off) as f64;
            if v != 0.0 {
                rec.longitude = Some((v * 10_000.0).round() / 10_000.0);
            }
        }
        if let Some(col_off) = self.field_offset(row_off, TZ_POS[self.db_type], is_v6) {
            rec.timezone = self.read_str(read_u32_le(&self.mmap, col_off) as usize);
        }
        if let Some(col_off) = self.field_offset(row_off, ISP_POS[self.db_type], is_v6) {
            rec.isp = self.read_str(read_u32_le(&self.mmap, col_off) as usize);
            if let Some(ref isp) = rec.isp {
                rec.is_datacenter = Some(is_datacenter_isp(isp));
            }
        }

        if rec.country_code.is_none() && rec.isp.is_none() && rec.city.is_none() {
            return Err(GeoError::NotFound(addr.to_string()));
        }

        rec.latency_us = Some(started.elapsed().as_micros() as u64);
        Ok(rec)
    }

    fn field_offset(&self, row_off: usize, pos: usize, is_v6: bool) -> Option<usize> {
        if pos < 2 || pos > self.db_column {
            return None;
        }
        let off = if is_v6 {
            row_off + 16 + (pos - 2) * 4
        } else {
            row_off + (pos - 1) * 4
        };
        (off + 4 <= self.mmap.len()).then_some(off)
    }

    fn read_str(&self, offset: usize) -> Option<String> {
        if offset >= self.mmap.len() {
            return None;
        }
        let len = self.mmap[offset] as usize;
        let end = offset.checked_add(1)?.checked_add(len)?;
        if end > self.mmap.len() {
            return None;
        }
        let s = std::str::from_utf8(&self.mmap[offset + 1..end])
            .ok()?
            .trim();
        if s.is_empty() || s == "-" {
            None
        } else {
            Some(s.to_string())
        }
    }

    fn bsearch_v4(&self, target: u32) -> Option<usize> {
        if self.v4_count == 0 {
            return None;
        }
        let row_len = self.db_column * 4;
        let (mut low, mut high) = (0usize, self.v4_count - 1);
        while low <= high {
            let mid = low + ((high - low) >> 1);
            let off = self.v4_base + mid * row_len;
            let from = read_u32_le(&self.mmap, off);
            let to = if mid + 1 < self.v4_count {
                read_u32_le(&self.mmap, off + row_len)
            } else {
                u32::MAX
            };
            if target < from {
                if mid == 0 {
                    break;
                }
                high = mid - 1;
            } else if target >= to && mid + 1 < self.v4_count {
                low = mid + 1;
            } else {
                return Some(off);
            }
        }
        None
    }

    fn bsearch_v6(&self, target: u128) -> Option<usize> {
        if self.v6_count == 0 {
            return None;
        }
        let row_len = 16 + (self.db_column - 1) * 4;
        let (mut low, mut high) = (0usize, self.v6_count - 1);
        while low <= high {
            let mid = low + ((high - low) >> 1);
            let off = self.v6_base + mid * row_len;
            let from = read_u128_le(&self.mmap, off);
            let to = if mid + 1 < self.v6_count {
                read_u128_le(&self.mmap, off + row_len)
            } else {
                u128::MAX
            };
            if target < from {
                if mid == 0 {
                    break;
                }
                high = mid - 1;
            } else if target >= to && mid + 1 < self.v6_count {
                low = mid + 1;
            } else {
                return Some(off);
            }
        }
        None
    }
}

#[async_trait]
impl GeoProvider for Ip2LocationDb {
    fn id(&self) -> &str {
        &self.id
    }

    fn metadata(&self) -> ProviderMeta {
        ProviderMeta {
            id: self.id.clone(),
            name: self.name.clone(),
            kind: ProviderKind::Ip2LocationBin,
            capabilities: ProviderCapabilities {
                ipv4: self.v4_count > 0,
                ipv6: self.v6_count > 0,
                country: COUNTRY_POS[self.db_type] > 0,
                asn: ISP_POS[self.db_type] > 0,
                state: REGION_POS[self.db_type] > 0,
                city: CITY_POS[self.db_type] > 0,
                reverse: false,
                batch: true,
            },
            version: Some(self.date_label.clone()),
            location: Some(self.path.display().to_string()),
        }
    }

    async fn lookup(&self, query: &str) -> Result<GeoRecord, GeoError> {
        self.lookup_sync(query)
    }
}

#[inline]
fn read_u32_le(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

#[inline]
fn read_f32_le(buf: &[u8], off: usize) -> f32 {
    f32::from_le_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]])
}

#[inline]
fn read_u128_le(buf: &[u8], off: usize) -> u128 {
    let mut arr = [0u8; 16];
    arr.copy_from_slice(&buf[off..off + 16]);
    u128::from_le_bytes(arr)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;
    use tempfile::tempdir;

    #[tokio::test]
    async fn reads_synthetic_ip2location_db6() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("IP2LOCATION-LITE-DB6.BIN");

        // Build DB6 (cols=7: ip_from, country, region, city, lat, lon, isp)
        let mut buf = vec![0u8; 64];
        let v4_base_1 = 65u32; // offset 64
        buf[0] = 6; // DB6
        buf[1] = 7; // 7 columns
        buf[2] = 26;
        buf[3] = 12;
        buf[4] = 15;
        buf[5..9].copy_from_slice(&2u32.to_le_bytes()); // 2 rows
        buf[9..13].copy_from_slice(&v4_base_1.to_le_bytes());

        // 2 rows * 7 * 4 = 56 bytes -> string pool starts at 64 + 56 = 120
        let pool_start = 120u32;
        let mut pool = Vec::new();
        let mut push_str = |s: &str| -> u32 {
            let off = pool_start + pool.len() as u32;
            pool.push(s.len() as u8);
            pool.extend_from_slice(s.as_bytes());
            off
        };

        let dash = push_str("-");
        let country_ptr = push_str("US");
        let _ = push_str("United States"); // immediately at country_ptr + 3
        let region_ptr = push_str("California");
        let city_ptr = push_str("Mountain View");
        let isp_ptr = push_str("Google LLC");

        // Row 0: 0.0.0.0 -> "-"
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&dash.to_le_bytes());
        buf.extend_from_slice(&dash.to_le_bytes());
        buf.extend_from_slice(&dash.to_le_bytes());
        buf.extend_from_slice(&0.0f32.to_le_bytes());
        buf.extend_from_slice(&0.0f32.to_le_bytes());
        buf.extend_from_slice(&dash.to_le_bytes());

        // Row 1: 8.8.8.0 -> Google US
        buf.extend_from_slice(&u32::from(Ipv4Addr::new(8, 8, 8, 0)).to_le_bytes());
        buf.extend_from_slice(&country_ptr.to_le_bytes());
        buf.extend_from_slice(&region_ptr.to_le_bytes());
        buf.extend_from_slice(&city_ptr.to_le_bytes());
        buf.extend_from_slice(&37.4056f32.to_le_bytes());
        buf.extend_from_slice(&(-122.0775f32).to_le_bytes());
        buf.extend_from_slice(&isp_ptr.to_le_bytes());

        buf.extend_from_slice(&pool);
        std::fs::write(&path, &buf).unwrap();

        let db = Ip2LocationDb::open("ip2loc-test", "IP2Location Test", &path).unwrap();
        let rec = db.lookup("8.8.8.8").await.unwrap();
        assert_eq!(rec.country_code.as_deref(), Some("US"));
        assert_eq!(rec.country.as_deref(), Some("United States"));
        assert_eq!(rec.region.as_deref(), Some("California"));
        assert_eq!(rec.city.as_deref(), Some("Mountain View"));
        assert_eq!(rec.isp.as_deref(), Some("Google LLC"));
        assert_eq!(rec.is_datacenter, Some(true));
    }
}
