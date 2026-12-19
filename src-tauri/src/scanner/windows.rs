use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};
use winreg::{HKEY, RegKey};

use crate::error::AppError;
use crate::leftovers::{scan_directory_candidates, SearchRoot};
use crate::models::{
    AppSource, FailedItemError, InstalledApp, LeftoverItem, LeftoverKind, RiskLevel,
    UninstallOptions, UninstallResult,
};
use crate::safety::{compute_path_size, delete_path_safely, validate_registry_key};
use crate::scanner::home_dir;
use crate::scanner::parsers::{
    is_valid_appx_package_name, parse_appx_json, parse_uninstall_command,
    parse_windows_install_date, rewrite_msi_uninstall,
};

fn read_registry_uninstall_root(
    hive: HKEY,
    hive_label: &str,
    subkey_path: &str,
    flags: u32,
    include_system: bool,
    seen: &mut HashSet<String>,
    apps: &mut Vec<InstalledApp>,
) {
    let root = RegKey::predef(hive);
    let Ok(uninstall_key) = root.open_subkey_with_flags(subkey_path, KEY_READ | flags) else {
        return;
    };

    for entry_name in uninstall_key.enum_keys().flatten() {
        let Ok(subkey) = uninstall_key.open_subkey_with_flags(&entry_name, KEY_READ | flags) else {
            continue;
        };
        let display_name: String = subkey.get_value("DisplayName").unwrap_or_default();
        if display_name.trim().is_empty() {
            continue;
        }
        let sys_component: u32 = subkey.get_value("SystemComponent").unwrap_or(0);
        if sys_component == 1 && !include_system {
            continue;
        }

        let uninstall_string: String = subkey.get_value("UninstallString").unwrap_or_default();
        let quiet_uninstall: String = subkey
            .get_value("QuietUninstallString")
            .unwrap_or_default();
        if uninstall_string.trim().is_empty() && quiet_uninstall.trim().is_empty() {
            continue;
        }

        let version: String = subkey
            .get_value("DisplayVersion")
            .unwrap_or_else(|_| "0.0.0".to_string());
        let dedup_key = format!("{}|{}", display_name.to_ascii_lowercase(), version);
        if !seen.insert(dedup_key) {
            continue;
        }

        let publisher: String = subkey
            .get_value("Publisher")
            .unwrap_or_else(|_| "Unknown".to_string());
        let install_date_raw: String = subkey.get_value("InstallDate").unwrap_or_default();
        let install_location: String = subkey.get_value("InstallLocation").unwrap_or_default();
        let est_size_kb: u32 = subkey.get_value("EstimatedSize").unwrap_or(0);
        let windows_installer: u32 = subkey.get_value("WindowsInstaller").unwrap_or(0);

        let full_reg_key = format!(r"{hive_label}\{subkey_path}\{entry_name}");
        let is_msi = windows_installer == 1
            || uninstall_string.to_ascii_lowercase().contains("msiexec");

        let mut is_broken = false;
        let mut broken_reason = None;
        if !install_location.trim().is_empty() && !Path::new(install_location.trim()).exists() {
            is_broken = true;
            broken_reason = Some(format!("Install directory missing: {}", install_location.trim()));
        } else if !is_msi {
            if let Some((prog, _)) = parse_uninstall_command(&uninstall_string) {
                if prog.contains('\\') && !Path::new(&prog).exists() {
                    is_broken = true;
                    broken_reason = Some(format!("Uninstaller executable missing: {prog}"));
                }
            }
        }

        let size_bytes = if est_size_kb > 0 {
            (est_size_kb as u64) * 1024
        } else if !install_location.trim().is_empty() && Path::new(install_location.trim()).is_dir() {
            compute_path_size(Path::new(install_location.trim()))
        } else {
            0
        };

        apps.push(InstalledApp {
            id: format!("winreg:{full_reg_key}"),
            name: display_name,
            publisher,
            version,
            install_date: parse_windows_install_date(&install_date_raw),
            size_bytes,
            source: if is_msi {
                AppSource::Msi
            } else {
                AppSource::Win32
            },
            install_location: if install_location.trim().is_empty() {
                None
            } else {
                Some(install_location.trim().to_string())
            },
            uninstall_command: if uninstall_string.trim().is_empty() {
                None
            } else {
                Some(uninstall_string)
            },
            quiet_uninstall_command: if quiet_uninstall.trim().is_empty() {
                None
            } else {
                Some(quiet_uninstall)
            },
            registry_key: Some(full_reg_key),
            bundle_or_package_id: Some(entry_name),
            desktop_file: None,
            is_system: sys_component == 1,
            is_broken,
            broken_reason,
            platform: "windows".to_string(),
        });
    }
}

