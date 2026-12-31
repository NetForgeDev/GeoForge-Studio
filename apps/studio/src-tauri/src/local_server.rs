use std::collections::HashMap;
use std::net::UdpSocket;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use axum::body::Bytes;
use axum::extract::State as AxumState;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::Router;
use geo_api::DnsResolver;
use geo_core::{
    normalize_ip, GeoProvider, GeoRecord, ReverseField, ReverseGeoProvider, ReverseIpVersion,
    ReverseQuery,
};
use serde_json::{json, Value};
use tokio::sync::{oneshot, Mutex, RwLock};

use crate::state::{InnerState, LocalApiConfig, LocalApiStatus};

struct RunningServer {
    shutdown_tx: Option<oneshot::Sender<()>>,
    join_handle: Option<tokio::task::JoinHandle<()>>,
    started_at: Instant,
    requests: Arc<AtomicU64>,
    config: LocalApiConfig,
    lan_ip: Option<String>,
}

pub struct LocalServerManager {
    active: Mutex<Option<RunningServer>>,
}

#[derive(Clone)]
struct ServerShared {
    inner: Arc<RwLock<InnerState>>,
    config: LocalApiConfig,
    requests: Arc<AtomicU64>,
    started_at: Instant,
}

impl LocalServerManager {
    pub fn new() -> Self {
        Self {
            active: Mutex::new(None),
        }
    }

    pub async fn start(
        &self,
        inner: Arc<RwLock<InnerState>>,
        config: LocalApiConfig,
    ) -> Result<LocalApiStatus, String> {
        self.stop().await;

        if config.require_token && config.token.trim().is_empty() {
            return Err("API token cannot be empty when 'Require API Token' is enabled".into());
        }

        let bind_host = if config.bind_host.trim().is_empty() {
            "127.0.0.1".to_string()
        } else {
            config.bind_host.trim().to_string()
        };
        let port = if config.port == 0 { 8787 } else { config.port };

        let listener = tokio::net::TcpListener::bind((bind_host.as_str(), port))
            .await
            .map_err(|e| format!("Failed to bind {bind_host}:{port} — {e}"))?;

        let requests = Arc::new(AtomicU64::new(0));
        let started_at = Instant::now();
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();

        let mut clean_cfg = config;
        clean_cfg.bind_host = bind_host;
        clean_cfg.port = port;

        let shared = ServerShared {
            inner,
            config: clean_cfg.clone(),
            requests: Arc::clone(&requests),
            started_at,
        };

        let router = Router::new().fallback(handle_request).with_state(shared);

        let join_handle = tokio::spawn(async move {
            let _ = axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    let _ = shutdown_rx.await;
                })
                .await;
        });

        let lan_ip = (clean_cfg.bind_host == "0.0.0.0")
            .then(detect_local_lan_ip)
            .flatten();
        let status = build_status(true, &clean_cfg, &requests, started_at, lan_ip.as_deref());

        let mut guard = self.active.lock().await;
        *guard = Some(RunningServer {
            shutdown_tx: Some(shutdown_tx),
            join_handle: Some(join_handle),
            started_at,
            requests,
            config: clean_cfg,
            lan_ip,
        });
        Ok(status)
    }

    pub async fn stop(&self) {
        let srv_opt = {
            let mut guard = self.active.lock().await;
            guard.take()
        };
        if let Some(mut srv) = srv_opt {
            if let Some(tx) = srv.shutdown_tx.take() {
                let _ = tx.send(());
            }
            if let Some(handle) = srv.join_handle.take() {
                let _ = tokio::time::timeout(std::time::Duration::from_secs(3), handle).await;
            }
        }
    }

    pub async fn status(&self, fallback_cfg: &LocalApiConfig) -> LocalApiStatus {
        let guard = self.active.lock().await;
        if let Some(ref srv) = *guard {
            build_status(
                true,
                &srv.config,
                &srv.requests,
                srv.started_at,
                srv.lan_ip.as_deref(),
            )
        } else {
            let lan = (fallback_cfg.bind_host == "0.0.0.0")
                .then(detect_local_lan_ip)
                .flatten();
            LocalApiStatus {
                running: false,
                bind_host: fallback_cfg.bind_host.clone(),
                port: fallback_cfg.port,
                base_url: format!("http://127.0.0.1:{}", fallback_cfg.port),
                lan_url: lan.map(|ip| format!("http://{ip}:{}", fallback_cfg.port)),
                requests_served: 0,
                uptime_secs: 0,
                active_source: fallback_cfg.default_source_id.clone(),
            }
        }
    }
}

