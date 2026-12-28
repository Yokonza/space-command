//! A small window for our own tests. It never takes the focus.
//! Usage: testwin <title> <folder> [--many N] [--renamed] [--twice] [--new-ids] [--other-class] [--canvas] [--top] [--form] [--front] [--drag] [--clear]
//! `--form` adds three plain fields: First name, City, Phone.
//! `--table` adds a 100-row table (Order, Customer, Total) with most rows out of sight.
//! `--tabs` adds two tabs, Orders (chosen) and Mail.
//! `--keys`: Tab in the first `--form` box goes to the second, and each Tab and Enter is written to keys.log with its box.
//! `--clock` adds a label that counts up ten times a second.
//! `--drag` adds a tile that moves only by a real drag into one of two boxes; the box it lands in goes to drop.txt.
//! `--clear` adds a Clear form button that empties the three form fields.
//! `--canvas` adds a drawing area with no controls that logs each click as "x,y" in clicks.log.
//! `--painted`: only that canvas, with the words Open, Save and Close painted on it (no names for UI Automation).
//! `--tray`: closing hides the window and the program runs on, like Discord. `--asks`: closing asks to save and stays.
//! `--busy`: answers no when Windows asks it to end (WM_QUERYENDSESSION).
//! Started with no arguments (as Start does): title "testwin", folder Temp, and `--single`.
//! `--backdrop --fill white|black|grey|silver|photo`: the full-screen backdrop in one colour, or in photo-like patches of
//! light and dark colour (caption contrast tests).
//! Every normal end writes bye-<pid>.txt into the folder, so a test can tell "ended by itself" from "killed".
//! `--frameless`: no caption bar, only a sizing border. `--hidden`: the window is made but never shown.
//! `--slow-exit`: after the last window closes, the process lives on 4 s, then ends.
//! `--spawn <exe>`: also starts `<exe> "Child window" <folder> --front` and writes its pid to child.pid.
//! `--helper`: also starts a windowless `ping` that runs 2 minutes and writes its pid to helper.pid.
//! `--aumid <id>`: sets the window's taskbar app id. `--second <title> <aumid>`: a second window in the same
//! process; the process ends when the last window closes.
//! A posted `HANG` message (WM_APP+8, wParam = seconds) makes the window stop answering that long, as a busy app.
//! `--slow-ms N`: every message another program sends (each question of UI Automation) waits N ms first.
//! `--single`: if a testwin of the same exe already runs, shows it (it writes shown.txt), prints its handle and ends.

// A window program, as real apps are: as a console program Windows opened a Terminal first for each start from Start.
#![windows_subsystem = "windows"]

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{GetStockObject, HBRUSH, WHITE_BRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

static FOLDER: OnceLock<PathBuf> = OnceLock::new();
static CLOSING: OnceLock<(bool, bool)> = OnceLock::new();
const BODY: i32 = 101;
const STATUS: i32 = 102;
const SLOW: usize = 1;
/// `--late`: "Show more" shows the hidden button a moment later, like a dialog that grows (mstsc's options).
const LATE: usize = 2;
const CLOCK: usize = 3;
const BOXES: [i32; 2] = [261, 262];
/// `--single`: a second start asks the first to show itself.
const SHOW: u32 = WM_APP + 7;
const HANG: u32 = WM_APP + 8;
static SLOW_MS: AtomicUsize = AtomicUsize::new(0);
static OPEN: AtomicUsize = AtomicUsize::new(0);
static SLOW_EXIT: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
static KEYS: AtomicBool = AtomicBool::new(false);

fn bye() {
    let _ = std::fs::write(FOLDER.get().unwrap().join(format!("bye-{}.txt", std::process::id())), "bye");
}

#[allow(clippy::too_many_arguments)]
fn child(parent: HWND, class: PCWSTR, text: &str, style: u32, id: i32, x: i32, y: i32, width: i32, height: i32) -> HWND {
    let style = WINDOW_STYLE(style) | WS_CHILD;
    unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            &HSTRING::from(text),
            style,
            x,
            y,
            width,
            height,
            Some(parent),
            Some(HMENU(id as isize as *mut _)),
            None,
            None,
        )
    }
    .unwrap()
}
fn text(hwnd: HWND, id: i32) -> String {
    unsafe {
        let c = GetDlgItem(Some(hwnd), id).unwrap();
        let mut b = vec![0u16; GetWindowTextLengthW(c) as usize + 1];
        let n = GetWindowTextW(c, &mut b);
        String::from_utf16_lossy(&b[..n as usize]).replace("\r\n", "\n")
    }
}
fn status(hwnd: HWND, s: &str) {
    let _ = unsafe { SetDlgItemTextW(hwnd, STATUS, &HSTRING::from(s)) };
}
fn save(hwnd: HWND) {
    std::fs::write(FOLDER.get().unwrap().join("note.txt"), text(hwnd, BODY)).unwrap();
}

