use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use geo_core::{normalize_ip, GeoError};
use reqwest::Client;
use rustls_pki_types::ServerName;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{lookup_host, TcpStream, UdpSocket};
use tokio::time::timeout;
use tokio_rustls::TlsConnector;

const DEFAULT_DOH_URL: &str = "https://cloudflare-dns.com/dns-query";
const QTYPE_A: u16 = 1;
const QTYPE_AAAA: u16 = 28;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DnsProtocol {
    System,
    Udp,
    Tcp,
    Dot,
    #[default]
    Doh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DnsIpPreference {
    #[default]
    V4First,
    V6First,
    V4Only,
    V6Only,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DnsConfig {
    #[serde(default)]
    pub protocol: DnsProtocol,
    #[serde(default = "default_dns_server")]
    pub server: String,
    #[serde(default)]
    pub tls_server_name: Option<String>,
    #[serde(default = "default_true")]
    pub use_proxy: bool,
    #[serde(default)]
    pub ip_preference: DnsIpPreference,
    #[serde(default = "default_dns_timeout_ms")]
    pub timeout_ms: u64,
}

fn default_dns_server() -> String {
    DEFAULT_DOH_URL.to_string()
}

fn default_true() -> bool {
    true
}

fn default_dns_timeout_ms() -> u64 {
    5000
}

impl Default for DnsConfig {
    fn default() -> Self {
        Self {
            protocol: DnsProtocol::Doh,
            server: default_dns_server(),
            tls_server_name: None,
            use_proxy: true,
            ip_preference: DnsIpPreference::V4First,
            timeout_ms: default_dns_timeout_ms(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct DohJsonResponse {
    #[serde(rename = "Answer", default)]
    answer: Vec<DohJsonAnswer>,
}

#[derive(Debug, Deserialize)]
struct DohJsonAnswer {
    #[serde(rename = "type")]
    rr_type: u16,
    data: String,
}

/// Multi-protocol DNS resolver supporting System Direct, UDP (53), TCP (53), DoT (853), and DoH (RFC 8484 + JSON).
pub struct DnsResolver {
    config: DnsConfig,
    http_client: Option<Client>,
}

impl DnsResolver {
    pub fn new(config: DnsConfig, global_proxy: Option<&str>) -> Result<Self, GeoError> {
        let http_client = if config.protocol == DnsProtocol::Doh {
            let mut builder = Client::builder()
                .timeout(Duration::from_millis(config.timeout_ms.max(500)))
                .user_agent(concat!("GeoForge-Studio/", env!("CARGO_PKG_VERSION")));
            if config.use_proxy {
                if let Some(p) = global_proxy.filter(|s| !s.trim().is_empty()) {
                    let prx = reqwest::Proxy::all(p.trim())
                        .map_err(|e| GeoError::Provider(format!("invalid DNS proxy: {e}")))?;
                    builder = builder.proxy(prx);
                }
            }
            Some(
                builder
                    .build()
                    .map_err(|e| GeoError::Provider(e.to_string()))?,
            )
        } else {
            None
        };

        Ok(Self {
            config,
            http_client,
        })
    }

    pub async fn resolve_to_ip(&self, input: &str) -> Result<IpAddr, GeoError> {
        if let Some(ip) = normalize_ip(input) {
            return Ok(ip);
        }
        let host = extract_hostname(input)
            .ok_or_else(|| GeoError::InvalidIp(format!("invalid IP or hostname: {input}")))?;

        if self.config.protocol == DnsProtocol::System {
            return self.resolve_system(&host).await;
        }

        let qtypes: &[u16] = match self.config.ip_preference {
            DnsIpPreference::V4First => &[QTYPE_A, QTYPE_AAAA],
            DnsIpPreference::V6First => &[QTYPE_AAAA, QTYPE_A],
            DnsIpPreference::V4Only => &[QTYPE_A],
            DnsIpPreference::V6Only => &[QTYPE_AAAA],
        };

        let mut last_err = None;
        for &qt in qtypes {
            match self.query_protocol(&host, qt).await {
                Ok(ips) if !ips.is_empty() => return Ok(ips[0]),
                Ok(_) => {}
                Err(e) => last_err = Some(e),
            }
        }

        if let Some(err) = last_err {
            Err(err)
        } else {
            Err(GeoError::NotFound(format!(
                "DNS resolution returned no matching A/AAAA record for {host}"
            )))
        }
    }

    async fn resolve_system(&self, host: &str) -> Result<IpAddr, GeoError> {
        let dur = Duration::from_millis(self.config.timeout_ms.max(500));
        let addrs: Vec<IpAddr> = timeout(dur, lookup_host((host, 0)))
            .await
            .map_err(|_| GeoError::Provider("system DNS lookup timed out".into()))?
            .map_err(|e| GeoError::Provider(format!("system DNS error: {e}")))?
            .map(|sa| sa.ip())
            .collect();

        pick_preferred_ip(&addrs, self.config.ip_preference).ok_or_else(|| {
            GeoError::NotFound(format!("system DNS returned no matching IP for {host}"))
        })
    }

    async fn query_protocol(&self, host: &str, qtype: u16) -> Result<Vec<IpAddr>, GeoError> {
        match self.config.protocol {
            DnsProtocol::System => Ok(vec![self.resolve_system(host).await?]),
            DnsProtocol::Udp => self.query_udp(host, qtype).await,
            DnsProtocol::Tcp => self.query_tcp(host, qtype).await,
            DnsProtocol::Dot => self.query_dot(host, qtype).await,
            DnsProtocol::Doh => self.query_doh(host, qtype).await,
        }
    }

    async fn query_udp(&self, host: &str, qtype: u16) -> Result<Vec<IpAddr>, GeoError> {
        let (srv_host, port) = parse_host_port(&self.config.server, 53)?;
        let target = resolve_server_addr(&srv_host, port).await?;
        let bind_addr = if target.is_ipv6() {
            "[::]:0"
        } else {
            "0.0.0.0:0"
        };

        let dur = Duration::from_millis(self.config.timeout_ms.max(500));
        let tx_id = next_tx_id();
        let pkt = build_dns_query(host, qtype, tx_id)?;
        let socket = UdpSocket::bind(bind_addr).await?;
        socket.connect(target).await?;

        timeout(dur, socket.send(&pkt))
            .await
            .map_err(|_| GeoError::Provider("UDP DNS send timed out".into()))??;

        let mut buf = [0u8; 4096];
        let n = timeout(dur, socket.recv(&mut buf))
            .await
            .map_err(|_| GeoError::Provider("UDP DNS receive timed out".into()))??;

        parse_dns_response_checked(&buf[..n], qtype, Some(tx_id))
    }

    async fn query_tcp(&self, host: &str, qtype: u16) -> Result<Vec<IpAddr>, GeoError> {
        let (srv_host, port) = parse_host_port(&self.config.server, 53)?;
        let target = resolve_server_addr(&srv_host, port).await?;
        let dur = Duration::from_millis(self.config.timeout_ms.max(500));
        let tx_id = next_tx_id();
        let pkt = build_dns_query(host, qtype, tx_id)?;

        let mut stream = timeout(dur, TcpStream::connect(target))
            .await
            .map_err(|_| GeoError::Provider("TCP DNS connect timed out".into()))??;

        let resp = timeout(dur, exchange_framed_dns(&mut stream, &pkt))
            .await
            .map_err(|_| GeoError::Provider("TCP DNS exchange timed out".into()))??;
        parse_dns_response_checked(&resp, qtype, Some(tx_id))
    }

    async fn query_dot(&self, host: &str, qtype: u16) -> Result<Vec<IpAddr>, GeoError> {
        let (srv_host, port) = parse_host_port(&self.config.server, 853)?;
        let target = resolve_server_addr(&srv_host, port).await?;
        let dur = Duration::from_millis(self.config.timeout_ms.max(500));
        let tx_id = next_tx_id();
        let pkt = build_dns_query(host, qtype, tx_id)?;

        let tls_cfg = cached_dot_tls_config()?;
        let sni = self
            .config
            .tls_server_name
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&srv_host);
        let server_name = ServerName::try_from(sni.trim().to_string())
            .map_err(|_| GeoError::Provider(format!("invalid DoT TLS server name: {sni}")))?;

        let tcp = timeout(dur, TcpStream::connect(target))
            .await
            .map_err(|_| GeoError::Provider("DoT TCP connect timed out".into()))??;

        let connector = TlsConnector::from(tls_cfg);
        let mut tls_stream = timeout(dur, connector.connect(server_name, tcp))
            .await
            .map_err(|_| GeoError::Provider("DoT TLS handshake timed out".into()))?
            .map_err(|e| GeoError::Provider(format!("DoT TLS handshake failed: {e}")))?;

        let resp = timeout(dur, exchange_framed_dns(&mut tls_stream, &pkt))
            .await
            .map_err(|_| GeoError::Provider("DoT DNS exchange timed out".into()))??;
        parse_dns_response_checked(&resp, qtype, Some(tx_id))
    }

    async fn query_doh(&self, host: &str, qtype: u16) -> Result<Vec<IpAddr>, GeoError> {
        let client = self
            .http_client
            .as_ref()
            .ok_or_else(|| GeoError::Provider("DoH HTTP client not initialized".into()))?;
        let endpoint = if self.config.server.trim().is_empty() {
            DEFAULT_DOH_URL
        } else {
            self.config.server.trim()
        };

        // Use JSON API for Google-style `/resolve` endpoints; standard RFC 8484 wire format elsewhere.
        if is_doh_json_endpoint(endpoint) {
            let rr = if qtype == QTYPE_AAAA { "AAAA" } else { "A" };
            let resp = client
                .get(endpoint)
                .header("Accept", "application/dns-json")
                .query(&[("name", host), ("type", rr)])
                .send()
                .await
                .map_err(|e| GeoError::Provider(format!("DoH request failed: {e}")))?;
            if !resp.status().is_success() {
                return Err(GeoError::Provider(format!(
                    "DoH server returned HTTP {}",
                    resp.status().as_u16()
                )));
            }
            let body: DohJsonResponse = resp
                .json()
                .await
                .map_err(|e| GeoError::Provider(format!("invalid DoH JSON: {e}")))?;
            let ips = body
                .answer
                .into_iter()
                .filter(|a| a.rr_type == qtype)
                .filter_map(|a| normalize_ip(&a.data))
                .collect();
            return Ok(ips);
        }

        let pkt = build_dns_query(host, qtype, 0)?;
        let resp = client
            .post(endpoint)
            .header("Content-Type", "application/dns-message")
            .header("Accept", "application/dns-message")
            .body(pkt)
            .send()
            .await
            .map_err(|e| GeoError::Provider(format!("DoH request failed: {e}")))?;
        if !resp.status().is_success() {
            return Err(GeoError::Provider(format!(
                "DoH server returned HTTP {}",
                resp.status().as_u16()
            )));
        }
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| GeoError::Provider(format!("DoH read failed: {e}")))?;
        parse_dns_response_checked(&bytes, qtype, Some(0))
    }
}

async fn exchange_framed_dns<S>(stream: &mut S, pkt: &[u8]) -> Result<Vec<u8>, GeoError>
where
    S: AsyncReadExt + AsyncWriteExt + Unpin,
{
    let len_prefix = (pkt.len() as u16).to_be_bytes();
    stream.write_all(&len_prefix).await?;
    stream.write_all(pkt).await?;
    stream.flush().await?;

    let mut resp_len_buf = [0u8; 2];
    stream.read_exact(&mut resp_len_buf).await?;
    let resp_len = u16::from_be_bytes(resp_len_buf) as usize;
    let mut resp = vec![0u8; resp_len];
    stream.read_exact(&mut resp).await?;
    Ok(resp)
}

fn cached_dot_tls_config() -> Result<Arc<rustls::ClientConfig>, GeoError> {
    static CONFIG: OnceLock<Result<Arc<rustls::ClientConfig>, String>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let mut root_store = rustls::RootCertStore::empty();
            root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
            // Intentionally use ring to avoid CMake/NASM build friction on Windows MSVC & Android NDK.
            #[allow(deprecated)]
            let crypto = Arc::new(rustls::crypto::ring::default_provider());
            rustls::ClientConfig::builder_with_provider(crypto)
                .with_safe_default_protocol_versions()
                .map_err(|e| e.to_string())
                .map(|b| Arc::new(b.with_root_certificates(root_store).with_no_client_auth()))
        })
        .clone()
        .map_err(GeoError::Provider)
}

fn is_doh_json_endpoint(endpoint: &str) -> bool {
    let no_frag = endpoint.split('#').next().unwrap_or(endpoint);
    let no_query = no_frag.split('?').next().unwrap_or(no_frag);
    no_query.trim_end_matches('/').ends_with("/resolve")
}

async fn resolve_server_addr(host: &str, port: u16) -> Result<SocketAddr, GeoError> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(SocketAddr::new(ip, port));
    }
    lookup_host((host, port))
        .await
        .map_err(|e| GeoError::Provider(format!("failed to resolve DNS server '{host}': {e}")))?
        .next()
        .ok_or_else(|| GeoError::Provider(format!("DNS server '{host}' resolved to no address")))
}

