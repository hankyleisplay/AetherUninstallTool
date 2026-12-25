use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use walkdir::WalkDir;
use winreg::enums::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
};
use winreg::{RegKey, HKEY};

use crate::error::AppError;
use crate::leftovers::{scan_directory_candidates, SearchRoot};
use crate::models::{
    AppSource, FailedItemError, InstalledApp, LeftoverItem, LeftoverKind, RiskLevel,
    UninstallOptions, UninstallResult, UninstallStage, UninstallWaitStatus,
};
use crate::process_wait::{wait_for_spawned_process, VerificationOutcome};
use crate::safety::{
    compute_path_size, delete_path_safely, validate_deletable_path, validate_registry_key,
};
use crate::scanner::parsers::{
    clean_x509_publisher, find_exe_in_standard_windows_dirs, find_fallback_uninstaller_in_dir,
    find_ico_in_dir, find_primary_exe_in_dir, is_generic_windows_host, is_guid_like, is_self_app,
    is_system_appx, is_valid_appx_package_name, match_app_path_exe, mirror_program_files_path,
    msi_guid_to_packed_product_code, normalize_windows_path, parse_appx_json,
    parse_appx_manifest_xml, parse_uninstall_command, parse_windows_icon_path,
    parse_windows_install_date, resolve_appx_logo_file, resolve_windows_uninstaller_path,
    rewrite_msi_uninstall,
};
use crate::scanner::{
    capture_pre_uninstall_snapshot, home_dir, is_app_removed, verify_uninstall_completion,
    UninstallObserver,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn hidden_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

fn resolve_existing_file_or_mirror(raw: &str) -> Option<String> {
    let path = Path::new(raw);
    if path.is_file() {
        return Some(raw.to_string());
    }
    mirror_program_files_path(raw).filter(|m| Path::new(m).is_file())
}

fn collect_standard_windows_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(val) = std::env::var_os(var) {
            let p = PathBuf::from(val);
            if !p.as_os_str().is_empty() && !roots.contains(&p) {
                roots.push(p);
            }
        }
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let local_path = PathBuf::from(local);
        if !local_path.as_os_str().is_empty() {
            if !roots.contains(&local_path) {
                roots.push(local_path.clone());
            }
            let programs = local_path.join("Programs");
            if !roots.contains(&programs) {
                roots.push(programs);
            }
        }
    }
    roots
}

fn load_windows_app_paths() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let sources = [
        (
            HKEY_LOCAL_MACHINE,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths",
            KEY_READ | KEY_WOW64_64KEY,
        ),
        (
            HKEY_CURRENT_USER,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths",
            KEY_READ,
        ),
    ];

    for (hive, subkey_path, flags) in sources {
        let root = RegKey::predef(hive);
        let Ok(app_paths_key) = root.open_subkey_with_flags(subkey_path, flags) else {
            continue;
        };
        for key_name in app_paths_key.enum_keys().flatten() {
            let Ok(subkey) = app_paths_key.open_subkey_with_flags(&key_name, flags) else {
                continue;
            };
            let Ok(raw_exe) = subkey.get_value::<String, _>("") else {
                continue;
            };
            let normalized = normalize_windows_path(&raw_exe);
            if normalized.is_empty() {
                continue;
            }
            let Some(resolved) = resolve_existing_file_or_mirror(&normalized) else {
                continue;
            };
            let stem = Path::new(&key_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(&key_name)
                .trim()
                .to_ascii_lowercase();
            if !stem.is_empty() {
                out.push((stem, resolved));
            }
        }
    }

    out
}

fn lookup_msi_product_icon(entry_name: &str) -> Option<String> {
    let packed = msi_guid_to_packed_product_code(entry_name)?;
    let candidates = [
        (
            HKEY_LOCAL_MACHINE,
            format!(r"SOFTWARE\Classes\Installer\Products\{packed}"),
            KEY_READ | KEY_WOW64_64KEY,
        ),
        (
            HKEY_CURRENT_USER,
            format!(r"SOFTWARE\Microsoft\Installer\Products\{packed}"),
            KEY_READ,
        ),
    ];

    for (hive, subkey_path, flags) in candidates {
        let root = RegKey::predef(hive);
        let Ok(key) = root.open_subkey_with_flags(&subkey_path, flags) else {
            continue;
        };
        let Ok(raw_icon) = key.get_value::<String, _>("ProductIcon") else {
            continue;
        };
        let resolved = parse_windows_icon_path(&raw_icon)
            .filter(|p| !is_generic_windows_host(p))
            .and_then(|p| resolve_existing_file_or_mirror(&p));
        if let Some(existing) = resolved {
            return Some(existing);
        }
    }

    None
}

