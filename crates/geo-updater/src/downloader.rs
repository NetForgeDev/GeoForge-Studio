use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use flate2::read::GzDecoder;
use futures_util::StreamExt;
use geo_core::GeoError;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use zip::ZipArchive;

use crate::catalog::{
    should_extract_geoforge_entry, DbArchiveFormat, DbCatalogEntry, DbSourceKind,
    GeoForgeModuleSelection,
};
use crate::github::check_github_update;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DownloadPhase {
    Resolving,
    Downloading,
    Extracting,
    Finalizing,
    Completed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub entry_id: String,
    pub phase: DownloadPhase,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstallOutcome {
    pub entry_id: String,
    pub installed_path: PathBuf,
    pub version: Option<String>,
    pub files_extracted: usize,
    pub total_size_bytes: u64,
}

pub async fn download_and_install<F>(
    entry: &DbCatalogEntry,
    dest_root: &Path,
    token: Option<&str>,
    modules: Option<&GeoForgeModuleSelection>,
    proxy: Option<&str>,
    mut on_progress: F,
) -> Result<InstallOutcome, GeoError>
where
    F: FnMut(DownloadProgress),
{
    fs::create_dir_all(dest_root)?;

    on_progress(DownloadProgress {
        entry_id: entry.id.clone(),
        phase: DownloadPhase::Resolving,
        downloaded_bytes: 0,
        total_bytes: None,
        percent: None,
    });

    let (download_url, version) = match &entry.source {
        DbSourceKind::GitHubRelease { repo, asset_name } => {
            let info = check_github_update(repo, asset_name, None, token, proxy).await?;
            (info.download_url, Some(info.remote_version))
        }
        DbSourceKind::DirectUrl { url } => {
            let resolved = if url.contains("{token}") {
                let tk = token.filter(|s| !s.trim().is_empty()).ok_or_else(|| {
                    GeoError::Provider("this database source requires a token".into())
                })?;
                url.replace("{token}", tk.trim())
            } else {
                url.clone()
            };
            (resolved, None)
        }
    };

    let mut builder = Client::builder()
        .timeout(Duration::from_secs(600))
        .user_agent(concat!("GeoForge-Studio/", env!("CARGO_PKG_VERSION")));
    if let Some(p) = proxy.filter(|s| !s.trim().is_empty()) {
        let prx = reqwest::Proxy::all(p.trim())
            .map_err(|e| GeoError::Provider(format!("invalid proxy: {e}")))?;
        builder = builder.proxy(prx);
    }
    let client = builder
        .build()
        .map_err(|e| GeoError::Provider(e.to_string()))?;

    let mut resp = client
        .get(&download_url)
        .send()
        .await
        .map_err(|e| GeoError::Provider(format!("download request failed: {e}")))?;
    if resp.status().as_u16() == 404 {
        if let Some(prev_url) = dbip_prev_month_url(&download_url) {
            if let Ok(fallback) = client.get(&prev_url).send().await {
                if fallback.status().is_success() {
                    resp = fallback;
                }
            }
        }
    }
    if !resp.status().is_success() {
        return Err(GeoError::Provider(format!(
            "download failed with HTTP {}",
            resp.status().as_u16()
        )));
    }

    let total_bytes = resp.content_length();
    let part_path = dest_root.join(format!(".{}.part", entry.id));
    let mut part_file = File::create(&part_path)?;
    let mut downloaded: u64 = 0;
    let mut stream = resp.bytes_stream();
    let mut last_emit = Instant::now();
    let mut last_pct: i32 = -1;

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| GeoError::Provider(format!("stream interrupted: {e}")))?;
        part_file.write_all(&bytes)?;
        downloaded += bytes.len() as u64;
        let percent = total_bytes
            .filter(|&t| t > 0)
            .map(|t| ((downloaded as f64 / t as f64) * 100.0).min(100.0) as f32);
        let pct_i = percent.map(|p| p as i32).unwrap_or(-1);
        let is_done = total_bytes == Some(downloaded);
        if is_done || pct_i != last_pct || last_emit.elapsed() >= Duration::from_millis(100) {
            last_emit = Instant::now();
            last_pct = pct_i;
            on_progress(DownloadProgress {
                entry_id: entry.id.clone(),
                phase: DownloadPhase::Downloading,
                downloaded_bytes: downloaded,
                total_bytes,
                percent,
            });
        }
    }
    part_file.flush()?;
    drop(part_file);

    on_progress(DownloadProgress {
        entry_id: entry.id.clone(),
        phase: DownloadPhase::Extracting,
        downloaded_bytes: downloaded,
        total_bytes,
        percent: Some(100.0),
    });

    let target_path = dest_root.join(&entry.target_name);
    let default_mods = GeoForgeModuleSelection::default();
    let sel = modules.unwrap_or(&default_mods);

    let (files_extracted, total_size_bytes) = match entry.format {
        DbArchiveFormat::GeoForgeV3Zip => {
            let staging = dest_root.join(format!(".{}.staging", entry.id));
            let p_clone = part_path.clone();
            let s_clone = staging.clone();
            let sel_clone = sel.clone();
            let stats = tokio::task::spawn_blocking(move || -> Result<(usize, u64), GeoError> {
                if s_clone.exists() {
                    fs::remove_dir_all(&s_clone)?;
                }
                fs::create_dir_all(&s_clone)?;
                extract_zip_filtered(&p_clone, &s_clone, |name| {
                    should_extract_geoforge_entry(name, &sel_clone)
                })
            })
            .await
            .map_err(|e| GeoError::Provider(format!("extract task failed: {e}")))??;

            on_progress(DownloadProgress {
                entry_id: entry.id.clone(),
                phase: DownloadPhase::Finalizing,
                downloaded_bytes: downloaded,
                total_bytes,
                percent: Some(100.0),
            });
            let t_clone = target_path.clone();
            tokio::task::spawn_blocking(move || safe_swap_path(&staging, &t_clone))
                .await
                .map_err(|e| GeoError::Provider(format!("swap task failed: {e}")))??;
            stats
        }
        DbArchiveFormat::ZipSingleFile => {
            let staging_file = dest_root.join(format!(".{}.staging.bin", entry.id));
            let p_clone = part_path.clone();
            let t_clone = target_path.clone();
            let size = tokio::task::spawn_blocking(move || -> Result<u64, GeoError> {
                let sz = extract_largest_from_zip(&p_clone, &staging_file)?;
                safe_swap_path(&staging_file, &t_clone)?;
                Ok(sz)
            })
            .await
            .map_err(|e| GeoError::Provider(format!("extract task failed: {e}")))??;
            (1, size)
        }
        DbArchiveFormat::GzipSingleFile => {
            let staging_file = dest_root.join(format!(".{}.staging.raw", entry.id));
            let p_clone = part_path.clone();
            let t_clone = target_path.clone();
            let size = tokio::task::spawn_blocking(move || -> Result<u64, GeoError> {
                let sz = extract_gzip(&p_clone, &staging_file)?;
                safe_swap_path(&staging_file, &t_clone)?;
                Ok(sz)
            })
            .await
            .map_err(|e| GeoError::Provider(format!("extract task failed: {e}")))??;
            (1, size)
        }
        DbArchiveFormat::RawFile => {
            let p_clone = part_path.clone();
            let t_clone = target_path.clone();
            tokio::task::spawn_blocking(move || safe_swap_path(&p_clone, &t_clone))
                .await
                .map_err(|e| GeoError::Provider(format!("swap task failed: {e}")))??;
            (1, downloaded)
        }
    };

    if part_path.exists() {
        let _ = fs::remove_file(&part_path);
    }

    on_progress(DownloadProgress {
        entry_id: entry.id.clone(),
        phase: DownloadPhase::Completed,
        downloaded_bytes: downloaded,
        total_bytes,
        percent: Some(100.0),
    });

    Ok(InstallOutcome {
        entry_id: entry.id.clone(),
        installed_path: target_path,
        version,
        files_extracted,
        total_size_bytes,
    })
}

