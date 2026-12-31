mod commands;
#[cfg(desktop)]
mod local_server;
mod service;
mod state;
mod updater;

use std::path::PathBuf;
use tauri::Manager;

use state::AppState;

pub(crate) fn resolve_storage_dir(
    app: &tauri::AppHandle,
) -> Result<(PathBuf, bool), std::io::Error> {
    #[cfg(desktop)]
    {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(exe_dir) = exe.parent() {
                let flag = exe_dir.join("portable.flag");
                let local_data = exe_dir.join("data");
                if flag.exists() || local_data.is_dir() {
                    return Ok((local_data, true));
                }
            }
        }
    }
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok((dir, false))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();

    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        if let Some(win) = app.get_webview_window("main") {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
        }
    }));

    builder
        .manage(AppState::new_pending())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let (data_dir, is_portable) = resolve_storage_dir(&handle)?;
            tauri::async_runtime::spawn(async move {
                let st = handle.state::<AppState>();
                st.ensure_initialized(data_dir, is_portable).await;

                #[cfg(desktop)]
                {
                    let cfg = st.inner.read().await.config.local_api.clone();
                    if cfg.auto_start {
                        let _ = st
                            .local_server
                            .start(std::sync::Arc::clone(&st.inner), cfg)
                            .await;
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::system::get_studio_state,
            commands::system::check_app_update,
            commands::system::detect_my_ip,
            commands::system::install_app_update,
            commands::lookup::lookup_multi,
            commands::lookup::lookup_batch,
            commands::lookup::extract_targets,
            commands::lookup::reverse_lookup,
            commands::lookup::export_reverse_rules,
            commands::lookup::export_records_to_csv,
            commands::databases::add_offline_db,
            commands::databases::toggle_offline_db,
            commands::databases::remove_offline_db,
            commands::apis::save_api_provider,
            commands::apis::delete_api_provider,
            commands::apis::test_api_provider,
            commands::databases::check_catalog_update,
            commands::databases::download_catalog_db,
            commands::databases::check_all_db_updates,
            commands::system::save_settings,
            commands::system::write_text_file,
            commands::system::test_dns,
            commands::system::open_external_url,
            commands::system::read_clipboard_text,
            commands::system::write_clipboard_text,
            commands::system::get_local_api_status,
            commands::system::save_local_api_config,
            commands::system::start_local_api,
            commands::system::stop_local_api,
        ])
        .run(tauri::generate_context!())
        .expect("error while running GeoForge Studio");
}
