//! Commands for routines: list, open, edit, run, try, record and delete.

use super::*;

#[tauri::command]
pub(crate) async fn routines(a: A<'_>) -> Result<Vec<Value>, String> {
    a.routines().await
}
#[tauri::command]
pub(crate) async fn run_routine(a: A<'_>, name: String) -> Result<(), String> {
    a.run_routine(&name).await
}

#[tauri::command]
pub(crate) async fn continue_routine(a: A<'_>, name: String, from: Option<u32>) -> Result<(), String> {
    a.continue_routine(&name, from).await
}

#[tauri::command]
pub(crate) async fn try_routine(a: A<'_>, name: String) -> Result<String, String> {
    a.try_routine(&name).await
}

#[tauri::command]
pub(crate) fn routine_open(a: A, name: String) -> Result<Value, String> {
    a.routine_open(&name)
}

#[tauri::command]
pub(crate) async fn routine_edit(
    a: A<'_>,
    name: String,
    order: Vec<usize>,
    fields: Vec<Option<sc_hands::routine::Field>>,
) -> Result<(), String> {
    a.routine_edit(&name, order, fields).await
}
#[tauri::command]
pub(crate) fn rows_look(
    a: A,
    name: String,
    text: Option<String>,
    head: Option<bool>,
    map: Option<Vec<Option<usize>>>,
) -> Result<Value, String> {
    a.rows_look(&name, text, head, map)
}
#[tauri::command]
pub(crate) async fn rows_start(
    a: A<'_>,
    name: String,
    text: String,
    head: bool,
    map: Vec<usize>,
    again: bool,
) -> Result<(), String> {
    a.rows_start(&name, &text, head, map, again).await
}
#[tauri::command]
pub(crate) async fn rows_again(a: A<'_>) -> Result<(), String> {
    a.rows_again().await
}
#[tauri::command]
pub(crate) async fn row_leave(a: A<'_>, name: String) -> Result<(), String> {
    a.row_leave(&name).await
}
#[tauri::command]
pub(crate) async fn rows_end(a: A<'_>, name: String) -> Result<(), String> {
    a.rows_end(&name).await
}
#[tauri::command]
pub(crate) fn rows_asked(a: A) -> Option<String> {
    a.rows_asked()
}
#[tauri::command]
pub(crate) async fn row_choose(a: A<'_>, name: String, done: bool) -> Result<(), String> {
    a.row_choose(&name, done).await
}
#[tauri::command]
pub(crate) async fn rows_go_on(a: A<'_>, name: String) -> Result<(), String> {
    a.rows_go_on(&name).await
}
#[tauri::command]
pub(crate) async fn save_routine(a: A<'_>, task: String, name: String, replace: Option<bool>) -> Result<(), String> {
    a.save_routine(&task, &name, replace.unwrap_or(false)).await
}
#[tauri::command]
pub(crate) async fn record(a: A<'_>, on: bool) -> Result<Value, String> {
    a.record(on).await
}
#[tauri::command]
pub(crate) async fn record_state(a: A<'_>) -> Result<bool, String> {
    a.record_state().await
}
#[tauri::command]
pub(crate) async fn record_end(a: A<'_>) -> Result<(), String> {
    a.record_end().await;
    Ok(())
}
#[tauri::command]
pub(crate) fn record_shown(a: A<'_>) -> Option<Value> {
    a.record_shown()
}
#[tauri::command]
pub(crate) async fn record_drop(a: A<'_>) -> Result<(), String> {
    a.record_drop().await;
    Ok(())
}
#[tauri::command]
pub(crate) async fn save_recording(
    a: A<'_>,
    name: String,
    fields: Vec<String>,
    keep: Vec<bool>,
    replace: Option<bool>,
) -> Result<(), String> {
    a.save_recording(&name, fields, keep, replace.unwrap_or(false)).await
}
#[tauri::command]
pub(crate) async fn delete_routine(a: A<'_>, name: String) -> Result<(), String> {
    a.delete_routine(&name).await
}
