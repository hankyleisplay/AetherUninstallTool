use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;
use uuid::Uuid;

use crate::demo;
use crate::error::AppError;
use crate::icons;
use crate::models::{
    AppSettings, BackupRecord, BatchUninstallResult, CleanLeftoversRequest, CleanLeftoversResult,
    DemoSandboxResult, FailedItemError, ForceRemoveRequest, ForceRemoveResult, IconRequest,
    InstalledApp, LeftoverItem, OperationAction, OperationLogEntry, OperationStatus,
    RestoreBackupResult, SystemInfo, UninstallOptions, UninstallProgressEvent, UninstallResult,
    UninstallStage, UninstallWaitStatus, UpdateInfo, UpdateInstallResult,
};
use crate::process_wait::VerificationOutcome;
use crate::safety::{create_backup_snapshot, restore_backup_snapshot};
use crate::scanner::{
    self, capture_pre_uninstall_snapshot, verify_uninstall_completion, UninstallObserver,
};
use crate::storage::StorageManager;
use crate::updater;

pub struct AppState {
    pub storage: StorageManager,
    pub icon_cache: Mutex<HashMap<String, Option<String>>>,
    pub uninstall_cancel: Arc<AtomicBool>,
}

#[allow(clippy::too_many_arguments)]
fn emit_uninstall_progress(
    app_handle: &AppHandle,
    app: &InstalledApp,
    current_index: usize,
    total_count: usize,
    stage: UninstallStage,
    active_processes: usize,
    elapsed_secs: u64,
    timeout_secs: u64,
) {
    let _ = app_handle.emit(
        "uninstall-progress",
        UninstallProgressEvent {
            app_id: app.id.clone(),
            app_name: app.name.clone(),
            stage,
            current_index,
            total_count,
            active_processes,
            elapsed_secs,
            timeout_secs,
        },
    );
}

async fn run_blocking<T, F>(task: F) -> Result<T, AppError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, AppError> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|e| AppError::CommandFailed(format!("Background task failed: {e}")))?
}

#[tauri::command]
pub fn get_system_info(state: State<'_, AppState>) -> SystemInfo {
    SystemInfo {
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        backup_dir: state.storage.backups_dir().to_string_lossy().to_string(),
        log_file: state.storage.log_file_path().to_string_lossy().to_string(),
    }
}

#[tauri::command]
pub async fn list_installed_apps(include_system: bool) -> Result<Vec<InstalledApp>, AppError> {
    run_blocking(move || scanner::list_apps(include_system)).await
}

#[tauri::command]
pub async fn get_app_icons(
    state: State<'_, AppState>,
    requests: Vec<IconRequest>,
) -> Result<HashMap<String, String>, AppError> {
    let mut result = HashMap::new();
    let mut missing = Vec::new();

    {
        let cache = state
            .icon_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        for req in requests {
            if let Some(cached) = cache.get(&req.id) {
                if let Some(url) = cached {
                    result.insert(req.id, url.clone());
                }
            } else {
                missing.push(req);
            }
        }
    }

    if missing.is_empty() {
        return Ok(result);
    }

    let extracted = run_blocking(move || {
        let mut pairs = Vec::with_capacity(missing.len());
        for req in missing {
            let icon = icons::extract_icon_data_url(&req);
            pairs.push((req.id, icon));
        }
        Ok(pairs)
    })
    .await?;

    let mut cache = state
        .icon_cache
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    for (id, icon_opt) in extracted {
        if let Some(ref url) = icon_opt {
            result.insert(id.clone(), url.clone());
        }
        cache.insert(id, icon_opt);
    }

    Ok(result)
}

#[tauri::command]
pub async fn scan_leftovers(app: InstalledApp) -> Result<Vec<LeftoverItem>, AppError> {
    run_blocking(move || scanner::scan_app_leftovers(&app)).await
}

