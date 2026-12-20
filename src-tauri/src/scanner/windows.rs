use std::collections::HashSet;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use winreg::enums::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
};
use winreg::{RegKey, HKEY};

use crate::error::AppError;
use crate::leftovers::{scan_directory_candidates, SearchRoot};
use crate::models::{
    AppSource, FailedItemError, InstalledApp, LeftoverItem, LeftoverKind, RiskLevel,
    UninstallOptions, UninstallResult,
};
use crate::safety::{delete_path_safely, validate_registry_key};
use crate::scanner::home_dir;
use crate::scanner::parsers::{
    clean_x509_publisher, find_fallback_uninstaller_in_dir, find_ico_in_dir,
    find_primary_exe_in_dir, is_generic_windows_host, is_guid_like, is_system_appx,
    is_valid_appx_package_name, mirror_program_files_path, normalize_windows_path, parse_appx_json,
    parse_appx_manifest_xml, parse_uninstall_command, parse_windows_icon_path,
    parse_windows_install_date, resolve_appx_logo_file, resolve_windows_uninstaller_path,
    rewrite_msi_uninstall,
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

fn resolve_registry_icon_source(
    display_icon_raw: &str,
    install_loc_opt: Option<&str>,
    display_name: &str,
    uninstaller_exe: Option<&str>,
    uninstaller_is_explicit: bool,
) -> Option<String> {
    if let Some(parsed) = parse_windows_icon_path(display_icon_raw) {
        if !is_generic_windows_host(&parsed) {
            if let Some(existing) = resolve_existing_file_or_mirror(&parsed) {
                return Some(existing);
            }
        }
    }

    if let Some(loc) = install_loc_opt {
        let mut candidate_dirs = vec![loc.to_string()];
        if let Some(mirrored) = mirror_program_files_path(loc) {
            candidate_dirs.push(mirrored);
        }
        for dir in &candidate_dirs {
            let p = Path::new(dir);
            if p.is_dir() {
                if let Some(exe) = find_primary_exe_in_dir(p, display_name) {
                    return Some(exe.to_string_lossy().to_string());
                }
            }
        }
        for dir in &candidate_dirs {
            let p = Path::new(dir);
            if p.is_dir() {
                if let Some(ico) = find_ico_in_dir(p, display_name) {
                    return Some(ico.to_string_lossy().to_string());
                }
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

    None
}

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
        if !seen.insert(dedup_key) {
            continue;
        }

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
        let is_msi =
            windows_installer == 1 || uninstall_string.to_ascii_lowercase().contains("msiexec");

        let uninstaller_exe = parse_uninstall_command(&uninstall_string)
            .map(|(prog, _)| resolve_windows_uninstaller_path(&prog, install_loc_opt.as_deref()))
            .filter(|p| !p.is_empty());
        let uninstaller_is_explicit = uninstaller_exe
            .as_deref()
            .map(|p| p.contains(['\\', '/']) && !is_generic_windows_host(p))
            .unwrap_or(false);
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

        // Resolve real icon file (exe/ico/png/svg) — never assigns a directory path.
        let icon_source = resolve_registry_icon_source(
            &display_icon_raw,
            install_loc_opt.as_deref(),
            &display_name,
            uninstaller_exe.as_deref(),
            uninstaller_is_explicit,
        );

        // Use registry EstimatedSize directly to keep initial scan near-instant.
        let size_bytes = (est_size_kb as u64) * 1024;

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

fn scan_registry_apps(include_system: bool) -> Vec<InstalledApp> {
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

fn scan_appx_apps(include_system: bool) -> Vec<InstalledApp> {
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
    let reg_handle = thread::spawn(move || scan_registry_apps(include_system));
    let appx_handle = thread::spawn(move || scan_appx_apps(include_system));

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
        let output = hidden_command("powershell")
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
    let (exec_prog, exec_args) = if prog_lower.ends_with(".msi") {
        let mut msi_args = vec!["/X".to_string(), clean_prog.clone()];
        if options.silent {
            msi_args.push("/qn".to_string());
            msi_args.push("/norestart".to_string());
        }
        ("msiexec.exe".to_string(), msi_args)
    } else if prog_lower.ends_with(".bat") || prog_lower.ends_with(".cmd") {
        let mut cmd_args = vec!["/C".to_string(), clean_prog.clone()];
        cmd_args.extend(args.clone());
        ("cmd.exe".to_string(), cmd_args)
    } else {
        (clean_prog.clone(), args.clone())
    };

    let mut command = Command::new(&exec_prog);
    command.args(&exec_args);
    if let Some(wd) = working_dir {
        command.current_dir(wd);
    }

    let output = match command.output() {
        Ok(out) => out,
        Err(err) if err.raw_os_error() == Some(740) => {
            match run_elevated_powershell(&exec_prog, &exec_args, working_dir) {
                Ok(out) => out,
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
            });
        }
        Err(err) => return Err(AppError::from(err)),
    };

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
    let output = hidden_command("reg").args(["delete", key, "/f"]).output()?;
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

    if let Some(loc_raw) = app.install_location.as_deref() {
        let loc = normalize_windows_path(loc_raw);
        if !loc.is_empty() {
            match delete_path_safely(Path::new(&loc), prefer_trash, dry_run, home.as_deref()) {
                Ok(bytes) => {
                    freed += bytes;
                    removed.push(loc);
                }
                Err(err) => failed.push(FailedItemError {
                    path: loc,
                    reason: err.to_string(),
                }),
            }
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
