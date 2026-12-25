use std::fs;
use std::path::{Component, Path, PathBuf};

use chrono::Utc;
use directories::ProjectDirs;
use uuid::Uuid;
use walkdir::WalkDir;

const SELF_PROTECTED_NAMES: &[&str] = &[
    "comhankyleisplayaetheruninstalltool",
    "aetheruninstaller",
    "aetheruninstalltool",
];

use crate::error::AppError;
use crate::models::{
    BackupItemRecord, BackupRecord, FailedItemError, LeftoverItem, LeftoverKind, OperationAction,
    RestoreBackupResult,
};

const CACHE_BACKUP_CAP_BYTES: u64 = 100 * 1024 * 1024;
const DEFAULT_BACKUP_CAP_BYTES: u64 = 250 * 1024 * 1024;

const UNIX_PROTECTED_EXACT: &[&str] = &[
    "/",
    "/bin",
    "/boot",
    "/dev",
    "/etc",
    "/home",
    "/lib",
    "/lib32",
    "/lib64",
    "/media",
    "/mnt",
    "/opt",
    "/proc",
    "/root",
    "/run",
    "/sbin",
    "/snap",
    "/srv",
    "/sys",
    "/tmp",
    "/usr",
    "/usr/bin",
    "/usr/lib",
    "/usr/local",
    "/usr/share",
    "/var",
    "/var/lib",
    "/var/log",
    "/var/cache",
    "/Applications",
    "/Applications/Utilities",
    "/Library",
    "/Library/Application Support",
    "/Library/Caches",
    "/Library/LaunchAgents",
    "/Library/LaunchDaemons",
    "/Library/Preferences",
    "/System",
    "/Users",
    "/Volumes",
    "/private",
];

const WINDOWS_PROTECTED_EXACT: &[&str] = &[
    "windows",
    "windows/system32",
    "windows/syswow64",
    "windows/winsxs",
    "program files",
    "program files (x86)",
    "programdata",
    "users",
    "system volume information",
    "recovery",
];

const HOME_PROTECTED_REL: &[&str] = &[
    ".config",
    ".cache",
    ".local",
    ".local/share",
    ".local/state",
    ".local/share/applications",
    ".var",
    ".var/app",
    "Applications",
    "Desktop",
    "Documents",
    "Downloads",
    "Music",
    "Pictures",
    "Videos",
    "Movies",
    "Library",
    "Library/Application Support",
    "Library/Caches",
    "Library/Preferences",
    "Library/Logs",
    "Library/Containers",
    "Library/Group Containers",
    "Library/Saved Application State",
    "Library/LaunchAgents",
    "AppData",
    "AppData/Roaming",
    "AppData/Local",
    "AppData/LocalLow",
];

fn normalize_slashes(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    let mut trimmed = replaced.as_str();
    while trimmed.len() > 1 && trimmed.ends_with('/') {
        // Keep drive roots like "C:/"
        if trimmed.len() == 3 && trimmed.as_bytes()[1] == b':' {
            break;
        }
        trimmed = &trimmed[..trimmed.len() - 1];
    }
    trimmed.to_string()
}

fn is_windows_drive_path(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
}

fn has_parent_traversal(raw: &str) -> bool {
    raw.replace('\\', "/")
        .split('/')
        .any(|segment| segment == "..")
}

