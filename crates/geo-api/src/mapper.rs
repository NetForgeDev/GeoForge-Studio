use geo_core::{is_datacenter_isp, iso_to_flag, normalize_ip, GeoRecord, IpType};
use serde_json::Value;

use crate::config::ResponseMapping;

/// Traverses dot/bracket JSON paths like `"country.iso_code"` or `"subdivisions[0].names.en"`.
pub fn extract_path<'a>(root: &'a Value, path: &str) -> Option<&'a Value> {
    let mut cur = root;
    let trimmed = path.trim().trim_start_matches("$.").trim_start_matches('$');
    if trimmed.is_empty() {
        return Some(cur);
    }

    for segment in trimmed.split('.') {
        if segment.is_empty() {
            continue;
        }
        let mut rest = segment;
        if let Some(bracket_pos) = rest.find('[') {
            let key = &rest[..bracket_pos];
            if !key.is_empty() {
                cur = cur.get(key)?;
            }
            rest = &rest[bracket_pos..];
            while let Some(after_open) = rest.strip_prefix('[') {
                let close = after_open.find(']')?;
                let idx: usize = after_open[..close].parse().ok()?;
                cur = cur.as_array()?.get(idx)?;
                rest = &after_open[close + 1..];
            }
        } else {
            cur = cur.get(rest)?;
        }
    }
    Some(cur)
}

