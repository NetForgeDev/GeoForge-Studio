use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use geo_updater::{fetch_latest_release, ReleaseAsset};
use reqwest::Client;
use serde::Serialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};

pub const APP_REPO: &str = "NetForgeDev/GeoForge-Studio";

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallStrategy {
    AutoRestart,
    RunInstaller,
    OpenRelease,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppUpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub published_at: Option<String>,
    pub release_notes: Option<String>,
    pub release_url: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size_bytes: Option<u64>,
    pub install_strategy: InstallStrategy,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AppUpdatePhase {
    Downloading,
    Verifying,
    Installing,
    Restarting,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppUpdateProgress {
    pub phase: AppUpdatePhase,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<f32>,
}

pub async fn check_for_app_update(
    github_token: Option<&str>,
    proxy: Option<&str>,
    is_portable: bool,
) -> Result<AppUpdateInfo, String> {
    let release = fetch_latest_release(APP_REPO, github_token, proxy)
        .await
        .map_err(|e| e.to_string())?;

    let current = env!("CARGO_PKG_VERSION").to_string();
    let update_available = parse_semver(&release.tag_name) > parse_semver(&current);
    let release_url = format!(
        "https://github.com/{APP_REPO}/releases/tag/{}",
        release.tag_name
    );
    let (asset, strategy) = select_platform_asset(&release.assets, is_portable);

    Ok(AppUpdateInfo {
        current_version: current,
        latest_version: release.tag_name,
        update_available,
        published_at: release.published_at,
        release_notes: release.body,
        release_url,
        asset_name: asset.map(|a| a.name.clone()),
        asset_url: asset.map(|a| a.browser_download_url.clone()),
        asset_size_bytes: asset.map(|a| a.size),
        install_strategy: strategy,
    })
}

pub async fn download_and_apply_update(
    app: &AppHandle,
    github_token: Option<&str>,
    proxy: Option<&str>,
    is_portable: bool,
) -> Result<String, String> {
    let release = fetch_latest_release(APP_REPO, github_token, proxy)
        .await
        .map_err(|e| e.to_string())?;

    let (asset_opt, strategy) = select_platform_asset(&release.assets, is_portable);
    let asset = asset_opt.ok_or_else(|| {
        "No matching update package found for this platform in the latest release".to_string()
    })?;

    if strategy == InstallStrategy::OpenRelease {
        return Ok(asset.browser_download_url.clone());
    }

    let client = build_http_client(proxy)?;
    let expected_sha256 = fetch_expected_sha256(&client, &release.assets, &asset.name).await;

    let update_dir = std::env::temp_dir().join("geoforge-studio-update");
    fs::create_dir_all(&update_dir).map_err(|e| e.to_string())?;
    let download_path = update_dir.join(&asset.name);

    let mut req = client.get(&asset.browser_download_url);
    if let Some(tk) = github_token.filter(|s| !s.trim().is_empty()) {
        req = req.bearer_auth(tk.trim());
    }
    let resp = req
        .send()
        .await
        .map_err(|e| format!("Failed to download update: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Update download failed with HTTP {}",
            resp.status().as_u16()
        ));
    }

    let total_bytes = resp.content_length().or(Some(asset.size));
    let mut out_file = File::create(&download_path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let mut stream = resp.bytes_stream();
    let mut last_emit = Instant::now();
    let mut last_pct: i32 = -1;

    while let Some(chunk) = stream.next().await {
        let bytes = chunk.map_err(|e| format!("Download interrupted: {e}"))?;
        out_file.write_all(&bytes).map_err(|e| e.to_string())?;
        hasher.update(&bytes);
        downloaded += bytes.len() as u64;
        let percent = total_bytes
            .filter(|&t| t > 0)
            .map(|t| ((downloaded as f64 / t as f64) * 100.0).min(100.0) as f32);
        let pct_i = percent.map(|p| p as i32).unwrap_or(-1);
        let is_done = total_bytes == Some(downloaded);
        if is_done || pct_i != last_pct || last_emit.elapsed() >= Duration::from_millis(100) {
            last_emit = Instant::now();
            last_pct = pct_i;
            emit_progress(
                app,
                AppUpdatePhase::Downloading,
                downloaded,
                total_bytes,
                percent,
            );
        }
    }
    out_file.flush().map_err(|e| e.to_string())?;
    drop(out_file);

    emit_progress(
        app,
        AppUpdatePhase::Verifying,
        downloaded,
        total_bytes,
        Some(100.0),
    );
    let expected = expected_sha256.ok_or_else(|| {
        let _ = fs::remove_file(&download_path);
        "SHA256SUMS.txt is missing or does not contain this package; update aborted for safety"
            .to_string()
    })?;
    let actual: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if !actual.eq_ignore_ascii_case(&expected) {
        let _ = fs::remove_file(&download_path);
        return Err("SHA-256 checksum verification failed; update aborted for safety".into());
    }

    emit_progress(
        app,
        AppUpdatePhase::Installing,
        downloaded,
        total_bytes,
        Some(100.0),
    );
    apply_platform_package(app, &download_path, is_portable)?;
    Ok(download_path.display().to_string())
}

fn emit_progress(
    app: &AppHandle,
    phase: AppUpdatePhase,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    percent: Option<f32>,
) {
    let _ = app.emit(
        "app-update-progress",
        &AppUpdateProgress {
            phase,
            downloaded_bytes,
            total_bytes,
            percent,
        },
    );
}

fn build_http_client(proxy: Option<&str>) -> Result<Client, String> {
    let mut builder = Client::builder()
        .timeout(Duration::from_secs(600))
        .user_agent(concat!("GeoForge-Studio/", env!("CARGO_PKG_VERSION")));
    if let Some(p) = proxy.filter(|s| !s.trim().is_empty()) {
        let prx = reqwest::Proxy::all(p.trim()).map_err(|e| format!("Invalid proxy: {e}"))?;
        builder = builder.proxy(prx);
    }
    builder.build().map_err(|e| e.to_string())
}

async fn fetch_expected_sha256(
    client: &Client,
    assets: &[ReleaseAsset],
    target_name: &str,
) -> Option<String> {
    let sums = assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))?;
    let text = client
        .get(&sums.browser_download_url)
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(name)) = (parts.next(), parts.next()) else {
            continue;
        };
        let clean_name = name.trim_start_matches('*');
        if clean_name.eq_ignore_ascii_case(target_name) && hash.len() == 64 {
            return Some(hash.to_string());
        }
    }
    None
}

