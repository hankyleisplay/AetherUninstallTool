use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::error::AppError;
use crate::leftovers::{scan_directory_candidates, SearchRoot};
use crate::models::{
    AppSource, FailedItemError, InstalledApp, LeftoverItem, LeftoverKind, RiskLevel,
    UninstallOptions, UninstallResult, UninstallStage, UninstallWaitStatus,
};
use crate::process_wait::{wait_for_spawned_process, VerificationOutcome};
use crate::safety::delete_path_safely;
use crate::scanner::parsers::{is_self_app, parse_info_plist_bytes};
use crate::scanner::{
    capture_pre_uninstall_snapshot, dir_size_bounded, home_dir, is_app_removed,
    verify_uninstall_completion, UninstallObserver,
};

fn list_brew_casks() -> HashSet<String> {
    let Ok(out) = Command::new("brew").args(["list", "--cask"]).output() else {
        return HashSet::new();
    };
    if !out.status.success() {
        return HashSet::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase())
        .collect()
}

fn resolve_bundle_icns(app_path: &Path, icon_file: Option<&str>) -> Option<String> {
    let resources = app_path.join("Contents/Resources");
    if !resources.is_dir() {
        return None;
    }

    if let Some(raw_name) = icon_file {
        let candidate = if raw_name.to_ascii_lowercase().ends_with(".icns") {
            resources.join(raw_name)
        } else {
            resources.join(format!("{raw_name}.icns"))
        };
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().to_string());
        }
        let png_candidate = resources.join(format!("{raw_name}.png"));
        if png_candidate.is_file() {
            return Some(png_candidate.to_string_lossy().to_string());
        }
    }

    if let Ok(entries) = fs::read_dir(&resources) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension()
                .and_then(|e| e.to_str())
                .map(|s| s.eq_ignore_ascii_case("icns"))
                .unwrap_or(false)
            {
                return Some(p.to_string_lossy().to_string());
            }
        }
    }
    None
}

pub fn list_apps(include_system: bool) -> Result<Vec<InstalledApp>, AppError> {
    let mut apps = Vec::new();
    let mut seen = HashSet::new();
    let casks = list_brew_casks();
    let current_exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));

    let mut roots = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/Applications/Utilities"),
    ];
    if let Some(home) = home_dir() {
        roots.push(home.join("Applications"));
    }

    for root in roots {
        let Ok(entries) = fs::read_dir(&root) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("app") {
                continue;
            }
            let id = format!("macapp:{}", path.to_string_lossy());
            if !seen.insert(id.clone()) {
                continue;
            }

            let fallback_name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Application")
                .to_string();
            let plist_path = path.join("Contents/Info.plist");
            let meta = fs::read(&plist_path)
                .ok()
                .and_then(|bytes| parse_info_plist_bytes(&bytes, &fallback_name));

            let (name, bundle_id, version, publisher, icon_file) = match meta {
                Some(m) => (m.name, m.bundle_id, m.version, m.publisher, m.icon_file),
                None => (
                    fallback_name,
                    None,
                    "0.0.0".to_string(),
                    "Unknown".to_string(),
                    None,
                ),
            };

            let path_str = path.to_string_lossy();
            if is_self_app(
                &name,
                bundle_id.as_deref(),
                Some(path_str.as_ref()),
                None,
                current_exe_dir.as_deref(),
            ) {
                continue;
            }

            let is_system = bundle_id
                .as_deref()
                .map(|b| b.starts_with("com.apple."))
                .unwrap_or(false);
            if is_system && !include_system {
                continue;
            }

            let cask_guess = name.to_ascii_lowercase().replace(' ', "-");
            let is_brew_cask = casks.contains(&cask_guess);
            let source = if is_brew_cask {
                AppSource::HomebrewCask
            } else {
                AppSource::MacApp
            };

            let size_bytes = dir_size_bounded(&path, 1500);
            let icon_source = resolve_bundle_icns(&path, icon_file.as_deref());

            apps.push(InstalledApp {
                id,
                name,
                publisher,
                version,
                install_date: None,
                size_bytes,
                source,
                install_location: Some(path.to_string_lossy().to_string()),
                uninstall_command: if is_brew_cask {
                    Some(format!("brew uninstall --cask {cask_guess}"))
                } else {
                    None
                },
                quiet_uninstall_command: if is_brew_cask {
                    Some(format!("brew uninstall --cask --zap {cask_guess}"))
                } else {
                    None
                },
                registry_key: None,
                bundle_or_package_id: bundle_id,
                desktop_file: None,
                icon_source,
                is_system,
                is_broken: false,
                broken_reason: None,
                platform: "macos".to_string(),
            });
        }
    }

    apps.sort_by_key(|a| a.name.to_ascii_lowercase());
    Ok(apps)
}