#[allow(clippy::too_many_arguments)]
fn resolve_registry_icon_source(
    display_icon_raw: &str,
    entry_name: &str,
    is_msi: bool,
    install_loc_opt: Option<&str>,
    display_name: &str,
    publisher: &str,
    uninstaller_exe: Option<&str>,
    uninstaller_is_explicit: bool,
    app_paths: &[(String, String)],
    standard_roots: &[PathBuf],
) -> Option<String> {
    if let Some(existing) = parse_windows_icon_path(display_icon_raw)
        .filter(|p| !is_generic_windows_host(p))
        .and_then(|p| resolve_existing_file_or_mirror(&p))
    {
        return Some(existing);
    }

    if is_msi {
        if let Some(msi_icon) = lookup_msi_product_icon(entry_name) {
            return Some(msi_icon);
        }
    }

    if let Some(loc) = install_loc_opt {
        let mut candidate_dirs = vec![loc.to_string()];
        if let Some(mirrored) = mirror_program_files_path(loc) {
            candidate_dirs.push(mirrored);
        }
        for dir in &candidate_dirs {
            if let Some(exe) = find_primary_exe_in_dir(Path::new(dir), display_name) {
                return Some(exe.to_string_lossy().to_string());
            }
        }
        for dir in &candidate_dirs {
            if let Some(ico) = find_ico_in_dir(Path::new(dir), display_name) {
                return Some(ico.to_string_lossy().to_string());
            }
        }
    }

    if uninstaller_is_explicit {
        if let Some(uninst) = uninstaller_exe {
            let uninst_path = Path::new(uninst);
            if let Some(parent) = uninst_path.parent() {
                if let Some(exe) = find_primary_exe_in_dir(parent, display_name) {
                    return Some(exe.to_string_lossy().to_string());
                }
                if let Some(grandparent) = parent.parent() {
                    if let Some(exe) = find_primary_exe_in_dir(grandparent, display_name) {
                        return Some(exe.to_string_lossy().to_string());
                    }
                }
            }
            if uninst_path.is_file() {
                return Some(uninst.to_string());
            }
        }
    }

    if let Some(matched) = match_app_path_exe(display_name, app_paths) {
        return Some(matched.to_string());
    }

    if let Some(exe) = find_exe_in_standard_windows_dirs(display_name, publisher, standard_roots) {
        return Some(exe.to_string_lossy().to_string());
    }

    None
}

#[allow(clippy::too_many_arguments)]
fn read_registry_uninstall_root(
    hive: HKEY,
    hive_label: &str,
    subkey_path: &str,
    flags: u32,
    include_system: bool,
    current_exe_dir: Option<&Path>,
    app_paths: &[(String, String)],
    standard_roots: &[PathBuf],
    seen: &mut HashMap<String, usize>,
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
        let is_system = sys_component == 1 || is_guid_like(&display_name);
        if is_system && !include_system {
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

        let publisher: String = subkey
            .get_value("Publisher")
            .unwrap_or_else(|_| "Unknown".to_string());
        let install_date_raw: String = subkey.get_value("InstallDate").unwrap_or_default();
        let install_location_raw: String = subkey.get_value("InstallLocation").unwrap_or_default();
        let display_icon_raw: String = subkey.get_value("DisplayIcon").unwrap_or_default();
        let est_size_kb: u32 = subkey.get_value("EstimatedSize").unwrap_or(0);
        let windows_installer: u32 = subkey.get_value("WindowsInstaller").unwrap_or(0);

        let install_loc = normalize_windows_path(&install_location_raw);
        let install_loc_opt = if install_loc.is_empty() {
            None
        } else {
            Some(install_loc.clone())
        };

        let full_reg_key = format!(r"{hive_label}\{subkey_path}\{entry_name}");
        if is_self_app(
            &display_name,
            Some(&entry_name),
            install_loc_opt.as_deref(),
            Some(&full_reg_key),
            current_exe_dir,
        ) {
            continue;
        }
        let is_msi =
            windows_installer == 1 || uninstall_string.to_ascii_lowercase().contains("msiexec");

        let uninstaller_exe = parse_uninstall_command(&uninstall_string)
            .map(|(prog, _)| resolve_windows_uninstaller_path(&prog, install_loc_opt.as_deref()))
            .filter(|p| !p.is_empty());
        let uninstaller_is_explicit = uninstaller_exe
            .as_deref()
            .map(|p| p.contains(['\\', '/']) && !is_generic_windows_host(p))
            .unwrap_or(false);

        // Resolve real icon file (exe/ico/png/svg/ARPPRODUCTICON) — never assigns a directory path.
        let icon_source = resolve_registry_icon_source(
            &display_icon_raw,
            &entry_name,
            is_msi,
            install_loc_opt.as_deref(),
            &display_name,
            &publisher,
            uninstaller_exe.as_deref(),
            uninstaller_is_explicit,
            app_paths,
            standard_roots,
        );

        let install_date = parse_windows_install_date(&install_date_raw);
        // Use registry EstimatedSize directly to keep initial scan near-instant.
        let size_bytes = (est_size_kb as u64) * 1024;

        if let Some(&existing_idx) = seen.get(&dedup_key) {
            let existing = &mut apps[existing_idx];
            if existing.icon_source.is_none() && icon_source.is_some() {
                existing.icon_source = icon_source;
            }
            if existing.install_location.is_none() && install_loc_opt.is_some() {
                existing.install_location = install_loc_opt;
            }
            if existing.size_bytes == 0 && size_bytes > 0 {
                existing.size_bytes = size_bytes;
            }
            if existing.install_date.is_none() && install_date.is_some() {
                existing.install_date = install_date;
            }
            if existing.quiet_uninstall_command.is_none() && !quiet_uninstall.trim().is_empty() {
                existing.quiet_uninstall_command = Some(quiet_uninstall);
            }
            continue;
        }

        let uninstaller_exists = uninstaller_exe
            .as_deref()
            .map(|p| Path::new(p).is_file())
            .unwrap_or(false);

        let mut is_broken = false;
        let mut broken_reason = None;
        if !is_msi {
            if let Some(ref loc) = install_loc_opt {
                let loc_path = Path::new(loc);
                if loc_path.exists() {
                    if uninstaller_is_explicit
                        && !uninstaller_exists
                        && find_fallback_uninstaller_in_dir(loc_path).is_none()
                    {
                        if let Some(ref prog) = uninstaller_exe {
                            is_broken = true;
                            broken_reason = Some(format!("Uninstaller executable missing: {prog}"));
                        }
                    }
                } else if !uninstaller_is_explicit || !uninstaller_exists {
                    is_broken = true;
                    broken_reason = Some(format!("Install directory missing: {loc}"));
                }
            } else if uninstaller_is_explicit && !uninstaller_exists {
                if let Some(ref prog) = uninstaller_exe {
                    is_broken = true;
                    broken_reason = Some(format!("Uninstaller executable missing: {prog}"));
                }
            }
        }

        seen.insert(dedup_key, apps.len());
        apps.push(InstalledApp {
            id: format!("winreg:{full_reg_key}"),
            name: display_name,
            publisher,
            version,
            install_date,
            size_bytes,
            source: if is_msi {
                AppSource::Msi
            } else {
                AppSource::Win32
            },
            install_location: install_loc_opt,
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
            icon_source,
            is_system,
            is_broken,
            broken_reason,
            platform: "windows".to_string(),
        });
    }
}

