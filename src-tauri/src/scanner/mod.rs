pub mod parsers;

#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
#[cfg(target_os = "windows")]
pub mod windows;

use std::path::Path;

use walkdir::WalkDir;

use crate::error::AppError;
use crate::models::{
    FailedItemError, InstalledApp, LeftoverItem, UninstallOptions, UninstallResult,
};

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
) -> Result<UninstallResult, AppError> {
    #[cfg(target_os = "linux")]
    {
        linux::uninstall_single_app(app, options)
    }
    #[cfg(target_os = "macos")]
    {
        macos::uninstall_single_app(app, options)
    }
    #[cfg(target_os = "windows")]
    {
        windows::uninstall_single_app(app, options)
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