pub fn scan_app_leftovers(app: &InstalledApp) -> Result<Vec<LeftoverItem>, AppError> {
    let Some(home) = home_dir() else {
        return Ok(Vec::new());
    };
    let lib = home.join("Library");
    let roots = vec![
        SearchRoot {
            path: lib.join("Application Support"),
            kind: LeftoverKind::Directory,
            default_risk: RiskLevel::Caution,
            label: "Application Support".to_string(),
            recurse_one_level: true,
        },
        SearchRoot {
            path: lib.join("Caches"),
            kind: LeftoverKind::Cache,
            default_risk: RiskLevel::Safe,
            label: "Library Caches".to_string(),
            recurse_one_level: false,
        },
        SearchRoot {
            path: lib.join("Preferences"),
            kind: LeftoverKind::Config,
            default_risk: RiskLevel::Caution,
            label: "Preferences (.plist)".to_string(),
            recurse_one_level: false,
        },
        SearchRoot {
            path: lib.join("Logs"),
            kind: LeftoverKind::Cache,
            default_risk: RiskLevel::Safe,
            label: "Library Logs".to_string(),
            recurse_one_level: false,
        },
        SearchRoot {
            path: lib.join("Saved Application State"),
            kind: LeftoverKind::Cache,
            default_risk: RiskLevel::Safe,
            label: "Saved Application State".to_string(),
            recurse_one_level: false,
        },
        SearchRoot {
            path: lib.join("Containers"),
            kind: LeftoverKind::Directory,
            default_risk: RiskLevel::Caution,
            label: "Sandbox Containers".to_string(),
            recurse_one_level: false,
        },
        SearchRoot {
            path: lib.join("Group Containers"),
            kind: LeftoverKind::Directory,
            default_risk: RiskLevel::High,
            label: "Shared Group Containers".to_string(),
            recurse_one_level: false,
        },
        SearchRoot {
            path: lib.join("LaunchAgents"),
            kind: LeftoverKind::LaunchAgent,
            default_risk: RiskLevel::Caution,
            label: "User LaunchAgents".to_string(),
            recurse_one_level: false,
        },
    ];
    Ok(scan_directory_candidates(&roots, app, Some(&home)))
}

fn finalize_wait_verification(
    app: &InstalledApp,
    pre_snap: &crate::scanner::PreUninstallSnapshot,
    observer: &mut UninstallObserver<'_>,
    exit_code: Option<i32>,
    success_message: String,
    stdout: String,
    stderr: String,
) -> UninstallResult {
    match verify_uninstall_completion(app, pre_snap, observer) {
        VerificationOutcome::Verified => UninstallResult {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            success: true,
            exit_code,
            message: success_message,
            stdout,
            stderr,
            dry_run: false,
            wait_status: UninstallWaitStatus::Verified,
        },
        VerificationOutcome::TimedOut => UninstallResult {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            success: false,
            exit_code,
            message: "Uninstaller exited, but the app still appears installed after 60s"
                .to_string(),
            stdout,
            stderr,
            dry_run: false,
            wait_status: UninstallWaitStatus::TimedOut,
        },
        VerificationOutcome::Cancelled => UninstallResult {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            success: false,
            exit_code,
            message: "Waiting cancelled by user; uninstaller continues in background".to_string(),
            stdout,
            stderr,
            dry_run: false,
            wait_status: UninstallWaitStatus::CancelledByUser,
        },
    }
}