fn scan_registry_apps(include_system: bool, current_exe_dir: Option<&Path>) -> Vec<InstalledApp> {
    let mut apps = Vec::new();
    let mut seen = HashMap::new();
    let app_paths = load_windows_app_paths();
    let standard_roots = collect_standard_windows_roots();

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
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
            KEY_WOW64_64KEY,
        ),
        (
            HKEY_CURRENT_USER,
            "HKCU",
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            0,
        ),
    ];

    for (hive, label, path, flags) in paths {
        read_registry_uninstall_root(
            hive,
            label,
            path,
            flags,
            include_system,
            current_exe_dir,
            &app_paths,
            &standard_roots,
            &mut seen,
            &mut apps,
        );
    }

    apps
}

fn clean_start_app_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("ms-resource:") || trimmed.starts_with("@{") || is_guid_like(trimmed) {
        return None;
    }
    Some(trimmed.to_string())
}

fn scan_appx_apps(include_system: bool, current_exe_dir: Option<&Path>) -> Vec<InstalledApp> {
    let mut apps = Vec::new();
    let mut seen = HashSet::new();

    let ps_script = "[Console]::OutputEncoding = [System.Text.Encoding]::UTF8; $OutputEncoding = [System.Text.Encoding]::UTF8; $startMap = @{}; try { Get-StartApps -ErrorAction Stop | ForEach-Object { if ($_.AppID -and $_.Name) { $fam = ($_.AppID -split '!')[0]; if (-not $startMap.ContainsKey($fam)) { $startMap[$fam] = $_.Name } } } } catch {}; Get-AppxPackage | ForEach-Object { $san = ''; if ($_.PackageFamilyName -and $startMap.ContainsKey($_.PackageFamilyName)) { $san = [string]$startMap[$_.PackageFamilyName] }; [PSCustomObject]@{ Name=$_.Name; PackageFullName=$_.PackageFullName; PackageFamilyName=$_.PackageFamilyName; PublisherId=$_.PublisherId; Publisher=$_.Publisher; Version=[string]$_.Version; InstallLocation=$_.InstallLocation; IsFramework=[bool]$_.IsFramework; NonRemovable=[bool]$_.NonRemovable; SignatureKind=[string]$_.SignatureKind; IsResourcePackage=[bool]$_.IsResourcePackage; StartAppName=$san } } | ConvertTo-Json -Compress";

    if let Ok(output) = hidden_command("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", ps_script])
        .output()
    {
        if output.status.success() {
            for rec in parse_appx_json(&String::from_utf8_lossy(&output.stdout)) {
                if rec.name.trim().is_empty() || rec.package_full_name.trim().is_empty() {
                    continue;
                }
                let id = format!("appx:{}", rec.package_full_name);
                if !seen.insert(id.clone()) {
                    continue;
                }

                let loc = normalize_windows_path(&rec.install_location);
                let install_location = if loc.is_empty() { None } else { Some(loc) };

                let manifest = install_location.as_deref().and_then(|dir| {
                    let manifest_path = Path::new(dir).join("AppxManifest.xml");
                    fs::read_to_string(manifest_path)
                        .ok()
                        .map(|xml| parse_appx_manifest_xml(&xml))
                });

                let resolved_display_name = clean_start_app_name(&rec.start_app_name)
                    .or_else(|| manifest.as_ref().and_then(|m| m.display_name.clone()));

                let is_system =
                    is_system_appx(&rec, manifest.as_ref(), resolved_display_name.as_deref());
                if is_system && !include_system {
                    continue;
                }

                let display_name = resolved_display_name.unwrap_or_else(|| rec.name.clone());
                if is_self_app(
                    &display_name,
                    Some(&rec.package_full_name),
                    install_location.as_deref(),
                    None,
                    current_exe_dir,
                ) {
                    continue;
                }
                let publisher = manifest
                    .as_ref()
                    .and_then(|m| m.publisher_display_name.clone())
                    .or_else(|| {
                        let cleaned = clean_x509_publisher(&rec.publisher);
                        if cleaned.is_empty() {
                            None
                        } else {
                            Some(cleaned)
                        }
                    })
                    .unwrap_or_else(|| "Microsoft Store".to_string());

                // Only pass a resolved image file path — NEVER a directory path.
                let icon_source = match (install_location.as_deref(), manifest.as_ref()) {
                    (Some(dir), Some(meta)) => {
                        resolve_appx_logo_file(Path::new(dir), &meta.logo_paths)
                            .map(|p| p.to_string_lossy().to_string())
                    }
                    _ => None,
                };

                apps.push(InstalledApp {
                    id,
                    name: display_name,
                    publisher,
                    version: if rec.version.trim().is_empty() {
                        "0.0.0".to_string()
                    } else {
                        rec.version
                    },
                    install_date: None,
                    size_bytes: 0,
                    source: AppSource::Appx,
                    icon_source,
                    install_location,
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
                    is_system,
                    is_broken: false,
                    broken_reason: None,
                    platform: "windows".to_string(),
                });
            }
        }
    }

    apps
}

