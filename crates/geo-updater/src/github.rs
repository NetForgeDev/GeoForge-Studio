use std::time::Duration;

use geo_core::GeoError;
use reqwest::Client;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseAsset {
    pub name: String,
    pub size: u64,
    pub browser_download_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub name: Option<String>,
    pub published_at: Option<String>,
    pub body: Option<String>,
    pub assets: Vec<ReleaseAsset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub repo: String,
    pub local_version: Option<String>,
    pub remote_version: String,
    pub update_available: bool,
    pub published_at: Option<String>,
    pub release_notes: Option<String>,
    pub download_url: String,
    pub asset_size_bytes: u64,
}

/// Builds a shared rustls-backed HTTP client with optional proxy and versioned User-Agent.
pub fn build_http_client(timeout_secs: u64, proxy: Option<&str>) -> Result<Client, GeoError> {
    let mut builder = Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .user_agent(concat!("GeoForge-Studio/", env!("CARGO_PKG_VERSION")));
    if let Some(p) = proxy.filter(|s| !s.trim().is_empty()) {
        let prx = reqwest::Proxy::all(p.trim())
            .map_err(|e| GeoError::Provider(format!("invalid proxy: {e}")))?;
        builder = builder.proxy(prx);
    }
    builder
        .build()
        .map_err(|e| GeoError::Provider(e.to_string()))
}

pub async fn fetch_latest_release(
    repo: &str,
    github_token: Option<&str>,
    proxy: Option<&str>,
) -> Result<ReleaseInfo, GeoError> {
    let client = build_http_client(15, proxy)?;

    let url = format!(
        "https://api.github.com/repos/{}/releases/latest",
        repo.trim()
    );
    let mut req = client
        .get(&url)
        .header("Accept", "application/vnd.github+json");
    if let Some(tk) = github_token.filter(|s| !s.trim().is_empty()) {
        req = req.bearer_auth(tk.trim());
    }

    let resp = req
        .send()
        .await
        .map_err(|e| GeoError::Provider(format!("GitHub API error: {e}")))?;
    if !resp.status().is_success() {
        return Err(GeoError::Provider(format!(
            "GitHub API returned HTTP {} for {repo}",
            resp.status().as_u16()
        )));
    }
    resp.json::<ReleaseInfo>()
        .await
        .map_err(|e| GeoError::Json(e.to_string()))
}

pub async fn check_github_update(
    repo: &str,
    asset_name: &str,
    local_version: Option<&str>,
    github_token: Option<&str>,
    proxy: Option<&str>,
) -> Result<UpdateCheckResult, GeoError> {
    let release = fetch_latest_release(repo, github_token, proxy).await?;
    let asset = release
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case(asset_name))
        .ok_or_else(|| {
            GeoError::NotFound(format!(
                "asset '{asset_name}' not found in {repo} release {}",
                release.tag_name
            ))
        })?;

    let update_available = match local_version {
        Some(local) => local.trim() != release.tag_name.trim(),
        None => true,
    };

    Ok(UpdateCheckResult {
        repo: repo.to_string(),
        local_version: local_version.map(ToString::to_string),
        remote_version: release.tag_name,
        update_available,
        published_at: release.published_at,
        release_notes: release.body,
        download_url: asset.browser_download_url.clone(),
        asset_size_bytes: asset.size,
    })
}
