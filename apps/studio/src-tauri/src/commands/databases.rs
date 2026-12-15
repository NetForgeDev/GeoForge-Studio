use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use geo_core::{GeoProvider, ProviderMeta};
use geo_db::OfflineDb;
use geo_updater::{
    check_github_update, default_catalog, download_and_install,
    downloader::extract_zip_filtered, DbSourceKind, GeoForgeModuleSelection, InstallOutcome,
    UpdateCheckResult,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use super::slugify_id;
use crate::state::{AppState, DbUpdateMode, OfflineDbConfig};

#[derive(Debug, Clone, Serialize)]
pub struct InstalledDbUpdate {
    pub entry_id: String,
    pub name: String,
    pub local_version: Option<String>,
    pub remote_version: String,
    pub update_available: bool,
    pub asset_size_bytes: u64,
    pub published_at: Option<String>,
    pub modules: Option<GeoForgeModuleSelection>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DbUpdateBatchResult {
    pub checked: bool,
    pub checked_at_epoch: u64,
    pub updates: Vec<InstalledDbUpdate>,
}

#[tauri::command]
pub async fn add_offline_db(
    state: State<'_, AppState>,
    name: String,
    path: String,
) -> Result<ProviderMeta, String> {
    let clean_path = path.trim().to_string();
    if clean_path.starts_with("content://") {
        return Err(
            "Android content URIs cannot be memory-mapped directly. Use the Database Hub below to download GeoForge V3 or public DBs into app storage."
                .into(),
        );
    }

    let id = slugify_id(&name, "db");
    let src_path = Path::new(&clean_path);
    let is_zip = src_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("zip"))
        .unwrap_or(false);

    let effective_path: PathBuf = if is_zip {
        let dest_dir = {
            let mut guard = state.inner.write().await;
            guard.offline_dbs.remove(&id);
            guard.databases_dir().join(&id)
        };
        if dest_dir.exists() {
            let _ = std::fs::remove_dir_all(&dest_dir);
        }
        std::fs::create_dir_all(&dest_dir).map_err(|e| e.to_string())?;
        extract_zip_filtered(src_path, &dest_dir, |_| true).map_err(|e| e.to_string())?;
        dest_dir
    } else {
        src_path.to_path_buf()
    };

    let db = OfflineDb::open_auto(&id, name.trim(), &effective_path).map_err(|e| e.to_string())?;
    let meta = db.metadata();

    let mut guard = state.inner.write().await;
    guard.config.offline_dbs.retain(|d| d.id != id);
    guard.config.offline_dbs.push(OfflineDbConfig {
        id: id.clone(),
        name: name.trim().to_string(),
        path: effective_path.display().to_string(),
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

    let (local_ver, proxy) = {
        let guard = state.inner.read().await;
        let ver = guard
            .config
            .offline_dbs
            .iter()
            .find(|d| d.catalog_id.as_deref() == Some(entry_id.as_str()) || d.id == entry_id)
            .and_then(|d| d.version.clone());
        (ver, guard.config.settings.effective_proxy())
    };

    check_github_update(
        &repo,
        &asset_name,
        local_ver.as_deref(),
        None,
        proxy.as_deref(),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn check_all_db_updates(
    state: State<'_, AppState>,
    force: Option<bool>,
) -> Result<DbUpdateBatchResult, String> {
    let now_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let (mode, interval_hours, last_check, installed, proxy) = {
        let guard = state.inner.read().await;
        (
            guard.config.settings.db_update_mode,
            guard.config.settings.db_update_interval_hours,
            guard.config.settings.last_db_check_epoch,
            guard.config.offline_dbs.clone(),
            guard.config.settings.effective_proxy(),
        )
    };

    let force_run = force.unwrap_or(false);
    if !force_run {
        if mode == DbUpdateMode::Off {
            return Ok(DbUpdateBatchResult {
                checked: false,
                checked_at_epoch: last_check,
                updates: Vec::new(),
            });
        }
        let interval_secs = (interval_hours as u64).saturating_mul(3600);
        if interval_secs > 0 && last_check > 0 && now_epoch.saturating_sub(last_check) < interval_secs {
            return Ok(DbUpdateBatchResult {
                checked: false,
                checked_at_epoch: last_check,
                updates: Vec::new(),
            });
        }
    }

    let catalog = default_catalog();
    let mut updates = Vec::new();

    for db in installed {
        let entry_id = db.catalog_id.as_deref().unwrap_or(db.id.as_str());
        let Some(entry) = catalog.iter().find(|e| e.id == entry_id) else {
            continue;
        };
        let DbSourceKind::GitHubRelease {
            ref repo,
            ref asset_name,
        } = entry.source
        else {
            continue;
        };

        if let Ok(res) = check_github_update(
            repo,
            asset_name,
            db.version.as_deref(),
            None,
            proxy.as_deref(),
        )
        .await
        {
            if res.update_available {
                updates.push(InstalledDbUpdate {
                    entry_id: entry.id.clone(),
                    name: entry.name.clone(),
                    local_version: res.local_version,
                    remote_version: res.remote_version,
                    update_available: true,
                    asset_size_bytes: res.asset_size_bytes,
                    published_at: res.published_at,
                    modules: db.modules.clone(),
                });
            }
        }
    }

    {
        let mut guard = state.inner.write().await;
        guard.config.settings.last_db_check_epoch = now_epoch;
        let _ = guard.save_config();
    }

    Ok(DbUpdateBatchResult {
        checked: true,
        checked_at_epoch: now_epoch,
        updates,
    })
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

    let (dest_root, effective_token, proxy) = {
        let mut guard = state.inner.write().await;
        guard.offline_dbs.remove(&entry.id);
        let tk = token.filter(|s| !s.trim().is_empty());
        (
            guard.databases_dir(),
            tk,
            guard.config.settings.effective_proxy(),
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