fn build_status(
    running: bool,
    cfg: &LocalApiConfig,
    requests: &AtomicU64,
    started_at: Instant,
    lan_ip: Option<&str>,
) -> LocalApiStatus {
    LocalApiStatus {
        running,
        bind_host: cfg.bind_host.clone(),
        port: cfg.port,
        base_url: format!("http://127.0.0.1:{}", cfg.port),
        lan_url: lan_ip.map(|ip| format!("http://{ip}:{}", cfg.port)),
        requests_served: requests.load(Ordering::Relaxed),
        uptime_secs: started_at.elapsed().as_secs(),
        active_source: cfg.default_source_id.clone(),
    }
}

fn detect_local_lan_ip() -> Option<String> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:80").ok()?;
    Some(sock.local_addr().ok()?.ip().to_string())
}

async fn handle_request(
    AxumState(shared): AxumState<ServerShared>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if method == Method::OPTIONS {
        return with_cors(
            StatusCode::NO_CONTENT.into_response(),
            shared.config.cors_enabled,
        );
    }

    shared.requests.fetch_add(1, Ordering::Relaxed);
    let query_map = parse_query(uri.query());
    let mut segments: Vec<String> = uri
        .path()
        .split('/')
        .filter(|s| !s.is_empty())
        .map(percent_decode)
        .collect();

    // Public health endpoint (no auth required)
    if method == Method::GET && segments.len() == 1 && segments[0] == "health" {
        let payload = json!({
            "status": "ok",
            "service": "GeoForge Studio Local API",
            "version": env!("CARGO_PKG_VERSION"),
            "uptime_secs": shared.started_at.elapsed().as_secs(),
            "requests_served": shared.requests.load(Ordering::Relaxed),
            "default_source": shared.config.default_source_id,
        });
        return json_resp(StatusCode::OK, payload, shared.config.cors_enabled);
    }

    // Parse optional JSON body once so token & ip/ips can be read from it
    let json_body: Option<Value> = if !body.is_empty() {
        serde_json::from_slice(&body).ok()
    } else {
        None
    };

    // Strip optional leading `/token/<tok>` or `/<tok>` segment unconditionally when it matches
    let expected_token = shared.config.token.trim();
    let mut path_token: Option<String> = None;
    if !expected_token.is_empty() {
        if segments.first().map(String::as_str) == Some("token")
            && segments.get(1).map(String::as_str) == Some(expected_token)
        {
            path_token = Some(segments[1].clone());
            segments.drain(0..2);
        } else if segments.first().map(String::as_str) == Some(expected_token) {
            path_token = Some(segments.remove(0));
        }
    }

    if shared.config.require_token {
        let supplied = extract_header_token(&headers)
            .or_else(|| query_map.get("token").cloned())
            .or_else(|| {
                json_body
                    .as_ref()
                    .and_then(|v| v.get("token"))
                    .and_then(Value::as_str)
                    .map(ToString::to_string)
            })
            .or(path_token);

        if expected_token.is_empty() || supplied.as_deref() != Some(expected_token) {
            return json_resp(
                StatusCode::UNAUTHORIZED,
                json!({ "success": false, "message": "Invalid or missing API token" }),
                shared.config.cors_enabled,
            );
        }
    }

    let requested_source = query_map
        .get("source")
        .cloned()
        .or_else(|| shared.config.default_source_id.clone());

    // GET /providers
    if method == Method::GET && segments.len() == 1 && segments[0] == "providers" {
        let guard = shared.inner.read().await;
        let metas = guard.collect_provider_metas();
        return json_resp(
            StatusCode::OK,
            json!({ "success": true, "providers": metas }),
            shared.config.cors_enabled,
        );
    }

    // GET /reverse?field=country&query=IR&ip_version=both&as_cidr=true&limit=5000
    if method == Method::GET && segments.len() == 1 && segments[0] == "reverse" {
        return handle_reverse(
            &shared,
            &query_map,
            query_map.get("source").map(String::as_str),
        )
        .await;
    }

    // POST /batch
    if method == Method::POST && segments.len() == 1 && segments[0] == "batch" {
        return handle_batch(&shared, json_body, requested_source.as_deref()).await;
    }

    // Single lookup: path `/<ip>`, query `?ip=`, `?query=`, `?q=`, bare `?<ip>`, or POST body `{"ip": ...}`
    let target = segments
        .first()
        .cloned()
        .or_else(|| {
            ["ip", "query", "q", "host", "domain", "address"]
                .iter()
                .find_map(|k| query_map.get(*k).cloned())
        })
        .or_else(|| query_map.get("_bare").cloned())
        .or_else(|| {
            json_body
                .as_ref()
                .and_then(|v| v.get("ip").or_else(|| v.get("query")))
                .and_then(Value::as_str)
                .map(ToString::to_string)
        })
        .or_else(|| {
            headers
                .get("x-forwarded-for")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.split(',').next())
                .map(|s| s.trim().to_string())
        })
        .unwrap_or_else(|| "127.0.0.1".to_string());

    handle_single(&shared, target, requested_source.as_deref()).await
}

