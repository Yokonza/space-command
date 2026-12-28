//! Commands for history, usage and memory notes.

use super::*;

#[tauri::command]
pub(crate) fn history(a: A, query: String) -> Vec<Value> {
    a.history(&query)
}
#[tauri::command]
pub(crate) fn receipt(a: A, task: String) -> Result<Value, String> {
    a.receipt(&task)
}
#[tauri::command]
pub(crate) async fn forget_history(a: A<'_>) -> Result<(), String> {
    a.forget_history().await
}
#[tauri::command]
pub(crate) async fn undo_offered(a: A<'_>, what: String, at: u64) -> Result<(), String> {
    a.undo_offered(&what, at).await
}
#[tauri::command]
pub(crate) fn memory_list(a: A, query: String) -> Result<Vec<Value>, String> {
    a.memory_list(&query)
}
#[tauri::command]
pub(crate) fn memory_save(a: A, note: String) -> Result<(), String> {
    a.memory_save(&note)
}
#[tauri::command]
pub(crate) fn memory_delete(a: A, id: String) -> Result<(), String> {
    a.memory_delete(&id)
}
#[tauri::command]
pub(crate) fn usage(a: A) -> Value {
    a.usage()
}
