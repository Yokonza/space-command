//! Commands for the windows and the desktop: the bar, the main page, the overlay, copy, links, updates, fonts,
//! the Never touch list and quit.

use super::*;

#[tauri::command]
pub(crate) fn overlay_hot(hot: State<Arc<Hot>>, rect: Option<[f64; 4]>) {
    hot.mark(rect);
}

/// The overlay's page hears every event now.
#[tauri::command]
pub(crate) fn overlay_ready(app: AppHandle) {
    crate::tell_waiting(&app);
    crate::rest_new_overlay(&app);
    crate::make_early(&app);
}
/// The main window's or the bar's page hears every event now: it is told what stands, as an order that runs.
#[tauri::command]
pub(crate) fn page_ready(w: WebviewWindow) {
    crate::tell_standing(&w);
}
/// The character's own menu opened: it gets the keyboard. Closed: the window that had it gets it back, unless the person
/// went on to another one meanwhile.
#[tauri::command]
pub(crate) fn overlay_menu(app: AppHandle, on: bool) {
    static BEFORE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
    let Some(w) = app.get_webview_window("overlay") else { return };
    let ours = w.hwnd().is_ok_and(|h| win::in_front(win::hwnd(h.0)));
    if on && !ours {
        BEFORE.store(win::front(), std::sync::atomic::Ordering::SeqCst);
        crate::take_front(&w);
    } else if !on && ours {
        win::bring_back(BEFORE.load(std::sync::atomic::Ordering::SeqCst));
    }
}
/// For a page made because of them: the numbers and marks on the screens the overlay is not on.
#[tauri::command]
pub(crate) fn more_marks_now() -> Value {
    json!(*lock(&crate::MORE))
}
/// Their time is over on that screen, so its window goes.
#[tauri::command]
pub(crate) async fn marks_over(app: AppHandle, screen: usize) {
    lock(&crate::MORE).remove(&screen);
    if let Some(w) = app.get_webview_window(&format!("marks-{screen}")) {
        let _ = w.destroy();
    }
}
/// How light the screen is behind `rect` (`[x, y, w, h]` in overlay CSS pixels, as `overlay_hot`), 0..1, for
/// the caption's Auto colour. None: no overlay, or no pixel could be read. Async: reading pixels is slow, so it
/// stays off the main thread.
#[tauri::command]
pub(crate) async fn backdrop(app: AppHandle, rect: [f64; 4]) -> Option<Vec<f64>> {
    let w = app.get_webview_window("overlay")?;
    let (p, s) = (w.outer_position().ok()?, w.scale_factor().ok()?);
    let [x, y, wd, ht] = rect;
    let (l, t) = (p.x as f64 + x * s, p.y as f64 + y * s);
    win::brightness([l, t, l + wd * s, t + ht * s].map(|v| v.round() as i32))
}
/// r36p: Settings, About, "Check this PC": what `--check` finds, one plain line each.
#[tauri::command]
pub(crate) async fn check_pc(a: A<'_>) -> Result<Vec<Value>, String> {
    let a = a.inner().clone();
    Ok(crate::cli::parts(&a).await.iter().map(|(n, r, _)| crate::app::found(n, r)).collect())
}
/// Settings, About, "Make a problem report": writes it and shows the file. Nothing is sent. Returns where it is.
#[tauri::command]
pub(crate) async fn problem_report(a: A<'_>) -> Result<String, String> {
    let a = a.inner().clone();
    crate::report::make(&a).await
}
#[tauri::command]
pub(crate) fn open_bar(a: A) {
    a.open_bar()
}
#[tauri::command]
pub(crate) fn open_main(a: A, page: String) {
    a.ui.show_main(&page)
}
/// r36n: "Check for updates" (tray): looks now and says what it found in one line.
#[tauri::command]
pub(crate) async fn check_updates(h: AppHandle, a: A<'_>) -> Result<String, ()> {
    Ok(crate::update::check_now(&h, &a.settings()).await)
}
/// The version that is ready to go in, and what is new in it; null when none is.
#[tauri::command]
pub(crate) fn update_ready(h: AppHandle) -> Option<Value> {
    crate::update::shown(&h)
}
/// "Update now": quits, puts the new version in and starts it, unless something runs (then says why).
#[tauri::command]
pub(crate) async fn update_now(h: AppHandle, a: A<'_>) -> Result<(), String> {
    if let Some(why) = crate::update::wait(&a) {
        return Err(why.into());
    }
    if a.hands.record_state().await == Ok(true) {
        return Err("A recording is on. The update waits until it ends.".into());
    }
    if crate::update::ready().is_none() {
        return Err("No new version is ready.".into());
    }
    crate::update::RESTART.store(true, std::sync::atomic::Ordering::SeqCst);
    end(&h)
}

#[tauri::command]
pub(crate) fn copy(text: String) -> Result<(), String> {
    win::set_clipboard(&text)
}
#[tauri::command]
pub(crate) fn quit(h: AppHandle) {
    end(&h)
}

#[tauri::command]
pub(crate) fn never_touch(a: A) -> Value {
    a.never_touch()
}
/// The order setup tries first. Notepad only where there is no Calculator: on Windows 11 it brings back the person's
/// old unsaved notes.
#[tauri::command]
pub(crate) fn first_order() -> &'static str {
    let calculator = "Packages/Microsoft.WindowsCalculator_8wekyb3d8bbwe";
    let there = std::env::var_os("LOCALAPPDATA").is_some_and(|d| std::path::Path::new(&d).join(calculator).is_dir());
    if there { "Open Calculator" } else { "Open Notepad" }
}
#[tauri::command]
pub(crate) fn open_docs(url: String) -> Result<(), String> {
    win::open_https(&url)
}
/// Saves a font file the person loaded, so every window can use it from now on. Returns its family name.
#[tauri::command]
pub(crate) async fn font_import(name: String, data: Vec<u8>) -> Result<String, String> {
    App::font_save(&store::dir().join("fonts"), &name, &data)
}
/// Every saved font as `{ name, data }`; each window registers them at start.
#[tauri::command]
pub(crate) async fn fonts() -> Vec<Value> {
    App::fonts(&store::dir().join("fonts"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_saved_font_is_listed_and_bad_names_are_refused() {
        use super::App;
        let dir = std::env::temp_dir().join(format!("sc-fonts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(App::font_save(&dir, "My Brand.TTF", &[0, 1, 0, 0]), Ok("My Brand".into()));
        for bad in ["notes.txt", "..\\evil.ttf", "../evil.ttf", "C:evil.ttf", "a/b.woff", ".ttf", "x\"y.otf"] {
            assert!(App::font_save(&dir, bad, &[0, 1, 0, 0]).is_err(), "{bad} must be refused");
        }
        assert!(App::font_save(&dir, "empty.woff2", &[]).is_err(), "an empty file is refused");
        assert!(App::font_save(&dir, "huge.woff2", &vec![0; App::FONT_MAX + 1]).is_err(), "too large is refused");
        std::fs::write(dir.join("readme.txt"), "not a font").unwrap();
        let list = App::fonts(&dir);
        assert_eq!(list, vec![serde_json::json!({ "name": "My Brand", "data": [0, 1, 0, 0] })]);
        assert!(!dir.parent().unwrap().join("evil.ttf").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