async fn handle_single(
    shared: &ServerShared,
    target: String,
    source_hint: Option<&str>,
) -> Response {
    let clean_target =
        crate::service::clean_single_query(&target).unwrap_or_else(|| target.clone());
    let (offline_opt, api_opt, dns_cfg, proxy) = resolve_provider(&shared.inner, source_hint).await;

    if let Some((sid, db)) = offline_opt {
        let lookup_target = if normalize_ip(&clean_target).is_some() {
            Ok(clean_target.clone())
        } else {
            match DnsResolver::new(dns_cfg, proxy.as_deref()) {
                Ok(res) => res
                    .resolve_to_ip(&clean_target)
                    .await
                    .map(|ip| ip.to_string())
                    .map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            }
        };

        let (status, rec) = match lookup_target {
            Ok(ip_str) => match db.lookup_sync(&ip_str) {
                Ok(mut r) => {
                    r.query = target;
                    (StatusCode::OK, r)
                }
                Err(e) => (
                    StatusCode::NOT_FOUND,
                    GeoRecord::failure(sid, Some(ip_str), target, None, e.to_string()),
                ),
            },
            Err(err) => (
                StatusCode::BAD_REQUEST,
                GeoRecord::failure(sid, None, target, None, err),
            ),
        };
        return json_resp(
            status,
            serde_json::to_value(rec).unwrap_or_else(|_| json!({"success": false})),
            shared.config.cors_enabled,
        );
    }

    if let Some((sid, api)) = api_opt {
        let (status, rec) = match api.lookup(&clean_target).await {
            Ok(mut r) => {
                r.query = target;
                (
                    if r.success {
                        StatusCode::OK
                    } else {
                        StatusCode::NOT_FOUND
                    },
                    r,
                )
            }
            Err(e) => (
                StatusCode::BAD_GATEWAY,
                GeoRecord::failure(sid, None, target, None, e.to_string()),
            ),
        };
        return json_resp(
            status,
            serde_json::to_value(rec).unwrap_or_else(|_| json!({"success": false})),
            shared.config.cors_enabled,
        );
    }

    json_resp(
        StatusCode::SERVICE_UNAVAILABLE,
        json!({ "success": false, "message": "No offline database or API provider available" }),
        shared.config.cors_enabled,
    )
}