fn alnum_lower(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn segment_matches_self(segment: &str) -> bool {
    let lower = segment.trim().to_ascii_lowercase();
    let mut stripped = lower.as_str();
    for suffix in [
        ".app",
        ".exe",
        ".lnk",
        ".desktop",
        ".plist",
        ".savedstate",
        ".cmd",
        ".bat",
    ] {
        if let Some(head) = stripped.strip_suffix(suffix) {
            stripped = head;
            break;
        }
    }
    let norm = alnum_lower(stripped);
    SELF_PROTECTED_NAMES.contains(&norm.as_str())
}

fn paths_overlap(a: &str, b: &str, case_insensitive: bool) -> bool {
    let a_norm = normalize_slashes(a);
    let b_norm = normalize_slashes(b);
    let (a_cmp, b_cmp) = if case_insensitive {
        (a_norm.to_ascii_lowercase(), b_norm.to_ascii_lowercase())
    } else {
        (a_norm, b_norm)
    };
    a_cmp == b_cmp
        || a_cmp.starts_with(&format!("{b_cmp}/"))
        || b_cmp.starts_with(&format!("{a_cmp}/"))
}

fn self_runtime_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    let mut push_unique = |p: PathBuf| {
        if !p.as_os_str().is_empty() && !roots.contains(&p) {
            roots.push(p);
        }
    };

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            push_unique(exe_dir.to_path_buf());
            if exe_dir.ends_with("Contents/MacOS") {
                if let Some(bundle_root) = exe_dir.parent().and_then(|c| c.parent()) {
                    if bundle_root
                        .extension()
                        .is_some_and(|e| e.eq_ignore_ascii_case("app"))
                    {
                        push_unique(bundle_root.to_path_buf());
                    }
                }
            }
        }
    }

    if let Some(proj) = ProjectDirs::from("com", "hankyleisplay", "AetherUninstallTool") {
        for dir in [
            proj.data_local_dir(),
            proj.data_dir(),
            proj.config_dir(),
            proj.cache_dir(),
        ] {
            push_unique(dir.to_path_buf());
            if let Some(parent) = dir.parent() {
                if parent
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(segment_matches_self)
                {
                    push_unique(parent.to_path_buf());
                }
            }
        }
    }

    roots
}

/// Returns true when `path` refers to (or overlaps with) Aether Uninstaller's own
/// identifiers, runtime install directory, or data directories.
pub fn is_self_protected_path_with(path: &Path, extra_roots: &[PathBuf]) -> bool {
    let raw = path.to_string_lossy();
    let norm = normalize_slashes(&raw);
    if norm.split('/').any(segment_matches_self) {
        return true;
    }

    let case_insensitive =
        is_windows_drive_path(&norm) || cfg!(target_os = "windows") || cfg!(target_os = "macos");
    for root in extra_roots {
        let root_raw = root.to_string_lossy();
        let root_norm = normalize_slashes(&root_raw);
        if root_norm.is_empty() || root_norm == "/" {
            continue;
        }
        if is_windows_drive_path(&root_norm) && root_norm.len() <= 3 {
            continue;
        }
        if paths_overlap(&norm, &root_norm, case_insensitive) {
            return true;
        }
    }

    false
}

/// Returns true when `path` refers to Aether Uninstaller's own files or directories.
pub fn is_self_protected_path(path: &Path) -> bool {
    is_self_protected_path_with(path, &self_runtime_roots())
}