fn parse_host_port(raw: &str, default_port: u16) -> Result<(String, u16), GeoError> {
    let mut s = raw.trim();
    for prefix in ["tls://", "udp://", "tcp://", "https://", "http://"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
        }
    }
    if let Some((before_slash, _)) = s.split_once('/') {
        s = before_slash;
    }
    if s.is_empty() {
        return Err(GeoError::Provider("DNS server address is empty".into()));
    }
    if let Some(inner) = s.strip_prefix('[') {
        if let Some((ip, rest)) = inner.split_once(']') {
            let port = rest
                .strip_prefix(':')
                .and_then(|p| p.parse::<u16>().ok())
                .unwrap_or(default_port);
            return Ok((ip.to_string(), port));
        }
    }
    if s.matches(':').count() == 1 {
        if let Some((host, p)) = s.split_once(':') {
            if let Ok(port) = p.parse::<u16>() {
                return Ok((host.to_string(), port));
            }
        }
    }
    Ok((s.to_string(), default_port))
}

fn pick_preferred_ip(addrs: &[IpAddr], pref: DnsIpPreference) -> Option<IpAddr> {
    let v4 = addrs.iter().copied().find(IpAddr::is_ipv4);
    let v6 = addrs.iter().copied().find(IpAddr::is_ipv6);
    match pref {
        DnsIpPreference::V4First => v4.or(v6),
        DnsIpPreference::V6First => v6.or(v4),
        DnsIpPreference::V4Only => v4,
        DnsIpPreference::V6Only => v6,
    }
}