fn extract_str(root: &Value, path: &Option<String>) -> Option<String> {
    let val = extract_path(root, path.as_deref()?)?;
    match val {
        Value::String(s) => {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_string())
        }
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn extract_f64(root: &Value, path: &Option<String>) -> Option<f64> {
    let val = extract_path(root, path.as_deref()?)?;
    match val {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

fn extract_bool(root: &Value, path: &Option<String>) -> Option<bool> {
    let val = extract_path(root, path.as_deref()?)?;
    match val {
        Value::Bool(b) => Some(*b),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Some(true),
            "false" | "0" | "no" => Some(false),
            _ => None,
        },
        Value::Number(n) => n.as_i64().map(|v| v != 0),
        _ => None,
    }
}

pub fn map_json_to_record(
    source_id: &str,
    query: &str,
    body: &Value,
    mapping: &ResponseMapping,
    latency_us: u64,
) -> GeoRecord {
    // Evaluate explicit provider success flag when configured
    if let Some(ref sp) = mapping.success_path {
        if let Some(val) = extract_path(body, sp) {
            let ok = if let Some(ref expected) = mapping.success_equals {
                match val {
                    Value::String(s) => s.eq_ignore_ascii_case(expected),
                    Value::Bool(b) => b.to_string().eq_ignore_ascii_case(expected),
                    Value::Number(n) => n.to_string() == *expected,
                    _ => false,
                }
            } else {
                match val {
                    Value::Bool(b) => *b,
                    Value::String(s) => {
                        s.eq_ignore_ascii_case("success") || s.eq_ignore_ascii_case("true")
                    }
                    _ => true,
                }
            };
            if !ok {
                let msg = extract_str(body, &mapping.error_message_path)
                    .unwrap_or_else(|| "API returned unsuccessful response".into());
                let mut fail = GeoRecord::failure(source_id, None, query.to_string(), None, msg);
                fail.latency_us = Some(latency_us);
                return fail;
            }
        }
    }

    let ip_str =
        extract_str(body, &mapping.ip).or_else(|| normalize_ip(query).map(|a| a.to_string()));
    let ip_type = ip_str.as_deref().and_then(normalize_ip).map(|a| match a {
        std::net::IpAddr::V4(_) => IpType::IPv4,
        std::net::IpAddr::V6(_) => IpType::IPv6,
    });

    let mut rec = GeoRecord {
        success: true,
        source_id: source_id.to_string(),
        ip: ip_str,
        query: query.to_string(),
        ip_type,
        continent: extract_str(body, &mapping.continent),
        continent_code: extract_str(body, &mapping.continent_code),
        country: extract_str(body, &mapping.country),
        country_code: extract_str(body, &mapping.country_code).map(|s| s.to_ascii_uppercase()),
        flag: None,
        region: extract_str(body, &mapping.region),
        city: extract_str(body, &mapping.city),
        latitude: extract_f64(body, &mapping.latitude),
        longitude: extract_f64(body, &mapping.longitude),
        timezone: extract_str(body, &mapping.timezone),
        asn: extract_str(body, &mapping.asn),
        isp: extract_str(body, &mapping.isp),
        is_datacenter: extract_bool(body, &mapping.is_datacenter),
        latency_us: Some(latency_us),
        message: None,
    };

    if (rec.latitude.is_none() || rec.longitude.is_none()) && mapping.lat_lon_csv.is_some() {
        if let Some(csv) = extract_str(body, &mapping.lat_lon_csv) {
            if let Some((la, lo)) = csv.split_once(',') {
                rec.latitude = rec.latitude.or_else(|| la.trim().parse().ok());
                rec.longitude = rec.longitude.or_else(|| lo.trim().parse().ok());
            }
        }
    }

    // Split "AS15169 Google LLC" when provider puts ASN and ISP in a single field
    if let (None, Some(ref isp)) = (&rec.asn, &rec.isp) {
        if let Some((first, rest)) = isp.split_once(' ') {
            if first.to_ascii_uppercase().starts_with("AS")
                && first[2..].chars().all(|c| c.is_ascii_digit())
                && !first[2..].is_empty()
            {
                rec.asn = Some(first.to_ascii_uppercase());
                if !rest.trim().is_empty() {
                    rec.isp = Some(rest.trim().to_string());
                }
            }
        }
    }
    if let Some(ref mut asn) = rec.asn {
        if asn.chars().all(|c| c.is_ascii_digit()) {
            *asn = format!("AS{asn}");
        }
    }

    if let Some(ref iso) = rec.country_code {
        rec.flag = Some(iso_to_flag(iso));
    }
    if rec.is_datacenter.is_none() {
        rec.is_datacenter = rec.isp.as_deref().map(is_datacenter_isp);
    }

    rec
}

/// Minimal RFC 4648 Base64 encoder for HTTP Basic Auth (avoids adding an extra dependency).
pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::builtin_presets;

    #[test]
    fn maps_maxmind_ipinfo_and_ipapi_responses() {
        let presets = builtin_presets();

        // ip-api.com
        let ip_api = presets.iter().find(|p| p.id == "ip-api").unwrap();
        let body = serde_json::json!({
            "status": "success",
            "query": "8.8.8.8",
            "country": "United States",
            "countryCode": "US",
            "regionName": "California",
            "city": "Mountain View",
            "lat": 37.4056,
            "lon": -122.0775,
            "timezone": "America/Los_Angeles",
            "isp": "Google LLC",
            "as": "AS15169 Google LLC",
            "hosting": true
        });
        let rec = map_json_to_record("ip-api", "8.8.8.8", &body, &ip_api.mapping, 1200);
        assert!(rec.success);
        assert_eq!(rec.country_code.as_deref(), Some("US"));
        assert_eq!(rec.city.as_deref(), Some("Mountain View"));
        assert_eq!(rec.is_datacenter, Some(true));

        // ipinfo.io (loc CSV + combined org)
        let ipinfo = presets.iter().find(|p| p.id == "ipinfo").unwrap();
        let body2 = serde_json::json!({
            "ip": "1.1.1.1",
            "city": "Sydney",
            "region": "New South Wales",
            "country": "AU",
            "loc": "-33.8688,151.2093",
            "org": "AS13335 Cloudflare, Inc.",
            "timezone": "Australia/Sydney"
        });
        let rec2 = map_json_to_record("ipinfo", "1.1.1.1", &body2, &ipinfo.mapping, 900);
        assert_eq!(rec2.country_code.as_deref(), Some("AU"));
        assert_eq!(rec2.asn.as_deref(), Some("AS13335"));
        assert_eq!(rec2.isp.as_deref(), Some("Cloudflare, Inc."));
        assert_eq!(rec2.latitude, Some(-33.8688));
        assert_eq!(rec2.longitude, Some(151.2093));

        // MaxMind nested array path
        let mm = presets.iter().find(|p| p.id == "maxmind-web").unwrap();
        let body3 = serde_json::json!({
            "country": { "iso_code": "DE", "names": { "en": "Germany" } },
            "subdivisions": [{ "names": { "en": "Hesse" } }],
            "city": { "names": { "en": "Frankfurt" } },
            "traits": { "ip_address": "1.2.3.4", "autonomous_system_number": 24940, "autonomous_system_organization": "Hetzner Online GmbH" }
        });
        let rec3 = map_json_to_record("maxmind-web", "1.2.3.4", &body3, &mm.mapping, 500);
        assert_eq!(rec3.country.as_deref(), Some("Germany"));
        assert_eq!(rec3.region.as_deref(), Some("Hesse"));
        assert_eq!(rec3.asn.as_deref(), Some("AS24940"));
        assert_eq!(rec3.is_datacenter, Some(true));
    }

    #[test]
    fn encodes_base64_correctly() {
        assert_eq!(encode_base64(b"user:pass"), "dXNlcjpwYXNz");
        assert_eq!(encode_base64(b"a"), "YQ==");
        assert_eq!(encode_base64(b"ab"), "YWI=");
    }
}