/// Validates that a filesystem path is safe to delete or restore into.
///
/// Rejects empty paths, relative paths, parent directory traversal (`..`),
/// self-application paths, OS roots, system folders, `$HOME`, and direct user container directories.
pub fn validate_deletable_path(path: &Path, home_dir: Option<&Path>) -> Result<(), AppError> {
    let raw = path.to_string_lossy();
    if raw.trim().is_empty() {
        return Err(AppError::ProtectedPath("empty path".to_string()));
    }
    if has_parent_traversal(&raw) {
        return Err(AppError::ProtectedPath(format!(
            "parent traversal is forbidden: {raw}"
        )));
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(AppError::ProtectedPath(format!(
            "parent traversal is forbidden: {raw}"
        )));
    }

    let normalized = normalize_slashes(&raw);
    let is_abs_unix = normalized.starts_with('/');
    let is_abs_win = is_windows_drive_path(&normalized)
        && (normalized.len() == 2 || normalized.as_bytes().get(2) == Some(&b'/'));
    if !is_abs_unix && !is_abs_win {
        return Err(AppError::ProtectedPath(format!(
            "relative paths are forbidden: {raw}"
        )));
    }

    if is_self_protected_path(path) {
        return Err(AppError::ProtectedPath(format!(
            "protected self application path: {raw}"
        )));
    }

    // Check Unix/macOS exact protected paths
    if is_abs_unix {
        for protected in UNIX_PROTECTED_EXACT {
            if normalized == *protected {
                return Err(AppError::ProtectedPath(raw.to_string()));
            }
        }
        // Protect core immutable OS trees entirely (except /Library/..., /Applications/..., /opt/...)
        for tree in ["/System/", "/bin/", "/sbin/", "/usr/bin/", "/usr/lib/", "/usr/sbin/", "/proc/", "/sys/", "/dev/"] {
            if normalized.starts_with(tree) {
                return Err(AppError::ProtectedPath(raw.to_string()));
            }
        }
    }

    // Check Windows drive roots and core protected directories
    if is_abs_win {
        let lower = normalized.to_ascii_lowercase();
        if lower.len() <= 3 {
            return Err(AppError::ProtectedPath(raw.to_string()));
        }
        let after_drive = &lower[3..];
        for protected in WINDOWS_PROTECTED_EXACT {
            if after_drive == *protected {
                return Err(AppError::ProtectedPath(raw.to_string()));
            }
        }
        if after_drive.starts_with("windows/") {
            return Err(AppError::ProtectedPath(raw.to_string()));
        }
        // Reject direct C:\Users\<name> home folders
        if let Some(rest) = after_drive.strip_prefix("users/") {
            if !rest.contains('/') {
                return Err(AppError::ProtectedPath(raw.to_string()));
            }
        }
    }

    // Protect home directory and direct top-level container directories inside home
    if let Some(home) = home_dir {
        let home_norm = normalize_slashes(&home.to_string_lossy());
        let compare_eq = |a: &str, b: &str| {
            if is_abs_win {
                a.eq_ignore_ascii_case(b)
            } else {
                a == b
            }
        };

        if compare_eq(&normalized, &home_norm) {
            return Err(AppError::ProtectedPath(raw.to_string()));
        }
        for rel in HOME_PROTECTED_REL {
            let candidate = if home_norm.ends_with('/') {
                format!("{home_norm}{rel}")
            } else {
                format!("{home_norm}/{rel}")
            };
            if compare_eq(&normalized, &candidate) {
                return Err(AppError::ProtectedPath(raw.to_string()));
            }
        }
    }

    // Protect direct /home/<user> or /Users/<user> directories even when home_dir is None
    for prefix in ["/home/", "/Users/"] {
        if let Some(rest) = normalized.strip_prefix(prefix) {
            if !rest.is_empty() && !rest.contains('/') {
                return Err(AppError::ProtectedPath(raw.to_string()));
            }
        }
    }

    Ok(())
}

