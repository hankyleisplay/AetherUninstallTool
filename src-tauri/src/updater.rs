use std::fs;
use std::io::Write;
use std::path::Path;
#[cfg(any(target_os = "windows", target_os = "macos"))]
use std::process::Command;
use std::time::Duration;

use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Emitter};

use crate::error::AppError;
use crate::models::{UpdateDownloadProgress, UpdateInfo, UpdateInstallResult};

pub const GITHUB_OWNER: &str = "hankyleisplay";
pub const GITHUB_REPO: &str = "AetherUninstallTool";

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubAsset {
    pub name: String,
    pub size: u64,
    pub browser_download_url: String,
    #[serde(default)]
    pub digest: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubRelease {
    pub tag_name: String,
    #[serde(default)]
    pub body: Option<String>,
    pub html_url: String,
    #[serde(default)]
    pub published_at: Option<String>,
    #[serde(default)]
    pub assets: Vec<GitHubAsset>,
}

/// Returns true if `latest_tag` (e.g. `"v0.2.0"`) is strictly newer than `current` (e.g. `"0.1.0"`).
pub fn is_newer_version(current: &str, latest_tag: &str) -> bool {
    let cur = Version::parse(current.trim().trim_start_matches(['v', 'V']));
    let lat = Version::parse(latest_tag.trim().trim_start_matches(['v', 'V']));
    match (cur, lat) {
        (Ok(c), Ok(l)) => l > c,
        _ => false,
    }
}

/// Returns true if the executable path appears to reside in Windows Program Files (typical MSI install).
pub fn path_looks_like_program_files(path: &Path) -> bool {
    let norm = path
        .to_string_lossy()
        .replace('\\', "/")
        .to_ascii_lowercase();
    norm.contains("/program files/") || norm.contains("/program files (x86)/")
}

#[cfg(target_os = "windows")]
fn detect_windows_prefers_msi() -> bool {
    std::env::current_exe()
        .ok()
        .is_some_and(|p| path_looks_like_program_files(&p))
}

/// Picks the best installer asset from a GitHub Release for the given OS and Windows channel preference.
pub fn select_asset_for_platform_with_preference<'a>(
    assets: &'a [GitHubAsset],
    os: &str,
    prefer_msi: bool,
) -> Option<&'a GitHubAsset> {
    let find_by = |predicate: &dyn Fn(&str) -> bool| {
        assets
            .iter()
            .find(|a| predicate(&a.name.to_ascii_lowercase()))
    };

    match os {
        "windows" => {
            if prefer_msi {
                find_by(&|n| n.ends_with(".msi"))
                    .or_else(|| find_by(&|n| n.ends_with("-setup.exe")))
                    .or_else(|| find_by(&|n| n.ends_with(".exe")))
            } else {
                find_by(&|n| n.ends_with("-setup.exe"))
                    .or_else(|| find_by(&|n| n.ends_with(".exe")))
                    .or_else(|| find_by(&|n| n.ends_with(".msi")))
            }
        }
        "macos" => find_by(&|n| n.ends_with("_universal.dmg"))
            .or_else(|| find_by(&|n| n.ends_with(".dmg"))),
        "linux" => find_by(&|n| n.ends_with(".appimage"))
            .or_else(|| find_by(&|n| n.ends_with(".deb"))),
        _ => None,
    }
}

/// Picks the best installer asset from a GitHub Release for the given OS.
pub fn select_asset_for_platform<'a>(
    assets: &'a [GitHubAsset],
    os: &str,
) -> Option<&'a GitHubAsset> {
    select_asset_for_platform_with_preference(assets, os, false)
}

/// Parses GitHub API asset digest string (`"sha256:<hex>"`) into lowercase hex.
pub fn extract_sha256_hex(digest: Option<&str>) -> Option<String> {
    let raw = digest?.trim();
    let hex_part = raw
        .strip_prefix("sha256:")
        .or_else(|| raw.strip_prefix("SHA256:"))?;
    let trimmed = hex_part.trim().to_ascii_lowercase();
    if trimmed.len() == 64 && trimmed.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(trimmed)
    } else {
        None
    }
}

fn is_allowed_download_url(url: &str) -> bool {
    let allowed_repo = format!("https://github.com/{GITHUB_OWNER}/{GITHUB_REPO}/");
    url.starts_with(&allowed_repo)
        || url.starts_with("https://objects.githubusercontent.com/")
        || url.starts_with("https://release-assets.githubusercontent.com/")
}