static FILL: OnceLock<String> = OnceLock::new();

/// `--fill`: paints the window. "photo" is 48 px patches whose colour and lightness vary like a busy photo.
fn fill(hwnd: HWND) {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::*;
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut r = windows::Win32::Foundation::RECT::default();
        let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut r);
        let rgb = |r: u32, g: u32, b: u32| COLORREF(r | (g << 8) | (b << 16));
        let solid = |c: COLORREF, rect: &windows::Win32::Foundation::RECT| {
            let brush = CreateSolidBrush(c);
            FillRect(dc, rect, brush);
            let _ = DeleteObject(brush.into());
        };
        match FILL.get().map(String::as_str) {
            Some("photo") => {
                let mut seed = 0x2545_F491u32;
                for y in (0..r.bottom).step_by(48) {
                    for x in (0..r.right).step_by(48) {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        let light = (seed >> 24) % 256;
                        let (a, b) = ((seed >> 8) % 256, (seed >> 16) % 256);
                        solid(
                            rgb(light.max(a) * 9 / 10, light, light.min(b) + 20),
                            &windows::Win32::Foundation::RECT { left: x, top: y, right: x + 48, bottom: y + 48 },
                        );
                    }
                }
            }
            Some("black") => solid(rgb(0, 0, 0), &r),
            Some("grey") => solid(rgb(128, 128, 128), &r),
            Some("silver") => solid(rgb(170, 170, 170), &r),
            _ => solid(rgb(255, 255, 255), &r),
        }
        let _ = EndPaint(hwnd, &ps);
    }
}

