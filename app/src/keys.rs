//! The Pause, Open-this-window and Dictation shortcuts. Hands owns stop, talk and bar (it needs a hook for those);
//! these only need to be heard, so the app registers them itself with RegisterHotKey.

use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

static THREAD: AtomicU32 = AtomicU32::new(0);
const RELOAD: u32 = WM_APP + 7;

/// "ctrl+alt+p" as RegisterHotKey wants it. None for empty, unknown or modifier-only keys.
fn hotkey(s: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let c = sc_hands::hooks::combo(s)?;
    let vk = c & 0xFFFF;
    if vk == 0 {
        return None;
    }
    let mods = [(1, MOD_CONTROL), (2, MOD_SHIFT), (4, MOD_ALT), (8, MOD_WIN)]
        .iter()
        .filter(|(b, _)| (c >> 16) & b != 0)
        .fold(MOD_NOREPEAT, |a, (_, m)| a | *m);
    Some((mods, vk))
}

/// Starts the listener once. `keys` reads the current [pause, show, dictate]; `hit` gets the number of the one pressed.
/// `taken` gets a message for each key that could not be registered.
pub fn start(
    keys: impl Fn() -> [String; 3] + Send + 'static,
    hit: impl Fn(usize) + Send + 'static,
    taken: impl Fn(String) + Send + 'static,
) {
    std::thread::spawn(move || {
        // SAFETY: hotkeys and messages belong to this thread only.
        unsafe {
            THREAD.store(GetCurrentThreadId(), SeqCst);
            let register = || {
                for (i, k) in keys().iter().enumerate() {
                    let _ = UnregisterHotKey(None, i as i32 + 1);
                    match hotkey(k) {
                        Some((m, vk)) if RegisterHotKey(None, i as i32 + 1, m, vk).is_err() => {
                            taken(format!("Another program already uses {k}. Choose another shortcut in Settings."))
                        }
                        Some(_) => {}
                        None if !k.trim().is_empty() => {
                            taken(format!("The shortcut {k} needs a normal key too, for example ctrl+alt+p."))
                        }
                        None => {}
                    }
                }
            };
            register();
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                match msg.message {
                    WM_HOTKEY => hit(msg.wParam.0.saturating_sub(1)),
                    RELOAD => register(),
                    _ => {}
                }
            }
        }
    });
}

/// Settings changed: register the shortcuts again.
pub fn reload() {
    let t = THREAD.load(SeqCst);
    if t != 0 {
        // SAFETY: posting a message to our own thread.
        let _ = unsafe { PostThreadMessageW(t, RELOAD, Default::default(), Default::default()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hotkeys() {
        let (m, vk) = hotkey("ctrl+alt+p").unwrap();
        assert_eq!(m, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT);
        assert_eq!(vk, u32::from(b'P'));
        assert!(hotkey("").is_none());
        assert!(hotkey("ctrl+win").is_none(), "RegisterHotKey cannot take modifiers alone");
    }
}
