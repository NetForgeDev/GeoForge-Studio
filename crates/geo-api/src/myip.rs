use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::time::Duration;

use geo_core::{normalize_ip, GeoError};
use reqwest::Client;
use serde::Serialize;
use tokio::net::{lookup_host, UdpSocket};
use tokio::time::timeout;

const STUN_MAGIC_COOKIE: u32 = 0x2112_A442;
const STUN_SERVERS: &[(&str, &str)] = &[
    ("stun.cloudflare.com:3478", "STUN (Cloudflare)"),
    ("stun.l.google.com:19302", "STUN (Google)"),
];
const HTTP_ECHO_URLS: &[(&str, &str)] = &[
    ("https://1.1.1.1/cdn-cgi/trace", "Cloudflare Trace"),
    ("https://api64.ipify.org", "ipify"),
    ("https://icanhazip.com", "icanhazip"),
];

#[derive(Debug, Clone, Serialize)]
pub struct DetectedIp {
    pub ip: String,
    pub method: String,
}

/// Detects the machine's public IP using a 3-layer strategy:
/// 1. Local Router UPnP IGD (`GetExternalIPAddress`) — works offline from international internet!
/// 2. RFC 5389 STUN over UDP (20-byte packet, works behind mobile CGNAT)
/// 3. User custom echo URL (optional domestic/self-hosted endpoint) + lightweight HTTP echo endpoints
pub async fn detect_public_ip(
    custom_echo_url: Option<&str>,
    global_proxy: Option<&str>,
    via_proxy: bool,
) -> Result<DetectedIp, GeoError> {
    if via_proxy {
        let proxy = global_proxy
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| GeoError::Provider("No global proxy configured in Settings".into()))?;
        return try_http_echo_all(custom_echo_url, Some(proxy))
            .await
            .ok_or_else(|| {
                GeoError::Provider(
                    "Unable to detect proxy exit IP (check proxy URL and connectivity)".into(),
                )
            });
    }

    // Direct mode (strictly bypasses proxy so user gets their real ISP IP):
    // Layer 1: Direct Router UPnP IGD on LAN (100% local, zero external API needed!)
    if let Some(ip) = try_upnp_external_ip().await {
        return Ok(DetectedIp {
            ip: ip.to_string(),
            method: "Router UPnP (LAN)".into(),
        });
    }

    // Layer 2: User's custom IP echo URL (ideal for domestic / self-hosted endpoint during national internet)
    if let Some(url) = custom_echo_url.filter(|s| !s.trim().is_empty()) {
        if let Some(ip) = try_http_echo(url.trim(), None).await {
            return Ok(DetectedIp {
                ip: ip.to_string(),
                method: "Custom Endpoint".into(),
            });
        }
    }

    // Layer 3: Lightweight RFC 5389 STUN over UDP
    for &(addr, label) in STUN_SERVERS {
        if let Some(ip) = try_stun(addr).await {
            return Ok(DetectedIp {
                ip: ip.to_string(),
                method: label.into(),
            });
        }
    }

    // Layer 4: Direct lightweight HTTP echo fallbacks
    if let Some(found) = try_http_echo_all(None, None).await {
        return Ok(found);
    }

    Err(GeoError::Provider(
        "Unable to detect public IP via Router UPnP, STUN, or HTTP echo endpoints".into(),
    ))
}

async fn try_http_echo_all(custom_url: Option<&str>, proxy: Option<&str>) -> Option<DetectedIp> {
    if let Some(url) = custom_url.filter(|s| !s.trim().is_empty()) {
        if let Some(ip) = try_http_echo(url.trim(), proxy).await {
            return Some(DetectedIp {
                ip: ip.to_string(),
                method: if proxy.is_some() {
                    "Custom Endpoint (Proxy)".into()
                } else {
                    "Custom Endpoint".into()
                },
            });
        }
    }
    for &(url, label) in HTTP_ECHO_URLS {
        if let Some(ip) = try_http_echo(url, proxy).await {
            return Some(DetectedIp {
                ip: ip.to_string(),
                method: if proxy.is_some() {
                    format!("{label} (Proxy)")
                } else {
                    label.into()
                },
            });
        }
    }
    None
}

