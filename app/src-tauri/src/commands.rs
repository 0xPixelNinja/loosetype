use loosetype_contracts::*;
use tauri::{AppHandle, Manager, State};

use crate::frame::{FrameAction, FrameView, Patch};
use crate::guide::{GuideView, Managed};
use crate::{Service, fake, frame};

/// One command for each method of `AppService`, with the same name.
macro_rules! forward {
    ($($name:ident($($arg:ident: $type:ty),*) -> $output:ty;)+) => {
        $(
            #[tauri::command(async)]
            fn $name(service: State<'_, Service>, $($arg: $type),*) -> Result<$output> {
                service.app.$name($($arg),*)
            }
        )+

        pub fn all() -> tauri_specta::Commands<tauri::Wry> {
            tauri_specta::collect_commands![
                place_bar,
                guide_view,
                watch_access,
                close_guide,
                size_guide,
                frame_view,
                act_on_window,
                place_maximize,
                $($name),+
            ]
        }
    };
}

forward! {
    app_info() -> AppInfo;
    settings() -> Settings;
    change_setting(change: SettingChange) -> Settings;
    login_blocked() -> bool;
    shortcut_problem() -> Option<ErrorCode>;
    pause_shortcuts(paused: bool) -> ();
    bar_state() -> BarState;
    drag_bar() -> ();
    start_dictation(press_to_stop: bool) -> ();
    keep_listening() -> ();
    stop_dictation() -> ();
    cancel_dictation() -> ();
    undo_cancel(id: DictationId) -> ();
    use_original(id: DictationId) -> ();
    open_bar_menu() -> ();
    history(query: HistoryQuery) -> HistoryPage;
    dictation(id: DictationId) -> Dictation;
    copy_text(id: DictationId, version: TextVersion) -> ();
    retry_dictation(id: DictationId, language: Option<LanguageTag>) -> ();
    delete_dictation(id: DictationId) -> ();
    undo_delete(id: DictationId) -> ();
    delete_history() -> ();
    context_read(id: DictationId) -> Option<ContextResult>;
    count_expired(retention_days: u16) -> u32;
    dictionary() -> Vec<DictionaryEntry>;
    add_word(draft: DictionaryDraft) -> DictionaryEntry;
    change_word(id: i64, draft: DictionaryDraft) -> DictionaryEntry;
    remove_word(id: i64) -> ();
    undo_remove_word(id: i64) -> ();
    packs() -> Vec<PackView>;
    recommend_packs(languages: Vec<LanguageTag>) -> Vec<PackId>;
    download_pack(id: PackId) -> ();
    cancel_download(id: PackId) -> ();
    remove_pack(id: PackId) -> ();
    microphones() -> Vec<Device>;
    permissions() -> Vec<PermissionStatus>;
    request_permission(capability: Capability) -> ();
    open_permission_settings(capability: Capability) -> ();
    open_screen(screen: Screen) -> ();
    update_state() -> UpdateState;
    check_for_update() -> UpdateState;
    restart_to_update() -> ();
    restart() -> ();
    report_problem() -> ();
}

#[tauri::command(async)]
fn place_bar(app: AppHandle, service: State<'_, Service>, placement: BarPlacement) -> Result<()> {
    if service.is_fake {
        fake::place(&app, placement).map_err(|e| Error::with_detail(ErrorCode::Internal, e))?;
    }
    service.app.place_bar(placement)
}

#[tauri::command(async)]
fn guide_view(app: AppHandle) -> Result<GuideView> {
    let guide = app.try_state::<Managed>();
    Ok(guide.map(|guide| guide.view()).unwrap_or_default())
}

#[tauri::command(async)]
fn watch_access(app: AppHandle, on: bool) -> Result<()> {
    if let Some(guide) = app.try_state::<Managed>() {
        guide.watch(on);
    }
    Ok(())
}

#[tauri::command(async)]
fn close_guide(app: AppHandle) -> Result<()> {
    if let Some(guide) = app.try_state::<Managed>() {
        guide.close();
    }
    Ok(())
}

#[tauri::command(async)]
fn size_guide(app: AppHandle, width: u16, height: u16) -> Result<()> {
    if let Some(guide) = app.try_state::<Managed>() {
        guide.resize(width, height);
    }
    Ok(())
}

#[tauri::command(async)]
fn frame_view(app: AppHandle) -> Result<FrameView> {
    frame::view(&app)
}

#[tauri::command(async)]
fn act_on_window(app: AppHandle, action: FrameAction) -> Result<()> {
    frame::act(&app, action)
}

#[tauri::command(async)]
fn place_maximize(app: AppHandle, patch: Patch) -> Result<()> {
    frame::place_maximize(&app, patch)
}
