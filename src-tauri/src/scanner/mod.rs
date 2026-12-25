pub mod parsers;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "windows")]
pub mod windows;

use std::path::Path;
use std::sync::atomic::AtomicBool;

use walkdir::WalkDir;

use crate::error::AppError;
use crate::models::{
    FailedItemError, InstalledApp, LeftoverItem, UninstallOptions, UninstallResult, UninstallStage,
};
use crate::process_wait::{
    verify_and_settle, VerificationOutcome, SETTLE_DELAY, VERIFY_POLL_INTERVAL, VERIFY_TIMEOUT,
};
use crate::safety::validate_deletable_path;

pub struct UninstallObserver<'a> {
    pub cancel: &'a AtomicBool,
    pub on_progress: &'a mut dyn FnMut(UninstallStage, usize, u64, u64),
}

#[derive(Debug, Clone, Default)]
pub struct PreUninstallSnapshot {
    pub had_registry_key: bool,
    pub had_install_location: bool,
    pub had_desktop_file: bool,
    pub had_appx_package: bool,
}

impl PreUninstallSnapshot {
    pub fn has_any_marker(&self) -> bool {
        self.had_registry_key
            || self.had_install_location
            || self.had_desktop_file
            || self.had_appx_package
    }
}

pub fn capture_pre_uninstall_snapshot(app: &InstalledApp) -> PreUninstallSnapshot {
    let home = home_dir();
    let had_install_location = app.install_location.as_deref().is_some_and(|loc| {
        let p = Path::new(loc);
        validate_deletable_path(p, home.as_deref()).is_ok() && p.exists()
    });
    let had_desktop_file = app
        .desktop_file
        .as_deref()
        .is_some_and(|f| Path::new(f).exists());

    #[cfg(target_os = "windows")]
    let (had_registry_key, had_appx_package) = {
        let reg = app
            .registry_key
            .as_deref()
            .is_some_and(windows::registry_key_exists_fast);
        let appx = app.source == crate::models::AppSource::Appx
            && app
                .bundle_or_package_id
                .as_deref()
                .is_some_and(windows::appx_package_exists);
        (reg, appx)
    };
    #[cfg(not(target_os = "windows"))]
    let (had_registry_key, had_appx_package) = (false, false);

    PreUninstallSnapshot {
        had_registry_key,
        had_install_location,
        had_desktop_file,
        had_appx_package,
    }
}

pub fn is_app_removed(app: &InstalledApp, snap: &PreUninstallSnapshot) -> bool {
    if !snap.has_any_marker() {
        return true;
    }

    #[cfg(target_os = "windows")]
    {
        if snap.had_appx_package {
            if let Some(pkg) = app.bundle_or_package_id.as_deref() {
                if !windows::appx_package_exists(pkg) {
                    return true;
                }
            }
        }
        if snap.had_registry_key {
            if let Some(key) = app.registry_key.as_deref() {
                if !windows::registry_key_exists_fast(key) {
                    return true;
                }
            }
        }
    }

    if snap.had_desktop_file {
        if let Some(desktop) = app.desktop_file.as_deref() {
            if !Path::new(desktop).exists() {
                return true;
            }
        }
    }

    if snap.had_install_location {
        if let Some(loc) = app.install_location.as_deref() {
            if !Path::new(loc).exists() {
                return true;
            }
        }
    }

    false
}

pub fn verify_uninstall_completion(
    app: &InstalledApp,
    snap: &PreUninstallSnapshot,
    observer: &mut UninstallObserver<'_>,
) -> VerificationOutcome {
    let cancel = observer.cancel;
    let on_progress = &mut *observer.on_progress;
    verify_and_settle(
        cancel,
        VERIFY_TIMEOUT,
        VERIFY_POLL_INTERVAL,
        SETTLE_DELAY,
        || is_app_removed(app, snap),
        |is_settling, elapsed_secs, timeout_secs| {
            let stage = if is_settling {
                UninstallStage::Settling
            } else {
                UninstallStage::VerifyingRemoval
            };
            on_progress(stage, 0, elapsed_secs, timeout_secs);
        },
    )
}

/// Computes bounded directory size so scanning huge bundles stays responsive.
#[allow(dead_code)]
pub fn dir_size_bounded(path: &Path, max_entries: usize) -> u64 {
    WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .take(max_entries)
        .filter_map(|e| e.ok())
        .filter_map(|e| e.metadata().ok())
        .filter(|m| m.is_file())
        .map(|m| m.len())
        .sum()
}

pub fn home_dir() -> Option<std::path::PathBuf> {
    directories::BaseDirs::new().map(|d| d.home_dir().to_path_buf())
}

pub fn list_apps(include_system: bool) -> Result<Vec<InstalledApp>, AppError> {
    #[cfg(target_os = "linux")]
    {
        linux::list_apps(include_system)
    }
    #[cfg(target_os = "macos")]
    {
        macos::list_apps(include_system)
    }
    #[cfg(target_os = "windows")]
    {
        windows::list_apps(include_system)
    }
}

pub fn scan_app_leftovers(app: &InstalledApp) -> Result<Vec<LeftoverItem>, AppError> {
    #[cfg(target_os = "linux")]
    {
        linux::scan_app_leftovers(app)
    }
    #[cfg(target_os = "macos")]
    {
        macos::scan_app_leftovers(app)
    }
    #[cfg(target_os = "windows")]
    {
        windows::scan_app_leftovers(app)
    }
}

pub fn uninstall_single_app(
    app: &InstalledApp,
    options: &UninstallOptions,
    observer: &mut UninstallObserver<'_>,
) -> Result<UninstallResult, AppError> {
    #[cfg(target_os = "linux")]
    {
        linux::uninstall_single_app(app, options, observer)
    }
    #[cfg(target_os = "macos")]
    {
        macos::uninstall_single_app(app, options, observer)
    }
    #[cfg(target_os = "windows")]
    {
        windows::uninstall_single_app(app, options, observer)
    }
}

pub fn force_remove_platform_entry(
    app: &InstalledApp,
    prefer_trash: bool,
    dry_run: bool,
) -> (Vec<String>, Vec<FailedItemError>, u64) {
    #[cfg(target_os = "linux")]
    {
        linux::force_remove_platform_entry(app, prefer_trash, dry_run)
    }
    #[cfg(target_os = "macos")]
    {
        macos::force_remove_platform_entry(app, prefer_trash, dry_run)
    }
    #[cfg(target_os = "windows")]
    {
        windows::force_remove_platform_entry(app, prefer_trash, dry_run)
    }
}

pub fn delete_platform_item(
    item: &LeftoverItem,
    prefer_trash: bool,
    dry_run: bool,
) -> Result<u64, AppError> {
    #[cfg(target_os = "windows")]
    {
        if item.kind == crate::models::LeftoverKind::RegistryKey {
            return windows::delete_registry_key_safely(&item.path, dry_run);
        }
    }
    crate::safety::delete_path_safely(
        Path::new(&item.path),
        prefer_trash,
        dry_run,
        home_dir().as_deref(),
    )
}
