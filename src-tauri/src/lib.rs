pub mod commands;
pub mod demo;
pub mod error;
pub mod icons;
pub mod leftovers;
pub mod models;
pub mod process_wait;
pub mod safety;
pub mod scanner;
pub mod storage;
pub mod updater;

use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use commands::AppState;
use storage::StorageManager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let storage = StorageManager::new().expect("failed to initialize application storage");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(AppState {
            storage,
            icon_cache: Mutex::new(HashMap::new()),
            uninstall_cancel: Arc::new(AtomicBool::new(false)),
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_system_info,
            commands::list_installed_apps,
            commands::get_app_icons,
            commands::scan_leftovers,
            commands::uninstall_app,
            commands::batch_uninstall,
            commands::cancel_uninstall_wait,
            commands::wait_for_uninstall_completion,
            commands::clean_leftovers,
            commands::force_remove_app,
            commands::remove_broken_entries,
            commands::list_backups,
            commands::restore_backup,
            commands::delete_backup,
            commands::list_operation_logs,
            commands::clear_operation_logs,
            commands::get_settings,
            commands::update_settings,
            commands::open_path_in_file_manager,
            commands::open_external_url,
            commands::check_for_updates,
            commands::download_and_install_update,
            commands::create_demo_test_apps,
            commands::cleanup_demo_test_apps,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Aether Uninstaller");
}
