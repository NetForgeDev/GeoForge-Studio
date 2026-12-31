use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use futures_util::stream::{self, StreamExt};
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

    let mut seen_hosts = HashSet::new();
    let unique_hosts: Vec<String> = cleaned
        .iter()
        .filter_map(|(_, t)| {
            if normalize_ip(t).is_none() && seen_hosts.insert(t.clone()) {
                Some(t.clone())
            } else {
                None
            }
        })
        .collect();

    if !unique_hosts.is_empty() {
        let resolver =
            Arc::new(DnsResolver::new(dns_cfg, proxy.as_deref()).map_err(|e| e.to_string())?);
        let resolved_list: Vec<(String, Result<String, String>)> = stream::iter(unique_hosts)
            .map(|host| {
                let res = Arc::clone(&resolver);
                async move {
                    let out = res
                        .resolve_to_ip(&host)
                        .await
                        .map(|ip| ip.to_string())
                        .map_err(|e| e.to_string());
                    (host, out)
                }
            })
            .buffer_unordered(8)
            .collect()
            .await;
        for (host, outcome) in resolved_list {
            dns_cache.insert(host, outcome);
        }
    }

    let pairs: Vec<(String, Result<String, String>)> = cleaned
        .into_iter()
        .map(|(orig, target)| {
            let resolved = if normalize_ip(&target).is_some() {
                Ok(target)
            } else {
                dns_cache
                    .get(&target)
                    .cloned()
                    .unwrap_or_else(|| Err("DNS resolver unavailable".into()))
            };
            (orig, resolved)
        })
        .collect();

    tokio::task::spawn_blocking(move || {
        pairs
            .into_iter()
            .map(|(orig, target)| match target {
                Ok(ip_str) => match db.lookup_sync(&ip_str) {
                    Ok(mut rec) => {
                        rec.query = orig;
                        rec
                    }
                    Err(e) => {
                        GeoRecord::failure(&source_id, Some(ip_str), orig, None, e.to_string())
                    }
                },
                Err(err) => GeoRecord::failure(&source_id, None, orig, None, err),
            })
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|e| e.to_string())
}
