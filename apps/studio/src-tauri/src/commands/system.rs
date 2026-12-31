use std::collections::HashMap;
#[cfg(desktop)]
use std::sync::Arc;

use geo_api::{detect_public_ip, ApiProviderConfig, DetectedIp, DnsConfig, DnsResolver};
use geo_core::ProviderMeta;
use geo_updater::{default_catalog, DbCatalogEntry};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_opener::OpenerExt;

use crate::state::{
    normalize_proxy_url, AppSettings, AppState, LocalApiConfig, LocalApiStatus, OfflineDbConfig,
};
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

#[derive(Debug, Serialize)]
pub struct DnsTestResult {
    pub host: String,
    pub ip: String,
    pub latency_ms: u64,
}

#[tauri::command]
pub async fn get_studio_state(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<StudioSnapshot, String> {
    if !state.inner.read().await.initialized {
        let (data_dir, is_portable) =
            crate::resolve_storage_dir(&app).map_err(|e| e.to_string())?;
        state.ensure_initialized(data_dir, is_portable).await;
    }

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
    let (proxy, is_portable) = {
        let guard = state.inner.read().await;
        (guard.config.settings.effective_proxy(), guard.is_portable)
    };
    check_for_app_update(None, proxy.as_deref(), is_portable).await
}

#[tauri::command]
pub async fn read_clipboard_text(
    #[cfg_attr(target_os = "android", allow(unused_variables))] app: AppHandle,
    #[cfg_attr(not(target_os = "android"), allow(unused_variables))] window: tauri::WebviewWindow,
) -> Result<String, String> {
    #[cfg(target_os = "android")]
    {
        read_android_clipboard_coerce(&window).await
    }
    #[cfg(all(mobile, not(target_os = "android")))]
    {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let app_clone = app.clone();
        app.run_on_main_thread(move || {
            let res = app_clone.clipboard().read_text().map_err(|e| e.to_string());
            let _ = tx.send(res);
        })
        .map_err(|e| e.to_string())?;
        rx.await.map_err(|e| e.to_string())?
    }
    #[cfg(not(mobile))]
    {
        tokio::task::spawn_blocking(move || app.clipboard().read_text().map_err(|e| e.to_string()))
            .await
            .map_err(|e| e.to_string())?
    }
}

#[tauri::command]
pub async fn write_clipboard_text(app: AppHandle, text: String) -> Result<String, String> {
    #[cfg(mobile)]
    {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let app_clone = app.clone();
        app.run_on_main_thread(move || {
            let res = app_clone
                .clipboard()
                .write_text(text)
                .map(|_| String::new())
                .map_err(|e| e.to_string());
            let _ = tx.send(res);
        })
        .map_err(|e| e.to_string())?;
        rx.await.map_err(|e| e.to_string())?
    }
    #[cfg(not(mobile))]
    {
        tokio::task::spawn_blocking(move || {
            app.clipboard()
                .write_text(text)
                .map(|_| String::new())
                .map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| e.to_string())?
    }
}

#[cfg(target_os = "android")]
async fn read_android_clipboard_coerce(window: &tauri::WebviewWindow) -> Result<String, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    window
        .with_webview(move |webview| {
            webview.jni_handle().exec(move |env, activity, _webview| {
                let res = read_android_clipboard_jni(env, activity);
                let _ = tx.send(res);
            });
        })
        .map_err(|e| e.to_string())?;
    rx.await.map_err(|e| e.to_string())?
}

#[cfg(target_os = "android")]
fn read_android_clipboard_jni(
    env: &mut jni::JNIEnv<'_>,
    activity: &jni::objects::JObject<'_>,
) -> Result<String, String> {
    use jni::objects::{JString, JValue};

    let service_name = env
        .new_string("clipboard")
        .map_err(|e| format!("JNI new_string: {e}"))?;
    let mgr = env
        .call_method(
            activity,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[JValue::Object(&service_name)],
        )
        .map_err(|e| {
            let _ = env.exception_clear();
            format!("getSystemService: {e}")
        })?
        .l()
        .map_err(|e| e.to_string())?;
    if mgr.is_null() {
        return Err("Android ClipboardManager unavailable".into());
    }

    let has_clip = env
        .call_method(&mgr, "hasPrimaryClip", "()Z", &[])
        .map_err(|e| {
            let _ = env.exception_clear();
            format!("hasPrimaryClip: {e}")
        })?
        .z()
        .map_err(|e| e.to_string())?;
    if !has_clip {
        return Ok(String::new());
    }

    let clip = env
        .call_method(&mgr, "getPrimaryClip", "()Landroid/content/ClipData;", &[])
        .map_err(|e| {
            let _ = env.exception_clear();
            format!("getPrimaryClip: {e}")
        })?
        .l()
        .map_err(|e| e.to_string())?;
    if clip.is_null() {
        return Ok(String::new());
    }

    let count = env
        .call_method(&clip, "getItemCount", "()I", &[])
        .map_err(|e| {
            let _ = env.exception_clear();
            format!("getItemCount: {e}")
        })?
        .i()
        .map_err(|e| e.to_string())?
        .clamp(0, 20);

    let mut parts = Vec::with_capacity(count as usize);
    for idx in 0..count {
        let item = env
            .call_method(
                &clip,
                "getItemAt",
                "(I)Landroid/content/ClipData$Item;",
                &[JValue::Int(idx)],
            )
            .map_err(|e| {
                let _ = env.exception_clear();
                format!("getItemAt: {e}")
            })?
            .l()
            .map_err(|e| e.to_string())?;
        if item.is_null() {
            continue;
        }

        // `coerceToText` converts plain text, HTML/Spanned rich text, URIs, and intents into text.
        let mut piece = match env.call_method(
            &item,
            "coerceToText",
            "(Landroid/content/Context;)Ljava/lang/CharSequence;",
            &[JValue::Object(activity)],
        ) {
            Ok(val) => match val.l() {
                Ok(cs) if !cs.is_null() => char_seq_to_string(env, &cs).unwrap_or_default(),
                _ => String::new(),
            },
            Err(_) => {
                let _ = env.exception_clear();
                String::new()
            }
        };

        if piece.is_empty() {
            if let Ok(val) = env.call_method(&item, "getHtmlText", "()Ljava/lang/String;", &[]) {
                if let Ok(html_obj) = val.l() {
                    if !html_obj.is_null() {
                        let html_str: String = env
                            .get_string(&JString::from(html_obj))
                            .map(Into::into)
                            .unwrap_or_default();
                        piece = strip_basic_html(&html_str);
                    }
                }
            } else {
                let _ = env.exception_clear();
            }
        }

        if !piece.is_empty() {
            parts.push(piece);
        }
    }

    Ok(parts.join("\n"))
}

#[cfg(target_os = "android")]
fn char_seq_to_string(
    env: &mut jni::JNIEnv<'_>,
    cs: &jni::objects::JObject<'_>,
) -> Result<String, String> {
    use jni::objects::JString;

    let jstr_obj = env
        .call_method(cs, "toString", "()Ljava/lang/String;", &[])
        .map_err(|e| {
            let _ = env.exception_clear();
            format!("CharSequence.toString: {e}")
        })?
        .l()
        .map_err(|e| e.to_string())?;
    if jstr_obj.is_null() {
        return Ok(String::new());
    }
    let jstr = JString::from(jstr_obj);
    let text = env
        .get_string(&jstr)
        .map_err(|e| format!("JNI get_string: {e}"))?;
    Ok(text.into())
}

#[cfg(target_os = "android")]
fn strip_basic_html(html: &str) -> String {
    let with_breaks = html
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("</p>", "\n")
        .replace("</div>", "\n")
        .replace("</li>", "\n");
    let mut out = String::with_capacity(with_breaks.len());
    let mut in_tag = false;
    for ch in with_breaks.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .trim()
        .to_string()
}

#[tauri::command]
pub async fn detect_my_ip(
    state: State<'_, AppState>,
    via_proxy: Option<bool>,
) -> Result<DetectedIp, String> {
    let (custom_url, proxy) = {
        let guard = state.inner.read().await;
        (
            guard.config.settings.custom_my_ip_url.clone(),
            guard.config.settings.effective_proxy(),
        )
    };
    detect_public_ip(
        custom_url.as_deref(),
        proxy.as_deref(),
        via_proxy.unwrap_or(false),
    )
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn install_app_update(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let (proxy, is_portable) = {
        let guard = state.inner.read().await;
        (guard.config.settings.effective_proxy(), guard.is_portable)
    };
    download_and_apply_update(&app, None, proxy.as_deref(), is_portable).await
}

#[tauri::command]
pub async fn save_settings(
    state: State<'_, AppState>,
    mut settings: AppSettings,
) -> Result<(), String> {
    settings.history_limit = settings.history_limit.clamp(10, 2000);
    let mut guard = state.inner.write().await;
    let proxy_changed = guard.config.settings.proxy != settings.proxy
        || guard.config.settings.proxy_remote_dns != settings.proxy_remote_dns;
    guard.config.settings = settings;
    if proxy_changed {
        guard.reload_api_providers();
    }
    guard.save_config()
}

#[tauri::command]
pub fn write_text_file(path: String, content: String) -> Result<(), String> {
    if path.trim().is_empty() || path.contains('\0') {
        return Err("Invalid destination file path".into());
    }
    if path.starts_with("content://") {
        return Err("Android content URIs cannot be written directly via filesystem".into());
    }
    let dest = std::path::Path::new(path.trim());
    if let Some(ext) = dest.extension().and_then(|e| e.to_str()) {
        let lower = ext.to_ascii_lowercase();
        if matches!(
            lower.as_str(),
            "exe" | "dll" | "bat" | "cmd" | "ps1" | "msi" | "so" | "dylib" | "app" | "apk"
        ) {
            return Err(format!(
                "Refusing to overwrite executable file type '.{lower}'"
            ));
        }
    }
    std::fs::write(dest, content).map_err(|e| e.to_string())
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
pub async fn test_dns(
    state: State<'_, AppState>,
    dns: DnsConfig,
    proxy: Option<String>,
    host: String,
    proxy_remote_dns: Option<bool>,
) -> Result<DnsTestResult, String> {
    let (saved_remote_dns, saved_proxy) = {
        let guard = state.inner.read().await;
        (
            guard.config.settings.proxy_remote_dns,
            guard.config.settings.effective_proxy(),
        )
    };
    let remote_dns = proxy_remote_dns.unwrap_or(saved_remote_dns);
    let effective_proxy = normalize_proxy_url(proxy.as_deref(), remote_dns).or(saved_proxy);
    let target = if host.trim().is_empty() {
        "github.com".to_string()
    } else {
        host.trim().to_string()
    };

    let started = std::time::Instant::now();
    let resolver = DnsResolver::new(dns, effective_proxy.as_deref()).map_err(|e| e.to_string())?;
    let ip = resolver
        .resolve_to_ip(&target)
        .await
        .map_err(|e| e.to_string())?;

    Ok(DnsTestResult {
        host: target,
        ip: ip.to_string(),
        latency_ms: started.elapsed().as_millis() as u64,
    })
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