fn dbip_prev_month_url(url: &str) -> Option<String> {
    if !url.starts_with("https://download.db-ip.com/free/") || !url.ends_with(".mmdb.gz") {
        return None;
    }
    let stem = url.strip_suffix(".mmdb.gz")?;
    if stem.len() < 8 {
        return None;
    }
    let (prefix, ym) = stem.split_at(stem.len() - 7);
    let (y_str, m_str) = ym.split_once('-')?;
    let year: i32 = y_str.parse().ok()?;
    let month: u32 = m_str.parse().ok()?;
    let (py, pm) = if month == 1 {
        (year - 1, 12)
    } else if (2..=12).contains(&month) {
        (year, month - 1)
    } else {
        return None;
    };
    Some(format!("{prefix}{py:04}-{pm:02}.mmdb.gz"))
}

/// Safely extracts matching files from a ZIP archive (flattens root folder & blocks ZipSlip).
pub fn extract_zip_filtered(
    zip_path: &Path,
    dest_dir: &Path,
    mut keep: impl FnMut(&str) -> bool,
) -> Result<(usize, u64), GeoError> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file).map_err(|e| GeoError::InvalidDatabase {
        path: zip_path.display().to_string(),
        reason: format!("invalid ZIP archive: {e}"),
    })?;

    let mut count = 0usize;
    let mut total_bytes = 0u64;

    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| GeoError::Provider(e.to_string()))?;
        if entry.is_dir() {
            continue;
        }
        let Some(safe_rel) = entry.enclosed_name() else {
            continue;
        };
        let Some(file_name) = safe_rel.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !keep(file_name) {
            continue;
        }

        let out_path = dest_dir.join(file_name);
        let mut out_file = File::create(&out_path)?;
        total_bytes += io::copy(&mut entry, &mut out_file)?;
        count += 1;
    }

    if count == 0 {
        return Err(GeoError::InvalidDatabase {
            path: zip_path.display().to_string(),
            reason: "no files matched selected modules in archive".into(),
        });
    }
    Ok((count, total_bytes))
}