#[tauri::command]
pub fn cancel_uninstall_wait(state: State<'_, AppState>) {
    state.uninstall_cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub async fn wait_for_uninstall_completion(
    app_handle: AppHandle,
    state: State<'_, AppState>,
    app: InstalledApp,
) -> Result<UninstallResult, AppError> {
    let storage = state.storage.clone();
    let cancel = state.uninstall_cancel.clone();
    cancel.store(false, Ordering::SeqCst);

    run_blocking(move || {
        let snap = capture_pre_uninstall_snapshot(&app);
        let mut on_progress = |stage, active_processes, elapsed_secs, timeout_secs| {
            emit_uninstall_progress(
                &app_handle,
                &app,
                1,
                1,
                stage,
                active_processes,
                elapsed_secs,
                timeout_secs,
            );
        };
        let mut observer = UninstallObserver {
            cancel: &cancel,
            on_progress: &mut on_progress,
        };

        let outcome = verify_uninstall_completion(&app, &snap, &mut observer);
        let result = match outcome {
            VerificationOutcome::Verified => UninstallResult {
                app_id: app.id.clone(),
                app_name: app.name.clone(),
                success: true,
                exit_code: Some(0),
                message: format!("Successfully uninstalled {}", app.name),
                stdout: String::new(),
                stderr: String::new(),
                dry_run: false,
                wait_status: UninstallWaitStatus::Verified,
            },
            VerificationOutcome::TimedOut => UninstallResult {
                app_id: app.id.clone(),
                app_name: app.name.clone(),
                success: false,
                exit_code: None,
                message: "Uninstaller exited, but the app still appears installed after 60s"
                    .to_string(),
                stdout: String::new(),
                stderr: String::new(),
                dry_run: false,
                wait_status: UninstallWaitStatus::TimedOut,
            },
            VerificationOutcome::Cancelled => UninstallResult {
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
            },
        };

        if result.wait_status == UninstallWaitStatus::Verified {
            let _ = storage.append_log(&OperationLogEntry {
                id: Uuid::new_v4().to_string(),
                timestamp: Utc::now().to_rfc3339(),
                action: OperationAction::Uninstall,
                app_name: app.name.clone(),
                status: OperationStatus::Success,
                freed_bytes: app.size_bytes,
                item_count: 1,
                backup_id: None,
                message: result.message.clone(),
            });
        }

        Ok(result)
    })
    .await
}

#[tauri::command]
pub async fn uninstall_app(
    app_handle: AppHandle,
    state: State<'_, AppState>,
    app: InstalledApp,
    options: UninstallOptions,
) -> Result<UninstallResult, AppError> {
    let storage = state.storage.clone();
    let cancel = state.uninstall_cancel.clone();
    cancel.store(false, Ordering::SeqCst);

    run_blocking(move || {
        let current_exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        if crate::scanner::parsers::is_self_app(
            &app.name,
            app.bundle_or_package_id.as_deref(),
            app.install_location.as_deref(),
            app.registry_key.as_deref(),
            current_exe_dir.as_deref(),
        ) {
            return Err(AppError::ProtectedPath(
                "Cannot remove Aether Uninstaller itself".to_string(),
            ));
        }
        let mut backup_id = None;
        if options.create_backup && !options.dry_run {
            if let Some(desktop) = app.desktop_file.as_deref() {
                let item = LeftoverItem {
                    id: Uuid::new_v4().to_string(),
                    path: desktop.to_string(),
                    kind: crate::models::LeftoverKind::Shortcut,
                    risk: crate::models::RiskLevel::Safe,
                    size_bytes: crate::safety::compute_path_size(Path::new(desktop)),
                    reason: "Desktop entry backup prior to uninstall".to_string(),
                    selected_by_default: true,
                };
                if let Ok(rec) = create_backup_snapshot(
                    &storage.backups_dir(),
                    &app.name,
                    OperationAction::Uninstall,
                    &[item],
                ) {
                    backup_id = Some(rec.id);
                }
            }
        }

        let mut on_progress = |stage, active_processes, elapsed_secs, timeout_secs| {
            emit_uninstall_progress(
                &app_handle,
                &app,
                1,
                1,
                stage,
                active_processes,
                elapsed_secs,
                timeout_secs,
            );
        };
        let mut observer = UninstallObserver {
            cancel: &cancel,
            on_progress: &mut on_progress,
        };

        let result = scanner::uninstall_single_app(&app, &options, &mut observer)?;
        let status = if options.dry_run {
            OperationStatus::Simulated
        } else if matches!(
            result.wait_status,
            UninstallWaitStatus::TimedOut | UninstallWaitStatus::CancelledByUser
        ) {
            OperationStatus::Partial
        } else if result.success {
            OperationStatus::Success
        } else {
            OperationStatus::Failed
        };

        let _ = storage.append_log(&OperationLogEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().to_rfc3339(),
            action: OperationAction::Uninstall,
            app_name: app.name.clone(),
            status,
            freed_bytes: if result.success { app.size_bytes } else { 0 },
            item_count: 1,
            backup_id,
            message: result.message.clone(),
        });

        Ok(result)
    })
    .await
}

