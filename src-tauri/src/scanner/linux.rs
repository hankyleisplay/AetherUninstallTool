use std::collections::{HashMap, HashSet};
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
use crate::safety::{compute_path_size, delete_path_safely};
use crate::scanner::parsers::{
    is_self_app, parse_desktop_entry, parse_dpkg_owner_batch, parse_dpkg_query_output,
    parse_flatpak_list_output, parse_snap_list_output, strip_desktop_exec_codes,
};
use crate::scanner::{
    capture_pre_uninstall_snapshot, home_dir, is_app_removed, verify_uninstall_completion,
    UninstallObserver,
};

fn command_exists(bin: &str) -> bool {
    if bin.contains('/') {
        return Path::new(bin).exists();
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in path_var.split(':') {
            let candidate = Path::new(dir).join(bin);
            if candidate.exists() {
                return true;
            }
        }
    }
    false
}

/// Resolves owning Debian packages for all system desktop files in a single `dpkg -S` call.
fn find_dpkg_owners_batch(paths: &[PathBuf]) -> HashMap<String, String> {
    if paths.is_empty() || !command_exists("dpkg") {
        return HashMap::new();
    }
    let mut map = HashMap::new();
    for chunk in paths.chunks(120) {
        let mut cmd = Command::new("dpkg");
        cmd.arg("-S");
        for path in chunk {
            cmd.arg(path);
        }
        if let Ok(output) = cmd.output() {
            // `dpkg -S` exits non-zero if even one file is unowned, yet stdout still contains matches.
            let parsed = parse_dpkg_owner_batch(&String::from_utf8_lossy(&output.stdout));
            map.extend(parsed);
        }
    }
    map
}

fn load_dpkg_map() -> HashMap<String, crate::scanner::parsers::DpkgRecord> {
    let output = Command::new("dpkg-query")
        .args([
            "-W",
            "-f=${Package}\t${Version}\t${Installed-Size}\t${Maintainer}\t${Status}\t${Priority}\n",
        ])
        .output();
    let Ok(out) = output else {
        return HashMap::new();
    };
    if !out.status.success() {
        return HashMap::new();
    }
    parse_dpkg_query_output(&String::from_utf8_lossy(&out.stdout))
        .into_iter()
        .map(|rec| (rec.package.clone(), rec))
        .collect()
}

