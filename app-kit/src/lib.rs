//! The behaviour of a preset.nz desktop app, shared across the family.
//!
//! An app declares its [`Command`]s and plugs in its [`Document`] (a [`History`] that can be
//! saved); app-kit builds the
//! native menu bar from them, keeps Edit > Undo and Redo titled and gated from the
//! history, routes Cmd+Z to a focused text field, and hands the command table to the
//! webview so the toolbar never repeats a label or an accelerator. It also owns the File
//! commands (Open Recent and Revert to Saved… included), the unsaved mark in the window title
//! and the status bar, and the close and quit guard (a native Save / Don't Save / Cancel dialog). The app passes [`on_window_event`] to
//! its builder and [`on_run_event`] to `run`.
//!
//! Like `preset-preferences` this is not a Tauri plugin: the app registers the
//! commands listed in [`menu`] in its own `generate_handler!`, so no capability
//! entries are needed.
//!
//! ```ignore
//! tauri::Builder::default()
//!     .plugin(preset_app_kit::window_state())
//!     .manage(MyDoc::new())
//!     .setup(|app| {
//!         AppKit::<tauri::Wry>::new("My App")
//!             .settings()
//!             .command(Command::item("doc.reset", "Reset").accelerator("CmdOrCtrl+Alt+R").menu(MenuName::Edit))
//!             .install::<MyDoc>(app.handle())?;
//!         Ok(())
//!     })
//!     .invoke_handler(tauri::generate_handler![
//!         preset_app_kit::app_kit_commands,
//!         preset_app_kit::app_kit_menu_state,
//!         preset_app_kit::app_kit_document,
//!         preset_app_kit::app_kit_history,
//!         preset_app_kit::app_kit_undo,
//!         preset_app_kit::app_kit_redo,
//!         preset_app_kit::app_kit_text_menu,
//!         // Only for apps with AI features: see the Platform note in the README.
//!         preset_app_kit::app_kit_platform_ai_available,
//!         // Only for apps with a `PathField`: see the Recent paths section of the README.
//!         preset_app_kit::app_kit_recent_paths,
//!         preset_app_kit::app_kit_remember_path,
//!         preset_app_kit::app_kit_pick_file,
//!         preset_app_kit::app_kit_reveal_path,
//!         preset_app_kit::app_kit_paths_exist,
//!         preset_app_kit::app_kit_path_field_menu,
//!     ])
//! ```

//! # Models (cargo feature `models`)
//!
//! [`models::install`] turns on the shared model downloads: it manages a [`models::ModelStore`],
//! records which models the app uses, cleans up stale partial downloads and emits
//! [`models::MODELS_EVENT`] as models change. The app lists `app_kit_models_list`,
//! `app_kit_models_download`, `app_kit_models_cancel`, `app_kit_models_remove` and
//! `app_kit_models_path` from [`models`] in its own `generate_handler!`.

mod command;
mod config;
mod document;
mod fullscreen;
mod guard;
mod history;
mod menu;
#[cfg(feature = "models")]
pub mod models;
mod paths;
pub mod platform;
mod recent;
mod restore;
pub mod splash;

pub use command::{display_shortcut, shortcut, Command, CommandInfo, Kind, MenuName};
pub use config::{AppSlots, FileSlots, MenuConfig};
pub use document::{
    can_revert, choice_of, close_action, display_name, revert_confirmed, window_title, Choice,
    CloseAction, Document, DocumentState,
};
pub use guard::{on_run_event, on_window_event};
pub use history::{edit_titles, EditTitles, History, HistoryState};
pub use menu::{
    app_kit_commands, app_kit_document, app_kit_history, app_kit_menu_state, app_kit_redo,
    app_kit_text_menu, app_kit_undo, forget_recent, note_recent, recent_documents,
    refresh_document, refresh_history, AppKit, CommandState, COMMAND_EVENT, DOCUMENT_EVENT,
    HISTORY_EVENT, TEXT_UNDO_EVENT,
};
pub use paths::{
    app_kit_path_field_menu, app_kit_paths_exist, app_kit_pick_file, app_kit_recent_paths,
    app_kit_remember_path, app_kit_reveal_path, PickFilter, RecentPaths,
};
pub use platform::{ai_available, app_kit_platform_ai_available, Platform};
pub use recent::{labels as recent_labels, Recents};
pub use restore::{app_kit_document_note, restore_main_window, window_state, NOTE_EVENT};
pub use splash::{app_kit_splash_painted, app_kit_splash_ready};
// At the root beside the other commands: `#[tauri::command]` exports its helper macros here, and
// `generate_handler!` looks for them next to the path it is given.
#[cfg(feature = "models")]
pub use models::{
    app_kit_models_cancel, app_kit_models_download, app_kit_models_list, app_kit_models_path,
    app_kit_models_remove,
};