extern "system" fn proc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == WM_PAINT && FILL.get().is_some() {
        fill(hwnd);
        return LRESULT(0);
    }
    match m {
        WM_COMMAND => match wp.0 & 0xFFFF {
            201 => status(hwnd, "bold"),
            202 | 212 | 222 => save(hwnd),
            // Says it saved, but did not. The file tells a test that the press came.
            203 => {
                std::fs::write(FOLDER.get().unwrap().join("broken.log"), "pressed").unwrap();
                status(hwnd, "Saved")
            }
            204 => {
                unsafe { SetTimer(Some(hwnd), SLOW, 400, None) };
            }
            205 => {
                use std::io::Write;
                let log = FOLDER.get().unwrap().join("sent.log");
                writeln!(std::fs::OpenOptions::new().append(true).create(true).open(log).unwrap(), "sent").unwrap();
            }
            206 => std::thread::sleep(std::time::Duration::from_secs(4)),
            207 => {
                let _ = unsafe { DestroyWindow(hwnd) };
            }
            213 => (230..233).for_each(|id| unsafe {
                let _ = SetDlgItemTextW(hwnd, id, &HSTRING::new());
            }),
            // Opened after the press returns: the menu's loop would hold the press.
            249 => unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP, WPARAM(0), LPARAM(0));
            },
            // `--shut`: its list closes again as it opens (CBN_DROPDOWN), as when the window loses the focus.
            240 if wp.0 >> 16 == 7 && std::env::args().any(|a| a == "--shut") => {
                let _ = unsafe {
                    PostMessageW(GetDlgItem(Some(hwnd), 240).ok(), 0x014F /* CB_SHOWDROPDOWN */, WPARAM(0), LPARAM(0))
                };
            }
            // The program hears which option was chosen (CBN_SELCHANGE).
            240 if wp.0 >> 16 == 1 => {
                let i = unsafe {
                    SendDlgItemMessageW(hwnd, 240, 0x0147 /* CB_GETCURSEL */, WPARAM(0), LPARAM(0))
                }
                .0;
                status(hwnd, &format!("size {i}"));
            }
            241 => status(hwnd, "tiles"),
            243 => unsafe {
                SetTimer(Some(hwnd), LATE, 300, None);
            },
            242 => status(hwnd, "details"),
            _ => {}
        },
        HANG => {
            std::thread::sleep(std::time::Duration::from_secs(wp.0 as u64));
        }
        // `--menu`: a classic pop-up menu, its own window like Explorer's View menu.
        WM_APP => unsafe {
            let menu = CreatePopupMenu().unwrap();
            let _ = AppendMenuW(menu, MF_STRING, 241, w!("Tiles"));
            let _ = AppendMenuW(menu, MF_STRING, 242, w!("Details"));
            let mut r = windows::Win32::Foundation::RECT::default();
            let _ = GetWindowRect(hwnd, &mut r);
            let _ = TrackPopupMenu(menu, TPM_LEFTALIGN, r.left + 40, r.top + 60, None, hwnd, None);
            let _ = DestroyMenu(menu);
        },
        WM_TIMER if wp.0 == CLOCK => unsafe {
            let since = windows::Win32::System::SystemInformation::GetTickCount64() / 100;
            let _ = SetDlgItemTextW(hwnd, 104, &HSTRING::from(format!("Tick {since}")));
        },
        WM_TIMER => {
            let _ = unsafe { KillTimer(Some(hwnd), wp.0) };
            match wp.0 {
                LATE => unsafe {
                    let _ = ShowWindow(GetDlgItem(Some(hwnd), 211).unwrap(), SW_SHOW);
                },
                _ => save(hwnd),
            }
        }
        WM_CLOSE => match CLOSING.get() {
            Some((true, _)) => unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            },
            Some((_, true)) => unsafe {
                let _ = SetWindowTextW(hwnd, w!("Save changes?"));
            },
            _ => return unsafe { DefWindowProcW(hwnd, m, wp, lp) },
        },
        SHOW => unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = std::fs::write(FOLDER.get().unwrap().join("shown.txt"), "shown");
        },
        // Only the last open window ends the process.
        WM_DESTROY if OPEN.fetch_sub(1, Relaxed) <= 1 => {
            if SLOW_EXIT.load(Relaxed) {
                std::thread::spawn(|| {
                    std::thread::sleep(std::time::Duration::from_secs(4));
                    bye();
                    std::process::exit(0)
                });
            } else {
                unsafe { PostQuitMessage(0) }
            }
        }
        WM_DESTROY => {}
        // `--busy`: answers no when asked to end (work in progress).
        WM_QUERYENDSESSION if BUSY.load(Relaxed) => {}
        // Like an editor: the text box gets the keys when the window comes to the front.
        WM_SETFOCUS => unsafe {
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(GetDlgItem(Some(hwnd), BODY).ok());
        },
        _ => return unsafe { DefWindowProcW(hwnd, m, wp, lp) },
    }
    LRESULT(0)
}

/// Client pixels of the canvas inside the test window.
pub const CANVAS: [i32; 4] = [10, 290, 410, 450];
/// `--painted`: each word and its left edge in canvas pixels; all at the same height, far apart.
pub const PAINTED: [(&str, i32); 3] = [("Open", 20), ("Save", 160), ("Close", 300)];
static PAINT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

