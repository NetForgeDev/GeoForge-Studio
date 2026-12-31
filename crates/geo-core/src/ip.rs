use std::collections::HashSet;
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

const FILE_EXT_DENYLIST: &[&str] = &[
    "json", "yaml", "yml", "toml", "xml", "html", "htm", "css", "js", "ts", "mjs", "cjs", "svelte",
    "vue", "jsx", "tsx", "rs", "py", "php", "go", "java", "kt", "c", "cpp", "h", "sh", "bat",
    "ps1", "exe", "msi", "dmg", "deb", "rpm", "apk", "appimage", "bin", "mmdb", "csv", "tsv",
    "txt", "log", "md", "zip", "gz", "tar", "7z", "rar", "png", "jpg", "jpeg", "gif", "svg",
    "webp", "ico", "woff", "woff2", "ttf", "otf", "pdf", "mp4", "mp3", "sqlite", "db", "lock",
    "bak", "tmp", "part", "flag", "keystore", "jks",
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
    if let Some((host, _)) = s.split_once('#') {
        s = host;
    }
    if let Some((host, _)) = s.split_once('?') {
        s = host;
    }
    if let Some((host, _)) = s.split_once('/') {
        s = host;
    }
    if let Some((_, host)) = s.rsplit_once('@') {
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

/// Extracts all unique IPv4, IPv6, and domain targets from arbitrary messy text, logs,
/// URLs, proxy links (`vless://`, `trojan://`, `socks5://`), `ip:port`, CIDRs, or defanged IOCs.
pub fn extract_targets_from_text(input: &str) -> Vec<String> {
    let refanged = input
        .replace("[.]", ".")
        .replace("(.)", ".")
        .replace("{.}", ".")
        .replace("[:]", ":")
        .replace("hxxps://", "https://")
        .replace("hxxp://", "http://")
        .replace("HXXPS://", "https://")
        .replace("HXXP://", "http://");

    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for raw_tok in refanged.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\''
                    | '`'
                    | '<'
                    | '>'
                    | '('
                    | ')'
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | ','
                    | ';'
                    | '|'
                    | '='
                    | '&'
                    | '\\'
                    | '،'
                    | '؛'
                    | '؟'
            )
    }) {
        let tok = raw_tok.trim_matches(|c: char| {
            matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '،' | '؛' | '؟')
        });
        if tok.len() < 2 {
            continue;
        }
        if let Some(target) = parse_token_to_target(tok) {
            let key = target.to_ascii_lowercase();
            if seen.insert(key) {
                out.push(target);
            }
        }
    }
    out
}

/// Extracts the first valid IP or domain target from messy single-line input.
pub fn extract_first_target(input: &str) -> Option<String> {
    if let Some(ip) = normalize_ip(input) {
        return Some(ip.to_string());
    }
    extract_targets_from_text(input).into_iter().next()
}

fn parse_token_to_target(tok: &str) -> Option<String> {
    if let Some(ip) = normalize_ip(tok) {
        return Some(ip.to_string());
    }

    let mut s = tok.trim();
    if let Some((_, rest)) = s.split_once("://") {
        s = rest;
    }
    if let Some((before, _)) = s.split_once('#') {
        s = before;
    }
    if let Some((before, _)) = s.split_once('?') {
        s = before;
    }
    if let Some((before, _)) = s.split_once('/') {
        s = before;
    }
    if let Some((_, after_at)) = s.rsplit_once('@') {
        s = after_at;
    }

    if let Some(ip) = normalize_ip(s) {
        return Some(ip.to_string());
    }

    if let Some((left, right)) = s.split_once(':') {
        if !left.contains('.') && !right.is_empty() && !right.chars().all(|c| c.is_ascii_digit()) {
            if let Some(target) = parse_token_to_target(right) {
                return Some(target);
            }
        }
    }

    let host_candidate = if s.matches(':').count() == 1 {
        let (h, p) = s.split_once(':')?;
        if p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty() {
            h
        } else {
            return None;
        }
    } else if s.contains(':') {
        return None;
    } else {
        s
    };

    if let Some(ip) = normalize_ip(host_candidate) {
        return Some(ip.to_string());
    }

    let clean = host_candidate.trim_matches('.').to_ascii_lowercase();
    is_plausible_domain(&clean).then_some(clean)
}

fn is_plausible_domain(host: &str) -> bool {
    if host.len() < 4 || host.len() > 253 || !host.contains('.') {
        return false;
    }
    let labels: Vec<&str> = host.split('.').collect();
    if labels.len() < 2 {
        return false;
    }
    for label in &labels {
        if label.is_empty() || label.len() > 63 || label.starts_with('-') || label.ends_with('-') {
            return false;
        }
        if !label
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return false;
        }
    }
    let tld = *labels.last().unwrap_or(&"");
    if !(2..=24).contains(&tld.len()) || !tld.bytes().all(|b| b.is_ascii_alphabetic()) {
        return false;
    }
    if FILE_EXT_DENYLIST.contains(&tld) {
        return false;
    }
    if labels.iter().all(|l| l.bytes().all(|b| b.is_ascii_digit())) {
        return false;
    }
    true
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

    #[test]
    fn extracts_targets_from_messy_logs_urls_and_proxy_links() {
        let messy = r#"
            سلام سرور اول: vless://uuid-123@185.199.108.153:443?security=reality#ir
            trojan://pass@[2001:4860:4860::8888]:443#google
            client=8.8.8.8:54321, backup=1.1.1.1/24, defanged=9[.]9[.]9[.]9
            hxxps://Api.Cloudflare.com:8443/client/v4?x=1 admin@github.com، [example.org]؛
            ignore: config.json v4-ranges.bin v1.2.0 999.999.1.1
        "#;
        let extracted = extract_targets_from_text(messy);
        assert_eq!(
            extracted,
            vec![
                "185.199.108.153",
                "2001:4860:4860::8888",
                "8.8.8.8",
                "1.1.1.1",
                "9.9.9.9",
                "api.cloudflare.com",
                "github.com",
                "example.org",
            ]
        );
    }
}
