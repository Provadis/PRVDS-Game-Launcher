mod backups;
mod commands;
mod logs;
mod state;
mod storage;
mod tracker;
mod tray;
mod updates;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // First, so a second start ends before it touches any files.
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !args.iter().any(|a| a == tray::HIDDEN_ARG) {
                tray::show(app);
            }
        }))
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![tray::HIDDEN_ARG]),
        ))
        .plugin(tauri_plugin_dialog::init())
        .plugin(updates::plugin())
        .manage(updates::PendingUpdate::default())
        .setup(|app| {
            let state = state::AppState::init(&app.package_info().version.to_string())?;
            shrink_stored_art(state.covers_dir());
            app.manage(state);
            tracker::spawn(app.handle().clone());
            backups::spawn(app.handle().clone());
            storage::spawn(app.handle().clone());
            tray::create(app.handle())?;
            tray::show_at_start(app.handle());
            Ok(())
        })
        .on_window_event(tray::on_window_event)
        .invoke_handler(tauri::generate_handler![
            commands::scan_desktop,
            commands::import_shortcuts,
            commands::orphaned_shortcuts,
            commands::adopt_shortcuts,
            commands::return_shortcuts,
            commands::scan_launchers,
            commands::import_launcher_games,
            commands::sync_launchers,
            commands::list_game_folders,
            commands::add_game_folders,
            commands::remove_game_folder,
            commands::set_folder_platform,
            commands::save_folder_choice,
            commands::list_games,
            commands::query_games,
            commands::get_game,
            commands::update_game,
            commands::bulk_edit,
            commands::suggestions,
            commands::launch_game,
            commands::cancel_launch,
            commands::save_bookmark,
            commands::delete_bookmark,
            commands::open_bookmark,
            commands::running_games,
            commands::sessions,
            commands::undo_import,
            commands::can_put_back,
            commands::remove_game,
            commands::tidy_desktop,
            commands::restore_all,
            commands::list_tags,
            commands::add_tag,
            commands::remove_tag,
            commands::list_collections,
            commands::create_collection,
            commands::rename_collection,
            commands::delete_collection,
            commands::set_in_collection,
            commands::list_views,
            commands::save_view,
            commands::delete_view,
            commands::list_boards,
            commands::create_board,
            commands::save_board,
            commands::delete_board,
            commands::art_options,
            commands::art_history,
            commands::restore_art,
            commands::set_art_auto,
            commands::check_art,
            commands::set_art_from_url,
            commands::set_art_from_file,
            commands::set_cover_from_bytes,
            commands::reload_art,
            commands::import_background,
            commands::refresh_metadata,
            commands::get_settings,
            commands::save_keys,
            commands::open_data_folder,
            backups::list_backups,
            backups::create_backup,
            backups::restore_backup,
            backups::startup_problem,
            backups::journal_notice,
            backups::reopen_library,
            backups::get_prefs,
            backups::set_pref,
            storage::storage_report,
            storage::recheck_sizes,
            storage::open_install_dir,
            storage::open_store,
            tray::hide_window,
            tray::quit_app,
            tray::set_tray_texts,
            tray::get_autostart,
            tray::set_autostart,
            logs::log_ui,
            logs::is_log_verbose,
            logs::set_log_verbose,
            logs::open_logs,
            updates::check_update,
            updates::install_update,
        ])
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                tracker::save(app);
                logs::finish();
            }
        });
}

/// Scales down covers and heroes saved before downloads were downscaled.
/// Runs once in the background; files that are small enough are only
/// looked at, not rewritten.
fn shrink_stored_art(dir: std::path::PathBuf) {
    use launcher_core::artwork::{ArtKind, shrink_file};
    std::thread::spawn(move || {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return;
        };
        for e in entries.flatten() {
            let path = e.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let kind = if name.contains("-hero-") {
                ArtKind::Hero
            } else {
                ArtKind::Cover
            };
            shrink_file(&path, kind);
        }
    });
}