fn select_platform_asset<'a>(
    assets: &'a [ReleaseAsset],
    is_portable: bool,
) -> (Option<&'a ReleaseAsset>, InstallStrategy) {
    #[cfg(target_os = "windows")]
    {
        if is_portable {
            let found = assets.iter().find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.contains("portable") && n.ends_with(".zip")
            });
            return (found, InstallStrategy::AutoRestart);
        }
        let setup = assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with("-installer.exe") || n.ends_with("-setup.exe")
            })
            .or_else(|| {
                assets
                    .iter()
                    .find(|a| a.name.to_ascii_lowercase().ends_with(".msi"))
            });
        return (setup, InstallStrategy::RunInstaller);
    }

    #[cfg(target_os = "linux")]
    {
        let _ = is_portable;
        let is_arm = std::env::consts::ARCH == "aarch64";
        let arch_ok = |n: &str| {
            if is_arm {
                n.contains("aarch64") || n.contains("arm64")
            } else {
                !n.contains("aarch64") && !n.contains("arm64")
            }
        };
        if std::env::var_os("APPIMAGE").is_some() {
            let found = assets.iter().find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".appimage") && arch_ok(&n)
            });
            return (found, InstallStrategy::AutoRestart);
        }
        if Path::new("/usr/bin/dpkg").exists() {
            if let Some(deb) = assets.iter().find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".deb") && arch_ok(&n)
            }) {
                return (Some(deb), InstallStrategy::RunInstaller);
            }
        }
        if Path::new("/usr/bin/rpm").exists() {
            if let Some(rpm) = assets.iter().find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".rpm") && arch_ok(&n)
            }) {
                return (Some(rpm), InstallStrategy::RunInstaller);
            }
        }
        let found = assets.iter().find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.ends_with(".appimage") && arch_ok(&n)
        });
        return (found, InstallStrategy::RunInstaller);
    }

    #[cfg(target_os = "macos")]
    {
        let _ = is_portable;
        let is_arm = std::env::consts::ARCH == "aarch64";
        let found = assets.iter().find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.ends_with(".dmg")
                && if is_arm {
                    n.contains("aarch64") || n.contains("arm64")
                } else {
                    n.contains("x64") || n.contains("x86_64")
                }
        });
        return (found, InstallStrategy::RunInstaller);
    }

    #[cfg(target_os = "android")]
    {
        let _ = is_portable;
        let found = assets
            .iter()
            .find(|a| a.name.to_ascii_lowercase().ends_with(".apk"));
        return (found, InstallStrategy::OpenRelease);
    }

    #[cfg(not(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "macos",
        target_os = "android"
    )))]
    {
        let _ = (assets, is_portable);
        (None, InstallStrategy::OpenRelease)
    }
}