fn next_tx_id() -> u16 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| (d.subsec_nanos() & 0xFFFF) as u16)
        .unwrap_or(0x1337)
}

/// Builds a minimal RFC 1035 DNS query packet with Recursion Desired (RD=1).
pub fn build_dns_query(host: &str, qtype: u16, tx_id: u16) -> Result<Vec<u8>, GeoError> {
    let mut pkt = Vec::with_capacity(64);
    pkt.extend_from_slice(&tx_id.to_be_bytes());
    pkt.extend_from_slice(&0x0100u16.to_be_bytes()); // standard query, RD=1
    pkt.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT=1
    pkt.extend_from_slice(&[0, 0, 0, 0, 0, 0]); // AN/NS/AR = 0

    for label in host.trim_matches('.').split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            return Err(GeoError::InvalidIp(format!(
                "invalid DNS label in '{host}'"
            )));
        }
        pkt.push(bytes.len() as u8);
        pkt.extend_from_slice(bytes);
    }
    pkt.push(0); // root label
    pkt.extend_from_slice(&qtype.to_be_bytes());
    pkt.extend_from_slice(&1u16.to_be_bytes()); // QCLASS=IN
    Ok(pkt)
}

/// Parses A / AAAA answer records from an RFC 1035 DNS response packet.
pub fn parse_dns_response(pkt: &[u8], expected_qtype: u16) -> Result<Vec<IpAddr>, GeoError> {
    parse_dns_response_checked(pkt, expected_qtype, None)
}