async fn try_http_echo(url: &str, proxy: Option<&str>) -> Option<IpAddr> {
    let mut builder = Client::builder()
        .timeout(Duration::from_secs(3))
        .user_agent(concat!("GeoForge-Studio/", env!("CARGO_PKG_VERSION")));
    if let Some(p) = proxy.filter(|s| !s.trim().is_empty()) {
        builder = builder.proxy(reqwest::Proxy::all(p.trim()).ok()?);
    } else {
        builder = builder.no_proxy();
    }
    let client = builder.build().ok()?;
    let resp = client.get(url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body = resp.text().await.ok()?;

    // Support Cloudflare `cdn-cgi/trace` (`ip=x.x.x.x`), JSON `{"ip":"..."}`, or plain IP text.
    for line in body.lines() {
        if let Some(val) = line.strip_prefix("ip=") {
            if let Some(ip) = normalize_ip(val).filter(|&a| is_routable_public_ip(a)) {
                return Some(ip);
            }
        }
    }
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) {
        if let Some(ip_s) = json
            .get("ip")
            .or_else(|| json.get("query"))
            .and_then(|v| v.as_str())
        {
            if let Some(ip) = normalize_ip(ip_s).filter(|&a| is_routable_public_ip(a)) {
                return Some(ip);
            }
        }
    }
    normalize_ip(&body).filter(|&a| is_routable_public_ip(a))
}

/// Discovers a local UPnP IGD router via SSDP multicast and queries `GetExternalIPAddress`.
async fn try_upnp_external_ip() -> Option<IpAddr> {
    let sock = UdpSocket::bind("0.0.0.0:0").await.ok()?;
    let service_types = [
        "urn:schemas-upnp-org:service:WANIPConnection:1",
        "urn:schemas-upnp-org:service:WANPPPConnection:1",
    ];

    for st in service_types {
        let req = format!(
            "M-SEARCH * HTTP/1.1\r\n\
             HOST: 239.255.255.250:1900\r\n\
             MAN: \"ssdp:discover\"\r\n\
             MX: 1\r\n\
             ST: {st}\r\n\r\n"
        );
        if sock
            .send_to(req.as_bytes(), "239.255.255.250:1900")
            .await
            .is_err()
        {
            continue;
        }
        let mut buf = [0u8; 2048];
        let Ok(Ok((n, _))) = timeout(Duration::from_millis(800), sock.recv_from(&mut buf)).await
        else {
            continue;
        };
        let text = String::from_utf8_lossy(&buf[..n]);
        let location = text.lines().find_map(|line| {
            let (k, v) = line.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case("location")
                .then(|| v.trim().to_string())
        });
        let Some(desc_url) = location else { continue };

        if let Some(ip) = query_upnp_control_url(&desc_url, st).await {
            if is_routable_public_ip(ip) {
                return Some(ip);
            }
        }
    }
    None
}