fn apply_platform_package(
    app: &AppHandle,
    package_path: &Path,
    is_portable: bool,
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::process::Command;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        if is_portable {
            let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let exe_dir = current_exe
                .parent()
                .ok_or_else(|| "Unable to locate executable directory".to_string())?;
            let staged_exe = exe_dir.join(".GeoForge.update.tmp.exe");
            extract_exe_from_portable_zip(package_path, &staged_exe)?;

            let script_path = std::env::temp_dir().join("geoforge_apply_update.bat");
            let pid = std::process::id();
            let script = format!(
                "@echo off\r\n\
                 setlocal\r\n\
                 set /a retries=0\r\n\
                 :wait\r\n\
                 tasklist /FI \"PID eq {pid}\" 2>NUL | find /I \"{pid}\" >NUL\r\n\
                 if \"%ERRORLEVEL%\"==\"0\" (\r\n\
                   set /a retries+=1\r\n\
                   if %retries% GEQ 20 goto apply\r\n\
                   timeout /t 1 /nobreak >NUL\r\n\
                   goto wait\r\n\
                 )\r\n\
                 :apply\r\n\
                 move /Y \"{staged}\" \"{target}\" >NUL\r\n\
                 start \"\" \"{target}\"\r\n\
                 del /F /Q \"{pkg}\" >NUL 2>&1\r\n\
                 del \"%~f0\" >NUL 2>&1\r\n",
                pid = pid,
                staged = staged_exe.display(),
                target = current_exe.display(),
                pkg = package_path.display()
            );
            fs::write(&script_path, script).map_err(|e| e.to_string())?;

            emit_progress(app, AppUpdatePhase::Restarting, 0, None, Some(100.0));
            Command::new("cmd")
                .args(["/C", &script_path.display().to_string()])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("Failed to launch updater script: {e}"))?;
            app.exit(0);
            return Ok(());
        }

        // Installed mode: launch NSIS setup or MSI installer and exit cleanly so it can upgrade.
        emit_progress(app, AppUpdatePhase::Restarting, 0, None, Some(100.0));
        let ext = package_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ext == "msi" {
            Command::new("msiexec")
                .args(["/i", &package_path.display().to_string()])
                .spawn()
                .map_err(|e| format!("Failed to start MSI installer: {e}"))?;
        } else {
            Command::new(package_path)
                .spawn()
                .map_err(|e| format!("Failed to start installer: {e}"))?;
        }
        app.exit(0);
        return Ok(());
    }

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        use std::path::PathBuf;
        use std::process::Command;

        let _ = is_portable;
        if let Ok(appimage_env) = std::env::var("APPIMAGE") {
            let target = PathBuf::from(&appimage_env);
            let parent = target
                .parent()
                .ok_or_else(|| "Invalid APPIMAGE path".to_string())?;
            let staged = parent.join(".GeoForge-Studio.AppImage.new");
            fs::copy(package_path, &staged).map_err(|e| e.to_string())?;
            let mut perms = fs::metadata(&staged)
                .map_err(|e| e.to_string())?
                .permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&staged, perms).map_err(|e| e.to_string())?;
            fs::rename(&staged, &target).map_err(|e| e.to_string())?;
            let _ = fs::remove_file(package_path);

            emit_progress(app, AppUpdatePhase::Restarting, 0, None, Some(100.0));
            Command::new(&target)
                .spawn()
                .map_err(|e| format!("Failed to relaunch AppImage: {e}"))?;
            app.exit(0);
            return Ok(());
        }

        Command::new("xdg-open")
            .arg(package_path)
            .spawn()
            .map_err(|e| format!("Failed to open downloaded package: {e}"))?;
        return Ok(());
    }

    #[cfg(target_os = "macos")]
    {
        use std::process::Command;

        let _ = (app, is_portable);
        Command::new("open")
            .arg(package_path)
            .spawn()
            .map_err(|e| format!("Failed to mount DMG package: {e}"))?;
        return Ok(());
    }

    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        let _ = (app, package_path, is_portable);
        Ok(())
    }
}

#[cfg(target_os = "windows")]
fn extract_exe_from_portable_zip(zip_path: &Path, dest_exe: &Path) -> Result<(), String> {
    use std::io;
    let file = File::open(zip_path).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("Invalid ZIP: {e}"))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        if entry.is_dir() || entry.enclosed_name().is_none() {
            continue;
        }
        if entry.name().to_ascii_lowercase().ends_with(".exe") {
            let mut out = File::create(dest_exe).map_err(|e| e.to_string())?;
            io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            return Ok(());
        }
    }
    Err("No executable found inside portable update ZIP".into())
}

fn parse_semver(tag: &str) -> (u64, u64, u64) {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let core = clean.split('-').next().unwrap_or(clean);
    let mut parts = core.split('.');
    let major = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let minor = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let patch = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (major, minor, patch)
}
