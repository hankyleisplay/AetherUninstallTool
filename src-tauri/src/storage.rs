use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

use crate::error::AppError;
use crate::models::{AppSettings, BackupRecord, OperationLogEntry};

/// Manages persistent app settings, operation logs (JSONL), and backup snapshots.
#[derive(Debug, Clone)]
pub struct StorageManager {
    base_dir: PathBuf,
}

impl StorageManager {
    pub fn new() -> Result<Self, AppError> {
        let base_dir = ProjectDirs::from("com", "hankyleisplay", "AetherUninstallTool")
            .map(|dirs| dirs.data_local_dir().to_path_buf())
            .unwrap_or_else(|| std::env::temp_dir().join("AetherUninstallTool"));
        let manager = Self { base_dir };
        manager.ensure_dirs()?;
        Ok(manager)
    }

    pub fn with_base_dir(base_dir: PathBuf) -> Result<Self, AppError> {
        let manager = Self { base_dir };
        manager.ensure_dirs()?;
        Ok(manager)
    }

    fn ensure_dirs(&self) -> Result<(), AppError> {
        fs::create_dir_all(&self.base_dir)?;
        fs::create_dir_all(self.backups_dir())?;
        Ok(())
    }

    pub fn settings_path(&self) -> PathBuf {
        self.base_dir.join("settings.json")
    }

    pub fn log_file_path(&self) -> PathBuf {
        self.base_dir.join("logs.jsonl")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.base_dir.join("backups")
    }

    pub fn load_settings(&self) -> AppSettings {
        let path = self.settings_path();
        if let Ok(content) = fs::read_to_string(path) {
            if let Ok(settings) = serde_json::from_str::<AppSettings>(&content) {
                return settings;
            }
        }
        AppSettings::default()
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<AppSettings, AppError> {
        self.ensure_dirs()?;
        let json = serde_json::to_string_pretty(settings)?;
        fs::write(self.settings_path(), json)?;
        Ok(settings.clone())
    }

    pub fn append_log(&self, entry: &OperationLogEntry) -> Result<(), AppError> {
        self.ensure_dirs()?;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.log_file_path())?;
        let line = serde_json::to_string(entry)?;
        writeln!(file, "{line}")?;
        Ok(())
    }

    pub fn read_logs(&self) -> Result<Vec<OperationLogEntry>, AppError> {
        let path = self.log_file_path();
        if !path.is_file() {
            return Ok(Vec::new());
        }
        let file = fs::File::open(path)?;
        let reader = BufReader::new(file);
        let mut entries = Vec::new();
        for line in reader.lines() {
            let line = line?;
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(entry) = serde_json::from_str::<OperationLogEntry>(trimmed) {
                entries.push(entry);
            }
        }
        // Newest first for UI display
        entries.reverse();
        Ok(entries)
    }

    pub fn clear_logs(&self) -> Result<(), AppError> {
        let path = self.log_file_path();
        if path.exists() {
            fs::write(path, "")?;
        }
        Ok(())
    }

    pub fn list_backups(&self) -> Result<Vec<BackupRecord>, AppError> {
        let dir = self.backups_dir();
        if !dir.is_dir() {
            return Ok(Vec::new());
        }
        let mut backups = Vec::new();
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let manifest = entry.path().join("manifest.json");
            if manifest.is_file() {
                if let Ok(raw) = fs::read_to_string(manifest) {
                    if let Ok(record) = serde_json::from_str::<BackupRecord>(&raw) {
                        backups.push(record);
                    }
                }
            }
        }
        backups.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(backups)
    }

    pub fn delete_backup(&self, backup_id: &str) -> Result<(), AppError> {
        if backup_id.contains('/') || backup_id.contains('\\') || backup_id.contains("..") {
            return Err(AppError::InvalidInput("invalid backup id".to_string()));
        }
        let target: PathBuf = self.backups_dir().join(backup_id);
        if !target.exists() {
            return Err(AppError::BackupNotFound(backup_id.to_string()));
        }
        if !is_direct_child(&self.backups_dir(), &target) {
            return Err(AppError::ProtectedPath(target.to_string_lossy().to_string()));
        }
        fs::remove_dir_all(target)?;
        Ok(())
    }
}

fn is_direct_child(parent: &Path, child: &Path) -> bool {
    child.parent() == Some(parent)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{OperationAction, OperationStatus};
    use tempfile::TempDir;

    #[test]
    fn persists_settings_and_logs() {
        let temp = TempDir::new().unwrap();
        let storage = StorageManager::with_base_dir(temp.path().to_path_buf()).unwrap();

        let defaults = storage.load_settings();
        assert!(defaults.prefer_trash);
        assert!(defaults.auto_backup);

        let updated = AppSettings {
            dry_run_mode: true,
            ..defaults
        };
        storage.save_settings(&updated).unwrap();
        assert!(storage.load_settings().dry_run_mode);

        storage
            .append_log(&OperationLogEntry {
                id: "1".to_string(),
                timestamp: "2026-12-19T10:00:00Z".to_string(),
                action: OperationAction::Uninstall,
                app_name: "Alpha".to_string(),
                status: OperationStatus::Success,
                freed_bytes: 1024,
                item_count: 1,
                backup_id: None,
                message: "ok".to_string(),
            })
            .unwrap();
        storage
            .append_log(&OperationLogEntry {
                id: "2".to_string(),
                timestamp: "2026-12-19T10:05:00Z".to_string(),
                action: OperationAction::CleanLeftovers,
                app_name: "Beta".to_string(),
                status: OperationStatus::Simulated,
                freed_bytes: 2048,
                item_count: 2,
                backup_id: None,
                message: "dry run".to_string(),
            })
            .unwrap();

        let logs = storage.read_logs().unwrap();
        assert_eq!(logs.len(), 2);
        assert_eq!(logs[0].id, "2");
        assert_eq!(logs[1].id, "1");

        storage.clear_logs().unwrap();
        assert!(storage.read_logs().unwrap().is_empty());
    }
}