extern "system" fn canvas(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == WM_PAINT && PAINT.load(std::sync::atomic::Ordering::Relaxed) {
        use windows::Win32::Graphics::Gdi::*;
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let font = CreateFontW(
                32,
                0,
                0,
                0,
                600,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                CLEARTYPE_QUALITY,
                0,
                w!("Segoe UI"),
            );
            let old = SelectObject(dc, font.into());
            for (word, x) in PAINTED {
                let wide: Vec<u16> = word.encode_utf16().collect();
                let _ = TextOutW(dc, x, 60, &wide);
            }
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
            let _ = EndPaint(hwnd, &ps);
        }
        return LRESULT(0);
    }
    if m == WM_LBUTTONDOWN {
        use std::io::Write;
        let (x, y) = ((lp.0 & 0xFFFF) as i16 as i32, ((lp.0 >> 16) & 0xFFFF) as i16 as i32);
        let log = FOLDER.get().unwrap().join("clicks.log");
        let mut f = std::fs::OpenOptions::new().append(true).create(true).open(log).unwrap();
        writeln!(f, "{},{}", x + CANVAS[0], y + CANVAS[1]).unwrap();
        // A mark in a new colour each time, so even a second click on the same pixel shows.
        static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let colour = [0x00C0_3020u32, 0x0020_A040, 0x0030_40D0][n as usize % 3];
        unsafe {
            use windows::Win32::Graphics::Gdi::*;
            let dc = GetDC(Some(hwnd));
            let brush = CreateSolidBrush(windows::Win32::Foundation::COLORREF(colour));
            FillRect(dc, &windows::Win32::Foundation::RECT { left: x - 3, top: y - 3, right: x + 4, bottom: y + 4 }, brush);
            let _ = DeleteObject(brush.into());
            ReleaseDC(Some(hwnd), dc);
        }
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(hwnd, m, wp, lp) }
}