#[tauri::command]
pub async fn batch_uninstall(
    app_handle: AppHandle,
    state: State<'_, AppState>,
    apps: Vec<InstalledApp>,
    options: UninstallOptions,
) -> Result<BatchUninstallResult, AppError> {
    if apps.is_empty() {
        return Err(AppError::InvalidInput("No applications selected".to_string()));
    }
    let storage = state.storage.clone();
    let cancel = state.uninstall_cancel.clone();
    cancel.store(false, Ordering::SeqCst);

    run_blocking(move || {
        let mut results = Vec::with_capacity(apps.len());
        let mut succeeded = 0usize;
        let mut failed = 0usize;
        let mut freed_bytes = 0u64;
        let total_count = apps.len();

        for (idx, app) in apps.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            let mut on_progress = |stage, active_processes, elapsed_secs, timeout_secs| {
                emit_uninstall_progress(
                    &app_handle,
                    app,
                    idx + 1,
                    total_count,
                    stage,
                    active_processes,
                    elapsed_secs,
                    timeout_secs,
                );
            };
            let mut observer = UninstallObserver {
                cancel: &cancel,
                on_progress: &mut on_progress,
            };

            match scanner::uninstall_single_app(app, &options, &mut observer) {
                Ok(res) => {
                    let stop_batch = matches!(
                        res.wait_status,
                        UninstallWaitStatus::CancelledByUser | UninstallWaitStatus::TimedOut
                    );
                    if res.success {
                        succeeded += 1;
                        freed_bytes += app.size_bytes;
                    } else {
                        failed += 1;
                    }
                    results.push(res);
                    if stop_batch {
                        break;
                    }
                }
                Err(err) => {
                    failed += 1;
                    results.push(UninstallResult {
                        app_id: app.id.clone(),
                        app_name: app.name.clone(),
                        success: false,
                        exit_code: None,
                        message: err.to_string(),
                        stdout: String::new(),
                        stderr: String::new(),
                        dry_run: options.dry_run,
                        wait_status: UninstallWaitStatus::NotApplicable,
                    });
                }
            }
        }

        let status = if options.dry_run {
            OperationStatus::Simulated
        } else if failed == 0 && results.len() == total_count {
            OperationStatus::Success
        } else if succeeded > 0 {
            OperationStatus::Partial
        } else {
            OperationStatus::Failed
        };

        let _ = storage.append_log(&OperationLogEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().to_rfc3339(),
            action: OperationAction::BatchUninstall,
            app_name: format!("{} apps", apps.len()),
            status,
            freed_bytes,
            item_count: apps.len(),
            backup_id: None,
            message: format!("Succeeded: {succeeded}, Failed: {failed}"),
        });

        Ok(BatchUninstallResult {
            results,
            succeeded,
            failed,
            freed_bytes,
            backup_id: None,
        })
    })
    .await
}

#[tauri::command]
pub async fn clean_leftovers(
    state: State<'_, AppState>,
    request: CleanLeftoversRequest,
) -> Result<CleanLeftoversResult, AppError> {
    if request.items.is_empty() {
        return Ok(CleanLeftoversResult {
            cleaned_count: 0,
            failed_items: Vec::new(),
            freed_bytes: 0,
            backup_id: None,
            dry_run: request.dry_run,
        });
    }
    let storage = state.storage.clone();
    run_blocking(move || {
        let backup_id = if request.create_backup && !request.dry_run {
            let rec = create_backup_snapshot(
                &storage.backups_dir(),
                &request.app_name,
                OperationAction::CleanLeftovers,
                &request.items,
            )?;
            Some(rec.id)
        } else {
            None
        };

        let mut cleaned_count = 0usize;
        let mut freed_bytes = 0u64;
        let mut failed_items = Vec::new();

        for item in &request.items {
            match scanner::delete_platform_item(item, request.prefer_trash, request.dry_run) {
                Ok(bytes) => {
                    cleaned_count += 1;
                    freed_bytes += bytes;
                }
                Err(err) => failed_items.push(FailedItemError {
                    path: item.path.clone(),
                    reason: err.to_string(),
                }),
            }
        }

        let status = if request.dry_run {
            OperationStatus::Simulated
        } else if failed_items.is_empty() {
            OperationStatus::Success
        } else if cleaned_count > 0 {
            OperationStatus::Partial
        } else {
            OperationStatus::Failed
        };

        let _ = storage.append_log(&OperationLogEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().to_rfc3339(),
            action: OperationAction::CleanLeftovers,
            app_name: request.app_name,
            status,
            freed_bytes,
            item_count: request.items.len(),
            backup_id: backup_id.clone(),
            message: format!("Cleaned: {cleaned_count}, Failed: {}", failed_items.len()),
        });

        Ok(CleanLeftoversResult {
            cleaned_count,
            failed_items,
            freed_bytes,
            backup_id,
            dry_run: request.dry_run,
        })
    })
    .await
}

