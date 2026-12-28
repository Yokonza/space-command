//! Tells us when a program changes something on screen, so we do not wait blindly.
//! Windows can miss or delay these events, so callers also look again now and then.

use std::cell::RefCell;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::*;

thread_local!(static TELL: RefCell<Option<Sender<()>>> = const { RefCell::new(None) });

extern "system" fn changed(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    TELL.with_borrow(|t| {
        if let Some(t) = t {
            let _ = t.send(());
        }
    });
}

pub struct Watch {
    events: Receiver<()>,
    thread: u32,
}

impl Watch {
    /// Returns once it is listening, so nothing that follows can be missed.
    pub fn start(process: u32) -> Self {
        let (tell, events) = channel();
        let (ready, started) = channel();
        thread::spawn(move || unsafe {
            TELL.set(Some(tell));
            // The first call makes Windows give this thread a message queue, so `drop` can end it.
            let mut m = MSG::default();
            let _ = PeekMessageW(&mut m, None, 0, 0, PM_NOREMOVE);
            let hook = SetWinEventHook(
                EVENT_OBJECT_CREATE,
                EVENT_OBJECT_VALUECHANGE,
                None,
                Some(changed),
                process,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
            let _ = ready.send(GetCurrentThreadId());
            while GetMessageW(&mut m, None, 0, 0).0 > 0 {
                DispatchMessageW(&m);
            }
            let _ = UnhookWinEvent(hook);
        });
        Self { events, thread: started.recv().unwrap_or(0) }
    }

    /// Waits for a change, or at most `limit`. Many changes at once count as one. True: one came.
    pub fn wait(&self, limit: Duration) -> bool {
        // If the watcher could not start there are no events at all: wait the normal way.
        let came = self.events.recv_timeout(limit);
        if let Err(std::sync::mpsc::RecvTimeoutError::Disconnected) = came {
            thread::sleep(limit);
        }
        while self.events.try_recv().is_ok() {}
        came.is_ok()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}
