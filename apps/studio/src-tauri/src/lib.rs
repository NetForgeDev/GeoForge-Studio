mod commands;
#[cfg(desktop)]
mod local_server;
mod state;
mod updater;

use std::path::PathBuf;
use tauri::Manager;

use state::AppState;

fn resolve_storage_dir(app: &tauri::App) -> Result<(PathBuf, bool), std::io::Error> {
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
    let mut builder = tauri::Builder::default();

    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(win) = app.get_webview_window("main") {
                let _ = win.unminimize();
                let _ = win.show();
                let _ = win.set_focus();
            }
        }));
    }

    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let (data_dir, is_portable) = resolve_storage_dir(app)?;
            let app_state = AppState::new(data_dir, is_portable);
            app.manage(app_state);

            #[cfg(desktop)]
            {
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let st = handle.state::<AppState>();
                    let cfg = st.inner.read().await.config.local_api.clone();
                    if cfg.auto_start {
                        let _ = st.local_server.start(std::sync::Arc::clone(&st.inner), cfg).await;
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_studio_state,
            commands::check_app_update,
            commands::install_app_update,
            commands::lookup_multi,
            commands::lookup_batch,
            commands::reverse_lookup,
            commands::export_reverse_rules,
            commands::export_records_to_csv,
            commands::add_offline_db,
            commands::toggle_offline_db,
            commands::remove_offline_db,
            commands::save_api_provider,
            commands::delete_api_provider,
            commands::test_api_provider,
            commands::check_catalog_update,
            commands::download_catalog_db,
            commands::save_settings,
            commands::write_text_file,
            commands::test_dns,
            commands::open_external_url,
            commands::get_local_api_status,
            commands::save_local_api_config,
            commands::start_local_api,
            commands::stop_local_api,
        ])
        .run(tauri::generate_context!())
        .expect("error while running GeoForge Studio");
}