fn normalize_target_key(raw: &str) -> String {
    let mut s = raw.trim().replace('\\', "/").to_ascii_lowercase();
    while s.len() > 1 && s.ends_with('/') {
        if s.len() == 3 && s.as_bytes()[1] == b':' {
            break;
        }
        s.pop();
    }
    s
}

#[tauri::command]
pub async fn force_remove_app(
    state: State<'_, AppState>,
    request: ForceRemoveRequest,
) -> Result<ForceRemoveResult, AppError> {
    let storage = state.storage.clone();
    run_blocking(move || {
        let current_exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.to_path_buf()));
        if crate::scanner::parsers::is_self_app(
            &request.app.name,
            request.app.bundle_or_package_id.as_deref(),
            request.app.install_location.as_deref(),
            request.app.registry_key.as_deref(),
            current_exe_dir.as_deref(),
        ) {
            return Err(AppError::ProtectedPath(
                "Cannot remove Aether Uninstaller itself".to_string(),
            ));
        }
        let mut backup_items = Vec::new();
        let mut backup_seen = HashSet::new();
        for item in &request.leftovers {
            if backup_seen.insert(normalize_target_key(&item.path)) {
                backup_items.push(item.clone());
            }
        }
        if let Some(desktop) = request.app.desktop_file.as_deref() {
            if backup_seen.insert(normalize_target_key(desktop)) {
                backup_items.push(LeftoverItem {
                    id: Uuid::new_v4().to_string(),
                    path: desktop.to_string(),
                    kind: crate::models::LeftoverKind::Shortcut,
                    risk: crate::models::RiskLevel::Safe,
                    size_bytes: crate::safety::compute_path_size(Path::new(desktop)),
                    reason: "Desktop entry".to_string(),
                    selected_by_default: true,
                });
            }
        }
        if let Some(reg) = request.app.registry_key.as_deref() {
            if backup_seen.insert(normalize_target_key(reg)) {
                backup_items.push(LeftoverItem {
                    id: Uuid::new_v4().to_string(),
                    path: reg.to_string(),
                    kind: crate::models::LeftoverKind::RegistryKey,
                    risk: crate::models::RiskLevel::Caution,
                    size_bytes: 0,
                    reason: "Registry uninstall key".to_string(),
                    selected_by_default: true,
                });
            }
        }

        let backup_id = if request.create_backup && !request.dry_run && !backup_items.is_empty() {
            let rec = create_backup_snapshot(
                &storage.backups_dir(),
                &request.app.name,
                OperationAction::ForceRemove,
                &backup_items,
            )?;
            Some(rec.id)
        } else {
            None
        };

        let (mut removed_paths, mut failed_items, mut freed_bytes) =
            scanner::force_remove_platform_entry(&request.app, request.prefer_trash, request.dry_run);

        let mut handled = HashSet::new();
        for p in &removed_paths {
            handled.insert(normalize_target_key(p));
        }
        for f in &failed_items {
            handled.insert(normalize_target_key(&f.path));
        }
        if let Some(loc) = request.app.install_location.as_deref() {
            if !loc.trim().is_empty() {
                handled.insert(normalize_target_key(loc));
            }
        }
        if let Some(reg) = request.app.registry_key.as_deref() {
            if !reg.trim().is_empty() {
                handled.insert(normalize_target_key(reg));
            }
        }
        if let Some(desktop) = request.app.desktop_file.as_deref() {
            if !desktop.trim().is_empty() {
                handled.insert(normalize_target_key(desktop));
            }
        }

        for item in &request.leftovers {
            let norm = normalize_target_key(&item.path);
            if !handled.insert(norm) {
                continue;
            }
            match scanner::delete_platform_item(item, request.prefer_trash, request.dry_run) {
                Ok(bytes) => {
                    freed_bytes += bytes;
                    removed_paths.push(item.path.clone());
                }
                Err(err) => failed_items.push(FailedItemError {
                    path: item.path.clone(),
                    reason: err.to_string(),
                }),
            }
        }

        #[cfg(target_os = "windows")]
        if !request.dry_run && !failed_items.is_empty() {
            crate::scanner::windows::retry_force_remove_elevated(
                &mut removed_paths,
                &mut failed_items,
                &mut freed_bytes,
                request.prefer_trash,
            );
        }

        let action = if request.app.is_broken {
            OperationAction::RemoveBroken
        } else {
            OperationAction::ForceRemove
        };
        let status = if request.dry_run {
            OperationStatus::Simulated
        } else if failed_items.is_empty() {
            OperationStatus::Success
        } else if !removed_paths.is_empty() {
            OperationStatus::Partial
        } else {
            OperationStatus::Failed
        };

        let _ = storage.append_log(&OperationLogEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().to_rfc3339(),
            action,
            app_name: request.app.name.clone(),
            status,
            freed_bytes,
            item_count: removed_paths.len() + failed_items.len(),
            backup_id: backup_id.clone(),
            message: format!(
                "Removed: {}, Failed: {}",
                removed_paths.len(),
                failed_items.len()
            ),
        });

        Ok(ForceRemoveResult {
            app_id: request.app.id,
            app_name: request.app.name,
            removed_paths,
            failed_items,
            freed_bytes,
            backup_id,
            dry_run: request.dry_run,
        })
    })
    .await
}