fn sanitize_asset_filename(name: &str) -> Result<String, AppError> {
    let trimmed = name.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
    {
        return Err(AppError::InvalidInput("Invalid update asset name".to_string()));
    }
    Ok(trimmed.to_string())
}

/// Builds the Windows passive in-place upgrade command and arguments with automatic relaunch.
pub fn build_windows_upgrade_command(dest_path: &Path) -> (String, Vec<String>) {
    let file_path = dest_path.to_string_lossy().to_string();
    let lower = file_path.to_ascii_lowercase();
    if lower.ends_with(".msi") {
        (
            "msiexec.exe".to_string(),
            vec![
                "/i".to_string(),
                file_path,
                "/passive".to_string(),
                "/norestart".to_string(),
                "AUTOLAUNCHAPP=1".to_string(),
            ],
        )
    } else {
        (
            file_path,
            vec![
                "/P".to_string(),
                "/UPDATE".to_string(),
                "/R".to_string(),
            ],
        )
    }
}

/// Queries GitHub Releases API for the latest published version.
pub async fn check_for_updates() -> Result<UpdateInfo, AppError> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(format!("AetherUninstallTool/{current}"))
        .build()
        .map_err(|e| AppError::CommandFailed(format!("Failed to initialize HTTP client: {e}")))?;

    let api_url =
        format!("https://api.github.com/repos/{GITHUB_OWNER}/{GITHUB_REPO}/releases/latest");
    let response = client
        .get(&api_url)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| AppError::CommandFailed(format!("Failed to check updates: {e}")))?;

    if !response.status().is_success() {
        return Err(AppError::CommandFailed(format!(
            "GitHub API returned status {}",
            response.status()
        )));
    }

    let release: GitHubRelease = response
        .json()
        .await
        .map_err(|e| AppError::CommandFailed(format!("Invalid release metadata: {e}")))?;

    let latest_clean = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let has_update = is_newer_version(&current, &release.tag_name);
    #[cfg(target_os = "windows")]
    let prefer_msi = detect_windows_prefers_msi();
    #[cfg(not(target_os = "windows"))]
    let prefer_msi = false;
    let chosen =
        select_asset_for_platform_with_preference(&release.assets, std::env::consts::OS, prefer_msi);

    Ok(UpdateInfo {
        current_version: current,
        latest_version: latest_clean,
        has_update,
        release_notes: release.body.unwrap_or_default(),
        release_url: release.html_url,
        published_at: release.published_at,
        asset_name: chosen.map(|a| a.name.clone()),
        asset_size: chosen.map(|a| a.size),
        download_url: chosen.map(|a| a.browser_download_url.clone()),
        expected_sha256: chosen.and_then(|a| extract_sha256_hex(a.digest.as_deref())),
    })
}

