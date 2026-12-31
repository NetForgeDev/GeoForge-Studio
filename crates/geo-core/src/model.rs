use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum IpType {
    IPv4,
    IPv6,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GeoRecord {
    pub success: bool,
    pub source_id: String,
    pub ip: Option<String>,
    pub query: String,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub ip_type: Option<IpType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub continent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub continent_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub country_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latitude: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub longitude: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asn: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub isp: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_datacenter: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latency_us: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl GeoRecord {
    pub fn empty_success(
        source_id: impl Into<String>,
        ip: String,
        query: String,
        ip_type: IpType,
    ) -> Self {
        Self {
            success: true,
            source_id: source_id.into(),
            ip: Some(ip),
            query,
            ip_type: Some(ip_type),
            continent: None,
            continent_code: None,
            country: None,
            country_code: None,
            flag: None,
            region: None,
            city: None,
            latitude: None,
            longitude: None,
            timezone: None,
            asn: None,
            isp: None,
            is_datacenter: None,
            latency_us: None,
            message: None,
        }
    }

    pub fn failure(
        source_id: impl Into<String>,
        ip: Option<String>,
        query: String,
        ip_type: Option<IpType>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            success: false,
            source_id: source_id.into(),
            ip,
            query,
            ip_type,
            continent: None,
            continent_code: None,
            country: None,
            country_code: None,
            flag: None,
            region: None,
            city: None,
            latitude: None,
            longitude: None,
            timezone: None,
            asn: None,
            isp: None,
            is_datacenter: None,
            latency_us: None,
            message: Some(message.into()),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReverseField {
    Country,
    Asn,
    Isp,
    State,
    Timezone,
    City,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReverseIpVersion {
    #[default]
    Both,
    V4,
    V6,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReverseQuery {
    pub field: ReverseField,
    pub query: String,
    #[serde(default)]
    pub ip_version: ReverseIpVersion,
    #[serde(default)]
    pub as_cidr: bool,
    #[serde(default = "default_reverse_limit")]
    pub limit: usize,
}

fn default_reverse_limit() -> usize {
    5000
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IpRange {
    pub start: String,
    pub end: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ReverseOutput {
    Ranges(Vec<IpRange>),
    Cidrs(Vec<String>),
}

impl ReverseOutput {
    pub fn len(&self) -> usize {
        match self {
            Self::Ranges(v) => v.len(),
            Self::Cidrs(v) => v.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReverseResult {
    pub success: bool,
    pub source_id: String,
    pub field: ReverseField,
    pub query: String,
    pub ipv4_count: usize,
    pub ipv6_count: usize,
    pub ipv4: ReverseOutput,
    pub ipv6: ReverseOutput,
    pub latency_us: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderKind {
    GeoForgeV3,
    MaxMindMmdb,
    Ip2LocationBin,
    Csv,
    HttpApi,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProviderCapabilities {
    pub ipv4: bool,
    pub ipv6: bool,
    pub country: bool,
    pub asn: bool,
    pub state: bool,
    pub city: bool,
    pub reverse: bool,
    pub batch: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderMeta {
    pub id: String,
    pub name: String,
    pub kind: ProviderKind,
    pub capabilities: ProviderCapabilities,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
}