fn extract_largest_from_zip(zip_path: &Path, dest_file: &Path) -> Result<u64, GeoError> {
    let file = File::open(zip_path)?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| GeoError::Provider(format!("invalid ZIP: {e}")))?;

    let mut best_idx = None;
    let mut best_size = 0u64;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| GeoError::Provider(e.to_string()))?;
        if entry.is_dir() || entry.enclosed_name().is_none() {
            continue;
        }
        let name = entry.name().to_ascii_lowercase();
        if (name.ends_with(".bin") || name.ends_with(".mmdb") || name.ends_with(".csv"))
            && entry.size() >= best_size
        {
            best_size = entry.size();
            best_idx = Some(i);
        }
    }

    let idx = best_idx.ok_or_else(|| {
        GeoError::Provider("no .bin/.mmdb/.csv payload found inside ZIP archive".into())
    })?;
    let mut entry = archive
        .by_index(idx)
        .map_err(|e| GeoError::Provider(e.to_string()))?;
    let mut out = File::create(dest_file)?;
    Ok(io::copy(&mut entry, &mut out)?)
}

pub fn extract_gzip(gz_path: &Path, dest_file: &Path) -> Result<u64, GeoError> {
    let input = File::open(gz_path)?;
    let mut decoder = GzDecoder::new(input);
    let mut out = File::create(dest_file)?;
    Ok(io::copy(&mut decoder, &mut out)?)
}

/// Replaces `dest` with `staging` safely on Windows, Linux, macOS, and Android.
fn safe_swap_path(staging: &Path, dest: &Path) -> Result<(), GeoError> {
    let backup = dest.with_extension("bak_swap");
    if backup.exists() {
        if backup.is_dir() {
            fs::remove_dir_all(&backup)?;
        } else {
            fs::remove_file(&backup)?;
        }
    }

    let had_existing = dest.exists();
    if had_existing {
        fs::rename(dest, &backup)?;
    }

    if let Err(err) = fs::rename(staging, dest) {
        if had_existing && backup.exists() {
            let _ = fs::rename(&backup, dest);
        }
        return Err(err.into());
    }

    if had_existing && backup.exists() {
        if backup.is_dir() {
            let _ = fs::remove_dir_all(&backup);
        } else {
            let _ = fs::remove_file(&backup);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    #[test]
    fn extracts_selected_modules_and_blocks_zipslip() {
        let dir = tempdir().unwrap();
        let zip_path = dir.path().join("GeoForge.Global.zip");
        {
            let f = File::create(&zip_path).unwrap();
            let mut zw = ZipWriter::new(f);
            let opts = SimpleFileOptions::default();

            zw.start_file("dict.json", opts).unwrap();
            zw.write_all(b"{}").unwrap();
            zw.start_file("v4-ranges.bin", opts).unwrap();
            zw.write_all(b"GFR4").unwrap();
            zw.start_file("v4-city.bin", opts).unwrap();
            zw.write_all(b"BIG_CITY").unwrap();
            zw.start_file("../../evil.txt", opts).unwrap();
            zw.write_all(b"nope").unwrap();
            zw.finish().unwrap();
        }

        let staging = dir.path().join("staging");
        fs::create_dir_all(&staging).unwrap();
        let sel = GeoForgeModuleSelection {
            city: false,
            ..Default::default()
        };
        let (count, _) = extract_zip_filtered(&zip_path, &staging, |name| {
            should_extract_geoforge_entry(name, &sel)
        })
        .unwrap();

        assert_eq!(count, 2);
        assert!(staging.join("dict.json").exists());
        assert!(staging.join("v4-ranges.bin").exists());
        assert!(!staging.join("v4-city.bin").exists());
        assert!(!dir.path().join("evil.txt").exists());

        let dest = dir.path().join("geoforge-global");
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("old.bin"), b"old").unwrap();
        safe_swap_path(&staging, &dest).unwrap();
        assert!(dest.join("v4-ranges.bin").exists());
        assert!(!dest.join("old.bin").exists());
    }
}