/// `--drag`: the tile follows no press or click, only a drag that ends inside a box.
extern "system" fn tile(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
    unsafe {
        match m {
            WM_LBUTTONDOWN => {
                SetCapture(hwnd);
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                let parent = GetParent(hwnd).unwrap();
                let mut at = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
                let _ = ClientToScreen(hwnd, &mut at);
                for id in BOXES {
                    let mut r = RECT::default();
                    let _ = GetWindowRect(GetDlgItem(Some(parent), id).unwrap(), &mut r);
                    if (r.left..r.right).contains(&at.x) && (r.top..r.bottom).contains(&at.y) {
                        let mut p = POINT { x: r.left + 10, y: r.top + 24 };
                        let _ = ScreenToClient(parent, &mut p);
                        let _ = SetWindowPos(hwnd, Some(HWND_TOP), p.x, p.y, 0, 0, SWP_NOSIZE);
                        std::fs::write(FOLDER.get().unwrap().join("drop.txt"), text(parent, id)).unwrap();
                    }
                }
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let mut r = RECT::default();
                let _ = GetClientRect(hwnd, &mut r);
                let mut b = [0u16; 64];
                let n = GetWindowTextW(hwnd, &mut b) as usize;
                DrawTextW(dc, &mut b[..n], &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                let _ = EndPaint(hwnd, &ps);
            }
            _ => return DefWindowProcW(hwnd, m, wp, lp),
        }
    }
    LRESULT(0)
}

// The spawned child and helper must outlive us; Windows has no zombies to reap.
#[allow(clippy::zombie_processes)]
fn main() {
    let mut args: Vec<String> = std::env::args().collect();
    // Started with no arguments, like a real single-instance app it shows the copy that already runs.
    if args.len() < 3 {
        args.truncate(1);
        args.extend(["testwin".into(), std::env::temp_dir().to_string_lossy().into_owned(), "--single".into()]);
    }
    FOLDER.set(PathBuf::from(&args[2])).unwrap();
    let has = |f: &str| args.iter().any(|a| a == f);
    CLOSING.set((has("--tray"), has("--asks"))).unwrap();
    let many: i32 = args.iter().position(|a| a == "--many").map_or(0, |i| args[i + 1].parse().unwrap());
    let rows: i32 = args.iter().position(|a| a == "--rows").map_or(50, |i| args[i + 1].parse().unwrap());
    let after = |f: &str, n: usize| args.iter().position(|a| a == f).map(|i| args[i + n].clone());
    SLOW_EXIT.store(has("--slow-exit"), Relaxed);
    BUSY.store(has("--busy"), Relaxed);
    KEYS.store(has("--keys"), Relaxed);
    sc_hands::init();
    if has("--single")
        && let Some(other) = running()
    {
        println!("{}", other.0 as u64);
        unsafe {
            let _ = PostMessageW(Some(other), SHOW, WPARAM(0), LPARAM(0));
        }
        return bye();
    }
    unsafe {
        let module = GetModuleHandleW(None).unwrap();
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: module.into(),
            lpszClassName: if has("--other-class") { w!("SomethingElse") } else { w!("SpaceCommandTest") },
            ..Default::default()
        };
        RegisterClassW(&class);
        // `--front`: may come to the front, like a normal app, for live tests of the whole app.
        let ex = match (has("--top"), has("--front")) {
            (true, true) => WS_EX_TOPMOST,
            (true, false) => WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            (false, true) => WINDOW_EX_STYLE(0),
            (false, false) => WS_EX_NOACTIVATE,
        };
        // `--veil`: a nearly unseen layer on top that lets clicks through, like a game's or recorder's overlay.
        let ex = if has("--veil") { WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST } else { ex };
        let style = if has("--frameless") { WS_POPUP | WS_THICKFRAME } else { WS_OVERLAPPEDWINDOW };
        let hwnd =
            CreateWindowExW(ex, class.lpszClassName, &HSTRING::from(&args[1]), style, 40, 40, 720, 520, None, None, None, None)
                .unwrap();
        OPEN.fetch_add(1, Relaxed);
        if has("--veil") {
            SetLayeredWindowAttributes(hwnd, Default::default(), 1, LWA_ALPHA).unwrap();
        }
        if let Some(id) = after("--aumid", 1) {
            set_aumid(hwnd, &id);
        }
        if let (Some(title), Some(id)) = (after("--second", 1), after("--second", 2)) {
            let second = CreateWindowExW(
                ex,
                class.lpszClassName,
                &HSTRING::from(title),
                WS_OVERLAPPEDWINDOW,
                100,
                100,
                720,
                520,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            OPEN.fetch_add(1, Relaxed);
            set_aumid(second, &id);
            let _ = ShowWindow(second, SW_SHOWNOACTIVATE);
        }
        // An empty window of ours behind a program under test, so a wrong click lands here.
        if has("--backdrop") {
            if let Some(i) = args.iter().position(|a| a == "--fill") {
                let _ = FILL.set(args[i + 1].clone());
            }
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
            let _ = SetWindowPos(hwnd, None, 0, 0, w, h, SWP_NOACTIVATE | SWP_NOZORDER);
            return run(hwnd);
        }
        if has("--painted") {
            PAINT.store(true, std::sync::atomic::Ordering::Relaxed);
            add_canvas(hwnd);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            return run(hwnd);
        }
        let (edit, label, button) = (w!("EDIT"), w!("STATIC"), w!("BUTTON"));
        let (vis, border) = (WS_VISIBLE.0, WS_BORDER.0);
        // `--vary`: the same window with other labels and controls in other places (generalization board).
        let vary = has("--vary");
        let l = |a: &'static str, b: &'static str| if vary { b } else { a };
        let (body_y, buttons_y) = if vary { (80, 10) } else { (10, 140) };
        child(hwnd, label, l("Body", "Text"), vis, 1, 10, body_y, 80, 20);
        let body = child(
            hwnd,
            edit,
            "",
            vis | border | (ES_MULTILINE | ES_AUTOVSCROLL | ES_WANTRETURN) as u32,
            BODY,
            100,
            body_y,
            560,
            80,
        );
        SendMessageW(body, 0x00C5 /* EM_SETLIMITTEXT */, Some(WPARAM(0)), None);
        child(hwnd, label, l("Field", "Code"), vis, 2, 10, body_y + 90, 80, 20);
        child(hwnd, edit, "", vis | border | ES_PASSWORD as u32, 103, 100, body_y + 90, 200, 22);
        child(hwnd, label, "ready", vis, STATUS, 320, body_y + 90, 200, 20);
        let save_name = if has("--renamed") { "Save draft" } else { l("Save note", "Keep note") };
        let mut buttons = [
            (201, l("Bold", "Make bold")),
            (if has("--new-ids") { 222 } else { 202 }, save_name),
            (203, "Save broken"),
            (204, "Save slowly"),
            (205, l("Send", "Send message")),
            (206, "Freeze"),
            (207, "Close window"),
            (208, "Copy me"),
            (209, "Copy me"),
        ];
        if vary {
            buttons.reverse();
        }
        // Answers a press with nothing anybody could see.
        if has("--continue") {
            buttons[0] = (214, "Continue");
        }
        for (i, (id, name)) in buttons.into_iter().enumerate() {
            child(hwnd, button, name, vis, id, 10 + (i as i32 % 5) * 130, buttons_y + (i as i32 / 5) * 30, 120, 25);
        }
        if has("--twice") {
            child(hwnd, button, save_name, vis, 212, 530, 170, 120, 25);
        }
        child(
            hwnd,
            button,
            l("Wrap lines", "Word wrap"),
            vis | BS_AUTOCHECKBOX as u32,
            210,
            if vary { 520 } else { 10 },
            205,
            120,
            22,
        );
        child(hwnd, button, "Hidden", 0, 211, 150, 205, 120, 22);
        // A drop-down: a fold-out with no press call of its own (work beside the person).
        if has("--clock") {
            child(hwnd, label, "Tick", vis, 104, 530, body_y + 90, 120, 20);
            SetTimer(Some(hwnd), CLOCK, 100, None);
        }
        if has("--late") {
            child(hwnd, button, "Show more", vis, 243, 470, 330, 80, 25);
        }
        if has("--menu") {
            child(hwnd, button, "View", vis, 249, 470, 300, 80, 25);
        }
        if has("--combo") {
            child(hwnd, label, "Size", vis, 39, 250, 207, 45, 20);
            let combo = child(hwnd, w!("COMBOBOX"), "", vis | 0x0003 /* CBS_DROPDOWNLIST */, 240, 300, 205, 150, 120);
            for option in [w!("Small"), w!("Medium")] {
                SendMessageW(combo, 0x0143 /* CB_ADDSTRING */, None, Some(LPARAM(option.as_ptr() as isize)));
            }
        }
        if has("--form") {
            let x = if vary { 360 } else { 10 };
            let names = if vary { ["Given name", "Town", "Mobile"] } else { ["First name", "City", "Phone"] };
            for (i, name) in names.into_iter().enumerate() {
                let y = if vary { 300 } else { 380 } + i as i32 * 30;
                child(hwnd, label, name, vis, 30 + i as i32, x, y, 80, 20);
                child(hwnd, edit, "", vis | border, 230 + i as i32, x + 90, y, 200, 22);
            }
        }
        if has("--clear") {
            let at = if vary { (560, 390) } else { (310, 440) };
            child(hwnd, button, l("Clear form", "Blank form"), vis, 213, at.0, at.1, 110, 25);
        }
        if has("--drag") {
            let class = WNDCLASSW {
                lpfnWndProc: Some(tile),
                hInstance: module.into(),
                hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
                lpszClassName: w!("SpaceCommandTile"),
                ..Default::default()
            };
            RegisterClassW(&class);
            let (y, xs, names) =
                if vary { (400, [120, 260], ["Finished", "Waiting"]) } else { (340, [570, 430], ["Done", "Later"]) };
            for (i, name) in names.into_iter().enumerate() {
                child(hwnd, label, name, vis | border | WS_CLIPSIBLINGS.0, BOXES[i], xs[i], y, 120, 60);
            }
            let (x, name) = if vary { (20, "Tea") } else { (330, "Milk") };
            child(hwnd, class.lpszClassName, name, vis | border, 260, x, y + 18, 80, 24);
        }
        // A list longer than its box, so most rows are out of sight.
        let list = child(hwnd, w!("LISTBOX"), "", vis | border | WS_VSCROLL.0, 220, if vary { 10 } else { 300 }, 205, 200, 70);
        for i in 0..rows {
            let row = HSTRING::from(format!("{} {i}", l("Row", "Entry")));
            SendMessageW(list, LB_ADDSTRING, None, Some(LPARAM(row.as_ptr() as isize)));
        }
        if has("--table") {
            use windows::Win32::UI::Controls::*;
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_LISTVIEW_CLASSES,
            });
            child(hwnd, label, "Orders", vis, 3, 510, 185, 80, 18);
            let table = child(hwnd, WC_LISTVIEWW, "Orders", vis | border | LVS_REPORT, 240, 510, 205, 190, 120);
            for (i, name) in ["Order", "Customer", "Total"].into_iter().enumerate() {
                let name = HSTRING::from(name);
                let c = LVCOLUMNW {
                    mask: LVCF_TEXT | LVCF_WIDTH,
                    cx: 60,
                    pszText: windows::core::PWSTR(name.as_ptr() as *mut _),
                    ..Default::default()
                };
                SendMessageW(table, LVM_INSERTCOLUMNW, Some(WPARAM(i)), Some(LPARAM(&c as *const _ as isize)));
            }
            for i in 1..=100 {
                for (sub, t) in
                    [format!("Order {i}"), format!("Customer {i}"), format!("{:.2}", i as f64 * 3.25)].into_iter().enumerate()
                {
                    let t = HSTRING::from(t);
                    let item = LVITEMW {
                        mask: LVIF_TEXT,
                        iItem: i - 1,
                        iSubItem: sub as i32,
                        pszText: windows::core::PWSTR(t.as_ptr() as *mut _),
                        ..Default::default()
                    };
                    let m = if sub == 0 { LVM_INSERTITEMW } else { LVM_SETITEMTEXTW };
                    SendMessageW(table, m, Some(WPARAM(i as usize - 1)), Some(LPARAM(&item as *const _ as isize)));
                }
            }
        }
        if has("--tabs") {
            use windows::Win32::UI::Controls::*;
            let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
                dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
                dwICC: ICC_TAB_CLASSES,
            });
            let tabs = child(hwnd, WC_TABCONTROLW, "Pages", vis, 250, 510, 10, 200, 30);
            for (i, name) in ["Orders", "Mail"].into_iter().enumerate() {
                let name = HSTRING::from(name);
                let t = TCITEMW { mask: TCIF_TEXT, pszText: windows::core::PWSTR(name.as_ptr() as *mut _), ..Default::default() };
                SendMessageW(tabs, TCM_INSERTITEMW, Some(WPARAM(i)), Some(LPARAM(&t as *const _ as isize)));
            }
        }
        for i in 0..many {
            child(hwnd, button, &format!("Item {i}"), vis, 1000 + i, 10 + (i % 20) * 34, 290 + (i / 20 % 10) * 18, 32, 16);
        }
        if has("--canvas") {
            add_canvas(hwnd);
        }
        if !has("--hidden") {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            if has("--front") {
                to_front(hwnd);
            }
        }
        let folder = FOLDER.get().unwrap();
        if let Some(exe) = after("--spawn", 1) {
            let kid = std::process::Command::new(exe)
                .args(["Child window", &args[2], "--front"])
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap();
            std::fs::write(folder.join("child.pid"), kid.id().to_string()).unwrap();
        }
        if has("--helper") {
            use std::os::windows::process::CommandExt;
            let kid = std::process::Command::new("cmd.exe")
                .args(["/c", "ping", "-n", "120", "127.0.0.1"])
                .creation_flags(0x0800_0000 /* CREATE_NO_WINDOW */)
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap();
            std::fs::write(folder.join("helper.pid"), kid.id().to_string()).unwrap();
        }
        if let Some(ms) = after("--slow-ms", 1) {
            SLOW_MS.store(ms.parse().unwrap(), Relaxed);
            let thread = windows::Win32::System::Threading::GetCurrentThreadId();
            let _ = SetWindowsHookExW(WH_CALLWNDPROC, Some(slow), None, thread);
        }
        run(hwnd);
    }
}