pub fn list_apps(include_system: bool) -> Result<Vec<InstalledApp>, AppError> {
    let mut apps = Vec::new();
    let mut seen_ids = HashSet::new();
    let dpkg_map = load_dpkg_map();
    let current_exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));

    // 1. Flatpak apps
    if command_exists("flatpak") {
        if let Ok(out) = Command::new("flatpak")
            .args([
                "list",
                "--app",
                "--columns=name,application,version,origin,size",
            ])
            .output()
        {
            if out.status.success() {
                for rec in parse_flatpak_list_output(&String::from_utf8_lossy(&out.stdout)) {
                    if is_self_app(&rec.name, Some(&rec.app_id), None, None, current_exe_dir.as_deref()) {
                        continue;
                    }
                    let id = format!("flatpak:{}", rec.app_id);
                    if !seen_ids.insert(id.clone()) {
                        continue;
                    }
                    apps.push(InstalledApp {
                        id,
                        name: rec.name,
                        publisher: rec.origin,
                        version: rec.version,
                        install_date: None,
                        size_bytes: rec.size_bytes,
                        source: AppSource::Flatpak,
                        install_location: None,
                        uninstall_command: Some(format!("flatpak uninstall -y {}", rec.app_id)),
                        quiet_uninstall_command: Some(format!(
                            "flatpak uninstall -y --noninteractive {}",
                            rec.app_id
                        )),
                        registry_key: None,
                        bundle_or_package_id: Some(rec.app_id.clone()),
                        desktop_file: None,
                        icon_source: Some(rec.app_id),
                        is_system: false,
                        is_broken: false,
                        broken_reason: None,
                        platform: "linux".to_string(),
                    });
                }
            }
        }
    }

    // 2. Snap apps
    if command_exists("snap") {
        if let Ok(out) = Command::new("snap").args(["list"]).output() {
            if out.status.success() {
                for rec in parse_snap_list_output(&String::from_utf8_lossy(&out.stdout)) {
                    if is_self_app(
                        &rec.name,
                        Some(&rec.name),
                        Some(&format!("/snap/{}", rec.name)),
                        None,
                        current_exe_dir.as_deref(),
                    ) {
                        continue;
                    }
                    let id = format!("snap:{}", rec.name);
                    if !seen_ids.insert(id.clone()) {
                        continue;
                    }
                    let is_system = rec.name == "bare"
                        || rec.name == "core"
                        || rec.name.starts_with("core2")
                        || rec.name == "snapd";
                    if is_system && !include_system {
                        continue;
                    }
                    apps.push(InstalledApp {
                        id,
                        name: rec.name.clone(),
                        publisher: rec.publisher,
                        version: rec.version,
                        install_date: None,
                        size_bytes: 0,
                        source: AppSource::Snap,
                        install_location: Some(format!("/snap/{}", rec.name)),
                        uninstall_command: Some(format!("pkexec snap remove {}", rec.name)),
                        quiet_uninstall_command: Some(format!(
                            "pkexec snap remove --purge {}",
                            rec.name
                        )),
                        registry_key: None,
                        bundle_or_package_id: Some(rec.name.clone()),
                        desktop_file: None,
                        icon_source: Some(rec.name),
                        is_system,
                        is_broken: false,
                        broken_reason: None,
                        platform: "linux".to_string(),
                    });
                }
            }
        }
    }

    // 3. Desktop entries (user + system), with batched `dpkg -S` owner lookup
    let mut desktop_dirs: Vec<(PathBuf, bool)> =
        vec![(PathBuf::from("/usr/share/applications"), false)];
    if let Some(home) = home_dir() {
        desktop_dirs.push((home.join(".local/share/applications"), true));
    }

    let mut parsed_entries = Vec::new();
    let mut system_desktop_paths = Vec::new();

    for (dir, is_user_dir) in desktop_dirs {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                continue;
            }
            let Ok(content) = fs::read_to_string(&path) else {
                continue;
            };
            let Some(meta) = parse_desktop_entry(&content, &path) else {
                continue;
            };
            if meta.entry_type != "Application" || meta.hidden {
                continue;
            }
            if meta.flatpak_id.is_some() || meta.snap_name.is_some() {
                continue;
            }
            if !is_user_dir {
                system_desktop_paths.push(path.clone());
            }
            parsed_entries.push((path, is_user_dir, meta));
        }
    }

    let owner_map = find_dpkg_owners_batch(&system_desktop_paths);

    for (path, is_user_dir, meta) in parsed_entries {
        let target_bin = meta
            .try_exec
            .clone()
            .or_else(|| strip_desktop_exec_codes(&meta.exec));

        let is_broken = match &target_bin {
            Some(bin) => !command_exists(bin),
            None => true,
        };
        let broken_reason = if is_broken {
            Some(format!(
                "Target executable missing: {}",
                target_bin.as_deref().unwrap_or("<empty Exec>")
            ))
        } else {
            None
        };

        let is_system = meta.no_display && !is_broken;
        if is_system && !include_system {
            continue;
        }

        let owner_pkg = if !is_user_dir {
            owner_map.get(&meta.path).cloned()
        } else {
            None
        };

        let (source, version, publisher, size_bytes, uninstall_cmd, quiet_cmd, pkg_id) =
            if let Some(pkg) = owner_pkg {
                if let Some(rec) = dpkg_map.get(&pkg) {
                    let id_key = format!("deb:{pkg}");
                    if !seen_ids.insert(id_key) {
                        continue;
                    }
                    let pub_name = rec
                        .maintainer
                        .split('<')
                        .next()
                        .unwrap_or(&rec.maintainer)
                        .trim()
                        .to_string();
                    (
                        AppSource::DebPackage,
                        rec.version.clone(),
                        if pub_name.is_empty() {
                            "Debian/Ubuntu".to_string()
                        } else {
                            pub_name
                        },
                        rec.size_bytes,
                        Some(format!("pkexec apt-get remove -y {pkg}")),
                        Some(format!("pkexec apt-get purge -y {pkg}")),
                        Some(pkg),
                    )
                } else {
                    (
                        AppSource::DesktopEntry,
                        "1.0".to_string(),
                        "Local".to_string(),
                        compute_path_size(&path),
                        None,
                        None,
                        meta.startup_wm_class.clone(),
                    )
                }
            } else {
                (
                    AppSource::DesktopEntry,
                    "1.0".to_string(),
                    "User".to_string(),
                    compute_path_size(&path),
                    None,
                    None,
                    meta.startup_wm_class.clone(),
                )
            };

        let id = format!("desktop:{}", path.to_string_lossy());
        if !seen_ids.insert(id.clone()) {
            continue;
        }
        let install_loc = target_bin.and_then(|b| {
            if b.contains('/') {
                Path::new(&b)
                    .parent()
                    .map(|p| p.to_string_lossy().to_string())
            } else {
                None
            }
        });
        if is_self_app(
            &meta.name,
            pkg_id.as_deref(),
            install_loc.as_deref(),
            None,
            current_exe_dir.as_deref(),
        ) {
            continue;
        }
        let icon_source = meta.icon.clone().or_else(|| pkg_id.clone());
        apps.push(InstalledApp {
            id,
            name: meta.name,
            publisher,
            version,
            install_date: None,
            size_bytes,
            source,
            install_location: install_loc,
            uninstall_command: uninstall_cmd,
            quiet_uninstall_command: quiet_cmd,
            registry_key: None,
            bundle_or_package_id: pkg_id,
            desktop_file: Some(meta.path),
            icon_source,
            is_system,
            is_broken,
            broken_reason,
            platform: "linux".to_string(),
        });
    }

    // 4. AppImage files in ~/Applications
    if let Some(home) = home_dir() {
        let appimage_dir = home.join("Applications");
        if let Ok(entries) = fs::read_dir(&appimage_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let ext = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|s| s.to_ascii_lowercase());
                if ext.as_deref() != Some("appimage") {
                    continue;
                }
                let id = format!("appimage:{}", path.to_string_lossy());
                if !seen_ids.insert(id.clone()) {
                    continue;
                }
                let name = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("AppImage")
                    .to_string();
                let path_str = path.to_string_lossy().to_string();
                if is_self_app(&name, None, Some(&path_str), None, current_exe_dir.as_deref()) {
                    continue;
                }
                let size_bytes = compute_path_size(&path);
                apps.push(InstalledApp {
                    id,
                    name,
                    publisher: "AppImage".to_string(),
                    version: "Portable".to_string(),
                    install_date: None,
                    size_bytes,
                    source: AppSource::AppImage,
                    install_location: Some(path_str),
                    uninstall_command: None,
                    quiet_uninstall_command: None,
                    registry_key: None,
                    bundle_or_package_id: None,
                    desktop_file: None,
                    icon_source: None,
                    is_system: false,
                    is_broken: false,
                    broken_reason: None,
                    platform: "linux".to_string(),
                });
            }
        }
    }

    // 5. Fallback for headless/minimal Linux machines: show optional dpkg packages
    if include_system || apps.is_empty() {
        for rec in dpkg_map.values() {
            if !include_system && (rec.priority == "required" || rec.priority == "important") {
                continue;
            }
            if is_self_app(&rec.package, Some(&rec.package), None, None, current_exe_dir.as_deref()) {
                continue;
            }
            let id = format!("deb:{}", rec.package);
            if !seen_ids.insert(id.clone()) {
                continue;
            }
            let pub_name = rec
                .maintainer
                .split('<')
                .next()
                .unwrap_or(&rec.maintainer)
                .trim()
                .to_string();
            apps.push(InstalledApp {
                id,
                name: rec.package.clone(),
                publisher: if pub_name.is_empty() {
                    "Debian/Ubuntu".to_string()
                } else {
                    pub_name
                },
                version: rec.version.clone(),
                install_date: None,
                size_bytes: rec.size_bytes,
                source: AppSource::DebPackage,
                install_location: None,
                uninstall_command: Some(format!("pkexec apt-get remove -y {}", rec.package)),
                quiet_uninstall_command: Some(format!("pkexec apt-get purge -y {}", rec.package)),
                registry_key: None,
                bundle_or_package_id: Some(rec.package.clone()),
                desktop_file: None,
                icon_source: Some(rec.package.clone()),
                is_system: rec.priority == "required" || rec.priority == "important",
                is_broken: false,
                broken_reason: None,
                platform: "linux".to_string(),
            });
            if !include_system && apps.len() >= 120 {
                break;
            }
        }
    }

    apps.sort_by_key(|a| a.name.to_ascii_lowercase());
    Ok(apps)
}