/// Downloads a verified release asset into a temp folder, emits progress events,
/// and launches the OS installer when appropriate.
pub async fn download_and_install_update(
    app: AppHandle,
    download_url: String,
    asset_name: String,
    expected_sha256: Option<String>,
) -> Result<UpdateInstallResult, AppError> {
    if !is_allowed_download_url(&download_url) {
        return Err(AppError::InvalidInput(
            "Download URL is not from the official repository".to_string(),
        ));
    }
    let clean_name = sanitize_asset_filename(&asset_name)?;
    let updates_dir = std::env::temp_dir().join("AetherUninstallTool-updates");
    fs::create_dir_all(&updates_dir)?;
    let dest_path = updates_dir.join(&clean_name);

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .user_agent(format!("AetherUninstallTool/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| AppError::CommandFailed(format!("Failed to initialize HTTP client: {e}")))?;

    let mut response = client
        .get(&download_url)
        .send()
        .await
        .map_err(|e| AppError::CommandFailed(format!("Download failed: {e}")))?;

    if !response.status().is_success() {
        return Err(AppError::CommandFailed(format!(
            "Download server returned status {}",
            response.status()
        )));
    }

    let total_bytes = response.content_length();
    let mut file = fs::File::create(&dest_path)?;
    let mut hasher = Sha256::new();
    let mut downloaded_bytes = 0u64;

    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|e| AppError::CommandFailed(format!("Error reading download stream: {e}")))?
    {
        file.write_all(&chunk)?;
        hasher.update(&chunk);
        downloaded_bytes += chunk.len() as u64;
        let percent = total_bytes.map(|total| {
            if total > 0 {
                (downloaded_bytes as f64 / total as f64) * 100.0
            } else {
                0.0
            }
        });
        let _ = app.emit(
            "update-progress",
            UpdateDownloadProgress {
                downloaded_bytes,
                total_bytes,
                percent,
                stage: "downloading".to_string(),
            },
        );
    }
    file.flush()?;
    drop(file);

    let _ = app.emit(
        "update-progress",
        UpdateDownloadProgress {
            downloaded_bytes,
            total_bytes,
            percent: Some(100.0),
            stage: "verifying".to_string(),
        },
    );

    if let Some(expected) = expected_sha256.as_deref() {
        let actual = hex::encode(hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected.trim()) {
            let _ = fs::remove_file(&dest_path);
            return Err(AppError::CommandFailed(format!(
                "SHA-256 verification failed (expected {expected}, got {actual})"
            )));
        }
    }

    let _ = app.emit(
        "update-progress",
        UpdateDownloadProgress {
            downloaded_bytes,
            total_bytes,
            percent: Some(100.0),
            stage: "launching".to_string(),
        },
    );

    launch_installer(&app, &dest_path)
}

fn launch_installer(app: &AppHandle, dest_path: &Path) -> Result<UpdateInstallResult, AppError> {
    let file_path = dest_path.to_string_lossy().to_string();
    let lower = file_path.to_ascii_lowercase();

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let (prog, args) = build_windows_upgrade_command(dest_path);
        let args_json = serde_json::to_string(&args).unwrap_or_else(|_| "[]".to_string());
        let pid = std::process::id().to_string();

        let waiter_script = concat!(
            "$pidToWait = [int]$env:AETHER_UPDATE_PID; ",
            "$file = $env:AETHER_UPDATE_FILE; ",
            "$rawArgs = ConvertFrom-Json $env:AETHER_UPDATE_ARGS; ",
            "try { $proc = Get-Process -Id $pidToWait -ErrorAction Stop; $null = $proc.WaitForExit(15000) } catch {}; ",
            "Start-Sleep -Milliseconds 350; ",
            "$argList = @($rawArgs | Where-Object { $null -ne $_ } | ForEach-Object { $s = [string]$_; if ($s -match '\\s') { '\"' + ($s -replace '\"', '\\\"') + '\"' } else { $s } }); ",
            "if ($argList.Count -gt 0) { Start-Process -FilePath $file -ArgumentList $argList } else { Start-Process -FilePath $file }"
        );

        let spawned = Command::new("powershell.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .env("AETHER_UPDATE_PID", pid)
            .env("AETHER_UPDATE_FILE", &prog)
            .env("AETHER_UPDATE_ARGS", args_json)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-Command",
                waiter_script,
            ])
            .spawn()
            .or_else(|_| Command::new(&prog).args(&args).spawn());

        spawned.map_err(|e| AppError::CommandFailed(format!("Failed to launch installer: {e}")))?;

        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(350));
            handle.exit(0);
        });

        let _ = lower;
        return Ok(UpdateInstallResult {
            launched: true,
            file_path,
            message: "In-place upgrade started; closing app to apply update and relaunch automatically.".to_string(),
            will_exit: true,
        });
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(dest_path)
            .spawn()
            .map_err(|e| AppError::CommandFailed(format!("Failed to open disk image: {e}")))?;
        let _ = app;
        let _ = lower;
        return Ok(UpdateInstallResult {
            launched: true,
            file_path,
            message: "Opened downloaded disk image (.dmg). Drag Aether Uninstaller into Applications.".to_string(),
            will_exit: false,
        });
    }

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        use tauri_plugin_opener::OpenerExt;

        if lower.ends_with(".appimage") {
            if let Ok(meta) = fs::metadata(dest_path) {
                let mut perms = meta.permissions();
                perms.set_mode(0o755);
                let _ = fs::set_permissions(dest_path, perms);
            }
        }
        let open_target = dest_path.parent().unwrap_or(dest_path);
        let _ = app
            .opener()
            .open_path(open_target.to_string_lossy().to_string(), None::<&str>);
        Ok(UpdateInstallResult {
            launched: true,
            file_path,
            message: "Update downloaded to temp folder and opened in file manager.".to_string(),
            will_exit: false,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_assets() -> Vec<GitHubAsset> {
        vec![
            GitHubAsset {
                name: "Aether.Uninstaller_0.2.0_amd64.deb".to_string(),
                size: 10,
                browser_download_url: "https://github.com/hankyleisplay/AetherUninstallTool/releases/download/v0.2.0/a.deb".to_string(),
                digest: None,
            },
            GitHubAsset {
                name: "Aether.Uninstaller_0.2.0_amd64.AppImage".to_string(),
                size: 20,
                browser_download_url: "https://github.com/hankyleisplay/AetherUninstallTool/releases/download/v0.2.0/a.AppImage".to_string(),
                digest: None,
            },
            GitHubAsset {
                name: "Aether.Uninstaller_0.2.0_x64_en-US.msi".to_string(),
                size: 30,
                browser_download_url: "https://github.com/hankyleisplay/AetherUninstallTool/releases/download/v0.2.0/a.msi".to_string(),
                digest: None,
            },
            GitHubAsset {
                name: "Aether.Uninstaller_0.2.0_x64-setup.exe".to_string(),
                size: 40,
                browser_download_url: "https://github.com/hankyleisplay/AetherUninstallTool/releases/download/v0.2.0/a.exe".to_string(),
                digest: Some("sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".to_string()),
            },
            GitHubAsset {
                name: "Aether.Uninstaller_0.2.0_universal.dmg".to_string(),
                size: 50,
                browser_download_url: "https://github.com/hankyleisplay/AetherUninstallTool/releases/download/v0.2.0/a.dmg".to_string(),
                digest: None,
            },
        ]
    }

    #[test]
    fn compares_semver_versions() {
        assert!(is_newer_version("0.1.0", "v0.2.0"));
        assert!(is_newer_version("0.1.0", "1.0.0"));
        assert!(!is_newer_version("0.2.0", "v0.2.0"));
        assert!(!is_newer_version("0.3.0", "v0.2.0"));
        assert!(!is_newer_version("0.2.0", "invalid-tag"));
    }

    #[test]
    fn selects_preferred_platform_assets_and_validates_digests() {
        let assets = sample_assets();
        assert_eq!(
            select_asset_for_platform(&assets, "windows").unwrap().name,
            "Aether.Uninstaller_0.2.0_x64-setup.exe"
        );
        assert_eq!(
            select_asset_for_platform_with_preference(&assets, "windows", true)
                .unwrap()
                .name,
            "Aether.Uninstaller_0.2.0_x64_en-US.msi"
        );
        assert_eq!(
            select_asset_for_platform_with_preference(&assets, "windows", false)
                .unwrap()
                .name,
            "Aether.Uninstaller_0.2.0_x64-setup.exe"
        );
        assert_eq!(
            select_asset_for_platform(&assets, "macos").unwrap().name,
            "Aether.Uninstaller_0.2.0_universal.dmg"
        );
        assert_eq!(
            select_asset_for_platform(&assets, "linux").unwrap().name,
            "Aether.Uninstaller_0.2.0_amd64.AppImage"
        );
        assert!(extract_sha256_hex(assets[3].digest.as_deref()).is_some());
        assert!(extract_sha256_hex(Some("sha256:short")).is_none());
        assert!(is_allowed_download_url(&assets[3].browser_download_url));
        assert!(is_allowed_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/123"
        ));
        assert!(!is_allowed_download_url("https://evil.example.com/setup.exe"));
    }

    #[test]
    fn detects_program_files_and_builds_windows_upgrade_commands() {
        assert!(path_looks_like_program_files(Path::new(
            r"C:\Program Files\Aether Uninstaller\aether-uninstall-tool.exe"
        )));
        assert!(path_looks_like_program_files(Path::new(
            r"C:\Program Files (x86)\Aether Uninstaller\aether-uninstall-tool.exe"
        )));
        assert!(!path_looks_like_program_files(Path::new(
            r"C:\Users\HANSON\AppData\Local\Aether Uninstaller\aether-uninstall-tool.exe"
        )));

        let exe_path = Path::new(r"C:\Temp\Aether.Uninstaller_0.4.3_x64-setup.exe");
        let (exe_prog, exe_args) = build_windows_upgrade_command(exe_path);
        assert_eq!(exe_prog, exe_path.to_string_lossy());
        assert_eq!(exe_args, vec!["/P", "/UPDATE", "/R"]);

        let msi_path = Path::new(r"C:\Temp\Aether.Uninstaller_0.4.3_x64_en-US.msi");
        let (msi_prog, msi_args) = build_windows_upgrade_command(msi_path);
        assert_eq!(msi_prog, "msiexec.exe");
        assert_eq!(
            msi_args,
            vec![
                "/i",
                r"C:\Temp\Aether.Uninstaller_0.4.3_x64_en-US.msi",
                "/passive",
                "/norestart",
                "AUTOLAUNCHAPP=1",
            ]
        );
    }
}
