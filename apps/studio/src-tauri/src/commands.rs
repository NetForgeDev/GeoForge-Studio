use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use futures_util::future::join_all;
use geo_api::{ApiProviderConfig, DnsConfig, DnsResolver, HttpGeoProvider};
use geo_core::{
    normalize_ip, GeoProvider, GeoRecord, ProviderMeta, ReverseGeoProvider, ReverseQuery,
    ReverseResult,
};
use geo_db::OfflineDb;
use geo_exporter::{export_records_csv, export_reverse, FirewallExportFormat};
use geo_updater::{
    check_github_update, default_catalog, download_and_install, DbCatalogEntry, DbSourceKind,
    GeoForgeModuleSelection, InstallOutcome, UpdateCheckResult,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

use crate::state::{AppSettings, AppState, LocalApiConfig, LocalApiStatus, OfflineDbConfig};
use crate::updater::{check_for_app_update, download_and_apply_update, AppUpdateInfo};

#[derive(Debug, Serialize)]
pub struct StudioSnapshot {
    pub providers: Vec<ProviderMeta>,
    pub offline_dbs: Vec<OfflineDbConfig>,
    pub api_providers: Vec<ApiProviderConfig>,
    pub load_errors: HashMap<String, String>,
    pub catalog: Vec<DbCatalogEntry>,
    pub settings: AppSettings,
    pub local_api: LocalApiConfig,
    pub local_api_status: LocalApiStatus,
    pub databases_dir: String,
    pub is_mobile: bool,
    pub is_portable: bool,
    pub app_version: String,
    pub os: String,
}

#[tauri::command]
pub async fn get_studio_state(state: State<'_, AppState>) -> Result<StudioSnapshot, String> {
    let (
        providers,
        offline_dbs,
        api_providers,
        load_errors,
        settings,
        local_api,
        databases_dir,
        is_portable,
    ) = {
        let guard = state.inner.read().await;
        (
            guard.collect_provider_metas(),
            guard.config.offline_dbs.clone(),
            guard.config.api_providers.clone(),
            guard.load_errors.clone(),
            guard.config.settings.clone(),
            guard.config.local_api.clone(),
            guard.databases_dir().display().to_string(),
            guard.is_portable,
        )
    };

    #[cfg(desktop)]
    let local_api_status = state.local_server.status(&local_api).await;
    #[cfg(not(desktop))]
    let local_api_status = LocalApiStatus::default();

    Ok(StudioSnapshot {
        providers,
        offline_dbs,
        api_providers,
        load_errors,
        catalog: default_catalog(),
        settings,
        local_api,
        local_api_status,
        databases_dir,
        is_mobile: cfg!(mobile),
        is_portable,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
    })
}

#[tauri::command]
pub async fn check_app_update(state: State<'_, AppState>) -> Result<AppUpdateInfo, String> {
    let (gh_token, proxy, is_portable) = {
        let guard = state.inner.read().await;
        (
            guard.config.settings.github_token.clone(),
            guard.config.settings.proxy.clone(),
            guard.is_portable,
        )
    };
    check_for_app_update(gh_token.as_deref(), proxy.as_deref(), is_portable).await
}

#[tauri::command]
pub async fn install_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let (gh_token, proxy, is_portable) = {
        let guard = state.inner.read().await;
        (
            guard.config.settings.github_token.clone(),
            guard.config.settings.proxy.clone(),
            guard.is_portable,
        )
    };
    download_and_apply_update(&app, gh_token.as_deref(), proxy.as_deref(), is_portable).await
}

