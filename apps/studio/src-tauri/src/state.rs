use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use geo_api::{builtin_presets, ApiProviderConfig, DnsConfig, HttpGeoProvider};
use geo_core::{GeoProvider, ProviderMeta};
use geo_db::OfflineDb;
use geo_updater::GeoForgeModuleSelection;
use serde::{Deserialize, Serialize};
use tokio::sync::RwLock;

#[cfg(desktop)]
use crate::local_server::LocalServerManager;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OfflineDbConfig {
    pub id: String,
    pub name: String,
    pub path: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub catalog_id: Option<String>,
    #[serde(default)]
    pub modules: Option<GeoForgeModuleSelection>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default = "default_lang")]
    pub language: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub proxy: Option<String>,
    #[serde(default = "default_true")]
    pub proxy_remote_dns: bool,
    #[serde(default = "default_doh")]
    pub doh_url: String,
    #[serde(default)]
    pub dns: DnsConfig,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default = "default_history_limit")]
    pub history_limit: usize,
    #[serde(default)]
    pub custom_my_ip_url: Option<String>,
    #[serde(default)]
    pub db_update_mode: DbUpdateMode,
    #[serde(default = "default_db_check_interval_hours")]
    pub db_update_interval_hours: u32,
    #[serde(default)]
    pub last_db_check_epoch: u64,
}

fn default_lang() -> String {
    "en".into()
}

fn default_theme() -> String {
    "midnight".into()
}

fn default_doh() -> String {
    "https://cloudflare-dns.com/dns-query".into()
}

fn default_history_limit() -> usize {
    100
}

fn default_db_check_interval_hours() -> u32 {
    168
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DbUpdateMode {
    Off,
    #[default]
    Notify,
    AutoUpdate,
}

fn default_bind_host() -> String {
    "127.0.0.1".into()
}

fn default_local_port() -> u16 {
    8787
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalApiConfig {
    #[serde(default = "default_bind_host")]
    pub bind_host: String,
    #[serde(default = "default_local_port")]
    pub port: u16,
    #[serde(default)]
    pub default_source_id: Option<String>,
    #[serde(default)]
    pub require_token: bool,
    #[serde(default)]
    pub token: String,
    #[serde(default = "default_true")]
    pub cors_enabled: bool,
    #[serde(default)]
    pub auto_start: bool,
}

impl Default for LocalApiConfig {
    fn default() -> Self {
        Self {
            bind_host: default_bind_host(),
            port: default_local_port(),
            default_source_id: None,
            require_token: false,
            token: String::new(),
            cors_enabled: true,
            auto_start: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct LocalApiStatus {
    pub running: bool,
    pub bind_host: String,
    pub port: u16,
    pub base_url: String,
    pub lan_url: Option<String>,
    pub requests_served: u64,
    pub uptime_secs: u64,
    pub active_source: Option<String>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            language: default_lang(),
            theme: default_theme(),
            proxy: None,
            proxy_remote_dns: true,
            doh_url: default_doh(),
            dns: DnsConfig::default(),
            auto_check_updates: true,
            history_limit: default_history_limit(),
            custom_my_ip_url: None,
            db_update_mode: DbUpdateMode::Notify,
            db_update_interval_hours: default_db_check_interval_hours(),
            last_db_check_epoch: 0,
        }
    }
}

impl AppSettings {
    /// Returns the effective proxy URL, upgrading `socks5://` to `socks5h://` when
    /// remote DNS resolution via SOCKS5 is enabled (prevents local DNS poisoning/filtering).
    pub fn effective_proxy(&self) -> Option<String> {
        normalize_proxy_url(self.proxy.as_deref(), self.proxy_remote_dns)
    }
}

pub fn normalize_proxy_url(raw: Option<&str>, remote_dns: bool) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    if remote_dns {
        if let Some(rest) = trimmed.strip_prefix("socks5://") {
            return Some(format!("socks5h://{rest}"));
        }
    }
    Some(trimmed.to_string())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub offline_dbs: Vec<OfflineDbConfig>,
    #[serde(default = "builtin_presets")]
    pub api_providers: Vec<ApiProviderConfig>,
    #[serde(default)]
    pub settings: AppSettings,
    #[serde(default)]
    pub local_api: LocalApiConfig,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            offline_dbs: Vec::new(),
            api_providers: builtin_presets(),
            settings: AppSettings::default(),
            local_api: LocalApiConfig::default(),
        }
    }
}

