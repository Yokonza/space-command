//! Commands for connections: connect, test, disconnect, list a provider's models, choose one for a role.

use super::*;

#[tauri::command]
pub(crate) async fn connect(a: A<'_>, id: String, fields: BTreeMap<String, String>) -> Result<Value, String> {
    Ok(a.connect(&id, fields).await)
}
#[tauri::command]
pub(crate) fn fields(a: A, id: String) -> BTreeMap<String, String> {
    a.fields(&id)
}
#[tauri::command]
pub(crate) async fn disconnect(a: A<'_>, id: String) -> Result<(), String> {
    a.disconnect(&id).await;
    Ok(())
}
#[tauri::command]
pub(crate) async fn test(a: A<'_>, id: String) -> Result<Value, String> {
    Ok(a.test(&id).await)
}
#[tauri::command]
pub(crate) async fn models(a: A<'_>, provider: String) -> Result<Vec<Value>, String> {
    a.models(&provider).await
}
#[tauri::command]
pub(crate) fn choose(a: A, role: String, id: String) -> Result<(), String> {
    a.choose(&role, &id)
}
/// The AIs on this PC, for setup in one click.
#[tauri::command]
pub(crate) async fn ai_found(a: A<'_>) -> Result<Vec<Value>, String> {
    Ok(a.ai_found().await)
}
#[tauri::command]
pub(crate) async fn ai_setup(a: A<'_>, id: String, model: Option<String>, role: String) -> Result<Value, String> {
    Ok(a.ai_setup(&id, model.as_deref(), &role).await)
}
#[tauri::command]
pub(crate) async fn account(a: A<'_>, id: String) -> Result<Value, String> {
    Ok(a.account(&id).await)
}
#[tauri::command]
pub(crate) fn sign_in(a: A, id: String) -> Result<(), String> {
    a.sign_in(&id)
}
#[tauri::command]
pub(crate) async fn install_agent(a: A<'_>, id: String) -> Result<String, String> {
    a.install_agent(&id).await
}
