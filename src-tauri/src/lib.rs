// Public only for the tests in `tests/`: unit tests in here would not start on
// Windows, see build.rs.
pub mod backups;
pub mod commands;
pub mod logs;
pub mod state;
pub mod storage;
pub mod tracker;
pub mod tray;
pub mod updates;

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
            commands::shortcuts::scan_desktop,
            commands::shortcuts::import_shortcuts,
            commands::shortcuts::orphaned_shortcuts,
            commands::shortcuts::adopt_shortcuts,
            commands::shortcuts::return_shortcuts,
            commands::launchers::scan_launchers,
            commands::launchers::import_launcher_games,
            commands::launchers::sync_launchers,
            commands::launchers::list_game_folders,
            commands::launchers::add_game_folders,
            commands::launchers::remove_game_folder,
            commands::launchers::set_folder_platform,
            commands::launchers::save_folder_choice,
            commands::games::list_games,
            commands::games::query_games,
            commands::games::get_game,
            commands::games::update_game,
            commands::games::bulk_edit,
            commands::games::suggestions,
            commands::launch::launch_game,
            commands::launch::cancel_launch,
            commands::launch::save_bookmark,
            commands::launch::delete_bookmark,
            commands::launch::open_bookmark,
            commands::launch::running_games,
            commands::games::sessions,
            commands::shortcuts::undo_import,
            commands::shortcuts::can_put_back,
            commands::shortcuts::remove_game,
            commands::shortcuts::tidy_desktop,
            commands::shortcuts::restore_all,
            commands::games::list_tags,
            commands::games::add_tag,
            commands::games::remove_tag,
            commands::games::list_collections,
            commands::games::create_collection,
            commands::games::rename_collection,
            commands::games::delete_collection,
            commands::games::set_in_collection,
            commands::views::list_views,
            commands::views::save_view,
            commands::views::delete_view,
            commands::views::list_boards,
            commands::views::create_board,
            commands::views::save_board,
            commands::views::delete_board,
            commands::art::art_options,
            commands::art::art_history,
            commands::art::restore_art,
            commands::art::set_art_auto,
            commands::art::check_art,
            commands::art::set_art_from_url,
            commands::art::set_art_from_file,
            commands::art::set_cover_from_bytes,
            commands::art::reload_art,
            commands::views::import_background,
            commands::art::refresh_metadata,
            commands::settings::get_settings,
            commands::settings::save_keys,
            commands::settings::open_data_folder,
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