#[tauri::command]
pub async fn remove_broken_entries(
    state: State<'_, AppState>,
    apps: Vec<InstalledApp>,
    prefer_trash: bool,
    create_backup: bool,
    dry_run: bool,
) -> Result<CleanLeftoversResult, AppError> {
    let storage = state.storage.clone();
    run_blocking(move || {
        let mut items = Vec::new();
        for app in &apps {
            if let Some(desktop) = app.desktop_file.as_deref() {
                items.push(LeftoverItem {
                    id: Uuid::new_v4().to_string(),
                    path: desktop.to_string(),
                    kind: crate::models::LeftoverKind::Shortcut,
                    risk: crate::models::RiskLevel::Safe,
                    size_bytes: crate::safety::compute_path_size(Path::new(desktop)),
                    reason: format!("Broken entry: {}", app.name),
                    selected_by_default: true,
                });
            }
            if let Some(reg) = app.registry_key.as_deref() {
                items.push(LeftoverItem {
                    id: Uuid::new_v4().to_string(),
                    path: reg.to_string(),
                    kind: crate::models::LeftoverKind::RegistryKey,
                    risk: crate::models::RiskLevel::Safe,
                    size_bytes: 0,
                    reason: format!("Broken registry entry: {}", app.name),
                    selected_by_default: true,
                });
            }
        }

        let backup_id = if create_backup && !dry_run && !items.is_empty() {
            Some(
                create_backup_snapshot(
                    &storage.backups_dir(),
                    &format!("{} broken entries", apps.len()),
                    OperationAction::RemoveBroken,
                    &items,
                )?
                .id,
            )
        } else {
            None
        };

        let mut cleaned_count = 0usize;
        let mut freed_bytes = 0u64;
        let mut failed_items = Vec::new();
        for item in &items {
            match scanner::delete_platform_item(item, prefer_trash, dry_run) {
                Ok(bytes) => {
                    cleaned_count += 1;
                    freed_bytes += bytes;
                }
                Err(err) => failed_items.push(FailedItemError {
                    path: item.path.clone(),
                    reason: err.to_string(),
                }),
            }
        }

        let status = if dry_run {
            OperationStatus::Simulated
        } else if failed_items.is_empty() {
            OperationStatus::Success
        } else if cleaned_count > 0 {
            OperationStatus::Partial
        } else {
            OperationStatus::Failed
        };

        let _ = storage.append_log(&OperationLogEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().to_rfc3339(),
            action: OperationAction::RemoveBroken,
            app_name: format!("{} broken entries", apps.len()),
            status,
            freed_bytes,
            item_count: items.len(),
            backup_id: backup_id.clone(),
            message: format!("Removed: {cleaned_count}, Failed: {}", failed_items.len()),
        });

        Ok(CleanLeftoversResult {
            cleaned_count,
            failed_items,
            freed_bytes,
            backup_id,
            dry_run,
        })
    })
    .await
}