#[tauri::command]
pub async fn lookup_multi(
    state: State<'_, AppState>,
    query: String,
    source_ids: Vec<String>,
) -> Result<Vec<GeoRecord>, String> {
    let trimmed = query.trim().to_string();
    if trimmed.is_empty() {
        return Err("Query cannot be empty".into());
    }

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
            guard.config.settings.proxy.clone(),
        )
    };

    if offline_targets.is_empty() && api_targets.is_empty() {
        return Err("No active database or API provider selected".into());
    }

    // Resolve hostnames/URLs via configured DNS (System/UDP/TCP/DoT/DoH) once for all offline DBs
    let resolved_for_offline = if !offline_targets.is_empty() && normalize_ip(&trimmed).is_none() {
        let resolver = DnsResolver::new(dns_cfg, proxy.as_deref()).map_err(|e| e.to_string())?;
        match resolver.resolve_to_ip(&trimmed).await {
            Ok(ip) => Ok(ip.to_string()),
            Err(e) => Err(e.to_string()),
        }
    } else {
        Ok(trimmed.clone())
    };

    let offline_futs = offline_targets.into_iter().map(|(id, db)| {
        let q_orig = trimmed.clone();
        let q_ip = resolved_for_offline.clone();
        async move {
            match q_ip {
                Ok(ip_str) => match db.lookup(&ip_str).await {
                    Ok(mut rec) => {
                        rec.query = q_orig;
                        rec
                    }
                    Err(e) => GeoRecord::failure(id, Some(ip_str), q_orig, None, e.to_string()),
                },
                Err(err) => GeoRecord::failure(id, None, q_orig, None, err),
            }
        }
    });

    let api_futs = api_targets.into_iter().map(|(id, api)| {
        let q = trimmed.clone();
        async move {
            match api.lookup(&q).await {
                Ok(rec) => rec,
                Err(e) => GeoRecord::failure(id, None, q, None, e.to_string()),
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
            guard.config.settings.proxy.clone(),
        )
    };

    if let Some(db) = offline_opt {
        let mut dns_cache: HashMap<String, Result<String, String>> = HashMap::new();
        let need_dns = clean.iter().any(|q| normalize_ip(q).is_none());
        let resolver = if need_dns {
            Some(DnsResolver::new(dns_cfg, proxy.as_deref()).map_err(|e| e.to_string())?)
        } else {
            None
        };

        let mut resolved_pairs = Vec::with_capacity(clean.len());
        for q in clean {
            if normalize_ip(&q).is_some() {
                resolved_pairs.push((q.clone(), Ok(q)));
            } else if let Some(cached) = dns_cache.get(&q) {
                resolved_pairs.push((q, cached.clone()));
            } else if let Some(ref res) = resolver {
                let r = res
                    .resolve_to_ip(&q)
                    .await
                    .map(|ip| ip.to_string())
                    .map_err(|e| e.to_string());
                dns_cache.insert(q.clone(), r.clone());
                resolved_pairs.push((q, r));
            }
        }

        let sid = source_id.clone();
        let out = tokio::task::spawn_blocking(move || {
            resolved_pairs
                .into_iter()
                .map(|(orig, target)| match target {
                    Ok(ip_str) => match db.lookup_sync(&ip_str) {
                        Ok(mut rec) => {
                            rec.query = orig;
                            rec
                        }
                        Err(e) => GeoRecord::failure(&sid, Some(ip_str), orig, None, e.to_string()),
                    },
                    Err(err) => GeoRecord::failure(&sid, None, orig, None, err),
                })
                .collect::<Vec<_>>()
        })
        .await
        .map_err(|e| e.to_string())?;
        return Ok(out);
    }

    if let Some(api) = api_opt {
        let res = api.lookup_batch(&clean).await;
        let out = clean
            .into_iter()
            .zip(res)
            .map(|(q, r)| match r {
                Ok(rec) => rec,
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

#[tauri::command]
pub async fn add_offline_db(
    state: State<'_, AppState>,
    name: String,
    path: String,
) -> Result<ProviderMeta, String> {
    let clean_path = path.trim().to_string();
    let id = slugify_id(&name, "db");
    let db = OfflineDb::open_auto(&id, name.trim(), Path::new(&clean_path))
        .map_err(|e| e.to_string())?;
    let meta = db.metadata();

    let mut guard = state.inner.write().await;
    guard.config.offline_dbs.retain(|d| d.id != id);
    guard.config.offline_dbs.push(OfflineDbConfig {
        id: id.clone(),
        name: name.trim().to_string(),
        path: clean_path,
        enabled: true,
        version: meta.version.clone(),
        catalog_id: None,
        modules: None,
    });
    guard.offline_dbs.insert(id.clone(), Arc::new(db));
    guard.load_errors.remove(&id);
    guard.save_config()?;
    Ok(meta)
}

#[tauri::command]
pub async fn toggle_offline_db(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    let mut guard = state.inner.write().await;
    if let Some(item) = guard.config.offline_dbs.iter_mut().find(|d| d.id == id) {
        item.enabled = enabled;
    }
    guard.save_config()
}

#[tauri::command]
pub async fn remove_offline_db(
    state: State<'_, AppState>,
    id: String,
    delete_files: bool,
) -> Result<(), String> {
    let path_to_delete = {
        let mut guard = state.inner.write().await;
        guard.offline_dbs.remove(&id);
        guard.load_errors.remove(&id);
        let removed = guard
            .config
            .offline_dbs
            .iter()
            .find(|d| d.id == id)
            .map(|d| d.path.clone());
        guard.config.offline_dbs.retain(|d| d.id != id);
        guard.save_config()?;
        removed
    };

    if delete_files {
        if let Some(p) = path_to_delete {
            let path = Path::new(&p);
            if path.is_dir() {
                let _ = std::fs::remove_dir_all(path);
            } else if path.is_file() {
                let _ = std::fs::remove_file(path);
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub async fn save_api_provider(
    state: State<'_, AppState>,
    mut config: ApiProviderConfig,
) -> Result<ProviderMeta, String> {
    if config.id.trim().is_empty() {
        config.id = slugify_id(&config.name, "api");
    }

    let mut guard = state.inner.write().await;
    let mut effective = config.clone();
    if effective.proxy.as_deref().unwrap_or("").trim().is_empty() {
        effective.proxy = guard.config.settings.proxy.clone();
    }
    let client = HttpGeoProvider::new(effective).map_err(|e| e.to_string())?;
    let meta = client.metadata();

    if let Some(existing) = guard.config.api_providers.iter_mut().find(|a| a.id == config.id) {
        *existing = config.clone();
    } else {
        guard.config.api_providers.push(config.clone());
    }
    guard.api_providers.insert(config.id.clone(), Arc::new(client));
    guard.load_errors.remove(&config.id);
    guard.save_config()?;
    Ok(meta)
}

#[tauri::command]
pub async fn delete_api_provider(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut guard = state.inner.write().await;
    guard.api_providers.remove(&id);
    guard.load_errors.remove(&id);
    guard.config.api_providers.retain(|a| a.id != id);
    guard.save_config()
}

#[tauri::command]
pub async fn test_api_provider(
    state: State<'_, AppState>,
    mut config: ApiProviderConfig,
    test_ip: String,
) -> Result<GeoRecord, String> {
    if config.proxy.as_deref().unwrap_or("").trim().is_empty() {
        let guard = state.inner.read().await;
        config.proxy = guard.config.settings.proxy.clone();
    }
    let client = HttpGeoProvider::new(config).map_err(|e| e.to_string())?;
    let target = if test_ip.trim().is_empty() {
        "8.8.8.8"
    } else {
        test_ip.trim()
    };
    client.lookup(target).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn check_catalog_update(
    state: State<'_, AppState>,
    entry_id: String,
) -> Result<UpdateCheckResult, String> {
    let catalog = default_catalog();
    let entry = catalog
        .into_iter()
        .find(|e| e.id == entry_id)
        .ok_or_else(|| format!("Catalog entry '{entry_id}' not found"))?;

    let (repo, asset_name) = match entry.source {
        DbSourceKind::GitHubRelease { repo, asset_name } => (repo, asset_name),
        DbSourceKind::DirectUrl { .. } => {
            return Err("Version check is only available for GitHub Release sources".into())
        }
    };

    let (local_ver, gh_token, proxy) = {
        let guard = state.inner.read().await;
        let ver = guard
            .config
            .offline_dbs
            .iter()
            .find(|d| d.catalog_id.as_deref() == Some(entry_id.as_str()) || d.id == entry_id)
            .and_then(|d| d.version.clone());
        (
            ver,
            guard.config.settings.github_token.clone(),
            guard.config.settings.proxy.clone(),
        )
    };

    check_github_update(
        &repo,
        &asset_name,
        local_ver.as_deref(),
        gh_token.as_deref(),
        proxy.as_deref(),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn download_catalog_db(
    app: AppHandle,
    state: State<'_, AppState>,
    entry_id: String,
    token: Option<String>,
    modules: Option<GeoForgeModuleSelection>,
) -> Result<InstallOutcome, String> {
    let catalog = default_catalog();
    let entry = catalog
        .into_iter()
        .find(|e| e.id == entry_id)
        .ok_or_else(|| format!("Catalog entry '{entry_id}' not found"))?;

    // Release any open Mmap handle for this DB before swapping files on Windows.
    let (dest_root, effective_token, proxy) = {
        let mut guard = state.inner.write().await;
        guard.offline_dbs.remove(&entry.id);
        let tk = token
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                matches!(entry.source, DbSourceKind::GitHubRelease { .. })
                    .then(|| guard.config.settings.github_token.clone())
                    .flatten()
            });
        (
            guard.databases_dir(),
            tk,
            guard.config.settings.proxy.clone(),
        )
    };

    let saved_modules = entry
        .supports_modular_select
        .then(|| modules.clone().unwrap_or_default());

    let outcome = download_and_install(
        &entry,
        &dest_root,
        effective_token.as_deref(),
        saved_modules.as_ref(),
        proxy.as_deref(),
        |progress| {
            let _ = app.emit("db-download-progress", &progress);
        },
    )
    .await
    .map_err(|e| e.to_string())?;

    let db = OfflineDb::open_auto(&entry.id, &entry.name, &outcome.installed_path)
        .map_err(|e| e.to_string())?;
    let meta = db.metadata();
    let version = outcome.version.clone().or(meta.version);

    let mut guard = state.inner.write().await;
    guard.config.offline_dbs.retain(|d| d.id != entry.id);
    guard.config.offline_dbs.push(OfflineDbConfig {
        id: entry.id.clone(),
        name: entry.name.clone(),
        path: outcome.installed_path.display().to_string(),
        enabled: true,
        version,
        catalog_id: Some(entry.id.clone()),
        modules: saved_modules,
    });
    guard.offline_dbs.insert(entry.id.clone(), Arc::new(db));
    guard.load_errors.remove(&entry.id);
    guard.save_config()?;
    Ok(outcome)
}

#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<(), String> {
    let mut guard = state.inner.write().await;
    let proxy_changed = guard.config.settings.proxy != settings.proxy;
    guard.config.settings = settings;
    if proxy_changed {
        guard.reload_all_providers();
    }
    guard.save_config()
}

#[tauri::command]
pub fn write_text_file(path: String, content: String) -> Result<(), String> {
    std::fs::write(&path, content).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_external_url(app: AppHandle, url: String) -> Result<(), String> {
    let clean = url.trim();
    if !clean.starts_with("https://") && !clean.starts_with("http://") {
        return Err("Only http:// and https:// URLs are allowed".into());
    }
    app.opener()
        .open_url(clean, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_local_api_status(state: State<'_, AppState>) -> Result<LocalApiStatus, String> {
    #[cfg(desktop)]
    {
        let cfg = state.inner.read().await.config.local_api.clone();
        Ok(state.local_server.status(&cfg).await)
    }
    #[cfg(not(desktop))]
    {
        let _ = state;
        Ok(LocalApiStatus::default())
    }
}

#[tauri::command]
pub async fn save_local_api_config(
    state: State<'_, AppState>,
    config: LocalApiConfig,
) -> Result<LocalApiStatus, String> {
    {
        let mut guard = state.inner.write().await;
        guard.config.local_api = config.clone();
        guard.save_config()?;
    }
    #[cfg(desktop)]
    {
        let was_running = state.local_server.status(&config).await.running;
        if was_running {
            return state
                .local_server
                .start(Arc::clone(&state.inner), config)
                .await;
        }
        Ok(state.local_server.status(&config).await)
    }
    #[cfg(not(desktop))]
    {
        Ok(LocalApiStatus::default())
    }
}

#[tauri::command]
pub async fn start_local_api(
    state: State<'_, AppState>,
    config: Option<LocalApiConfig>,
) -> Result<LocalApiStatus, String> {
    #[cfg(desktop)]
    {
        let effective = if let Some(cfg) = config {
            let mut guard = state.inner.write().await;
            guard.config.local_api = cfg.clone();
            guard.save_config()?;
            cfg
        } else {
            state.inner.read().await.config.local_api.clone()
        };
        state
            .local_server
            .start(Arc::clone(&state.inner), effective)
            .await
    }
    #[cfg(not(desktop))]
    {
        let _ = (state, config);
        Err("Local API Server is only supported on desktop platforms".into())
    }
}

#[tauri::command]
pub async fn stop_local_api(state: State<'_, AppState>) -> Result<LocalApiStatus, String> {
    #[cfg(desktop)]
    {
        state.local_server.stop().await;
        let cfg = state.inner.read().await.config.local_api.clone();
        Ok(state.local_server.status(&cfg).await)
    }
    #[cfg(not(desktop))]
    {
        let _ = state;
        Ok(LocalApiStatus::default())
    }
}

#[derive(Debug, Serialize)]
pub struct DnsTestResult {
    pub host: String,
    pub ip: String,
    pub latency_ms: u64,
}

#[tauri::command]
pub async fn test_dns(
    state: State<'_, AppState>,
    dns: DnsConfig,
    proxy: Option<String>,
    host: String,
) -> Result<DnsTestResult, String> {
    let effective_proxy = proxy
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            state
                .inner
                .try_read()
                .ok()
                .and_then(|g| g.config.settings.proxy.clone())
        });
    let target = if host.trim().is_empty() {
        "github.com".to_string()
    } else {
        host.trim().to_string()
    };

    let started = std::time::Instant::now();
    let resolver = DnsResolver::new(dns, effective_proxy.as_deref()).map_err(|e| e.to_string())?;
    let ip = resolver.resolve_to_ip(&target).await.map_err(|e| e.to_string())?;

    Ok(DnsTestResult {
        host: target,
        ip: ip.to_string(),
        latency_ms: started.elapsed().as_millis() as u64,
    })
}


fn slugify_id(name: &str, prefix: &str) -> String {
    let slug: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("{prefix}-{ts}")
    } else {
        trimmed.to_string()
    }
}