async fn handle_batch(
    shared: &ServerShared,
    json_body: Option<Value>,
    source_hint: Option<&str>,
) -> Response {
    let items: Vec<String> = match json_body {
        Some(Value::Array(arr)) => arr
            .into_iter()
            .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
            .filter(|s| !s.is_empty())
            .collect(),
        Some(Value::Object(map)) => map
            .get("ips")
            .or_else(|| map.get("queries"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    };

    if items.is_empty() {
        return json_resp(
            StatusCode::BAD_REQUEST,
            json!({ "success": false, "message": "Provide JSON body {\"ips\": [\"8.8.8.8\", ...]}" }),
            shared.config.cors_enabled,
        );
    }

    let (offline_opt, api_opt, dns_cfg, proxy) = resolve_provider(&shared.inner, source_hint).await;
    if let Some((sid, db)) = offline_opt {
        let results = crate::service::run_offline_batch(db, sid, items, dns_cfg, proxy)
            .await
            .unwrap_or_default();
        return json_resp(
            StatusCode::OK,
            json!({ "success": true, "count": results.len(), "results": results }),
            shared.config.cors_enabled,
        );
    }

    if let Some((sid, api)) = api_opt {
        let normalized: Vec<String> = items
            .iter()
            .map(|q| crate::service::clean_single_query(q).unwrap_or_else(|| q.clone()))
            .collect();
        let raw = api.lookup_batch(&normalized).await;
        let results: Vec<GeoRecord> = items
            .into_iter()
            .zip(raw)
            .map(|(q, r)| match r {
                Ok(mut rec) => {
                    rec.query = q;
                    rec
                }
                Err(e) => GeoRecord::failure(&sid, None, q, None, e.to_string()),
            })
            .collect();
        return json_resp(
            StatusCode::OK,
            json!({ "success": true, "count": results.len(), "results": results }),
            shared.config.cors_enabled,
        );
    }

    json_resp(
        StatusCode::SERVICE_UNAVAILABLE,
        json!({ "success": false, "message": "No provider available" }),
        shared.config.cors_enabled,
    )
}

async fn handle_reverse(
    shared: &ServerShared,
    query_map: &HashMap<String, String>,
    source_hint: Option<&str>,
) -> Response {
    let Some(q) = query_map
        .get("query")
        .or_else(|| query_map.get("q"))
        .cloned()
    else {
        return json_resp(
            StatusCode::BAD_REQUEST,
            json!({ "success": false, "message": "Missing required 'query' parameter" }),
            shared.config.cors_enabled,
        );
    };
    let field = match query_map
        .get("field")
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
        .unwrap_or("country")
    {
        "country" => ReverseField::Country,
        "asn" => ReverseField::Asn,
        "isp" | "org" => ReverseField::Isp,
        "state" | "region" => ReverseField::State,
        "timezone" => ReverseField::Timezone,
        "city" => ReverseField::City,
        other => {
            return json_resp(
                StatusCode::BAD_REQUEST,
                json!({ "success": false, "message": format!("Unsupported reverse field '{other}'") }),
                shared.config.cors_enabled,
            );
        }
    };
    let ip_version = match query_map
        .get("ip_version")
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
        .unwrap_or("both")
    {
        "v4" | "4" => ReverseIpVersion::V4,
        "v6" | "6" => ReverseIpVersion::V6,
        _ => ReverseIpVersion::Both,
    };
    let as_cidr = matches!(
        query_map
            .get("as_cidr")
            .map(|s| s.to_ascii_lowercase())
            .as_deref(),
        Some("true" | "1" | "yes")
    );
    let limit = query_map
        .get("limit")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(5000)
        .clamp(1, 200_000);

    let db_opt = {
        let guard = shared.inner.read().await;
        if let Some(id) = source_hint.filter(|s| !s.trim().is_empty()) {
            guard.offline_dbs.get(id).cloned()
        } else {
            shared
                .config
                .default_source_id
                .as_deref()
                .and_then(|id| guard.offline_dbs.get(id))
                .filter(|db| db.metadata().capabilities.reverse)
                .cloned()
                .or_else(|| {
                    guard
                        .config
                        .offline_dbs
                        .iter()
                        .filter(|cfg| cfg.enabled)
                        .filter_map(|cfg| guard.offline_dbs.get(&cfg.id))
                        .find(|db| db.metadata().capabilities.reverse)
                        .cloned()
                })
                .or_else(|| {
                    guard
                        .config
                        .offline_dbs
                        .iter()
                        .filter_map(|cfg| guard.offline_dbs.get(&cfg.id))
                        .find(|db| db.metadata().capabilities.reverse)
                        .cloned()
                })
        }
    };

    let Some(db) = db_opt else {
        return json_resp(
            StatusCode::SERVICE_UNAVAILABLE,
            json!({ "success": false, "message": "No offline database loaded for reverse lookup" }),
            shared.config.cors_enabled,
        );
    };

    let req = ReverseQuery {
        field,
        query: q,
        ip_version,
        as_cidr,
        limit,
    };
    match tokio::task::spawn_blocking(move || db.reverse_lookup(&req)).await {
        Ok(Ok(res)) => json_resp(
            StatusCode::OK,
            serde_json::to_value(res).unwrap_or_else(|_| json!({"success": false})),
            shared.config.cors_enabled,
        ),
        Ok(Err(e)) => json_resp(
            StatusCode::BAD_REQUEST,
            json!({ "success": false, "message": e.to_string() }),
            shared.config.cors_enabled,
        ),
        Err(e) => json_resp(
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({ "success": false, "message": e.to_string() }),
            shared.config.cors_enabled,
        ),
    }
}

async fn resolve_provider(
    inner: &Arc<RwLock<InnerState>>,
    source_hint: Option<&str>,
) -> (
    Option<(String, Arc<geo_db::OfflineDb>)>,
    Option<(String, Arc<geo_api::HttpGeoProvider>)>,
    geo_api::DnsConfig,
    Option<String>,
) {
    let guard = inner.read().await;
    let dns = guard.config.settings.dns.clone();
    let proxy = guard.config.settings.effective_proxy();

    if let Some(id) = source_hint.filter(|s| !s.trim().is_empty()) {
        if let Some(db) = guard.offline_dbs.get(id) {
            return (Some((id.to_string(), Arc::clone(db))), None, dns, proxy);
        }
        if let Some(api) = guard.api_providers.get(id) {
            return (None, Some((id.to_string(), Arc::clone(api))), dns, proxy);
        }
    }

    // Fallback: prefer first enabled offline DB, then any offline DB, then first enabled API
    if let Some(cfg) = guard
        .config
        .offline_dbs
        .iter()
        .find(|d| d.enabled && guard.offline_dbs.contains_key(&d.id))
        .or_else(|| {
            guard
                .config
                .offline_dbs
                .iter()
                .find(|d| guard.offline_dbs.contains_key(&d.id))
        })
    {
        if let Some(db) = guard.offline_dbs.get(&cfg.id) {
            return (Some((cfg.id.clone(), Arc::clone(db))), None, dns, proxy);
        }
    }

    if let Some(cfg) = guard
        .config
        .api_providers
        .iter()
        .find(|a| a.enabled && guard.api_providers.contains_key(&a.id))
    {
        if let Some(api) = guard.api_providers.get(&cfg.id) {
            return (None, Some((cfg.id.clone(), Arc::clone(api))), dns, proxy);
        }
    }

    (None, None, dns, proxy)
}

fn extract_header_token(headers: &HeaderMap) -> Option<String> {
    if let Some(v) = headers.get("x-api-key").and_then(|v| v.to_str().ok()) {
        let t = v.trim();
        if !t.is_empty() {
            return Some(t.to_string());
        }
    }
    if let Some(v) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
    {
        if let Some(bearer) = v
            .trim()
            .strip_prefix("Bearer ")
            .or_else(|| v.trim().strip_prefix("bearer "))
        {
            let t = bearer.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

fn parse_query(raw: Option<&str>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let Some(q) = raw else { return map };
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(percent_decode(k).to_ascii_lowercase(), percent_decode(v));
        } else {
            map.entry("_bare".to_string())
                .or_insert_with(|| percent_decode(pair));
        }
    }
    map
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn json_resp(status: StatusCode, body: Value, cors: bool) -> Response {
    let resp = (status, axum::Json(body)).into_response();
    with_cors(resp, cors)
}

fn with_cors(mut resp: Response, cors: bool) -> Response {
    if cors {
        let h = resp.headers_mut();
        h.insert(
            header::ACCESS_CONTROL_ALLOW_ORIGIN,
            HeaderValue::from_static("*"),
        );
        h.insert(
            header::ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("GET, POST, OPTIONS"),
        );
        h.insert(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static("Content-Type, Authorization, X-API-Key"),
        );
    }
    resp
}