/// `--slow-ms`: messages sent from another thread or program (`wp` != 0) wait first.
unsafe extern "system" fn slow(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 && wp.0 != 0 {
        std::thread::sleep(std::time::Duration::from_millis(SLOW_MS.load(Relaxed) as u64));
    }
    unsafe { CallNextHookEx(None, code, wp, lp) }
}

/// `--aumid`: the taskbar groups windows by this id.
fn set_aumid(hwnd: HWND, id: &str) {
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::System::Variant::VT_LPWSTR;
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
    const KEY: PROPERTYKEY =
        PROPERTYKEY { fmtid: windows::core::GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
    let id = HSTRING::from(id);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // The store copies the value, so the string may stay owned by `id`.
        let mut value = PROPVARIANT::default();
        (*value.Anonymous.Anonymous).vt = VT_LPWSTR;
        (*value.Anonymous.Anonymous).Anonymous.pwszVal = windows::core::PWSTR(id.as_ptr() as *mut _);
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).unwrap();
        store.SetValue(&KEY, &value).unwrap();
        store.Commit().unwrap();
        // Dropping it would free `id`'s memory with CoTaskMemFree: the string is not ours to free that way.
        std::mem::forget(value);
    }
}

/// `--single`: a top-level test window of another process started from this same exe.
fn running() -> Option<HWND> {
    use windows::Win32::System::Threading::*;
    let ours = std::env::current_exe().ok()?.to_string_lossy().to_lowercase();
    let mut at = None;
    loop {
        at = Some(unsafe { FindWindowExW(None, at, w!("SpaceCommandTest"), None) }.ok()?);
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(at?, Some(&mut pid)) };
        if pid == std::process::id() {
            continue;
        }
        let Ok(p) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }) else { continue };
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, windows::core::PWSTR(b.as_mut_ptr()), &mut n) };
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(p) };
        if ok.is_ok() && String::from_utf16_lossy(&b[..n as usize]).to_lowercase() == ours {
            return at;
        }
    }
}