/// Parses A / AAAA records while optionally verifying the DNS transaction ID.
pub fn parse_dns_response_checked(
    pkt: &[u8],
    expected_qtype: u16,
    expected_tx_id: Option<u16>,
) -> Result<Vec<IpAddr>, GeoError> {
    if pkt.len() < 12 {
        return Err(GeoError::Provider("truncated DNS response header".into()));
    }
    if let Some(tx) = expected_tx_id {
        let got_tx = u16::from_be_bytes([pkt[0], pkt[1]]);
        if got_tx != tx {
            return Err(GeoError::Provider(format!(
                "DNS transaction ID mismatch (expected {tx:#06x}, got {got_tx:#06x})"
            )));
        }
    }
    let rcode = pkt[3] & 0x0F;
    if rcode != 0 {
        return Err(GeoError::NotFound(format!(
            "DNS server returned RCODE {rcode}"
        )));
    }
    let qdcount = u16::from_be_bytes([pkt[4], pkt[5]]) as usize;
    let ancount = u16::from_be_bytes([pkt[6], pkt[7]]) as usize;

    let mut pos = 12usize;
    for _ in 0..qdcount {
        pos = skip_dns_name(pkt, pos)?;
        pos = pos
            .checked_add(4)
            .filter(|&p| p <= pkt.len())
            .ok_or_else(|| GeoError::Provider("truncated DNS question".into()))?;
    }

    let mut ips = Vec::new();
    for _ in 0..ancount {
        pos = skip_dns_name(pkt, pos)?;
        if pos + 10 > pkt.len() {
            break;
        }
        let rtype = u16::from_be_bytes([pkt[pos], pkt[pos + 1]]);
        let rdlen = u16::from_be_bytes([pkt[pos + 8], pkt[pos + 9]]) as usize;
        pos += 10;
        if pos + rdlen > pkt.len() {
            break;
        }
        let rdata = &pkt[pos..pos + rdlen];
        if rtype == expected_qtype {
            if rtype == QTYPE_A && rdlen == 4 {
                ips.push(IpAddr::V4(Ipv4Addr::new(
                    rdata[0], rdata[1], rdata[2], rdata[3],
                )));
            } else if rtype == QTYPE_AAAA && rdlen == 16 {
                let mut arr = [0u8; 16];
                arr.copy_from_slice(rdata);
                ips.push(IpAddr::V6(Ipv6Addr::from(arr)));
            }
        }
        pos += rdlen;
    }
    Ok(ips)
}

