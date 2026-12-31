use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    #[default]
    Get,
    Post,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ApiAuth {
    #[default]
    None,
    PathToken {
        token: String,
    },
    QueryParam {
        key: String,
        token: String,
    },
    Header {
        name: String,
        value: String,
    },
    Bearer {
        token: String,
    },
    Basic {
        username: String,
        password: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BatchRequestStyle {
    /// Sends `{"<body_key>": ["ip1", "ip2"]}` (e.g. GeoForge Worker `/batch`).
    #[default]
    ObjectField,
    /// Sends a top-level JSON array `["ip1", "ip2"]` (e.g. ip-api.com `/batch`).
    RawArray,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchConfig {
    pub url_template: String,
    #[serde(default)]
    pub style: BatchRequestStyle,
    #[serde(default = "default_batch_key")]
    pub body_key: String,
    #[serde(default)]
    pub response_items_path: Option<String>,
    #[serde(default = "default_max_batch")]
    pub max_items: usize,
}

fn default_batch_key() -> String {
    "ips".to_string()
}

fn default_max_batch() -> usize {
    100
}

/// Dot/bracket JSON path mapping from any provider response into `GeoRecord`.
/// Examples: `"country_code"`, `"country.iso_code"`, `"subdivisions[0].names.en"`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ResponseMapping {
    pub success_path: Option<String>,
    pub success_equals: Option<String>,
    pub error_message_path: Option<String>,
    pub ip: Option<String>,
    pub continent: Option<String>,
    pub continent_code: Option<String>,
    pub country: Option<String>,
    pub country_code: Option<String>,
    pub region: Option<String>,
    pub city: Option<String>,
    pub latitude: Option<String>,
    pub longitude: Option<String>,
    /// Optional combined `"lat,lon"` field (used by ipinfo.io `loc`).
    pub lat_lon_csv: Option<String>,
    pub timezone: Option<String>,
    pub asn: Option<String>,
    pub isp: Option<String>,
    pub is_datacenter: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApiProviderConfig {
    pub id: String,
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    pub url_template: String,
    #[serde(default)]
    pub method: HttpMethod,
    #[serde(default)]
    pub auth: ApiAuth,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub body_template: Option<String>,
    #[serde(default)]
    pub batch: Option<BatchConfig>,
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
    #[serde(default)]
    pub proxy: Option<String>,
    pub mapping: ResponseMapping,
}

fn default_true() -> bool {
    true
}

fn default_timeout_ms() -> u64 {
    8000
}
