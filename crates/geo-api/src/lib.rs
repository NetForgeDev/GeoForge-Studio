pub mod client;
pub mod config;
pub mod dns;
pub mod mapper;
pub mod myip;
pub mod presets;

pub use client::HttpGeoProvider;
pub use config::{
    ApiAuth, ApiProviderConfig, BatchConfig, BatchRequestStyle, HttpMethod, ResponseMapping,
};
pub use dns::{extract_hostname, DnsConfig, DnsIpPreference, DnsProtocol, DnsResolver};
pub use myip::{detect_public_ip, DetectedIp};
pub use presets::builtin_presets;
