use std::sync::Arc;

use geo_api::{ApiProviderConfig, HttpGeoProvider};
use geo_core::{GeoProvider, GeoRecord, ProviderMeta};
use tauri::State;

use super::slugify_id;
use crate::state::AppState;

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
        effective.proxy = guard.config.settings.effective_proxy();
    }
    let client = HttpGeoProvider::new(effective).map_err(|e| e.to_string())?;
    let meta = client.metadata();

    if let Some(existing) = guard
        .config
        .api_providers
        .iter_mut()
        .find(|a| a.id == config.id)
    {
        *existing = config.clone();
    } else {
        guard.config.api_providers.push(config.clone());
    }
    guard
        .api_providers
        .insert(config.id.clone(), Arc::new(client));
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
        config.proxy = guard.config.settings.effective_proxy();
    }
    let client = HttpGeoProvider::new(config).map_err(|e| e.to_string())?;
    let target = if test_ip.trim().is_empty() {
        "8.8.8.8"
    } else {
        test_ip.trim()
    };
    client.lookup(target).await.map_err(|e| e.to_string())
}
