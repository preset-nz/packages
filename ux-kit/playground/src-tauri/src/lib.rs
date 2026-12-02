use tauri::Manager;

mod doc;
mod folders;
mod menu;
mod prefs;
mod splash;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // The splash spike's clock starts here (splash.rs).
    let start = std::time::Instant::now();
    tauri::Builder::default()
        // Window size and position survive a relaunch; the last document reopens through
        // on_run_event below.
        .plugin(preset_app_kit::window_state())
        .manage(doc::Doc::sample())
        .manage(splash::Splash::new(start))
        // app-kit's close guard sees the main window's CloseRequested through this.
        .on_window_event(preset_app_kit::on_window_event)
        .setup(|app| {
            let path = preset_preferences::tauri::default_path(app.handle())?;
            app.manage(preset_preferences::Preferences::open(prefs::schema(), path));
            menu::install(app.handle())?;
            // The spike splash isn't app-kit's, so the main window's place is restored here
            // (app-kit's splash does it itself). Goes with the spike in app-kit epic 07, story 03.
            preset_app_kit::restore_main_window(app.handle());
            splash::open(app.handle())?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            doc::rhizome_rows,
            doc::rhizome_schema,
            doc::rhizome_set,
            doc::rhizome_reset,
            doc::effect_add,
            doc::effect_remove,
            doc::effect_move,
            doc::rhizome_gesture_begin,
            doc::rhizome_gesture_apply,
            doc::rhizome_gesture_end,
            doc::rhizome_gesture_cancel,
            preset_preferences::tauri::preferences_get,
            preset_preferences::tauri::preferences_set,
            preset_preferences::tauri::preferences_reset,
            preset_app_kit::app_kit_commands,
            preset_app_kit::app_kit_document,
            preset_app_kit::app_kit_menu_state,
            preset_app_kit::app_kit_history,
            preset_app_kit::app_kit_undo,
            preset_app_kit::app_kit_redo,
            preset_app_kit::app_kit_text_menu,
            preset_app_kit::app_kit_document_note,
            preset_app_kit::app_kit_recent_paths,
            preset_app_kit::app_kit_remember_path,
            preset_app_kit::app_kit_pick_file,
            preset_app_kit::app_kit_reveal_path,
            preset_app_kit::app_kit_paths_exist,
            preset_app_kit::app_kit_path_field_menu,
            splash::splash_painted,
            splash::app_ready,
        ])
        .build(tauri::generate_context!())
        .expect("error while building the ux-kit playground")
        // Relaunch restore, files from the Finder, and quits that skip the menu (the Dock's
        // Quit, logging out) reach app-kit here.
        .run(|app, event| preset_app_kit::on_run_event(app, &event));
}
