use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

/// Origin/package format of an installed application across platforms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppSource {
    Win32,
    Msi,
    Appx,
    MacApp,
    HomebrewCask,
    DebPackage,
    Flatpak,
    Snap,
    AppImage,
    DesktopEntry,
    Unknown,
}

/// Normalized installed application record.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub install_date: Option<String>,
    pub size_bytes: u64,
    pub source: AppSource,
    pub install_location: Option<String>,
    pub uninstall_command: Option<String>,
    pub quiet_uninstall_command: Option<String>,
    pub registry_key: Option<String>,
    pub bundle_or_package_id: Option<String>,
    pub desktop_file: Option<String>,
    #[serde(default)]
    pub icon_source: Option<String>,
    pub is_system: bool,
    pub is_broken: bool,
    pub broken_reason: Option<String>,
    pub platform: String,
}

/// Request item for lazy batched application icon extraction.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IconRequest {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub source: Option<AppSource>,
    #[serde(default)]
    pub icon_source: Option<String>,
    #[serde(default)]
    pub install_location: Option<String>,
    #[serde(default)]
    pub uninstall_command: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LeftoverKind {
    Directory,
    File,
    Cache,
    Config,
    RegistryKey,
    Shortcut,
    LaunchAgent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RiskLevel {
    Safe,
    Caution,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftoverItem {
    pub id: String,
    pub path: String,
    pub kind: LeftoverKind,
    pub risk: RiskLevel,
    pub size_bytes: u64,
    pub reason: String,
    pub selected_by_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallOptions {
    pub silent: bool,
    pub purge_config: bool,
    pub prefer_trash: bool,
    pub create_backup: bool,
    pub dry_run: bool,
}

impl Default for UninstallOptions {
    fn default() -> Self {
        Self {
            silent: false,
            purge_config: false,
            prefer_trash: true,
            create_backup: true,
            dry_run: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum UninstallWaitStatus {
    #[default]
    Verified,
    TimedOut,
    CancelledByUser,
    NotApplicable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UninstallStage {
    Launching,
    WaitingForProcess,
    VerifyingRemoval,
    Settling,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallProgressEvent {
    pub app_id: String,
    pub app_name: String,
    pub stage: UninstallStage,
    pub current_index: usize,
    pub total_count: usize,
    pub active_processes: usize,
    pub elapsed_secs: u64,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UninstallResult {
    pub app_id: String,
    pub app_name: String,
    pub success: bool,
    pub exit_code: Option<i32>,
    pub message: String,
    pub stdout: String,
    pub stderr: String,
    pub dry_run: bool,
    #[serde(default)]
    pub wait_status: UninstallWaitStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchUninstallResult {
    pub results: Vec<UninstallResult>,
    pub succeeded: usize,
    pub failed: usize,
    pub freed_bytes: u64,
    pub backup_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanLeftoversRequest {
    pub app_name: String,
    pub items: Vec<LeftoverItem>,
    pub prefer_trash: bool,
    pub create_backup: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FailedItemError {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanLeftoversResult {
    pub cleaned_count: usize,
    pub failed_items: Vec<FailedItemError>,
    pub freed_bytes: u64,
    pub backup_id: Option<String>,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForceRemoveRequest {
    pub app: InstalledApp,
    pub leftovers: Vec<LeftoverItem>,
    pub prefer_trash: bool,
    pub create_backup: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ForceRemoveResult {
    pub app_id: String,
    pub app_name: String,
    pub removed_paths: Vec<String>,
    pub failed_items: Vec<FailedItemError>,
    pub freed_bytes: u64,
    pub backup_id: Option<String>,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupItemRecord {
    pub original_path: String,
    pub stored_rel_path: Option<String>,
    pub kind: LeftoverKind,
    pub size_bytes: u64,
    pub metadata_only: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupRecord {
    pub id: String,
    pub created_at: String,
    pub app_name: String,
    pub action: OperationAction,
    pub item_count: usize,
    pub total_size_bytes: u64,
    pub items: Vec<BackupItemRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreBackupResult {
    pub backup_id: String,
    pub restored_count: usize,
    pub skipped_count: usize,
    pub failed_items: Vec<FailedItemError>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OperationStatus {
    Success,
    Partial,
    Failed,
    Simulated,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OperationAction {
    Uninstall,
    BatchUninstall,
    CleanLeftovers,
    ForceRemove,
    RemoveBroken,
    RestoreBackup,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OperationLogEntry {
    pub id: String,
    pub timestamp: String,
    pub action: OperationAction,
    pub app_name: String,
    pub status: OperationStatus,
    pub freed_bytes: u64,
    pub item_count: usize,
    pub backup_id: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub prefer_trash: bool,
    pub auto_backup: bool,
    pub auto_scan_leftovers: bool,
    pub show_system_apps: bool,
    pub dry_run_mode: bool,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            prefer_trash: true,
            auto_backup: true,
            auto_scan_leftovers: true,
            show_system_apps: false,
            dry_run_mode: false,
            auto_check_updates: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemInfo {
    pub os: String,
    pub arch: String,
    pub app_version: String,
    pub backup_dir: String,
    pub log_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub release_notes: String,
    pub release_url: String,
    pub published_at: Option<String>,
    pub asset_name: Option<String>,
    pub asset_size: Option<u64>,
    pub download_url: Option<String>,
    pub expected_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDownloadProgress {
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: Option<f64>,
    pub stage: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInstallResult {
    pub launched: bool,
    pub file_path: String,
    pub message: String,
    pub will_exit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DemoSandboxResult {
    pub affected_count: usize,
    pub message: String,
}
