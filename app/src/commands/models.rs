//! Commands for models on this PC: download, delete, find, and their folder; the PC's hardware.

use super::*;

#[tauri::command]
pub(crate) fn download(a: A, id: String) -> Result<(), String> {
    a.download(&id)
}
#[tauri::command]
pub(crate) fn cancel_download(a: A, id: String) {
    a.cancel_download(&id)
}
#[tauri::command]
pub(crate) async fn delete_model(a: A<'_>, id: String) -> Result<(), String> {
    a.delete_model(&id).await
}
#[tauri::command]
pub(crate) fn find_models(a: A) -> usize {
    a.check_models()
}
#[tauri::command]
pub(crate) async fn local_models(a: A<'_>) -> Result<Vec<Value>, String> {
    Ok(a.local_models().await)
}
#[tauri::command]
pub(crate) async fn import_models(a: A<'_>, folder: String) -> Result<String, String> {
    a.import_models(&folder).await
}
#[tauri::command]
pub(crate) fn models_folder(a: A) -> String {
    a.models_folder()
}
#[tauri::command]
pub(crate) fn set_models_folder(a: A, path: String) -> Result<String, String> {
    a.set_models_folder(&path)
}
/// Windows' folder picker over the main window. It runs on its own thread, so the windows keep drawing.
#[tauri::command]
pub(crate) async fn pick_folder(app: tauri::AppHandle, start: Option<String>) -> Result<Option<String>, String> {
    let owner = app.get_webview_window("main").and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize);
    tauri::async_runtime::spawn_blocking(move || win::pick_folder(owner, start.as_deref())).await.map_err(|e| e.to_string())?
}
#[tauri::command]
pub(crate) fn open_models_folder(a: A) -> Result<(), String> {
    a.open_models_folder()
}
#[tauri::command]
/// Its own thread: asking the graphics cards took 326 ms at a cold start, and the main thread draws every window.
pub(crate) async fn hardware() -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(win::hardware).await.map_err(|e| e.to_string())
}
/// Its own thread: a network folder or a big one would otherwise freeze every window (a plain command runs on the
/// main thread).
#[tauri::command]
pub(crate) async fn scan_models(folder: String) -> Result<Vec<crate::runtime::scan::Found>, String> {
    let scan = move || crate::runtime::scan::scan(std::path::Path::new(&folder));
    tauri::async_runtime::spawn_blocking(scan).await.map_err(|e| e.to_string())?
}
#[tauri::command]
pub(crate) async fn use_found(a: A<'_>, found: crate::runtime::scan::Found) -> Result<String, String> {
    a.use_found(found).await
}