async fn query_upnp_control_url(desc_url: &str, service_type: &str) -> Option<IpAddr> {
    let client = Client::builder()
        .timeout(Duration::from_millis(1200))
        .no_proxy()
        .build()
        .ok()?;
    let xml = client.get(desc_url).send().await.ok()?.text().await.ok()?;

    // Locate the matching service block and its <controlURL>
    let st_pos = xml.find(service_type)?;
    let slice = &xml[st_pos..];
    let ctrl_rel = extract_xml_tag(slice, "controlURL")?;

    let control_url = if ctrl_rel.starts_with("http://") || ctrl_rel.starts_with("https://") {
        ctrl_rel
    } else {
        let base = url_origin(desc_url)?;
        if ctrl_rel.starts_with('/') {
            format!("{base}{ctrl_rel}")
        } else {
            format!("{base}/{ctrl_rel}")
        }
    };

    let soap = format!(
        "<?xml version=\"1.0\"?>\
         <s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" \
         s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\">\
         <s:Body><u:GetExternalIPAddress xmlns:u=\"{service_type}\"/></s:Body>\
         </s:Envelope>"
    );

    let resp_xml = client
        .post(&control_url)
        .header("Content-Type", "text/xml; charset=\"utf-8\"")
        .header(
            "SOAPAction",
            format!("\"{service_type}#GetExternalIPAddress\""),
        )
        .body(soap)
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;

    let ip_str = extract_xml_tag(&resp_xml, "NewExternalIPAddress")?;
    normalize_ip(&ip_str)
}

fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
    let mut pos = 0usize;
    while let Some(rel_lt) = xml[pos..].find('<') {
        let tag_start = pos + rel_lt + 1;
        let Some(rel_gt) = xml[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + rel_gt;
        let raw_open = xml[tag_start..tag_end].trim();
        let is_close_or_self =
            raw_open.starts_with('/') || raw_open.starts_with('?') || raw_open.ends_with('/');
        if !is_close_or_self {
            let name = raw_open.split_whitespace().next().unwrap_or("");
            let local = name.rsplit(':').next().unwrap_or(name);
            if local.eq_ignore_ascii_case(tag) {
                let content_start = tag_end + 1;
                let mut search = content_start;
                while let Some(c_rel) = xml[search..].find("</") {
                    let c_start = search + c_rel + 2;
                    let c_gt = xml[c_start..].find('>')?;
                    let c_name = xml[c_start..c_start + c_gt].trim();
                    let c_local = c_name.rsplit(':').next().unwrap_or(c_name);
                    if c_local.eq_ignore_ascii_case(tag) {
                        return Some(xml[content_start..search + c_rel].trim().to_string());
                    }
                    search = c_start + c_gt + 1;
                }
                return None;
            }
        }
        pos = tag_end + 1;
    }
    None
}

fn url_origin(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let host_port = rest.split('/').next()?;
    Some(format!("{scheme}://{host_port}"))
}

/// Sends a minimal 20-byte RFC 5389 STUN Binding Request and parses XOR-MAPPED-ADDRESS / MAPPED-ADDRESS.
async fn try_stun(server: &str) -> Option<IpAddr> {
    let addrs: Vec<std::net::SocketAddr> = timeout(Duration::from_secs(2), lookup_host(server))
        .await
        .ok()?
        .ok()?
        .collect();

    let tx_id: [u8; 12] = [
        0x47, 0x46, 0x53, 0x54, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08,
    ];
    let mut pkt = [0u8; 20];
    pkt[0..2].copy_from_slice(&0x0001u16.to_be_bytes()); // Binding Request
    pkt[4..8].copy_from_slice(&STUN_MAGIC_COOKIE.to_be_bytes());
    pkt[8..20].copy_from_slice(&tx_id);

    for target in addrs {
        let bind_addr = if target.is_ipv6() {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        };
        let Ok(sock) = UdpSocket::bind(bind_addr).await else {
            continue;
        };
        if sock.connect(target).await.is_err() {
            continue;
        }
        if !matches!(
            timeout(Duration::from_secs(2), sock.send(&pkt)).await,
            Ok(Ok(_))
        ) {
            continue;
        }
        let mut buf = [0u8; 512];
        let Ok(Ok(n)) = timeout(Duration::from_secs(2), sock.recv(&mut buf)).await else {
            continue;
        };
        if let Some(ip) =
            parse_stun_response(&buf[..n], &tx_id).filter(|&a| is_routable_public_ip(a))
        {
            return Some(ip);
        }
    }
    None
}