/// Validates that a Windows registry key is safe to remove or export.
pub fn validate_registry_key(key: &str) -> Result<(), AppError> {
    let trimmed = key.trim().trim_end_matches('\\');
    if trimmed.is_empty() {
        return Err(AppError::ProtectedPath("empty registry key".to_string()));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err(AppError::ProtectedPath(format!(
            "control characters are forbidden in registry key: {key}"
        )));
    }
    if trimmed.contains("\\\\")
        || trimmed.split('\\').any(|segment| segment.trim().is_empty() || segment == "..")
    {
        return Err(AppError::ProtectedPath(format!(
            "invalid registry key path: {key}"
        )));
    }

    let upper = trimmed.to_ascii_uppercase();
    let allowed_roots = [
        "HKCU\\",
        "HKEY_CURRENT_USER\\",
        "HKLM\\",
        "HKEY_LOCAL_MACHINE\\",
    ];
    if !allowed_roots.iter().any(|root| upper.starts_with(root)) {
        return Err(AppError::ProtectedPath(format!(
            "unsupported registry hive: {key}"
        )));
    }

    let parts: Vec<&str> = trimmed.split('\\').filter(|s| !s.is_empty()).collect();
    if parts.len() < 3 {
        return Err(AppError::ProtectedPath(format!(
            "registry key is too shallow: {key}"
        )));
    }
    if parts.iter().any(|seg| segment_matches_self(seg)) {
        return Err(AppError::ProtectedPath(format!(
            "protected self registry key: {key}"
        )));
    }

    // Normalize hive prefix for allow/deny checks
    let normalized = upper
        .replacen("HKEY_CURRENT_USER\\", "HKCU\\", 1)
        .replacen("HKEY_LOCAL_MACHINE\\", "HKLM\\", 1);

    // Explicitly allow leaf application keys under Uninstall roots, while blocking the root itself.
    const ALLOWED_UNINSTALL_ROOTS: &[&str] = &[
        "HKCU\\SOFTWARE\\MICROSOFT\\WINDOWS\\CURRENTVERSION\\UNINSTALL",
        "HKLM\\SOFTWARE\\MICROSOFT\\WINDOWS\\CURRENTVERSION\\UNINSTALL",
        "HKLM\\SOFTWARE\\WOW6432NODE\\MICROSOFT\\WINDOWS\\CURRENTVERSION\\UNINSTALL",
    ];
    for root in ALLOWED_UNINSTALL_ROOTS {
        if normalized == *root {
            return Err(AppError::ProtectedPath(format!(
                "protected uninstall root key: {key}"
            )));
        }
        if let Some(leaf) = normalized.strip_prefix(&format!("{root}\\")) {
            if !leaf.trim().is_empty() {
                return Ok(());
            }
        }
    }

    let denied_roots = [
        "HKLM\\SYSTEM",
        "HKLM\\SAM",
        "HKLM\\SECURITY",
        "HKLM\\BCD",
        "HKLM\\HARDWARE",
        "HKLM\\SOFTWARE\\CLASSES",
        "HKLM\\SOFTWARE\\MICROSOFT\\WINDOWS",
        "HKLM\\SOFTWARE\\MICROSOFT\\WINDOWS NT",
        "HKLM\\SOFTWARE\\WOW6432NODE\\MICROSOFT\\WINDOWS",
        "HKLM\\SOFTWARE\\WOW6432NODE\\MICROSOFT\\WINDOWS NT",
    ];
    for denied in denied_roots {
        if normalized == denied || normalized.starts_with(&format!("{denied}\\")) {
            return Err(AppError::ProtectedPath(format!(
                "protected registry key: {key}"
            )));
        }
    }

    Ok(())
}

/// Computes the total size in bytes of a file or directory tree without following symlinks.
pub fn compute_path_size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() || meta.file_type().is_symlink() {
        return meta.len();
    }
    if meta.is_dir() {
        WalkDir::new(path)
            .follow_links(false)
            .into_iter()
            .filter_map(|e| e.ok())
            .filter_map(|e| e.metadata().ok())
            .filter(|m| m.is_file())
            .map(|m| m.len())
            .sum()
    } else {
        0
    }
}

/// Safely removes a file or directory after verifying path guards.
///
/// When `prefer_trash` is `true`, uses the OS trash/recycle bin and returns an
/// explicit error if moving to trash fails instead of silently deleting permanently.
pub fn delete_path_safely(
    path: &Path,
    prefer_trash: bool,
    dry_run: bool,
    home_dir: Option<&Path>,
) -> Result<u64, AppError> {
    validate_deletable_path(path, home_dir)?;

    if !path.exists() && fs::symlink_metadata(path).is_err() {
        return Ok(0);
    }

    let size = compute_path_size(path);
    if dry_run {
        return Ok(size);
    }

    if prefer_trash {
        trash::delete(path).map_err(|err| {
            AppError::CommandFailed(format!(
                "Failed to move '{}' to Trash/Recycle Bin: {err}",
                path.display()
            ))
        })?;
    } else {
        let meta = fs::symlink_metadata(path)?;
        if meta.is_dir() && !meta.file_type().is_symlink() {
            fs::remove_dir_all(path)?;
        } else {
            fs::remove_file(path)?;
        }
    }

    Ok(size)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<u64, AppError> {
    fs::create_dir_all(dst)?;
    let mut total = 0u64;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if file_type.is_symlink() {
            // Avoid following arbitrary symlinks during backup snapshots.
            continue;
        }
        if file_type.is_dir() {
            total += copy_dir_recursive(&src_path, &dst_path)?;
        } else if file_type.is_file() {
            let copied = fs::copy(&src_path, &dst_path)?;
            total += copied;
        }
    }
    Ok(total)
}