#[tauri::command]
pub fn list_backups(state: State<'_, AppState>) -> Result<Vec<BackupRecord>, AppError> {
    state.storage.list_backups()
}

#[tauri::command]
pub async fn restore_backup(
    state: State<'_, AppState>,
    backup_id: String,
) -> Result<RestoreBackupResult, AppError> {
    let storage = state.storage.clone();
    run_blocking(move || {
        let result = restore_backup_snapshot(
            &storage.backups_dir(),
            &backup_id,
            scanner::home_dir().as_deref(),
        )?;

        let status = if result.failed_items.is_empty() {
            OperationStatus::Success
        } else if result.restored_count > 0 {
            OperationStatus::Partial
        } else {
            OperationStatus::Failed
        };

        let _ = storage.append_log(&OperationLogEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: Utc::now().to_rfc3339(),
            action: OperationAction::RestoreBackup,
            app_name: backup_id.clone(),
            status,
            freed_bytes: 0,
            item_count: result.restored_count,
            backup_id: Some(backup_id),
            message: format!(
                "Restored: {}, Skipped: {}, Failed: {}",
                result.restored_count,
                result.skipped_count,
                result.failed_items.len()
            ),
        });

        Ok(result)
    })
    .await
}

#[tauri::command]
pub fn delete_backup(state: State<'_, AppState>, backup_id: String) -> Result<(), AppError> {
    state.storage.delete_backup(&backup_id)
}

#[tauri::command]
pub fn list_operation_logs(state: State<'_, AppState>) -> Result<Vec<OperationLogEntry>, AppError> {
    state.storage.read_logs()
}

#[tauri::command]
pub fn clear_operation_logs(state: State<'_, AppState>) -> Result<(), AppError> {
    state.storage.clear_logs()
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.storage.load_settings()
}

#[tauri::command]
pub fn update_settings(
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, AppError> {
    state.storage.save_settings(&settings)
}

#[tauri::command]
pub fn open_path_in_file_manager(app: AppHandle, path: String) -> Result<(), AppError> {
    let cleaned = path.trim().trim_matches('"').trim();
    let target = Path::new(cleaned);
    if !target.exists() {
        return Err(AppError::NotFound(cleaned.to_string()));
    }
    let open_target = if target.is_file() {
        target.parent().unwrap_or(target)
    } else {
        target
    };
    app.opener()
        .open_path(open_target.to_string_lossy().to_string(), None::<&str>)
        .map_err(|err| AppError::CommandFailed(err.to_string()))
}

#[tauri::command]
pub fn open_external_url(app: AppHandle, url: String) -> Result<(), AppError> {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") {
        return Err(AppError::InvalidInput("Only https:// URLs are allowed".to_string()));
    }
    app.opener()
        .open_url(trimmed, None::<&str>)
        .map_err(|err| AppError::CommandFailed(err.to_string()))
}

#[tauri::command]
pub async fn check_for_updates() -> Result<UpdateInfo, AppError> {
    updater::check_for_updates().await
}

#[tauri::command]
pub async fn download_and_install_update(
    app: AppHandle,
    download_url: String,
    asset_name: String,
    expected_sha256: Option<String>,
) -> Result<UpdateInstallResult, AppError> {
    updater::download_and_install_update(app, download_url, asset_name, expected_sha256).await
}

#[tauri::command]
pub async fn create_demo_test_apps() -> Result<DemoSandboxResult, AppError> {
    run_blocking(demo::create_demo_test_apps).await
}

#[tauri::command]
pub async fn cleanup_demo_test_apps() -> Result<DemoSandboxResult, AppError> {
    run_blocking(demo::cleanup_demo_test_apps).await
}