fn skip_dns_name(pkt: &[u8], mut pos: usize) -> Result<usize, GeoError> {
    let mut jumps = 0usize;
    while pos < pkt.len() {
        let len = pkt[pos];
        if len == 0 {
            return Ok(pos + 1);
        }
        if (len & 0xC0) == 0xC0 {
            if pos + 2 > pkt.len() {
                return Err(GeoError::Provider(
                    "truncated DNS compression pointer".into(),
                ));
            }
            return Ok(pos + 2);
        }
        pos += 1 + (len as usize);
        jumps += 1;
        if jumps > 128 {
            return Err(GeoError::Provider("malformed DNS name".into()));
        }
    }
    Err(GeoError::Provider("unexpected end of DNS name".into()))
}

pub fn extract_hostname(input: &str) -> Option<String> {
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
    if let Some((host, _)) = s.split_once('/') {
        s = host;
    }
    if let Some((host, _)) = s.split_once('?') {
        s = host;
    }
    if let Some((_, host)) = s.rsplit_once('@') {
        s = host;
    }
    if let Some((host, _)) = s.split_once(':') {
        s = host;
    }
    let clean = s.trim_matches('.');
    if clean.contains('.')
        && clean
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
    {
        Some(clean.to_ascii_lowercase())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_and_parses_rfc1035_packets() {
        let query = build_dns_query("example.com", QTYPE_A, 0x1234).unwrap();
        assert_eq!(&query[0..2], &[0x12, 0x34]);

        // Synthesize DNS A response with 0xC0 0x0C name pointer -> 93.184.216.34
        let mut resp = query.clone();
        resp[2] = 0x81;
        resp[3] = 0x80; // QR=1, RCODE=0
        resp[6] = 0x00;
        resp[7] = 0x01; // ANCOUNT=1
        resp.extend_from_slice(&[
            0xC0, 0x0C, // pointer to QNAME
            0x00, 0x01, // TYPE A
            0x00, 0x01, // CLASS IN
            0x00, 0x00, 0x00, 0x3C, // TTL 60
            0x00, 0x04, // RDLENGTH 4
            93, 184, 216, 34,
        ]);

        let ips = parse_dns_response_checked(&resp, QTYPE_A, Some(0x1234)).unwrap();
        assert_eq!(ips, vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))]);
        assert!(parse_dns_response_checked(&resp, QTYPE_A, Some(0x9999)).is_err());
    }

    #[test]
    fn extracts_hostnames_and_parses_host_ports() {
        assert_eq!(
            extract_hostname("https://GitHub.com:443/NetForgeDev/GeoForge?tab=1"),
            Some("github.com".into())
        );
        assert_eq!(
            extract_hostname("https://example.com#section@ignored"),
            Some("example.com".into())
        );
        assert!(is_doh_json_endpoint("https://dns.google/resolve/?ct=json"));
        assert!(!is_doh_json_endpoint(
            "https://cloudflare-dns.com/dns-query"
        ));
        assert_eq!(
            parse_host_port("tls://1.1.1.1", 853).unwrap(),
            ("1.1.1.1".into(), 853)
        );
        assert_eq!(
            parse_host_port("[2606:4700:4700::1111]:853", 853).unwrap(),
            ("2606:4700:4700::1111".into(), 853)
        );
    }
}