/// Creates a backup snapshot folder containing payloads and `manifest.json`.
pub fn create_backup_snapshot(
    backup_root: &Path,
    app_name: &str,
    action: OperationAction,
    items: &[LeftoverItem],
) -> Result<BackupRecord, AppError> {
    let id = Uuid::new_v4().to_string();
    let created_at = Utc::now().to_rfc3339();
    let snapshot_dir = backup_root.join(&id);
    let payload_dir = snapshot_dir.join("payload");
    fs::create_dir_all(&payload_dir)?;

    let mut records = Vec::with_capacity(items.len());
    let mut total_size = 0u64;

    for (idx, item) in items.iter().enumerate() {
        if item.kind == LeftoverKind::RegistryKey {
            #[cfg(target_os = "windows")]
            {
                let reg_rel = format!("payload/item_{idx}.reg");
                let reg_path = snapshot_dir.join(&reg_rel);
                if validate_registry_key(&item.path).is_ok() {
                    let reg_str = reg_path.to_string_lossy();
                    let mut cmd = std::process::Command::new("reg");
                    {
                        use std::os::windows::process::CommandExt;
                        cmd.creation_flags(0x0800_0000);
                    }
                    let status = cmd
                        .args(["export", &item.path, reg_str.as_ref(), "/y"])
                        .status();
                    if matches!(status, Ok(s) if s.success()) {
                        let size = fs::metadata(&reg_path).map(|m| m.len()).unwrap_or(0);
                        total_size += size;
                        records.push(BackupItemRecord {
                            original_path: item.path.clone(),
                            stored_rel_path: Some(reg_rel),
                            kind: item.kind.clone(),
                            size_bytes: size,
                            metadata_only: false,
                        });
                        continue;
                    }
                }
            }
            records.push(BackupItemRecord {
                original_path: item.path.clone(),
                stored_rel_path: None,
                kind: item.kind.clone(),
                size_bytes: item.size_bytes,
                metadata_only: true,
            });
            continue;
        }

        let src = Path::new(&item.path);
        if !src.exists() {
            records.push(BackupItemRecord {
                original_path: item.path.clone(),
                stored_rel_path: None,
                kind: item.kind.clone(),
                size_bytes: 0,
                metadata_only: true,
            });
            continue;
        }

        let size = compute_path_size(src);
        let cap = if item.kind == LeftoverKind::Cache {
            CACHE_BACKUP_CAP_BYTES
        } else {
            DEFAULT_BACKUP_CAP_BYTES
        };

        if size > cap {
            records.push(BackupItemRecord {
                original_path: item.path.clone(),
                stored_rel_path: None,
                kind: item.kind.clone(),
                size_bytes: size,
                metadata_only: true,
            });
            continue;
        }

        let file_name = src
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("entry")
            .replace(['/', '\\', ':'], "_");
        let rel = format!("payload/{idx}_{file_name}");
        let dst = snapshot_dir.join(&rel);

        let copy_res = if src.is_dir() {
            copy_dir_recursive(src, &dst)
        } else {
            fs::copy(src, &dst).map_err(AppError::from)
        };
        match copy_res {
            Ok(copied_size) => {
                total_size += copied_size;
                records.push(BackupItemRecord {
                    original_path: item.path.clone(),
                    stored_rel_path: Some(rel),
                    kind: item.kind.clone(),
                    size_bytes: copied_size,
                    metadata_only: false,
                });
            }
            Err(_) => {
                // Locked or restricted files shouldn't abort force removal — record metadata only.
                let _ = fs::remove_dir_all(&dst);
                let _ = fs::remove_file(&dst);
                records.push(BackupItemRecord {
                    original_path: item.path.clone(),
                    stored_rel_path: None,
                    kind: item.kind.clone(),
                    size_bytes: size,
                    metadata_only: true,
                });
            }
        }
    }

    let record = BackupRecord {
        id: id.clone(),
        created_at,
        app_name: app_name.to_string(),
        action,
        item_count: records.len(),
        total_size_bytes: total_size,
        items: records,
    };

    let manifest_path = snapshot_dir.join("manifest.json");
    let json = serde_json::to_string_pretty(&record)?;
    fs::write(manifest_path, json)?;

    Ok(record)
}

