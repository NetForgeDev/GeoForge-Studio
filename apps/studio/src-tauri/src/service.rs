use std::collections::HashMap;
use std::sync::Arc;

use geo_api::{DnsConfig, DnsResolver};
use geo_core::{extract_first_target, normalize_ip, GeoRecord};
use geo_db::OfflineDb;

/// Normalizes a messy single query (URL, `ip:port`, proxy URI, log snippet, or plain IP/domain).
pub fn clean_single_query(raw: &str) -> Option<String> {
    extract_first_target(raw)
}

/// Shared offline batch engine with DNS deduplication used by both Tauri commands and Local HTTP API.
pub async fn run_offline_batch(
    db: Arc<OfflineDb>,
    source_id: String,
    queries: Vec<String>,
    dns_cfg: DnsConfig,
    proxy: Option<String>,
) -> Result<Vec<GeoRecord>, String> {
    let mut dns_cache: HashMap<String, Result<String, String>> = HashMap::new();
    let cleaned: Vec<(String, String)> = queries
        .into_iter()
        .map(|orig| {
            let target = extract_first_target(&orig).unwrap_or_else(|| orig.clone());
            (orig, target)
        })
        .collect();

    let need_dns = cleaned.iter().any(|(_, t)| normalize_ip(t).is_none());
    let resolver = if need_dns {
        Some(DnsResolver::new(dns_cfg, proxy.as_deref()).map_err(|e| e.to_string())?)
    } else {
        None
    };

    let mut pairs = Vec::with_capacity(cleaned.len());
    for (orig, target) in cleaned {
        if normalize_ip(&target).is_some() {
            pairs.push((orig, Ok(target)));
        } else if let Some(cached) = dns_cache.get(&target) {
            pairs.push((orig, cached.clone()));
        } else if let Some(ref res) = resolver {
            let resolved = res
                .resolve_to_ip(&target)
                .await
                .map(|ip| ip.to_string())
                .map_err(|e| e.to_string());
            dns_cache.insert(target, resolved.clone());
            pairs.push((orig, resolved));
        } else {
            pairs.push((orig, Err("DNS resolver unavailable".into())));
        }
    }

    tokio::task::spawn_blocking(move || {
        pairs
            .into_iter()
            .map(|(orig, target)| match target {
                Ok(ip_str) => match db.lookup_sync(&ip_str) {
                    Ok(mut rec) => {
                        rec.query = orig;
                        rec
                    }
                    Err(e) => GeoRecord::failure(&source_id, Some(ip_str), orig, None, e.to_string()),
                },
                Err(err) => GeoRecord::failure(&source_id, None, orig, None, err),
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|e| e.to_string())
}