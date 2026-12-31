pub mod catalog;
pub mod downloader;
pub mod github;

pub use catalog::{
    default_catalog, should_extract_geoforge_entry, DbArchiveFormat, DbCatalogEntry, DbSourceKind,
    GeoForgeModuleSelection,
};
pub use downloader::{download_and_install, DownloadPhase, DownloadProgress, InstallOutcome};
pub use github::{
    build_http_client, check_github_update, fetch_latest_release, ReleaseAsset, ReleaseInfo,
    UpdateCheckResult,
};