pub struct InnerState {
    pub initialized: bool,
    pub data_dir: PathBuf,
    pub is_portable: bool,
    pub config_path: PathBuf,
    pub config: AppConfig,
    pub offline_dbs: HashMap<String, Arc<OfflineDb>>,
    pub api_providers: HashMap<String, Arc<HttpGeoProvider>>,
    pub load_errors: HashMap<String, String>,
}

impl InnerState {
    pub fn placeholder() -> Self {
        Self {
            initialized: false,
            data_dir: PathBuf::new(),
            is_portable: false,
            config_path: PathBuf::new(),
            config: AppConfig::default(),
            offline_dbs: HashMap::new(),
            api_providers: HashMap::new(),
            load_errors: HashMap::new(),
        }
    }

    pub fn load(data_dir: PathBuf, is_portable: bool) -> Self {
        let _ = fs::create_dir_all(&data_dir);
        let _ = fs::create_dir_all(data_dir.join("databases"));
        let config_path = data_dir.join("config.json");

        let mut config: AppConfig = fs::read_to_string(&config_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        // Prune legacy unconfigured placeholder GeoForge Worker preset automatically
        config.api_providers.retain(|a| {
            !(a.id == "geoforge-worker"
                && !a.enabled
                && a.url_template.contains("your-subdomain.workers.dev"))
        });

        let mut state = Self {
            initialized: true,
            data_dir,
            is_portable,
            config_path,
            config,
            offline_dbs: HashMap::new(),
            api_providers: HashMap::new(),
            load_errors: HashMap::new(),
        };
        state.reload_all_providers();
        state
    }

    pub fn databases_dir(&self) -> PathBuf {
        self.data_dir.join("databases")
    }

    pub fn save_config(&self) -> Result<(), String> {
        let tmp = self.config_path.with_extension("json.tmp");
        let body = serde_json::to_string_pretty(&self.config).map_err(|e| e.to_string())?;
        fs::write(&tmp, body).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &self.config_path).map_err(|e| e.to_string())
    }

    pub fn reload_all_providers(&mut self) {
        self.offline_dbs.clear();
        self.load_errors.clear();

        for db_cfg in &self.config.offline_dbs {
            match OfflineDb::open_auto(&db_cfg.id, &db_cfg.name, Path::new(&db_cfg.path)) {
                Ok(db) => {
                    self.offline_dbs.insert(db_cfg.id.clone(), Arc::new(db));
                }
                Err(err) => {
                    self.load_errors.insert(db_cfg.id.clone(), err.to_string());
                }
            }
        }

        self.reload_api_providers();
    }

    pub fn reload_api_providers(&mut self) {
        self.api_providers.clear();
        for api_cfg in &self.config.api_providers {
            self.load_errors.remove(&api_cfg.id);
        }

        let global_proxy = self.config.settings.effective_proxy();
        for api_cfg in &self.config.api_providers {
            let mut effective = api_cfg.clone();
            if effective.proxy.as_deref().unwrap_or("").trim().is_empty() {
                effective.proxy = global_proxy.clone();
            }
            match HttpGeoProvider::new(effective) {
                Ok(client) => {
                    self.api_providers
                        .insert(api_cfg.id.clone(), Arc::new(client));
                }
                Err(err) => {
                    self.load_errors.insert(api_cfg.id.clone(), err.to_string());
                }
            }
        }
    }

    pub fn collect_provider_metas(&self) -> Vec<ProviderMeta> {
        let mut list = Vec::new();
        for cfg in &self.config.offline_dbs {
            if let Some(db) = self.offline_dbs.get(&cfg.id) {
                let mut meta = db.metadata();
                if meta.version.is_none() {
                    meta.version = cfg.version.clone();
                }
                list.push(meta);
            }
        }
        for cfg in &self.config.api_providers {
            if let Some(api) = self.api_providers.get(&cfg.id) {
                list.push(api.metadata());
            }
        }
        list
    }
}

pub struct AppState {
    pub inner: Arc<RwLock<InnerState>>,
    #[cfg(desktop)]
    pub local_server: LocalServerManager,
}

impl AppState {
    pub fn new_pending() -> Self {
        Self {
            inner: Arc::new(RwLock::new(InnerState::placeholder())),
            #[cfg(desktop)]
            local_server: LocalServerManager::new(),
        }
    }

    pub async fn ensure_initialized(&self, data_dir: PathBuf, is_portable: bool) {
        if self.inner.read().await.initialized {
            return;
        }
        let mut guard = self.inner.write().await;
        if !guard.initialized {
            *guard = InnerState::load(data_dir, is_portable);
        }
    }
}