/// `--front`: come forward like a program the person just started. Windows lets only the thread that holds the
/// foreground hand it over, so join that thread's input queue for the call (live app tests run in a screen turn).
unsafe fn to_front(hwnd: HWND) {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    unsafe {
        let fg = GetForegroundWindow();
        let theirs = GetWindowThreadProcessId(fg, None);
        let ours = GetCurrentThreadId();
        let joined = theirs != 0 && theirs != ours && AttachThreadInput(ours, theirs, true).as_bool();
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        if joined {
            let _ = AttachThreadInput(ours, theirs, false);
        }
    }
}

fn add_canvas(hwnd: HWND) {
    unsafe {
        let module = GetModuleHandleW(None).unwrap();
        let class = WNDCLASSW {
            lpfnWndProc: Some(canvas),
            hInstance: module.into(),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
            lpszClassName: w!("SpaceCommandCanvas"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let [l, t, r, b] = CANVAS;
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class.lpszClassName,
            None,
            WS_CHILD | WS_VISIBLE,
            l,
            t,
            r - l,
            b - t,
            Some(hwnd),
            None,
            None,
            None,
        )
        .unwrap();
    }
}

fn run(hwnd: HWND) {
    println!("{}", hwnd.0 as u64);
    let mut msg = MSG::default();
    unsafe {
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let id = GetDlgCtrlID(msg.hwnd);
            if KEYS.load(Relaxed) && msg.message == WM_KEYDOWN && matches!(msg.wParam.0, 0x09 | 0x0D) {
                use std::io::Write;
                let log = FOLDER.get().unwrap().join("keys.log");
                let key = if msg.wParam.0 == 0x09 { "tab" } else { "enter" };
                writeln!(std::fs::OpenOptions::new().append(true).create(true).open(log).unwrap(), "{key} {id}").unwrap();
                if (key, id) == ("tab", 230) {
                    let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(GetDlgItem(Some(hwnd), 231).ok());
                }
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    bye();
}
