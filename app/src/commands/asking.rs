//! Commands for a request and the voice: ask, stop, pause, talk, speak, and the app's state and settings.

use super::*;

#[tauri::command]
pub(crate) fn state(a: A) -> store::AppState {
    a.state()
}
#[tauri::command]
pub(crate) async fn set(a: A<'_>, path: String, value: Value) -> Result<(), String> {
    a.set(&path, value).await
}
#[tauri::command]
pub(crate) async fn ask(a: A<'_>, text: String) -> Result<(), String> {
    a.ask(&text).await
}
#[tauri::command]
pub(crate) async fn stop(a: A<'_>) -> Result<(), String> {
    a.person_stops(false).await;
    Ok(())
}
#[tauri::command]
pub(crate) async fn pause(a: A<'_>, on: bool) -> Result<(), String> {
    a.pause(on).await;
    Ok(())
}
#[tauri::command]
pub(crate) fn hide_character(a: A, on: bool) {
    a.hide_character(on)
}
#[tauri::command]
pub(crate) async fn talk(a: A<'_>, down: bool) -> Result<(), String> {
    a.talk(down).await
}
#[tauri::command]
pub(crate) fn hush(a: A) {
    a.hush()
}
#[tauri::command]
pub(crate) fn mics() -> Vec<Value> {
    // The names sc-voice opens by, so a chosen microphone is found again.
    sc_voice::audio::mics().into_iter().map(|n| json!({"id": n, "name": n})).collect::<Vec<_>>()
}
#[tauri::command]
pub(crate) async fn say(a: A<'_>, text: String) -> Result<(), String> {
    a.say(&text).await
}