pub fn list_apps(include_system: bool) -> Result<Vec<InstalledApp>, AppError> {
    let mut apps = Vec::new();
    let mut seen = HashSet::new();

    let paths = [
        (
            HKEY_LOCAL_MACHINE,
            "HKLM",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            KEY_WOW64_64KEY,
        ),
        (
            HKEY_LOCAL_MACHINE,
            "HKLM",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            KEY_WOW64_32KEY,
        ),
        (
            HKEY_CURRENT_USER,
            "HKCU",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            0,
        ),
    ];

    for (hive, label, path, flags) in paths {
        read_registry_uninstall_root(hive, label, path, flags, include_system, &mut seen, &mut apps);
    }

    // Microsoft Store / Appx packages via PowerShell JSON
    if let Ok(output) = Command::new("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Get-AppxPackage | Select-Object Name,PackageFullName,PublisherId,Publisher,Version,InstallLocation,IsFramework | ConvertTo-Json -Compress",
        ])
        .output()
    {
        if output.status.success() {
            for rec in parse_appx_json(&String::from_utf8_lossy(&output.stdout)) {
                if rec.is_framework && !include_system {
                    continue;
                }
                let id = format!("appx:{}", rec.package_full_name);
                if !seen.insert(id.clone()) {
                    continue;
                }
                apps.push(InstalledApp {
                    id,
                    name: rec.name.clone(),
                    publisher: rec.publisher,
                    version: rec.version,
                    install_date: None,
                    size_bytes: 0,
                    source: AppSource::Appx,
                    install_location: if rec.install_location.is_empty() {
                        None
                    } else {
                        Some(rec.install_location)
                    },
                    uninstall_command: Some(format!(
                        "Remove-AppxPackage -Package {}",
                        rec.package_full_name
                    )),
                    quiet_uninstall_command: Some(format!(
                        "Remove-AppxPackage -Package {}",
                        rec.package_full_name
                    )),
                    registry_key: None,
                    bundle_or_package_id: Some(rec.package_full_name),
                    desktop_file: None,
                    is_system: rec.is_framework,
                    is_broken: false,
                    broken_reason: None,
                    platform: "windows".to_string(),
                });
            }
        }
    }

    apps.sort_by_key(|a| a.name.to_ascii_lowercase());
    Ok(apps)
}

pub fn scan_app_leftovers(app: &InstalledApp) -> Result<Vec<LeftoverItem>, AppError> {
    let mut roots = Vec::new();
    for (env_var, kind, risk, label) in [
        ("APPDATA", LeftoverKind::Config, RiskLevel::Caution, "Roaming AppData"),
        ("LOCALAPPDATA", LeftoverKind::Cache, RiskLevel::Safe, "Local AppData"),
        ("PROGRAMDATA", LeftoverKind::Directory, RiskLevel::Caution, "ProgramData"),
        ("ProgramFiles", LeftoverKind::Directory, RiskLevel::High, "Program Files"),
        ("ProgramFiles(x86)", LeftoverKind::Directory, RiskLevel::High, "Program Files (x86)"),
    ] {
        if let Ok(val) = std::env::var(env_var) {
            roots.push(SearchRoot {
                path: PathBuf::from(val),
                kind,
                default_risk: risk,
                label: label.to_string(),
                recurse_one_level: true,
            });
        }
    }

    let mut items = scan_directory_candidates(&roots, app, home_dir().as_deref());

    // Add matching HKCU/HKLM SOFTWARE subkeys
    if let Some(key) = app.registry_key.as_deref() {
        if validate_registry_key(key).is_ok() {
            items.push(LeftoverItem {
                id: format!("reg:{key}"),
                path: key.to_string(),
                kind: LeftoverKind::RegistryKey,
                risk: RiskLevel::Caution,
                size_bytes: 0,
                reason: "Windows uninstall registry entry".to_string(),
                selected_by_default: false,
            });
        }
    }

    Ok(items)
}

