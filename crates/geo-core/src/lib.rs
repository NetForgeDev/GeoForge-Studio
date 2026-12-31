pub mod error;
pub mod ip;
pub mod model;
pub mod provider;

pub use error::GeoError;
pub use ip::{
    extract_first_target, extract_targets_from_text, is_datacenter_isp, iso_to_flag, normalize_ip,
    summarize_v4_range, summarize_v6_range,
};
pub use model::{
    GeoRecord, IpRange, IpType, ProviderCapabilities, ProviderKind, ProviderMeta, ReverseField,
    ReverseIpVersion, ReverseOutput, ReverseQuery, ReverseResult,
};
pub use provider::{GeoProvider, ReverseGeoProvider};