pub fn list_apps(include_system: bool) -> Result<Vec<InstalledApp>, AppError> {
    let exe_dir_reg = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let exe_dir_appx = exe_dir_reg.clone();

    let reg_handle = thread::spawn(move || scan_registry_apps(include_system, exe_dir_reg.as_deref()));
    let appx_handle = thread::spawn(move || scan_appx_apps(include_system, exe_dir_appx.as_deref()));

    let mut apps = reg_handle.join().unwrap_or_default();
    let appx_apps = appx_handle.join().unwrap_or_default();
    apps.extend(appx_apps);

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

fn resolve_command_invocation(
    cmd_str: &str,
    install_location: Option<&str>,
    silent: bool,
) -> Result<(String, Vec<String>), AppError> {
    if cmd_str.to_ascii_lowercase().contains("msiexec") {
        if let Some(msi_inv) = rewrite_msi_uninstall(cmd_str, silent) {
            return Ok(msi_inv);
        }
    }
    let (program, args) = parse_uninstall_command(cmd_str)
        .ok_or_else(|| AppError::CommandFailed("Failed to parse uninstall command".to_string()))?;
    let clean_prog = resolve_windows_uninstaller_path(&program, install_location);
    Ok((clean_prog, args))
}

pub fn registry_key_exists_fast(key: &str) -> bool {
    let trimmed = key.trim();
    let (hive, rest) = if let Some(s) = trimmed
        .strip_prefix("HKEY_LOCAL_MACHINE\\")
        .or_else(|| trimmed.strip_prefix("HKLM\\"))
        .or_else(|| trimmed.strip_prefix("hkey_local_machine\\"))
        .or_else(|| trimmed.strip_prefix("hklm\\"))
    {
        (HKEY_LOCAL_MACHINE, s)
    } else if let Some(s) = trimmed
        .strip_prefix("HKEY_CURRENT_USER\\")
        .or_else(|| trimmed.strip_prefix("HKCU\\"))
        .or_else(|| trimmed.strip_prefix("hkey_current_user\\"))
        .or_else(|| trimmed.strip_prefix("hkcu\\"))
    {
        (HKEY_CURRENT_USER, s)
    } else {
        return registry_key_exists(trimmed);
    };

    let root = RegKey::predef(hive);
    if root
        .open_subkey_with_flags(rest, KEY_READ | KEY_WOW64_64KEY)
        .is_ok()
    {
        return true;
    }
    if hive == HKEY_LOCAL_MACHINE
        && !rest.to_ascii_lowercase().contains("wow6432node\\")
        && root
            .open_subkey_with_flags(rest, KEY_READ | KEY_WOW64_32KEY)
            .is_ok()
    {
        return true;
    }
    false
}

pub fn appx_package_exists(pkg_full_name: &str) -> bool {
    if !is_valid_appx_package_name(pkg_full_name) {
        return false;
    }
    hidden_command("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!(
                "if (Get-AppxPackage -Package '{pkg_full_name}' -ErrorAction SilentlyContinue) {{ exit 0 }} else {{ exit 1 }}"
            ),
        ])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn run_elevated_powershell(
    exec_prog: &str,
    exec_args: &[String],
    working_dir: Option<&Path>,
) -> std::io::Result<std::process::Output> {
    let args_json = serde_json::to_string(exec_args).unwrap_or_else(|_| "[]".to_string());
    let mut cmd = hidden_command("powershell");
    cmd.env("AETHER_UNINST_PROG", exec_prog)
        .env("AETHER_UNINST_ARGS", args_json);
    if let Some(wd) = working_dir {
        cmd.current_dir(wd);
    }
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "$p = $env:AETHER_UNINST_PROG; $raw = ConvertFrom-Json $env:AETHER_UNINST_ARGS; $a = @($raw | Where-Object { $null -ne $_ }); if ($a.Count -gt 0) { $proc = Start-Process -FilePath $p -ArgumentList $a -Verb RunAs -Wait -PassThru } else { $proc = Start-Process -FilePath $p -Verb RunAs -Wait -PassThru }; if ($proc) { exit $proc.ExitCode } else { exit 1 }",
    ])
    .output()
}