pub fn uninstall_single_app(
    app: &InstalledApp,
    options: &UninstallOptions,
    observer: &mut UninstallObserver<'_>,
) -> Result<UninstallResult, AppError> {
    if options.dry_run {
        return Ok(UninstallResult {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            success: true,
            exit_code: Some(0),
            message: format!("Simulated uninstall of {}", app.name),
            stdout: String::new(),
            stderr: String::new(),
            dry_run: true,
            wait_status: UninstallWaitStatus::NotApplicable,
        });
    }

    let pre_snap = capture_pre_uninstall_snapshot(app);
    (observer.on_progress)(UninstallStage::Launching, 0, 0, 0);

    if app.source == AppSource::HomebrewCask {
        let cask = app.name.to_ascii_lowercase().replace(' ', "-");
        let mut cmd = Command::new("brew");
        cmd.args(["uninstall", "--cask"]);
        if options.purge_config {
            cmd.arg("--zap");
        }
        cmd.arg(&cask).stdout(Stdio::piped()).stderr(Stdio::piped());
        let child = cmd.spawn()?;
        let wait_res = wait_for_spawned_process(child, observer.cancel, false, |active, elapsed| {
            (observer.on_progress)(UninstallStage::WaitingForProcess, active, elapsed, 0);
        });
        if wait_res.cancelled {
            return Ok(UninstallResult {
                app_id: app.id.clone(),
                app_name: app.name.clone(),
                success: false,
                exit_code: None,
                message: "Waiting cancelled by user; uninstaller continues in background"
                    .to_string(),
                stdout: String::new(),
                stderr: String::new(),
                dry_run: false,
                wait_status: UninstallWaitStatus::CancelledByUser,
            });
        }
        if wait_res.exit_code == Some(0) || is_app_removed(app, &pre_snap) {
            return Ok(finalize_wait_verification(
                app,
                &pre_snap,
                observer,
                wait_res.exit_code,
                format!("Successfully uninstalled Homebrew cask {cask}"),
                wait_res.stdout,
                wait_res.stderr,
            ));
        }
        return Ok(UninstallResult {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            success: false,
            exit_code: wait_res.exit_code,
            message: if !wait_res.stderr.is_empty() {
                wait_res.stderr.clone()
            } else {
                format!("Homebrew exited with status {:?}", wait_res.exit_code)
            },
            stdout: wait_res.stdout,
            stderr: wait_res.stderr,
            dry_run: false,
            wait_status: UninstallWaitStatus::NotApplicable,
        });
    }

    let Some(loc) = app.install_location.as_deref() else {
        return Err(AppError::InvalidInput("Missing .app bundle path".to_string()));
    };
    delete_path_safely(
        Path::new(loc),
        options.prefer_trash,
        false,
        home_dir().as_deref(),
    )?;
    Ok(finalize_wait_verification(
        app,
        &pre_snap,
        observer,
        Some(0),
        format!("Moved {} to Trash", app.name),
        String::new(),
        String::new(),
    ))
}

pub fn force_remove_platform_entry(
    app: &InstalledApp,
    prefer_trash: bool,
    dry_run: bool,
) -> (Vec<String>, Vec<FailedItemError>, u64) {
    let mut removed = Vec::new();
    let mut failed = Vec::new();
    let mut freed = 0u64;
    if let Some(loc) = app.install_location.as_deref() {
        match delete_path_safely(
            Path::new(loc),
            prefer_trash,
            dry_run,
            home_dir().as_deref(),
        ) {
            Ok(bytes) => {
                freed += bytes;
                removed.push(loc.to_string());
            }
            Err(err) => failed.push(FailedItemError {
                path: loc.to_string(),
                reason: err.to_string(),
            }),
        }
    }
    (removed, failed, freed)
}