pub fn uninstall_single_app(
    app: &InstalledApp,
    options: &UninstallOptions,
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
        });
    }

    if app.source == AppSource::Appx {
        let Some(pkg) = app.bundle_or_package_id.as_deref() else {
            return Err(AppError::InvalidInput("Missing Appx package name".to_string()));
        };
        if !is_valid_appx_package_name(pkg) {
            return Err(AppError::InvalidInput("Invalid Appx package name".to_string()));
        }
        let output = Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &format!("Remove-AppxPackage -Package '{pkg}'"),
            ])
            .output()?;
        let success = output.status.success();
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Ok(UninstallResult {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            success,
            exit_code: output.status.code(),
            message: if success {
                format!("Successfully uninstalled {}", app.name)
            } else if !stderr.is_empty() {
                stderr.clone()
            } else {
                format!("Remove-AppxPackage exited with status {:?}", output.status.code())
            },
            stdout,
            stderr,
            dry_run: false,
        });
    }

    let raw_cmd = if options.silent {
        app.quiet_uninstall_command
            .as_deref()
            .or(app.uninstall_command.as_deref())
    } else {
        app.uninstall_command.as_deref()
    };

    let Some(cmd_str) = raw_cmd else {
        return Err(AppError::CommandFailed(
            "No uninstall command found for this application".to_string(),
        ));
    };

    let (program, args) = if app.source == AppSource::Msi {
        rewrite_msi_uninstall(cmd_str, options.silent)
            .or_else(|| parse_uninstall_command(cmd_str))
            .ok_or_else(|| AppError::CommandFailed("Failed to parse MSI command".to_string()))?
    } else {
        parse_uninstall_command(cmd_str)
            .ok_or_else(|| AppError::CommandFailed("Failed to parse uninstall command".to_string()))?
    };

    let output = Command::new(&program).args(&args).output()?;
    let success = output.status.success();
    Ok(UninstallResult {
        app_id: app.id.clone(),
        app_name: app.name.clone(),
        success,
        exit_code: output.status.code(),
        message: if success {
            format!("Successfully uninstalled {}", app.name)
        } else {
            format!("Uninstaller exited with status {:?}", output.status.code())
        },
        stdout: String::from_utf8_lossy(&output.stdout).trim().to_string(),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_string(),
        dry_run: false,
    })
}

pub fn delete_registry_key_safely(key: &str, dry_run: bool) -> Result<u64, AppError> {
    validate_registry_key(key)?;
    if dry_run {
        return Ok(0);
    }
    let output = Command::new("reg").args(["delete", key, "/f"]).output()?;
    if !output.status.success() {
        return Err(AppError::CommandFailed(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(0)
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

    if let Some(loc) = app.install_location.as_deref() {
        match delete_path_safely(Path::new(loc), prefer_trash, dry_run, home.as_deref()) {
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

    if let Some(key) = app.registry_key.as_deref() {
        match delete_registry_key_safely(key, dry_run) {
            Ok(_) => removed.push(key.to_string()),
            Err(err) => failed.push(FailedItemError {
                path: key.to_string(),
                reason: err.to_string(),
            }),
        }
    }

    (removed, failed, freed)
}