pub fn scan_app_leftovers(app: &InstalledApp) -> Result<Vec<LeftoverItem>, AppError> {
    let Some(home) = home_dir() else {
        return Ok(Vec::new());
    };
    let roots = vec![
        SearchRoot {
            path: home.join(".config"),
            kind: LeftoverKind::Config,
            default_risk: RiskLevel::Caution,
            label: "User config (~/.config)".to_string(),
            recurse_one_level: true,
        },
        SearchRoot {
            path: home.join(".cache"),
            kind: LeftoverKind::Cache,
            default_risk: RiskLevel::Safe,
            label: "User cache (~/.cache)".to_string(),
            recurse_one_level: true,
        },
        SearchRoot {
            path: home.join(".local/share"),
            kind: LeftoverKind::Directory,
            default_risk: RiskLevel::Caution,
            label: "User data (~/.local/share)".to_string(),
            recurse_one_level: true,
        },
        SearchRoot {
            path: home.join(".local/state"),
            kind: LeftoverKind::Cache,
            default_risk: RiskLevel::Safe,
            label: "User state (~/.local/state)".to_string(),
            recurse_one_level: true,
        },
        SearchRoot {
            path: home.join(".var/app"),
            kind: LeftoverKind::Directory,
            default_risk: RiskLevel::Caution,
            label: "Flatpak app data (~/.var/app)".to_string(),
            recurse_one_level: false,
        },
        SearchRoot {
            path: home.join(".local/share/applications"),
            kind: LeftoverKind::Shortcut,
            default_risk: RiskLevel::Safe,
            label: "Desktop shortcut".to_string(),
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

    let home = home_dir();
    match app.source {
        AppSource::Flatpak => {
            let Some(app_id) = app.bundle_or_package_id.as_deref() else {
                return Err(AppError::InvalidInput("Missing Flatpak app ID".to_string()));
            };
            let mut cmd = Command::new("flatpak");
            cmd.args(["uninstall", "-y"]);
            if options.silent {
                cmd.arg("--noninteractive");
            }
            if options.purge_config {
                cmd.arg("--delete-data");
            }
            cmd.arg(app_id);
            run_command_result(app, cmd, &pre_snap, observer)
        }
        AppSource::Snap => {
            let Some(snap_name) = app.bundle_or_package_id.as_deref() else {
                return Err(AppError::InvalidInput("Missing Snap name".to_string()));
            };
            let mut cmd = Command::new("pkexec");
            cmd.args(["snap", "remove"]);
            if options.purge_config {
                cmd.arg("--purge");
            }
            cmd.arg(snap_name);
            run_command_result(app, cmd, &pre_snap, observer)
        }
        AppSource::DebPackage => {
            let Some(pkg) = app.bundle_or_package_id.as_deref() else {
                return Err(AppError::InvalidInput("Missing package name".to_string()));
            };
            let action = if options.purge_config {
                "purge"
            } else {
                "remove"
            };
            let mut cmd = Command::new("pkexec");
            cmd.args(["apt-get", action, "-y", pkg]);
            run_command_result(app, cmd, &pre_snap, observer)
        }
        AppSource::AppImage => {
            let Some(loc) = app.install_location.as_deref() else {
                return Err(AppError::InvalidInput("Missing AppImage path".to_string()));
            };
            delete_path_safely(Path::new(loc), options.prefer_trash, false, home.as_deref())?;
            Ok(finalize_wait_verification(
                app,
                &pre_snap,
                observer,
                Some(0),
                format!("Removed AppImage: {loc}"),
                String::new(),
                String::new(),
            ))
        }
        AppSource::DesktopEntry => {
            if let Some(desktop) = app.desktop_file.as_deref() {
                delete_path_safely(
                    Path::new(desktop),
                    options.prefer_trash,
                    false,
                    home.as_deref(),
                )?;
                return Ok(finalize_wait_verification(
                    app,
                    &pre_snap,
                    observer,
                    Some(0),
                    format!("Removed desktop entry: {desktop}"),
                    String::new(),
                    String::new(),
                ));
            }
            Err(AppError::CommandFailed(
                "No uninstall command available for this desktop entry".to_string(),
            ))
        }
        _ => Err(AppError::CommandFailed(format!(
            "Unsupported Linux app source: {:?}",
            app.source
        ))),
    }
}

fn run_command_result(
    app: &InstalledApp,
    mut cmd: Command,
    pre_snap: &crate::scanner::PreUninstallSnapshot,
    observer: &mut UninstallObserver<'_>,
) -> Result<UninstallResult, AppError> {
    let child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let wait_res = wait_for_spawned_process(child, observer.cancel, false, |active, elapsed| {
        (observer.on_progress)(UninstallStage::WaitingForProcess, active, elapsed, 0);
    });
    if wait_res.cancelled {
        return Ok(UninstallResult {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            success: false,
            exit_code: None,
            message: "Waiting cancelled by user; uninstaller continues in background".to_string(),
            stdout: String::new(),
            stderr: String::new(),
            dry_run: false,
            wait_status: UninstallWaitStatus::CancelledByUser,
        });
    }
    if wait_res.exit_code == Some(0) || is_app_removed(app, pre_snap) {
        return Ok(finalize_wait_verification(
            app,
            pre_snap,
            observer,
            wait_res.exit_code,
            format!("Successfully uninstalled {}", app.name),
            wait_res.stdout,
            wait_res.stderr,
        ));
    }
    Ok(UninstallResult {
        app_id: app.id.clone(),
        app_name: app.name.clone(),
        success: false,
        exit_code: wait_res.exit_code,
        message: if !wait_res.stderr.is_empty() {
            wait_res.stderr.clone()
        } else {
            format!("Uninstaller exited with status {:?}", wait_res.exit_code)
        },
        stdout: wait_res.stdout,
        stderr: wait_res.stderr,
        dry_run: false,
        wait_status: UninstallWaitStatus::NotApplicable,
    })
}

pub fn force_remove_platform_entry(
    app: &InstalledApp,
    prefer_trash: bool,
    dry_run: bool,
) -> (Vec<String>, Vec<FailedItemError>, u64) {
    let mut removed = Vec::new();
    let mut failed = Vec::new();
    let mut freed = 0u64;
    let home = home_dir();

    if let Some(desktop) = app.desktop_file.as_deref() {
        let p = Path::new(desktop);
        match delete_path_safely(p, prefer_trash, dry_run, home.as_deref()) {
            Ok(bytes) => {
                freed += bytes;
                removed.push(desktop.to_string());
            }
            Err(err) => failed.push(FailedItemError {
                path: desktop.to_string(),
                reason: err.to_string(),
            }),
        }
    }

    if app.source == AppSource::AppImage {
        if let Some(loc) = app.install_location.as_deref() {
            let p = Path::new(loc);
            match delete_path_safely(p, prefer_trash, dry_run, home.as_deref()) {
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
    }

    (removed, failed, freed)
}