pub fn parse_stun_response(pkt: &[u8], expected_tx: &[u8; 12]) -> Option<IpAddr> {
    if pkt.len() < 20 || &pkt[8..20] != expected_tx {
        return None;
    }
    let msg_len = u16::from_be_bytes([pkt[2], pkt[3]]) as usize;
    let end = (20 + msg_len).min(pkt.len());
    let mut pos = 20usize;

    while pos + 4 <= end {
        let attr_type = u16::from_be_bytes([pkt[pos], pkt[pos + 1]]);
        let attr_len = u16::from_be_bytes([pkt[pos + 2], pkt[pos + 3]]) as usize;
        pos += 4;
        if pos + attr_len > end {
            break;
        }
        let val = &pkt[pos..pos + attr_len];

        // 0x0020 = XOR-MAPPED-ADDRESS, 0x0001 = MAPPED-ADDRESS
        if (attr_type == 0x0020 || attr_type == 0x0001) && val.len() >= 8 {
            let family = val[1];
            let is_xor = attr_type == 0x0020;
            if family == 0x01 && val.len() >= 8 {
                let raw = u32::from_be_bytes([val[4], val[5], val[6], val[7]]);
                let ip = if is_xor { raw ^ STUN_MAGIC_COOKIE } else { raw };
                return Some(IpAddr::V4(Ipv4Addr::from(ip)));
            }
            if family == 0x02 && val.len() >= 20 {
                let mut bytes = [0u8; 16];
                bytes.copy_from_slice(&val[4..20]);
                if is_xor {
                    let cookie = STUN_MAGIC_COOKIE.to_be_bytes();
                    for i in 0..4 {
                        bytes[i] ^= cookie[i];
                    }
                    for i in 0..12 {
                        bytes[4 + i] ^= expected_tx[i];
                    }
                }
                return Some(IpAddr::V6(Ipv6Addr::from(bytes)));
            }
        }
        // STUN attributes are padded to 4-byte boundaries
        pos += (attr_len + 3) & !3;
    }
    None
}

pub fn is_routable_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            let is_cgnat = o[0] == 100 && (o[1] & 0xC0) == 64;
            !v4.is_unspecified()
                && !v4.is_loopback()
                && !v4.is_private()
                && !v4.is_link_local()
                && !v4.is_broadcast()
                && !v4.is_multicast()
                && !v4.is_documentation()
                && !is_cgnat
        }
        IpAddr::V6(v6) => {
            let s0 = v6.segments()[0];
            let is_ula = (s0 & 0xFE00) == 0xFC00;
            let is_ll = (s0 & 0xFFC0) == 0xFE80;
            !v6.is_unspecified() && !v6.is_loopback() && !v6.is_multicast() && !is_ula && !is_ll
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_stun_xor_mapped_ipv4() {
        let tx = [1u8; 12];
        let ip = u32::from(Ipv4Addr::new(203, 0, 113, 42));
        let xored = (ip ^ STUN_MAGIC_COOKIE).to_be_bytes();

        let mut pkt = Vec::new();
        pkt.extend_from_slice(&0x0101u16.to_be_bytes()); // Binding Success
        pkt.extend_from_slice(&12u16.to_be_bytes()); // attr length
        pkt.extend_from_slice(&STUN_MAGIC_COOKIE.to_be_bytes());
        pkt.extend_from_slice(&tx);
        // XOR-MAPPED-ADDRESS (0x0020), len 8
        pkt.extend_from_slice(&0x0020u16.to_be_bytes());
        pkt.extend_from_slice(&8u16.to_be_bytes());
        pkt.extend_from_slice(&[0x00, 0x01, 0x00, 0x00]); // family IPv4 + port
        pkt.extend_from_slice(&xored);

        assert_eq!(
            parse_stun_response(&pkt, &tx),
            Some(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 42)))
        );
        assert!(!is_routable_public_ip(IpAddr::V4(Ipv4Addr::new(
            100, 64, 1, 1
        ))));
        assert!(is_routable_public_ip(IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8))));
    }
}
