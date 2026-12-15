use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

const DC_KEYWORDS: &[&str] = &[
    "amazon",
    "aws",
    "google",
    "microsoft",
    "azure",
    "cloudflare",
    "digitalocean",
    "hetzner",
    "ovh",
    "linode",
    "akamai",
    "vultr",
    "choopa",
    "oracle",
    "alibaba",
    "tencent",
    "contabo",
    "scaleway",
    "leaseweb",
    "cogent",
    "psychz",
    "quadranet",
    "datacamp",
    "m247",
    "cdn77",
    "fastly",
    "fly.io",
    "render",
    "vercel",
    "netlify",
    "heroku",
    "rackspace",
    "upcloud",
    "ionos",
    "hostinger",
    "godaddy",
    "namecheap",
    "bluehost",
    "dreamhost",
    "kamatera",
    "equinix",
    "hosting",
    "datacenter",
    "data center",
    "colocation",
    "server",
    "vps",
    "cloud",
];

/// Parses raw IPs, bracketed IPv6 (`[::1]:443`), `ip:port`, and URLs pointing to IP literals,
/// normalizing IPv4-mapped IPv6 (`::ffff:x.x.x.x`) into pure IPv4.
pub fn normalize_ip(input: &str) -> Option<IpAddr> {
    let mut s = input.trim();
    if s.is_empty() {
        return None;
    }

    if let Some((_, rest)) = s.split_once("://") {
        s = rest;
    }
    if let Some((host, _)) = s.split_once('/') {
        s = host;
    }
    if let Some((host, _)) = s.split_once('?') {
        s = host;
    }

    let candidate = if let Some(inner) = s.strip_prefix('[') {
        inner.split_once(']').map(|(ip, _)| ip).unwrap_or(inner)
    } else if s.matches(':').count() == 1 {
        s.split_once(':').map(|(ip, _)| ip).unwrap_or(s)
    } else {
        s
    };

    let addr: IpAddr = candidate.parse().ok()?;
    Some(match addr {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => IpAddr::V6(v6),
        },
        v4 => v4,
    })
}

pub fn iso_to_flag(iso: &str) -> String {
    let bytes = iso.trim().as_bytes();
    if bytes.len() == 2 && bytes[0].is_ascii_alphabetic() && bytes[1].is_ascii_alphabetic() {
        let a = bytes[0].to_ascii_uppercase() as u32 + 127_397;
        let b = bytes[1].to_ascii_uppercase() as u32 + 127_397;
        if let (Some(c1), Some(c2)) = (char::from_u32(a), char::from_u32(b)) {
            let mut out = String::with_capacity(8);
            out.push(c1);
            out.push(c2);
            return out;
        }
    }
    "🌐".to_string()
}

pub fn is_datacenter_isp(isp: &str) -> bool {
    let lower = isp.to_ascii_lowercase();
    DC_KEYWORDS.iter().any(|kw| lower.contains(kw))
}

/// Converts an inclusive IPv4 range `[start, end]` into minimal CIDR blocks.
pub fn summarize_v4_range(start: u32, end: u32, limit: usize) -> Vec<String> {
    if start > end || limit == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut cur = start;

    while out.len() < limit {
        let tz = if cur == 0 { 32 } else { cur.trailing_zeros() };
        let rem = end - cur;
        let max_bits = if rem == u32::MAX {
            32
        } else {
            (rem + 1).ilog2()
        };
        let step_bits = tz.min(max_bits);
        let prefix = 32 - step_bits;
        out.push(format!("{}/{}", Ipv4Addr::from(cur), prefix));

        if step_bits == 32 {
            break;
        }
        let block_size = 1u32 << step_bits;
        if rem < block_size {
            break;
        }
        cur += block_size;
    }
    out
}

/// Converts an inclusive IPv6 range `[start, end]` into minimal CIDR blocks.
pub fn summarize_v6_range(start: u128, end: u128, limit: usize) -> Vec<String> {
    if start > end || limit == 0 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut cur = start;

    while out.len() < limit {
        let tz = if cur == 0 { 128 } else { cur.trailing_zeros() };
        let rem = end - cur;
        let max_bits = if rem == u128::MAX {
            128
        } else {
            (rem + 1).ilog2()
        };
        let step_bits = tz.min(max_bits);
        let prefix = 128 - step_bits;
        out.push(format!("{}/{}", Ipv6Addr::from(cur), prefix));

        if step_bits == 128 {
            break;
        }
        let block_size = 1u128 << step_bits;
        if rem < block_size {
            break;
        }
        cur += block_size;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_various_ip_inputs() {
        assert_eq!(
            normalize_ip("8.8.8.8:443"),
            Some(IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)))
        );
        assert_eq!(
            normalize_ip("https://[2001:4860:4860::8888]:443/dns-query"),
            Some(IpAddr::V6("2001:4860:4860::8888".parse().unwrap()))
        );
        assert_eq!(
            normalize_ip("::ffff:1.1.1.1"),
            Some(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)))
        );
        assert_eq!(normalize_ip("google.com"), None);
    }

    #[test]
    fn computes_flags_and_datacenter_detection() {
        assert_eq!(iso_to_flag("ir"), "🇮🇷");
        assert_eq!(iso_to_flag("US"), "🇺🇸");
        assert_eq!(iso_to_flag(""), "🌐");
        assert!(is_datacenter_isp("Google LLC"));
        assert!(is_datacenter_isp("Hetzner Online GmbH"));
        assert!(!is_datacenter_isp("Iran Telecommunication Company"));
    }

    #[test]
    fn summarizes_v4_and_v6_cidrs_without_overflow() {
        assert_eq!(
            summarize_v4_range(0, u32::MAX, 10),
            vec!["0.0.0.0/0".to_string()]
        );
        let s = u32::from(Ipv4Addr::new(1, 1, 1, 1));
        let e = u32::from(Ipv4Addr::new(1, 1, 1, 3));
        assert_eq!(
            summarize_v4_range(s, e, 10),
            vec!["1.1.1.1/32".to_string(), "1.1.1.2/31".to_string()]
        );
        assert_eq!(
            summarize_v6_range(0, u128::MAX, 10),
            vec!["::/0".to_string()]
        );
    }
}