fn spawn_elevated_powershell_for_uninstall(
    exec_prog: &str,
    exec_args: &[String],
    working_dir: Option<&Path>,
) -> std::io::Result<Child> {
    let args_json = serde_json::to_string(exec_args).unwrap_or_else(|_| "[]".to_string());
    let mut cmd = hidden_command("powershell");
    cmd.env("AETHER_UNINST_PROG", exec_prog)
        .env("AETHER_UNINST_ARGS", args_json)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(wd) = working_dir {
        cmd.current_dir(wd);
    }
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "$p = $env:AETHER_UNINST_PROG; $raw = ConvertFrom-Json $env:AETHER_UNINST_ARGS; $a = @($raw | Where-Object { $null -ne $_ }); if ($a.Count -gt 0) { $proc = Start-Process -FilePath $p -ArgumentList $a -Verb RunAs -PassThru } else { $proc = Start-Process -FilePath $p -Verb RunAs -PassThru }; if (-not $proc) { exit 1 }; [Console]::Out.WriteLine(\"AETHER_ELEVATED_PID:$($proc.Id)\"); [Console]::Out.Flush(); $proc.WaitForExit(); exit $proc.ExitCode",
    ])
    .spawn()
}

fn finalize_wait_verification(
    app: &InstalledApp,
    pre_snap: &crate::scanner::PreUninstallSnapshot,
    observer: &mut UninstallObserver<'_>,
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
) -> UninstallResult {
    match verify_uninstall_completion(app, pre_snap, observer) {
        VerificationOutcome::Verified => UninstallResult {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            success: true,
            exit_code,
            message: format!("Successfully uninstalled {}", app.name),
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

    if app.source == AppSource::Appx {
        let Some(pkg) = app.bundle_or_package_id.as_deref() else {
            return Err(AppError::InvalidInput("Missing Appx package name".to_string()));
        };
        if !is_valid_appx_package_name(pkg) {
            return Err(AppError::InvalidInput("Invalid Appx package name".to_string()));
        }
        let child = hidden_command("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                &format!("Remove-AppxPackage -Package '{pkg}'"),
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;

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
                format!("Remove-AppxPackage exited with status {:?}", wait_res.exit_code)
            },
            stdout: wait_res.stdout,
            stderr: wait_res.stderr,
            dry_run: false,
            wait_status: UninstallWaitStatus::NotApplicable,
        });
    }

    let primary_cmd = if options.silent {
        app.quiet_uninstall_command
            .as_deref()
            .or(app.uninstall_command.as_deref())
    } else {
        app.uninstall_command.as_deref()
    };
    let alt_cmd = if options.silent {
        app.uninstall_command.as_deref()
    } else {
        app.quiet_uninstall_command.as_deref()
    };

    let Some(cmd_str) = primary_cmd else {
        return Err(AppError::CommandFailed(
            "No uninstall command found for this application".to_string(),
        ));
    };

    let (mut clean_prog, mut args) =
        resolve_command_invocation(cmd_str, app.install_location.as_deref(), options.silent)?;

    let needs_explicit_file = |prog: &str| {
        prog.contains(['\\', '/']) && !Path::new(prog).is_file()
    };

    if needs_explicit_file(&clean_prog) {
        let mut recovered = false;
        if let Some(other) = alt_cmd {
            if other != cmd_str {
                if let Ok((alt_prog, alt_args)) =
                    resolve_command_invocation(other, app.install_location.as_deref(), options.silent)
                {
                    if !needs_explicit_file(&alt_prog) {
                        clean_prog = alt_prog;
                        args = alt_args;
                        recovered = true;
                    }
                }
            }
        }
        if !recovered {
            if let Some(loc) = app.install_location.as_deref() {
                if let Some(fallback) = find_fallback_uninstaller_in_dir(Path::new(loc)) {
                    clean_prog = fallback.to_string_lossy().to_string();
                    args.clear();
                    recovered = true;
                }
            }
        }
        if !recovered {
            return Ok(UninstallResult {
                app_id: app.id.clone(),
                app_name: app.name.clone(),
                success: false,
                exit_code: None,
                message: format!("Uninstaller executable not found: {clean_prog}"),
                stdout: String::new(),
                stderr: String::new(),
                dry_run: false,
                wait_status: UninstallWaitStatus::NotApplicable,
            });
        }
    }

    let working_dir = Path::new(&clean_prog)
        .parent()
        .filter(|p| p.is_dir())
        .or_else(|| {
            app.install_location
                .as_deref()
                .map(Path::new)
                .filter(|p| p.is_dir())
        });

    let prog_lower = clean_prog.to_ascii_lowercase();
    let is_batch = prog_lower.ends_with(".bat") || prog_lower.ends_with(".cmd");
    let (exec_prog, exec_args) = if prog_lower.ends_with(".msi") {
        let mut msi_args = vec!["/X".to_string(), clean_prog.clone()];
        if options.silent {
            msi_args.push("/qn".to_string());
            msi_args.push("/norestart".to_string());
        }
        ("msiexec.exe".to_string(), msi_args)
    } else if is_batch {
        let mut cmd_args = vec![
            "/D".to_string(),
            "/C".to_string(),
            "call".to_string(),
            clean_prog.clone(),
        ];
        cmd_args.extend(args.clone());
        ("cmd.exe".to_string(), cmd_args)
    } else {
        (clean_prog.clone(), args.clone())
    };

    let mut command = if is_batch && options.silent {
        hidden_command(&exec_prog)
    } else {
        Command::new(&exec_prog)
    };
    command
        .args(&exec_args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(wd) = working_dir {
        command.current_dir(wd);
    }

    let (child, capture_elevated_pid) = match command.spawn() {
        Ok(c) => (c, false),
        Err(err) if err.raw_os_error() == Some(740) => {
            match spawn_elevated_powershell_for_uninstall(&exec_prog, &exec_args, working_dir) {
                Ok(c) => (c, true),
                Err(elev_err) => {
                    return Ok(UninstallResult {
                        app_id: app.id.clone(),
                        app_name: app.name.clone(),
                        success: false,
                        exit_code: None,
                        message: format!("Administrator elevation failed: {elev_err}"),
                        stdout: String::new(),
                        stderr: elev_err.to_string(),
                        dry_run: false,
                        wait_status: UninstallWaitStatus::NotApplicable,
                    });
                }
            }
        }
        Err(err)
            if err.kind() == std::io::ErrorKind::NotFound
                || matches!(err.raw_os_error(), Some(2) | Some(3)) =>
        {
            return Ok(UninstallResult {
                app_id: app.id.clone(),
                app_name: app.name.clone(),
                success: false,
                exit_code: None,
                message: format!("Uninstaller path not found: {clean_prog} ({err})"),
                stdout: String::new(),
                stderr: err.to_string(),
                dry_run: false,
                wait_status: UninstallWaitStatus::NotApplicable,
            });
        }
        Err(err) => return Err(AppError::from(err)),
    };

    let wait_res =
        wait_for_spawned_process(child, observer.cancel, capture_elevated_pid, |active, elapsed| {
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

    let exit_ok = matches!(wait_res.exit_code, Some(0) | Some(3010));
    if !exit_ok && !is_app_removed(app, &pre_snap) {
        let message = if let Some(first_line) = wait_res.stderr.lines().find(|l| !l.trim().is_empty()) {
            format!(
                "Uninstaller exited with status {:?}: {}",
                wait_res.exit_code,
                first_line.trim()
            )
        } else {
            format!("Uninstaller exited with status {:?}", wait_res.exit_code)
        };
        return Ok(UninstallResult {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            success: false,
            exit_code: wait_res.exit_code,
            message,
            stdout: wait_res.stdout,
            stderr: wait_res.stderr,
            dry_run: false,
            wait_status: UninstallWaitStatus::NotApplicable,
        });
    }

    Ok(finalize_wait_verification(
        app,
        &pre_snap,
        observer,
        wait_res.exit_code,
        wait_res.stdout,
        wait_res.stderr,
    ))
}

fn registry_key_exists(key: &str) -> bool {
    hidden_command("reg")
        .args(["query", key])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn is_hklm_key(key: &str) -> bool {
    let upper = key.trim().to_ascii_uppercase();
    upper.starts_with("HKLM\\") || upper.starts_with("HKEY_LOCAL_MACHINE\\")
}

fn delete_registry_key_non_elevated(key: &str) -> Result<bool, AppError> {
    validate_registry_key(key)?;
    if !registry_key_exists(key) {
        return Ok(false);
    }
    let output = hidden_command("reg").args(["delete", key, "/f"]).output()?;
    if output.status.success() || !registry_key_exists(key) {
        return Ok(true);
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let reason = if !stderr.is_empty() {
        stderr
    } else if !stdout.is_empty() {
        stdout
    } else {
        format!("reg delete exited with status {:?}", output.status.code())
    };
    Err(AppError::CommandFailed(reason))
}

pub fn delete_registry_key_safely(key: &str, dry_run: bool) -> Result<u64, AppError> {
    validate_registry_key(key)?;
    if dry_run {
        return Ok(0);
    }
    match delete_registry_key_non_elevated(key) {
        Ok(_) => Ok(0),
        Err(err) if is_hklm_key(key) => {
            let args = vec!["delete".to_string(), key.to_string(), "/f".to_string()];
            match run_elevated_powershell("reg.exe", &args, None) {
                Ok(out) if out.status.success() || !registry_key_exists(key) => Ok(0),
                Ok(out) => {
                    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    Err(AppError::CommandFailed(if !stderr.is_empty() {
                        stderr
                    } else {
                        err.to_string()
                    }))
                }
                Err(_) => Err(err),
            }
        }
        Err(err) => Err(err),
    }
}

#[allow(clippy::permissions_set_readonly_false)]
fn clear_readonly_recursive(path: &Path) {
    if !path.exists() {
        return;
    }
    if path.is_file() {
        if let Ok(meta) = fs::metadata(path) {
            let mut perms = meta.permissions();
            if perms.readonly() {
                perms.set_readonly(false);
                let _ = fs::set_permissions(path, perms);
            }
        }
        return;
    }
    for entry in WalkDir::new(path).follow_links(false).into_iter().flatten() {
        if let Ok(meta) = entry.metadata() {
            let mut perms = meta.permissions();
            if perms.readonly() {
                perms.set_readonly(false);
                let _ = fs::set_permissions(entry.path(), perms);
            }
        }
    }
}

fn remove_appx_package(pkg: &str, dry_run: bool) -> Result<(), AppError> {
    if !is_valid_appx_package_name(pkg) {
        return Err(AppError::InvalidInput("Invalid Appx package name".to_string()));
    }
    if dry_run {
        return Ok(());
    }
    let output = hidden_command("powershell")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!("Remove-AppxPackage -Package '{pkg}'"),
        ])
        .output()?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let elev_args = vec![
        "-NoProfile".to_string(),
        "-NonInteractive".to_string(),
        "-Command".to_string(),
        format!("Remove-AppxPackage -AllUsers -Package '{pkg}'"),
    ];
    if matches!(
        run_elevated_powershell("powershell.exe", &elev_args, None),
        Ok(elev_out) if elev_out.status.success()
    ) {
        return Ok(());
    }
    Err(AppError::CommandFailed(if !stderr.is_empty() {
        stderr
    } else {
        format!("Remove-AppxPackage exited with status {:?}", output.status.code())
    }))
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

    if app.source == AppSource::Appx {
        if let Some(pkg) = app.bundle_or_package_id.as_deref() {
            match remove_appx_package(pkg, dry_run) {
                Ok(()) => removed.push(pkg.to_string()),
                Err(err) => failed.push(FailedItemError {
                    path: pkg.to_string(),
                    reason: err.to_string(),
                }),
            }
        }
        return (removed, failed, freed);
    }

    if let Some(loc_raw) = app.install_location.as_deref() {
        let loc = normalize_windows_path(loc_raw);
        if !loc.is_empty() {
            let loc_path = Path::new(&loc);
            match delete_path_safely(loc_path, prefer_trash, dry_run, home.as_deref()) {
                Ok(bytes) => {
                    freed += bytes;
                    removed.push(loc);
                }
                Err(err) => {
                    if !dry_run
                        && loc_path.exists()
                        && validate_deletable_path(loc_path, home.as_deref()).is_ok()
                    {
                        let size = compute_path_size(loc_path);
                        clear_readonly_recursive(loc_path);
                        let direct_res = if loc_path.is_dir() {
                            fs::remove_dir_all(loc_path)
                        } else {
                            fs::remove_file(loc_path)
                        };
                        match direct_res {
                            Ok(()) => {
                                freed += size;
                                removed.push(loc);
                            }
                            Err(_) => failed.push(FailedItemError {
                                path: loc,
                                reason: err.to_string(),
                            }),
                        }
                    } else {
                        failed.push(FailedItemError {
                            path: loc,
                            reason: err.to_string(),
                        });
                    }
                }
            }
        }
    }

    // Attempt non-elevated registry delete first; any HKLM Access Denied errors
    // are batched into a single UAC prompt by retry_force_remove_elevated.
    if let Some(key) = app.registry_key.as_deref() {
        if dry_run {
            match validate_registry_key(key) {
                Ok(()) => removed.push(key.to_string()),
                Err(err) => failed.push(FailedItemError {
                    path: key.to_string(),
                    reason: err.to_string(),
                }),
            }
        } else {
            match delete_registry_key_non_elevated(key) {
                Ok(_) => removed.push(key.to_string()),
                Err(err) => failed.push(FailedItemError {
                    path: key.to_string(),
                    reason: err.to_string(),
                }),
            }
        }
    }

    (removed, failed, freed)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ElevatedForcePayload {
    paths: Vec<String>,
    reg_keys: Vec<String>,
    prefer_trash: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ElevatedForceOutput {
    #[serde(default)]
    removed: Vec<String>,
    #[serde(default)]
    failed: Vec<FailedItemError>,
}

const ELEVATED_FORCE_PS1: &str = r#"param(
    [Parameter(Mandatory=$true)][string]$PayloadPath,
    [Parameter(Mandatory=$true)][string]$ResultPath
)
$ErrorActionPreference = 'Continue'
$removed = New-Object System.Collections.Generic.List[string]
$failed = New-Object System.Collections.Generic.List[object]

try {
    $raw = Get-Content -LiteralPath $PayloadPath -Raw -Encoding UTF8 -ErrorAction Stop
    $payload = $raw | ConvertFrom-Json -ErrorAction Stop
} catch {
    @{ removed = @(); failed = @(@{ path = $PayloadPath; reason = $_.Exception.Message }) } | ConvertTo-Json -Depth 4 -Compress | Set-Content -LiteralPath $ResultPath -Encoding UTF8
    exit 1
}

$useTrash = [bool]$payload.preferTrash
if ($useTrash) {
    try { Add-Type -AssemblyName Microsoft.VisualBasic -ErrorAction Stop } catch { $useTrash = $false }
}

foreach ($p in @($payload.paths)) {
    if ([string]::IsNullOrWhiteSpace($p)) { continue }
    if (-not (Test-Path -LiteralPath $p)) {
        $removed.Add($p)
        continue
    }
    $deleted = $false
    if ($useTrash) {
        try {
            $item = Get-Item -LiteralPath $p -Force -ErrorAction Stop
            if ($item.PSIsContainer) {
                [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($p, 'OnlyErrorDialogs', 'SendToRecycleBin')
            } else {
                [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($p, 'OnlyErrorDialogs', 'SendToRecycleBin')
            }
            $deleted = -not (Test-Path -LiteralPath $p)
        } catch {
            $deleted = $false
        }
    }
    if (-not $deleted) {
        try {
            $item = Get-Item -LiteralPath $p -Force -ErrorAction Stop
            if ($item.PSIsContainer) {
                Get-ChildItem -LiteralPath $p -Recurse -Force -ErrorAction SilentlyContinue | ForEach-Object {
                    try { $_.Attributes = 'Normal' } catch {}
                }
            }
            try { $item.Attributes = 'Normal' } catch {}
            Remove-Item -LiteralPath $p -Recurse -Force -ErrorAction Stop
            $deleted = -not (Test-Path -LiteralPath $p)
        } catch {
            $failed.Add(@{ path = $p; reason = $_.Exception.Message })
        }
    }
    if ($deleted) {
        $removed.Add($p)
    }
}

foreach ($k in @($payload.regKeys)) {
    if ([string]::IsNullOrWhiteSpace($k)) { continue }
    try {
        & reg.exe query $k *> $null
        if ($LASTEXITCODE -ne 0) {
            $removed.Add($k)
            continue
        }
        $out = & reg.exe delete $k /f 2>&1
        if ($LASTEXITCODE -eq 0) {
            $removed.Add($k)
        } else {
            & reg.exe query $k *> $null
            if ($LASTEXITCODE -ne 0) {
                $removed.Add($k)
            } else {
                $msg = ($out | Out-String).Trim()
                if ([string]::IsNullOrWhiteSpace($msg)) { $msg = "reg delete exited with code $LASTEXITCODE" }
                $failed.Add(@{ path = $k; reason = $msg })
            }
        }
    } catch {
        $failed.Add(@{ path = $k; reason = $_.Exception.Message })
    }
}

$result = @{
    removed = @($removed)
    failed = @($failed)
}
$result | ConvertTo-Json -Depth 5 -Compress | Set-Content -LiteralPath $ResultPath -Encoding UTF8
"#;

/// Batches all eligible failed Windows force-remove paths and HKLM keys into ONE UAC prompt.
pub fn retry_force_remove_elevated(
    removed_paths: &mut Vec<String>,
    failed_items: &mut Vec<FailedItemError>,
    freed_bytes: &mut u64,
    prefer_trash: bool,
) {
    let home = home_dir();
    let mut reg_keys = Vec::new();
    let mut fs_paths = Vec::new();
    let mut path_sizes = std::collections::HashMap::<String, u64>::new();
    let mut retry_set = HashSet::new();

    for item in failed_items.iter() {
        let lower = item.path.to_ascii_lowercase();
        if (lower.starts_with("hklm\\")
            || lower.starts_with("hkey_local_machine\\")
            || lower.starts_with("hkcu\\")
            || lower.starts_with("hkey_current_user\\"))
            && validate_registry_key(&item.path).is_ok()
        {
            if registry_key_exists(&item.path) {
                reg_keys.push(item.path.clone());
                retry_set.insert(item.path.clone());
            } else {
                // Already removed
                removed_paths.push(item.path.clone());
                retry_set.insert(item.path.clone());
            }
            continue;
        }

        let p = Path::new(&item.path);
        if validate_deletable_path(p, home.as_deref()).is_ok() && p.exists() {
            path_sizes.insert(item.path.clone(), compute_path_size(p));
            fs_paths.push(item.path.clone());
            retry_set.insert(item.path.clone());
        }
    }

    if reg_keys.is_empty() && fs_paths.is_empty() {
        failed_items.retain(|f| !retry_set.contains(&f.path));
        return;
    }

    let tmp_dir = std::env::temp_dir();
    let job_id = Uuid::new_v4().to_string();
    let payload_path = tmp_dir.join(format!("aether-force-{job_id}.json"));
    let script_path = tmp_dir.join(format!("aether-force-{job_id}.ps1"));
    let result_path = tmp_dir.join(format!("aether-force-{job_id}-out.json"));

    let payload = ElevatedForcePayload {
        paths: fs_paths.clone(),
        reg_keys: reg_keys.clone(),
        prefer_trash,
    };

    let write_ok = serde_json::to_string(&payload)
        .ok()
        .and_then(|json| fs::write(&payload_path, json).ok())
        .and_then(|_| fs::write(&script_path, ELEVATED_FORCE_PS1).ok())
        .is_some();

    if !write_ok {
        let _ = fs::remove_file(&payload_path);
        let _ = fs::remove_file(&script_path);
        return;
    }

    let ps_args = vec![
        "-NoProfile".to_string(),
        "-NonInteractive".to_string(),
        "-ExecutionPolicy".to_string(),
        "Bypass".to_string(),
        "-WindowStyle".to_string(),
        "Hidden".to_string(),
        "-File".to_string(),
        script_path.to_string_lossy().to_string(),
        "-PayloadPath".to_string(),
        payload_path.to_string_lossy().to_string(),
        "-ResultPath".to_string(),
        result_path.to_string_lossy().to_string(),
    ];

    let _elev_res = run_elevated_powershell("powershell.exe", &ps_args, None);
    let parsed_out = fs::read_to_string(&result_path)
        .ok()
        .and_then(|raw| {
            let trimmed = raw.trim_start_matches('\u{feff}').trim();
            serde_json::from_str::<ElevatedForceOutput>(trimmed).ok()
        });

    let _ = fs::remove_file(&payload_path);
    let _ = fs::remove_file(&script_path);
    let _ = fs::remove_file(&result_path);

    let mut remaining_failed: Vec<FailedItemError> = failed_items
        .iter()
        .filter(|f| !retry_set.contains(&f.path))
        .cloned()
        .collect();

    if let Some(out) = parsed_out {
        for r in out.removed {
            if let Some(sz) = path_sizes.get(&r) {
                *freed_bytes += *sz;
            }
            removed_paths.push(r);
        }
        remaining_failed.extend(out.failed);
    } else {
        for p in fs_paths.into_iter().chain(reg_keys) {
            remaining_failed.push(FailedItemError {
                path: p,
                reason: "Administrator elevation was cancelled or failed".to_string(),
            });
        }
    }

    *failed_items = remaining_failed;
}