/// Restores all backed-up files, directories, and registry exports from a snapshot.
pub fn restore_backup_snapshot(
    backup_root: &Path,
    backup_id: &str,
    home_dir: Option<&Path>,
) -> Result<RestoreBackupResult, AppError> {
    if backup_id.contains('/') || backup_id.contains('\\') || backup_id.contains("..") {
        return Err(AppError::InvalidInput("invalid backup id".to_string()));
    }

    let snapshot_dir = backup_root.join(backup_id);
    let manifest_path = snapshot_dir.join("manifest.json");
    if !manifest_path.is_file() {
        return Err(AppError::BackupNotFound(backup_id.to_string()));
    }

    let raw = fs::read_to_string(&manifest_path)?;
    let record: BackupRecord = serde_json::from_str(&raw)?;

    let mut restored_count = 0usize;
    let mut skipped_count = 0usize;
    let mut failed_items = Vec::new();

    for item in &record.items {
        if item.metadata_only {
            skipped_count += 1;
            continue;
        }
        let Some(rel) = item.stored_rel_path.as_deref() else {
            skipped_count += 1;
            continue;
        };
        if has_parent_traversal(rel) {
            failed_items.push(FailedItemError {
                path: item.original_path.clone(),
                reason: "Invalid backup payload path".to_string(),
            });
            continue;
        }

        let stored_path = snapshot_dir.join(rel);
        if !stored_path.exists() {
            failed_items.push(FailedItemError {
                path: item.original_path.clone(),
                reason: "Backup payload missing on disk".to_string(),
            });
            continue;
        }

        if item.kind == LeftoverKind::RegistryKey {
            #[cfg(target_os = "windows")]
            {
                let stored_str = stored_path.to_string_lossy();
                let mut cmd = std::process::Command::new("reg");
                {
                    use std::os::windows::process::CommandExt;
                    cmd.creation_flags(0x0800_0000);
                }
                let status = cmd
                    .args(["import", stored_str.as_ref()])
                    .status();
                match status {
                    Ok(s) if s.success() => restored_count += 1,
                    Ok(s) => failed_items.push(FailedItemError {
                        path: item.original_path.clone(),
                        reason: format!("reg import exited with code {:?}", s.code()),
                    }),
                    Err(e) => failed_items.push(FailedItemError {
                        path: item.original_path.clone(),
                        reason: e.to_string(),
                    }),
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                skipped_count += 1;
            }
            continue;
        }

        let original_path = Path::new(&item.original_path);
        if let Err(err) = validate_deletable_path(original_path, home_dir) {
            failed_items.push(FailedItemError {
                path: item.original_path.clone(),
                reason: err.to_string(),
            });
            continue;
        }

        if let Some(parent) = original_path.parent() {
            if let Err(err) = fs::create_dir_all(parent) {
                failed_items.push(FailedItemError {
                    path: item.original_path.clone(),
                    reason: err.to_string(),
                });
                continue;
            }
        }

        let result = if stored_path.is_dir() {
            copy_dir_recursive(&stored_path, original_path)
        } else {
            fs::copy(&stored_path, original_path).map_err(AppError::from)
        };

        match result {
            Ok(_) => restored_count += 1,
            Err(err) => failed_items.push(FailedItemError {
                path: item.original_path.clone(),
                reason: err.to_string(),
            }),
        }
    }

    Ok(RestoreBackupResult {
        backup_id: record.id,
        restored_count,
        skipped_count,
        failed_items,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::RiskLevel;
    use tempfile::TempDir;

    #[test]
    fn blocks_system_and_home_protected_paths() {
        let home = Path::new("/home/alice");

        for blocked in [
            "/",
            "/bin",
            "/etc",
            "/usr",
            "/usr/bin/ls",
            "/home",
            "/home/alice",
            "/home/alice/.config",
            "/home/alice/.local/share",
            "/home/alice/Desktop",
            "/Applications",
            "/System/Library/CoreServices",
            "/Library/Application Support",
            "relative/path",
            "/home/alice/.config/../.ssh",
            "C:\\",
            "C:\\Windows",
            "C:\\Windows\\System32\\cmd.exe",
            "C:\\Program Files",
            "C:\\Users",
            "C:\\Users\\Alice",
        ] {
            let res = validate_deletable_path(Path::new(blocked), Some(home));
            assert!(res.is_err(), "expected path to be blocked: {blocked}");
        }
    }

    #[test]
    fn allows_specific_app_and_leftover_paths() {
        let home = Path::new("/home/alice");
        for allowed in [
            "/home/alice/.config/acme-editor",
            "/home/alice/.cache/acme-editor",
            "/home/alice/.local/share/applications/acme.desktop",
            "/Applications/Acme.app",
            "/opt/acme-app",
            "C:\\Users\\Alice\\AppData\\Roaming\\AcmeApp",
            "C:\\Program Files\\AcmeApp",
        ] {
            let res = validate_deletable_path(Path::new(allowed), Some(home));
            assert!(res.is_ok(), "expected path to be allowed: {allowed}");
        }
    }

    #[test]
    fn validates_registry_keys_safely() {
        // Regular vendor keys and uninstall leaf keys are allowed
        assert!(validate_registry_key("HKCU\\SOFTWARE\\AcmeCorp\\Editor").is_ok());
        assert!(validate_registry_key("HKLM\\SOFTWARE\\AcmeCorp").is_ok());
        assert!(
            validate_registry_key("HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Google Chrome")
                .is_ok()
        );
        assert!(
            validate_registry_key(
                "HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{44E83376-CE68-45EB-9B3C-1234567890AB}"
            )
            .is_ok()
        );
        assert!(
            validate_registry_key("HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\AetherTestDemo")
                .is_ok()
        );
        assert!(
            validate_registry_key("HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\7-Zip")
                .is_ok()
        );

        // Uninstall container roots and core OS registry trees MUST be blocked
        assert!(
            validate_registry_key("HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall")
                .is_err()
        );
        assert!(
            validate_registry_key(
                "HKLM\\SOFTWARE\\WOW6432Node\\Microsoft\\Windows\\CurrentVersion\\Uninstall"
            )
            .is_err()
        );
        assert!(
            validate_registry_key("HKCU\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall")
                .is_err()
        );
        assert!(
            validate_registry_key("HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run")
                .is_err()
        );
        assert!(validate_registry_key("HKLM\\SYSTEM\\CurrentControlSet").is_err());
        assert!(validate_registry_key("HKLM\\SOFTWARE\\Microsoft\\Windows").is_err());
        assert!(validate_registry_key("HKCU\\SOFTWARE").is_err());
        assert!(validate_registry_key("INVALID\\SOFTWARE\\App").is_err());
        assert!(validate_registry_key("HKCU\\SOFTWARE\\\\App").is_err());
        assert!(validate_registry_key("HKCU\\SOFTWARE\\..\\App").is_err());
        assert!(validate_registry_key("HKCU\\SOFTWARE\\App\nBad").is_err());
    }

    #[test]
    fn backup_delete_dry_run_and_restore_round_trip() {
        let temp = TempDir::new().unwrap();
        let fake_home = temp.path().join("home");
        let app_cfg = fake_home.join(".config").join("sample-app");
        let backup_root = temp.path().join("backups");
        fs::create_dir_all(&app_cfg).unwrap();
        let cfg_file = app_cfg.join("settings.json");
        fs::write(&cfg_file, r#"{"theme":"dark"}"#).unwrap();

        let item = LeftoverItem {
            id: "1".to_string(),
            path: app_cfg.to_string_lossy().to_string(),
            kind: LeftoverKind::Config,
            risk: RiskLevel::Caution,
            size_bytes: 16,
            reason: "test config".to_string(),
            selected_by_default: true,
        };

        // Dry run keeps original intact
        let dry_freed = delete_path_safely(&app_cfg, false, true, Some(&fake_home)).unwrap();
        assert_eq!(dry_freed, 16);
        assert!(cfg_file.exists());

        // Snapshot backup
        let record = create_backup_snapshot(
            &backup_root,
            "SampleApp",
            OperationAction::CleanLeftovers,
            &[item],
        )
        .unwrap();
        assert_eq!(record.item_count, 1);
        assert_eq!(record.total_size_bytes, 16);

        // Permanent deletion (no trash needed in headless tests)
        let freed = delete_path_safely(&app_cfg, false, false, Some(&fake_home)).unwrap();
        assert_eq!(freed, 16);
        assert!(!app_cfg.exists());

        // Restore snapshot
        let restored = restore_backup_snapshot(&backup_root, &record.id, Some(&fake_home)).unwrap();
        assert_eq!(restored.restored_count, 1);
        assert!(restored.failed_items.is_empty());
        assert_eq!(fs::read_to_string(&cfg_file).unwrap(), r#"{"theme":"dark"}"#);
    }

    #[test]
    fn protects_self_paths_and_registry_keys_while_allowing_demo_apps() {
        let home = Path::new("/home/alice");
        for blocked in [
            r"C:\Users\HANSON\AppData\Local\com.hankyleisplay.aetheruninstalltool",
            r"C:\Users\HANSON\AppData\Local\Aether Uninstaller",
            r"C:\Users\HANSON\AppData\Local\Aether Uninstaller\resources",
            r"C:\Users\HANSON\AppData\Local\hankyleisplay\AetherUninstallTool",
            "/Applications/Aether Uninstaller.app",
            "/home/alice/.local/share/aetheruninstalltool",
            "/Users/alice/Library/Preferences/com.hankyleisplay.aetheruninstalltool.plist",
        ] {
            assert!(
                validate_deletable_path(Path::new(blocked), Some(home)).is_err(),
                "expected self path to be blocked: {blocked}"
            );
        }

        let custom_roots = vec![PathBuf::from(r"D:\CustomTools\MyUninstaller")];
        assert!(is_self_protected_path_with(
            Path::new(r"D:\CustomTools\MyUninstaller"),
            &custom_roots
        ));
        assert!(is_self_protected_path_with(
            Path::new(r"D:\CustomTools\MyUninstaller\sub"),
            &custom_roots
        ));
        assert!(!is_self_protected_path_with(
            Path::new(r"D:\CustomTools\MyUninstallerOther"),
            &custom_roots
        ));

        for allowed in [
            r"C:\Users\HANSON\AppData\Local\AetherTestDemo",
            r"C:\Users\HANSON\AppData\Local\AetherTestDemoCache",
            r"C:\Users\HANSON\AppData\Local\AetherBrokenDemo",
            "/home/alice/.local/share/aether-demo/AetherTestDemo",
        ] {
            assert!(
                validate_deletable_path(Path::new(allowed), Some(home)).is_ok(),
                "expected demo path to remain allowed: {allowed}"
            );
        }

        assert!(
            validate_registry_key(
                r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Aether Uninstaller"
            )
            .is_err()
        );
        assert!(
            validate_registry_key(
                r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\AetherUninstallTool"
            )
            .is_err()
        );
        assert!(
            validate_registry_key(
                r"HKCU\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\AetherTestDemo"
            )
            .is_ok()
        );
    }
}
