use std::sync::Arc;

use futures_util::future::join_all;
use geo_api::DnsResolver;
use geo_core::{
    extract_targets_from_text, normalize_ip, GeoProvider, GeoRecord, ReverseGeoProvider,
    ReverseQuery, ReverseResult,
};
use geo_exporter::{export_records_csv, export_reverse, FirewallExportFormat};
use tauri::State;

use crate::service::{clean_single_query, run_offline_batch};
use crate::state::AppState;

#[tauri::command]
pub fn extract_targets(text: String) -> Vec<String> {
    extract_targets_from_text(&text)
}

#[tauri::command]
pub async fn lookup_multi(
    state: State<'_, AppState>,
    query: String,
    source_ids: Vec<String>,
) -> Result<Vec<GeoRecord>, String> {
    let raw_trimmed = query.trim().to_string();
    if raw_trimmed.is_empty() {
        return Err("Query cannot be empty".into());
    }
    let clean_target = clean_single_query(&raw_trimmed).unwrap_or_else(|| raw_trimmed.clone());

    let (offline_targets, api_targets, dns_cfg, proxy) = {
        let guard = state.inner.read().await;
        let ids: Vec<String> = if source_ids.is_empty() {
            let mut defaults: Vec<String> = guard
                .config
                .offline_dbs
                .iter()
                .filter(|d| d.enabled && guard.offline_dbs.contains_key(&d.id))
                .map(|d| d.id.clone())
                .collect();
            defaults.extend(
                guard
                    .config
                    .api_providers
                    .iter()
                    .filter(|a| a.enabled && guard.api_providers.contains_key(&a.id))
                    .map(|a| a.id.clone()),
            );
            defaults
        } else {
            source_ids
        };

        let mut off = Vec::new();
        let mut apis = Vec::new();
        for id in ids {
            if let Some(db) = guard.offline_dbs.get(&id) {
                off.push((id, Arc::clone(db)));
            } else if let Some(api) = guard.api_providers.get(&id) {
                apis.push((id, Arc::clone(api)));
            }
        }
        (
            off,
            apis,
            guard.config.settings.dns.clone(),
            guard.config.settings.effective_proxy(),
        )
    };

    if offline_targets.is_empty() && api_targets.is_empty() {
        return Err("No active database or API provider selected".into());
    }

    let resolved_target = if normalize_ip(&clean_target).is_none() {
        let resolver = DnsResolver::new(dns_cfg, proxy.as_deref()).map_err(|e| e.to_string())?;
        match resolver.resolve_to_ip(&clean_target).await {
            Ok(ip) => Ok(ip.to_string()),
            Err(e) => Err(e.to_string()),
        }
    } else {
        Ok(clean_target.clone())
    };

    let offline_futs = offline_targets.into_iter().map(|(id, db)| {
        let q_display = clean_target.clone();
        let q_ip = resolved_target.clone();
        async move {
            match q_ip {
                Ok(ip_str) => match db.lookup(&ip_str).await {
                    Ok(mut rec) => {
                        rec.query = q_display;
                        rec
                    }
                    Err(e) => GeoRecord::failure(id, Some(ip_str), q_display, None, e.to_string()),
                },
                Err(err) => GeoRecord::failure(id, None, q_display, None, err),
            }
        }
    });

    let api_futs = api_targets.into_iter().map(|(id, api)| {
        let q_display = clean_target.clone();
        let q_lookup = resolved_target
            .as_ref()
            .cloned()
            .unwrap_or_else(|_| clean_target.clone());
        async move {
            match api.lookup(&q_lookup).await {
                Ok(mut rec) => {
                    rec.query = q_display;
                    rec
                }
                Err(e) => GeoRecord::failure(id, None, q_display, None, e.to_string()),
            }
        }
    });

    let (mut out, api_out) = tokio::join!(join_all(offline_futs), join_all(api_futs));
    out.extend(api_out);
    Ok(out)
}

#[tauri::command]
pub async fn lookup_batch(
    state: State<'_, AppState>,
    queries: Vec<String>,
    source_id: String,
) -> Result<Vec<GeoRecord>, String> {
    let clean: Vec<String> = queries
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    if clean.is_empty() {
        return Ok(Vec::new());
    }

    let (offline_opt, api_opt, dns_cfg, proxy) = {
        let guard = state.inner.read().await;
        (
            guard.offline_dbs.get(&source_id).cloned(),
            guard.api_providers.get(&source_id).cloned(),
            guard.config.settings.dns.clone(),
            guard.config.settings.effective_proxy(),
        )
    };

    if let Some(db) = offline_opt {
        return run_offline_batch(db, source_id, clean, dns_cfg, proxy).await;
    }

    if let Some(api) = api_opt {
        let mut dns_cache = std::collections::HashMap::<String, String>::new();
        let cleaned: Vec<String> = clean
            .iter()
            .map(|q| clean_single_query(q).unwrap_or_else(|| q.clone()))
            .collect();
        let need_dns = cleaned.iter().any(|t| normalize_ip(t).is_none());
        let resolver = if need_dns {
            DnsResolver::new(dns_cfg, proxy.as_deref()).ok()
        } else {
            None
        };

        let mut resolved = Vec::with_capacity(cleaned.len());
        for target in cleaned {
            if normalize_ip(&target).is_some() {
                resolved.push(target);
            } else if let Some(cached) = dns_cache.get(&target) {
                resolved.push(cached.clone());
            } else if let Some(ref res) = resolver {
                let mapped = res
                    .resolve_to_ip(&target)
                    .await
                    .map(|ip| ip.to_string())
                    .unwrap_or_else(|_| target.clone());
                dns_cache.insert(target, mapped.clone());
                resolved.push(mapped);
            } else {
                resolved.push(target);
            }
        }

        let res = api.lookup_batch(&resolved).await;
        let out = clean
            .into_iter()
            .zip(res)
            .map(|(q, r)| match r {
                Ok(mut rec) => {
                    rec.query = q;
                    rec
                }
                Err(e) => GeoRecord::failure(&source_id, None, q, None, e.to_string()),
            })
            .collect();
        return Ok(out);
    }

    Err(format!("Provider '{source_id}' not found"))
}

#[tauri::command]
pub async fn reverse_lookup(
    state: State<'_, AppState>,
    source_id: String,
    query: ReverseQuery,
) -> Result<ReverseResult, String> {
    let db = {
        let guard = state.inner.read().await;
        guard
            .offline_dbs
            .get(&source_id)
            .cloned()
            .ok_or_else(|| format!("Offline database '{source_id}' not found"))?
    };

    tokio::task::spawn_blocking(move || db.reverse_lookup(&query))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn export_reverse_rules(
    result: ReverseResult,
    format: FirewallExportFormat,
) -> Result<String, String> {
    Ok(export_reverse(&result, &format))
}

#[tauri::command]
pub fn export_records_to_csv(records: Vec<GeoRecord>) -> Result<String, String> {
    Ok(export_records_csv(&records))
}
