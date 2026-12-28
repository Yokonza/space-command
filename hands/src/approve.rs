//! The approval window, drawn by Hands itself (plan, section 8; B8, C6, SC08).

use sc_core::approval::Question;
use std::cell::RefCell;
use std::ptr::null_mut;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::GdiPlus::*;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::{
    CLSID_AccPropServices, HCF_HIGHCONTRASTON, HIGHCONTRASTW, IAccPropServices, PROPID_ACC_ROLE, ROLE_SYSTEM_PUSHBUTTON,
};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetThreadDpiAwarenessContext};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::{GetCurrentInputMessageSource, IMO_HARDWARE, INPUT_MESSAGE_SOURCE};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

/// Window class of the approval window.
pub const CLASS: PCWSTR = w!("SpaceCommandApprovalWindow");
/// Its two buttons: real child windows, so the keyboard and screen readers can reach them. The window draws them.
const BUTTON_CLASS: PCWSTR = w!("SpaceCommandApprovalButton");
/// Buttons stay dead this long after the window shows, so a click meant for something else cannot land on Allow.
const ARM: Duration = Duration::from_millis(400);
const TICK_MS: u32 = 100;
const PAD: f32 = 24.0;
const WIDTH: f32 = 440.0;
const BUTTON: (f32, f32) = (100.0, 32.0);
const DECLINE: u8 = 1;
const ALLOW: u8 = 2;
const WM_MOUSELEAVE: u32 = 0x02A3; // Lives behind the Controls feature, which Hands does not need.
/// Longer values are cut here, and the window says so.
const MAX_VALUE: usize = 20_000;
const NOT_ALL: &str = "Not everything is shown.";

/// Shows the question and waits. True only when a real person clicked Allow within `limit`.
/// Silence, a closed window, focus moving away, or injected input all mean no.
pub fn ask(q: &Question, limit: Duration) -> bool {
    ask_text(&q.title, &q.details, &q.why, limit)
}

/// The same window for any question, such as App's `Confirm`. The caller makes hidden characters visible.
pub fn ask_text(title: &str, details: &[(&'static str, String)], why: &str, limit: Duration) -> bool {
    // Own thread, own message loop: never pumps the caller's windows.
    std::thread::scope(|s| s.spawn(|| run(title, details, why, limit)).join().unwrap_or(false))
}

/// Closes every open question as a no. Used by Stop.
pub fn close_all() {
    let mut after = None;
    while let std::result::Result::Ok(h) = unsafe { FindWindowExW(None, after, CLASS, None) } {
        let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        after = Some(h);
    }
}

/// Focus moved to some third window: not the one in front before we opened, not ours.
fn moved_away(now: HWND, before: HWND, me: HWND) -> bool {
    !now.is_invalid() && now != before && now != me
}

/// A yes counts only while the question is open and nothing else took the front. Checked at the click itself too.
fn still_open(now: Instant, deadline: Instant, front: HWND, before: HWND, me: HWND) -> bool {
    now < deadline && !moved_away(front, before, me)
}

/// Window height and text view height for `content` px of text, `chrome` px of padding and buttons,
/// on a work area `work` px tall. The buttons always fit; the text scrolls instead.
fn fit(content: f32, chrome: f32, work: f32) -> (f32, f32) {
    let height = (content + chrome).ceil().min(work);
    (height, (height - chrome).max(0.0))
}

/// The new scroll offset, kept inside the text.
fn scroll_to(offset: f32, delta: f32, content: f32, view: f32) -> f32 {
    (offset + delta).clamp(0.0, (content - view).max(0.0))
}

/// Core cuts long context values to 120 characters plus "... (N characters)", and keeps at most 20 context entries.
fn cut(details: &[(&str, String)]) -> bool {
    let shortened = |v: &str| {
        v.rsplit_once("... (").is_some_and(|(head, tail)| {
            head.chars().count() == 120 && tail.strip_suffix(" characters)").is_some_and(|n| n.parse::<usize>().is_ok())
        })
    };
    details.iter().any(|(_, v)| shortened(v) || v.chars().count() > MAX_VALUE)
        || details.iter().filter(|(l, _)| matches!(*l, "Text" | "File")).count() >= 20
}

struct Text {
    s: Vec<u16>,
    px: f32,
    bold: bool,
    soft: bool,
    gap: f32,
    /// Inside the scrolling text, not the window.
    rect: RectF,
}

struct State {
    texts: Vec<Text>,
    decline: RectF,
    allow: RectF,
    /// The part of the window the text scrolls in.
    view: RectF,
    content: f32,
    scroll: f32,
    cut: bool,
    family: *mut GpFontFamily,
    dark: bool,
    contrast: bool,
    /// [Decline, Allow] child windows, in focus order.
    buttons: [HWND; 2],
    /// Space, Enter or Esc pressed down while the window was lit: only its release answers.
    pressed: Option<u16>,
    scale: f32,
    before: HWND,
    shown: Instant,
    deadline: Instant,
    lit: bool,
    hover: u8,
    down: u8,
    yes: bool,
}

thread_local!(static STATE: RefCell<Option<State>> = const { RefCell::new(None) });

fn with<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|s| s.try_borrow_mut().ok()?.as_mut().map(f))
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn run(title: &str, details: &[(&'static str, String)], why: &str, limit: Duration) -> bool {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut token = 0;
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
        if GdiplusStartup(&mut token, &input, null_mut()) != Ok {
            return false;
        }
        let yes = window(title, details, why, limit);
        GdiplusShutdown(token);
        yes
    }
}

unsafe fn window(title: &str, details: &[(&'static str, String)], why: &str, limit: Duration) -> bool {
    let text = |s: &str, px, bold, soft, gap| Text { s: wide(s), px, bold, soft, gap, rect: RectF::default() };
    let mut texts = vec![text(title, 17.0, true, false, 0.0)];
    for (i, (label, value)) in details.iter().enumerate() {
        let mut shown: String = value.chars().take(MAX_VALUE).collect();
        if shown.len() < value.len() {
            shown.push_str("...");
        }
        let value = shown;
        let gap = if i == 0 { 12.0 } else { 4.0 };
        // In big words, so the person sees it before saying yes (review 3, point 3).
        texts.push(match *label {
            "Warning" => text(&value, 19.0, true, false, gap),
            _ => text(&format!("{label}: {value}"), 13.5, false, false, gap),
        });
    }
    texts.push(text(why, 13.0, false, true, 12.0));
    let cut = cut(details);
    // The whole question is the window's name, so a screen reader reads all of it.
    let mut said: Vec<u16> = texts.iter().flat_map(|t| t.s.iter().copied().chain(wide("\n"))).collect();
    if cut {
        said.extend(wide(NOT_ALL));
    }
    said.push(0);

    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc); // Fails harmlessly when already registered.
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(button_proc), lpszClassName: BUTTON_CLASS, ..wc });
        let mut family = null_mut();
        if GdipCreateFontFamilyFromName(w!("Segoe UI Variable Text"), null_mut(), &mut family) != Ok {
            GdipCreateFontFamilyFromName(w!("Segoe UI"), null_mut(), &mut family);
        }
        let dark = dark();
        let contrast = high_contrast();
        let now = Instant::now();
        let before = GetForegroundWindow();
        STATE.with(|s| {
            *s.borrow_mut() = Some(State {
                texts,
                decline: RectF::default(),
                allow: RectF::default(),
                view: RectF::default(),
                content: 0.0,
                scroll: 0.0,
                cut,
                family,
                dark,
                contrast,
                buttons: [HWND::default(); 2],
                pressed: None,
                scale: 1.0,
                before,
                shown: now,
                deadline: now + limit,
                lit: false,
                hover: 0,
                down: 0,
                yes: false,
            })
        });
        // Born 1x1 at the cursor so it gets that monitor's DPI, then sized and centred there.
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let made = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            CLASS,
            PCWSTR(said.as_ptr()),
            WS_POPUP,
            p.x,
            p.y,
            1,
            1,
            None,
            None,
            Some(inst),
            None,
        );
        if let windows::core::Result::Ok(h) = made {
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
            let dark_bar = BOOL::from(dark);
            let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark_bar as *const _ as _, 4);
            let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let buttons = [w!("Decline"), w!("Allow")].map(|name| {
                let style = WS_CHILD | WS_VISIBLE | WS_TABSTOP;
                let b =
                    CreateWindowExW(WINDOW_EX_STYLE(0), BUTTON_CLASS, name, style, 0, 0, 1, 1, Some(h), None, Some(inst), None);
                let b = b.unwrap_or_default();
                as_button(b, true);
                b
            });
            with(|st| {
                st.buttons = buttons;
                layout(h, st)
            });
            let _ = ShowWindow(h, SW_SHOW);
            let _ = SetForegroundWindow(h); // May be refused; the mouse still works.
            with(|st| {
                st.shown = Instant::now();
                st.deadline = st.shown + limit;
            });
            SetTimer(Some(h), 1, TICK_MS, None);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if com.is_ok() {
                CoUninitialize();
            }
        }
        let st = STATE.with(|s| s.borrow_mut().take());
        GdipDeleteFontFamily(family);
        st.is_some_and(|s| s.yes)
    }
}

/// Windows app mode: HKCU\...\Themes\Personalize AppsUseLightTheme == 0 means dark.
fn dark() -> bool {
    windows::core::link!("advapi32.dll" "system" fn RegGetValueW(key: isize, sub: PCWSTR, value: PCWSTR, flags: u32, kind: *mut u32, data: *mut core::ffi::c_void, len: *mut u32) -> u32);
    let (mut v, mut n) = (1u32, 4u32);
    let hkcu = 0x8000_0001u32 as i32 as isize;
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let r = unsafe { RegGetValueW(hkcu, key, w!("AppsUseLightTheme"), 0x10, null_mut(), &mut v as *mut u32 as _, &mut n) };
    r == 0 && v == 0
}

/// Windows high contrast is on: the window then takes the system's own colours.
fn high_contrast() -> bool {
    let mut hc = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    let got = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some(&mut hc as *mut _ as _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    got.is_ok() && hc.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Tells screen readers that `b` is a push button; its name is its window text. It has no default action, so
/// UI Automation's Invoke does nothing: only a real key press or click answers. `on: false` takes it away again.
unsafe fn as_button(b: HWND, on: bool) {
    let windows::core::Result::Ok(acc) =
        (unsafe { CoCreateInstance::<_, IAccPropServices>(&CLSID_AccPropServices, None, CLSCTX_INPROC_SERVER) })
    else {
        return;
    };
    let (client, role) = (OBJID_CLIENT.0 as u32, VARIANT::from(ROLE_SYSTEM_PUSHBUTTON as i32));
    let _ = match on {
        true => unsafe { acc.SetHwndProp(b, client, CHILDID_SELF, PROPID_ACC_ROLE, &role) },
        false => unsafe { acc.ClearHwndProps(b, client, CHILDID_SELF, &[PROPID_ACC_ROLE]) },
    };
}

unsafe fn font(family: *mut GpFontFamily, px: f32, bold: bool) -> *mut GpFont {
    let mut f = null_mut();
    let style = if bold { FontStyleBold } else { FontStyleRegular };
    unsafe { GdipCreateFont(family, px, style.0, UnitPixel, &mut f) };
    f
}

unsafe fn format(center: bool) -> *mut GpStringFormat {
    let mut f = null_mut();
    unsafe {
        GdipCreateStringFormat(StringFormatFlagsLineLimit.0, 0, &mut f);
        GdipSetStringFormatTrimming(f, StringTrimmingEllipsisWord);
        if center {
            GdipSetStringFormatAlign(f, StringAlignmentCenter);
            GdipSetStringFormatLineAlign(f, StringAlignmentCenter);
        }
    }
    f
}

/// Measures the text at the window's DPI, then sizes and centres the window on its monitor.
unsafe fn layout(h: HWND, st: &mut State) {
    unsafe {
        let s = GetDpiForWindow(h).max(96) as f32 / 96.0;
        st.scale = s;
        let (pad, inner) = (PAD * s, (WIDTH - 2.0 * PAD) * s);
        let dc = GetDC(Some(h));
        let mut g = null_mut();
        GdipCreateFromHDC(dc, &mut g);
        let fmt = format(false);
        let mut y = 0.0;
        for t in &mut st.texts {
            let f = font(st.family, t.px * s, t.bold);
            let (mut out, mut line) = (RectF::default(), 0.0);
            let room = RectF { X: 0.0, Y: 0.0, Width: inner, Height: 1e6 };
            GdipMeasureString(g, PCWSTR(t.s.as_ptr()), t.s.len() as i32, f, &room, fmt, &mut out, null_mut(), null_mut());
            GdipGetFontHeight(f, g, &mut line);
            GdipDeleteFont(f);
            y += t.gap * s;
            let height = out.Height.ceil();
            t.rect = RectF { X: pad, Y: y, Width: inner, Height: height };
            y += height;
        }
        GdipDeleteStringFormat(fmt);
        GdipDeleteGraphics(g);
        ReleaseDC(Some(h), dc);
        let (bw, bh) = (BUTTON.0 * s, BUTTON.1 * s);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
        let r = mi.rcWork;
        let (height, view) = fit(y, 2.0 * pad + 20.0 * s + bh, (r.bottom - r.top) as f32);
        st.view = RectF { X: pad, Y: pad, Width: inner, Height: view };
        st.content = y;
        st.scroll = scroll_to(st.scroll, 0.0, y, view);
        st.allow = RectF { X: pad + inner - bw, Y: height - pad - bh, Width: bw, Height: bh };
        st.decline = RectF { X: st.allow.X - 8.0 * s - bw, ..st.allow };
        for (b, r) in st.buttons.iter().zip([st.decline, st.allow]) {
            let _ =
                SetWindowPos(*b, None, r.X as i32, r.Y as i32, r.Width as i32, r.Height as i32, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        let (width, height) = ((WIDTH * s) as i32, height as i32);
        let (x, y) = (r.left + (r.right - r.left - width) / 2, r.top + (r.bottom - r.top - height) / 2);
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), x, y, width, height, SWP_NOACTIVATE);
    }
}

/// [background, text, soft text, neutral, neutral hover, accent, accent hover, text on accent]
fn colors(dark: bool, contrast: bool) -> [u32; 8] {
    if contrast {
        // COLORREF is 0x00BBGGRR; GDI+ wants 0xAARRGGBB.
        let sys = |i| {
            let c = unsafe { GetSysColor(i) };
            0xFF00_0000 | (c & 0xFF) << 16 | (c & 0xFF00) | (c >> 16 & 0xFF)
        };
        let (back, ink, face, mark, on_mark) =
            (sys(COLOR_WINDOW), sys(COLOR_WINDOWTEXT), sys(COLOR_BTNFACE), sys(COLOR_HIGHLIGHT), sys(COLOR_HIGHLIGHTTEXT));
        [back, ink, ink, face, face, mark, mark, on_mark]
    } else if dark {
        [0xFF2B2B2B, 0xFFFFFFFF, 0xFFBDBDBD, 0xFF3D3D3D, 0xFF4A4A4A, 0xFF4CC2FF, 0xFF6DCEFF, 0xFF000000]
    } else {
        [0xFFF9F9F9, 0xFF1B1B1B, 0xFF5F5F5F, 0xFFE3E3E3, 0xFFD6D6D6, 0xFF005FB8, 0xFF1A70C4, 0xFFFFFFFF]
    }
}

unsafe fn text(g: *mut GpGraphics, s: &[u16], f: *mut GpFont, r: &RectF, fmt: *mut GpStringFormat, color: u32) {
    let mut b = null_mut();
    unsafe {
        GdipCreateSolidFill(color, &mut b);
        GdipDrawString(g, PCWSTR(s.as_ptr()), s.len() as i32, f, r, fmt, b as _);
        GdipDeleteBrush(b as _);
    }
}

/// A rounded rectangle, filled with `color`, or with only its edge drawn `line` px wide when `line` is above 0.
unsafe fn rounded(g: *mut GpGraphics, r: &RectF, radius: f32, color: u32, line: f32) {
    let (mut p, d) = (null_mut(), radius * 2.0);
    unsafe {
        GdipCreatePath(FillModeAlternate, &mut p);
        GdipAddPathArc(p, r.X, r.Y, d, d, 180.0, 90.0);
        GdipAddPathArc(p, r.X + r.Width - d, r.Y, d, d, 270.0, 90.0);
        GdipAddPathArc(p, r.X + r.Width - d, r.Y + r.Height - d, d, d, 0.0, 90.0);
        GdipAddPathArc(p, r.X, r.Y + r.Height - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(p);
        if line > 0.0 {
            let mut pen = null_mut();
            GdipCreatePen1(color, line, UnitPixel, &mut pen);
            GdipDrawPath(g, pen, p);
            GdipDeletePen(pen);
        } else {
            let mut b = null_mut();
            GdipCreateSolidFill(color, &mut b);
            GdipFillPath(g, b as _, p);
            GdipDeleteBrush(b as _);
        }
        GdipDeletePath(p);
    }
}

unsafe fn paint(h: HWND, st: &State) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let mut rc = RECT::default();
        let _ = GetClientRect(h, &mut rc);
        let mem = CreateCompatibleDC(Some(dc));
        let bmp = CreateCompatibleBitmap(dc, rc.right, rc.bottom);
        let old = SelectObject(mem, bmp.into());
        let mut g = null_mut();
        GdipCreateFromHDC(mem, &mut g);
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetTextRenderingHint(g, TextRenderingHintClearTypeGridFit);
        let c = colors(st.dark, st.contrast);
        GdipGraphicsClear(g, c[0]);
        let (fmt, v) = (format(false), &st.view);
        GdipSetClipRectI(g, v.X as i32, v.Y as i32, v.Width.ceil() as i32, v.Height as i32, CombineModeReplace);
        for t in &st.texts {
            let r = RectF { Y: t.rect.Y + v.Y - st.scroll, ..t.rect };
            if r.Y + r.Height < v.Y || r.Y > v.Y + v.Height {
                continue;
            }
            let f = font(st.family, t.px * st.scale, t.bold);
            text(g, &t.s, f, &r, fmt, if t.soft { c[2] } else { c[1] });
            GdipDeleteFont(f);
        }
        GdipResetClip(g);
        if st.content > v.Height && v.Height > 0.0 {
            // A thin bar in the right margin shows there is more to read.
            let thumb = (v.Height * v.Height / st.content).max(20.0 * st.scale);
            let y = v.Y + (v.Height - thumb) * st.scroll / (st.content - v.Height);
            let bar = RectF { X: v.X + v.Width + 10.0 * st.scale, Y: y, Width: 4.0 * st.scale, Height: thumb };
            rounded(g, &bar, 2.0 * st.scale, (c[2] & 0x00FF_FFFF) | 0x8000_0000, 0.0);
        }
        if st.cut {
            GdipSetStringFormatLineAlign(fmt, StringAlignmentCenter);
            let f = font(st.family, 13.0 * st.scale, false);
            let r = RectF { X: v.X, Width: st.decline.X - v.X - 8.0 * st.scale, ..st.decline };
            text(g, &wide(NOT_ALL), f, &r, fmt, c[1]);
            GdipDeleteFont(f);
        }
        GdipDeleteStringFormat(fmt);
        // Dimmed until armed.
        let ink = |color: u32| if st.lit { color } else { (color & 0x00FF_FFFF) | 0x6600_0000 };
        let (fmt, f, s) = (format(true), font(st.family, 14.0 * st.scale, false), st.scale);
        let focus = focused(st);
        for (r, label, id, base, hover, fg) in
            [(&st.decline, "Decline", DECLINE, c[3], c[4], c[1]), (&st.allow, "Allow", ALLOW, c[5], c[6], c[7])]
        {
            rounded(g, r, 6.0 * s, ink(if st.lit && st.hover == id { hover } else { base }), 0.0);
            if st.contrast {
                rounded(g, r, 6.0 * s, c[1], 1.0 * s);
            }
            text(g, &wide(label), f, r, fmt, ink(fg));
            // The focus ring: in the text colour, 2 px outside the button, so it shows in every theme.
            if focus == id {
                let ring = RectF { X: r.X - 3.0 * s, Y: r.Y - 3.0 * s, Width: r.Width + 6.0 * s, Height: r.Height + 6.0 * s };
                rounded(g, &ring, 8.0 * s, c[1], 2.0 * s);
            }
        }
        GdipDeleteFont(f);
        GdipDeleteStringFormat(fmt);
        GdipDeleteGraphics(g);
        let _ = BitBlt(dc, 0, 0, rc.right, rc.bottom, Some(mem), 0, 0, SRCCOPY);
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        let _ = EndPaint(h, &ps);
    }
}

fn hit(st: &State, lp: LPARAM) -> u8 {
    let (x, y) = ((lp.0 & 0xFFFF) as i16 as f32, ((lp.0 >> 16) & 0xFFFF) as i16 as f32);
    let inside = |r: &RectF| x >= r.X && x < r.X + r.Width && y >= r.Y && y < r.Y + r.Height;
    if inside(&st.allow) {
        ALLOW
    } else if inside(&st.decline) {
        DECLINE
    } else {
        0
    }
}

/// Which button has the keyboard focus: DECLINE, ALLOW or 0.
fn focused(st: &State) -> u8 {
    let now = unsafe { GetFocus() };
    match st.buttons.iter().position(|b| !b.is_invalid() && *b == now) {
        Some(0) => DECLINE,
        Some(_) => ALLOW,
        None => 0,
    }
}

/// What a key does to the answer. Space or Enter press the focused button and Esc declines, each on its release,
/// and only when its press came after the window lit up: a key held down from before (it only repeats now) or the
/// press that opened the window never answers. `Some(yes)` closes the window.
fn answer(pressed: &mut Option<u16>, down: bool, vk: u16, repeat: bool, focus: u8) -> Option<bool> {
    let answers = [VK_SPACE.0, VK_RETURN.0, VK_ESCAPE.0].contains(&vk);
    match down {
        true if repeat => None,
        true => {
            *pressed = answers.then_some(vk);
            None
        }
        false if *pressed == Some(vk) => {
            *pressed = None;
            Some(vk != VK_ESCAPE.0 && focus == ALLOW)
        }
        false => None,
    }
}

/// Only input that came from a real mouse or keyboard counts. Posted, sent or injected input is dropped.
fn hardware() -> bool {
    let mut s = INPUT_MESSAGE_SOURCE::default();
    unsafe { GetCurrentInputMessageSource(&mut s) }.is_ok() && s.originId == IMO_HARDWARE
}

enum Next {
    Nothing,
    Redraw,
    Close,
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let input = (WM_MOUSEFIRST..=WM_MOUSELAST).contains(&m) || (WM_KEYFIRST..=WM_KEYLAST).contains(&m);
    if input && (!hardware() || with(|st| st.lit) != Some(true)) {
        return LRESULT(0);
    }
    let next = match m {
        WM_PAINT => {
            with(|st| unsafe { paint(h, st) });
            return LRESULT(0);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_DPICHANGED => {
            with(|st| unsafe { layout(h, st) });
            Next::Redraw
        }
        WM_TIMER => with(|st| {
            if !still_open(Instant::now(), st.deadline, unsafe { GetForegroundWindow() }, st.before, h) {
                Next::Close
            } else if !st.lit && st.shown.elapsed() >= ARM {
                st.lit = true;
                Next::Redraw
            } else {
                Next::Nothing
            }
        })
        .unwrap_or(Next::Close),
        WM_MOUSEMOVE => {
            let mut t =
                TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = unsafe { TrackMouseEvent(&mut t) };
            with(|st| {
                let was = std::mem::replace(&mut st.hover, 0);
                st.hover = hit(st, lp);
                if was != st.hover { Next::Redraw } else { Next::Nothing }
            })
            .unwrap_or(Next::Nothing)
        }
        WM_MOUSELEAVE => with(|st| {
            (st.hover, st.down) = (0, 0);
            Next::Redraw
        })
        .unwrap_or(Next::Nothing),
        WM_LBUTTONDOWN => {
            with(|st| st.down = hit(st, lp));
            Next::Nothing
        }
        WM_LBUTTONUP => with(|st| {
            let (down, up) = (std::mem::take(&mut st.down), hit(st, lp));
            st.yes = down == ALLOW
                && up == ALLOW
                && still_open(Instant::now(), st.deadline, unsafe { GetForegroundWindow() }, st.before, h);
            if down == up && up != 0 { Next::Close } else { Next::Nothing }
        })
        .unwrap_or(Next::Nothing),
        // The window itself never keeps the focus: Decline gets it first.
        WM_SETFOCUS => {
            if let Some(b) = with(|st| st.buttons[0]) {
                let _ = unsafe { SetFocus(Some(b)) };
            }
            return LRESULT(0);
        }
        WM_KEYDOWN | WM_KEYUP if [VK_SPACE, VK_RETURN, VK_ESCAPE].contains(&VIRTUAL_KEY(wp.0 as u16)) => with(|st| {
            let repeat = lp.0 & (1 << 30) != 0;
            let focus = focused(st);
            match answer(&mut st.pressed, m == WM_KEYDOWN, wp.0 as u16, repeat, focus) {
                Some(yes) => {
                    st.yes = yes && still_open(Instant::now(), st.deadline, unsafe { GetForegroundWindow() }, st.before, h);
                    Next::Close
                }
                None => Next::Nothing,
            }
        })
        .unwrap_or(Next::Nothing),
        // Two buttons: Tab, Shift+Tab and every arrow move to the other one.
        WM_KEYDOWN if [VK_TAB, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN].contains(&VIRTUAL_KEY(wp.0 as u16)) => {
            if let Some((b, other)) = with(|st| {
                st.pressed = None;
                (st.buttons, (focused(st) == DECLINE) as usize)
            }) {
                let _ = unsafe { SetFocus(Some(b[other])) };
            }
            Next::Redraw
        }
        WM_KEYDOWN | WM_MOUSEWHEEL => with(|st| {
            let line = 20.0 * st.scale;
            let page = (st.view.Height - line).max(line);
            let by = match (m, VIRTUAL_KEY(wp.0 as u16)) {
                (WM_MOUSEWHEEL, _) => -((wp.0 >> 16) as i16 as f32) / 120.0 * 3.0 * line,
                (_, VK_PRIOR) => -page,
                (_, VK_NEXT) => page,
                (_, VK_HOME) => f32::NEG_INFINITY,
                (_, VK_END) => f32::INFINITY,
                _ => 0.0,
            };
            let next = scroll_to(st.scroll, by, st.content, st.view.Height);
            let was = std::mem::replace(&mut st.scroll, next);
            if was != st.scroll { Next::Redraw } else { Next::Nothing }
        })
        .unwrap_or(Next::Nothing),
        WM_DESTROY => {
            unsafe { PostQuitMessage(0) };
            return LRESULT(0);
        }
        _ => return unsafe { DefWindowProcW(h, m, wp, lp) },
    };
    match next {
        Next::Nothing => {}
        Next::Redraw => {
            let _ = unsafe { InvalidateRect(Some(h), None, false) };
        }
        Next::Close => {
            let _ = unsafe { DestroyWindow(h) };
        }
    }
    LRESULT(0)
}

/// A button: the window draws it and takes its clicks (`HTTRANSPARENT`); its keys go through the window's own checks,
/// in this same message, so `hardware()` still sees where they came from.
unsafe extern "system" fn button_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let parent = unsafe { GetParent(h) }.unwrap_or_default();
    match m {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_KEYFIRST..=WM_KEYLAST => unsafe { proc(parent, m, wp, lp) },
        WM_SETFOCUS | WM_KILLFOCUS => {
            let _ = unsafe { InvalidateRect(Some(parent), None, false) };
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            unsafe { BeginPaint(h, &mut ps) };
            let _ = unsafe { EndPaint(h, &ps) };
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_DESTROY => {
            unsafe { as_button(h, false) };
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(h, m, wp, lp) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UX-001: Space or Enter press the focused button, Esc declines, each only by a press that began after the
    /// window lit up.
    #[test]
    fn keys_answer_only_by_a_fresh_press() {
        let key = |presses: &[(bool, VIRTUAL_KEY, bool)], focus| {
            let mut pressed = None;
            presses.iter().filter_map(|&(down, vk, repeat)| answer(&mut pressed, down, vk.0, repeat, focus)).next()
        };
        let tap = |vk| [(true, vk, false), (false, vk, false)];
        assert_eq!(key(&tap(VK_SPACE), ALLOW), Some(true));
        assert_eq!(key(&tap(VK_RETURN), ALLOW), Some(true));
        assert_eq!(key(&tap(VK_SPACE), DECLINE), Some(false));
        assert_eq!(key(&tap(VK_RETURN), DECLINE), Some(false));
        assert_eq!(key(&tap(VK_ESCAPE), ALLOW), Some(false), "Esc declines wherever the focus is");
        assert_eq!(key(&[(false, VK_RETURN, false)], ALLOW), None, "the Enter that opened it is let go: nothing");
        let held = [(true, VK_SPACE, true), (true, VK_SPACE, true), (false, VK_SPACE, false)];
        assert_eq!(key(&held, ALLOW), None, "held down from before: it only repeats, and its release answers nothing");
        assert_eq!(key(&[(true, VK_SPACE, false), (false, VK_RETURN, false)], ALLOW), None, "another key's release");
        assert_eq!(key(&tap(VK_TAB), ALLOW), None);
    }

    /// UX-001 on the real window: screen readers see the whole question and two named buttons, Decline has the
    /// focus, and neither UI Automation's Invoke nor injected keys answer. Saves a picture in Temp.
    #[test]
    fn screen_readers_see_the_question_and_no_program_can_say_yes() {
        use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED};
        use windows::Win32::UI::Accessibility::*;
        if crate::no_turn() {
            return;
        }
        let details = vec![("File", "D:/notes/old.txt".to_string())];
        let waiting =
            std::thread::spawn(move || ask_text("Delete old.txt?", &details, "You asked to delete it.", Duration::from_secs(8)));
        let h = (0..200)
            .find_map(|_| {
                std::thread::sleep(Duration::from_millis(10));
                unsafe { FindWindowW(CLASS, None) }.ok()
            })
            .expect("the approval window never appeared");
        std::thread::sleep(ARM + Duration::from_millis(300));
        let mut r = RECT::default();
        unsafe { GetWindowRect(h, &mut r) }.unwrap();
        let shot = crate::shot::take_window(h.0 as u64, [r.left, r.top, r.right, r.bottom], 0, true, &[]).unwrap();
        std::fs::write(std::env::temp_dir().join("sc-approval-window.png"), &shot.bytes).unwrap();
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let ui: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_ALL).unwrap();
            let window = ui.ElementFromHandle(h).unwrap();
            let name = String::from_utf16_lossy(&window.CurrentName().unwrap());
            assert!(
                name.contains("Delete old.txt?") && name.contains("D:/notes/old.txt") && name.contains("You asked"),
                "{name}"
            );
            let buttons = ui.CreatePropertyCondition(UIA_ControlTypePropertyId, &UIA_ButtonControlTypeId.0.into()).unwrap();
            let found = window.FindAll(TreeScope_Children, &buttons).unwrap();
            let names: Vec<_> = (0..found.Length().unwrap())
                .map(|i| String::from_utf16_lossy(&found.GetElement(i).unwrap().CurrentName().unwrap()))
                .collect();
            assert_eq!(names, ["Decline", "Allow"]);
            let mut gui = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
            let _ = GetGUIThreadInfo(GetWindowThreadProcessId(h, None), &mut gui);
            assert_eq!(
                gui.hwndFocus,
                FindWindowExW(Some(h), None, BUTTON_CLASS, w!("Decline")).unwrap(),
                "Decline has the first focus"
            );
            let allow = found.GetElement(1).unwrap();
            if let windows::core::Result::Ok(p) = allow.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId) {
                let _ = p.Invoke();
            }
            if let windows::core::Result::Ok(p) =
                allow.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(UIA_LegacyIAccessiblePatternId)
            {
                let _ = p.DoDefaultAction();
            }
            // Injected keys go only to our own window, and only while it is in front.
            if GetForegroundWindow() == h {
                let key = |vk: VIRTUAL_KEY, up| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: vk,
                            dwFlags: if up { KEYEVENTF_KEYUP } else { Default::default() },
                            ..Default::default()
                        },
                    },
                };
                let keys = [VK_TAB, VK_SPACE, VK_RETURN].map(|k| [key(k, false), key(k, true)]).concat();
                SendInput(&keys, size_of::<INPUT>() as i32);
            }
            std::thread::sleep(Duration::from_millis(300));
            // Closed already only as a no (another program took the front on this shared PC); Invoke never answers.
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        assert!(!waiting.join().unwrap(), "Invoke or injected keys said yes");
    }

    #[test]
    fn focus_moving_to_a_third_window_means_no() {
        let (before, me, other) = (HWND(1 as _), HWND(2 as _), HWND(3 as _));
        assert!(!moved_away(before, before, me));
        assert!(!moved_away(me, before, me));
        assert!(!moved_away(HWND::default(), before, me), "no foreground for a moment is not a move");
        assert!(moved_away(other, before, me));
    }

    #[test]
    fn a_yes_after_the_deadline_or_with_another_window_in_front_does_not_count() {
        let (before, me, other, now) = (HWND(1 as _), HWND(2 as _), HWND(3 as _), Instant::now());
        let later = now + Duration::from_secs(1);
        assert!(still_open(now, later, me, before, me));
        assert!(!still_open(later, later, me, before, me), "the deadline has passed");
        assert!(!still_open(now, later, other, before, me), "another window is in front");
    }

    #[test]
    fn never_taller_than_the_work_area_and_the_buttons_always_fit() {
        assert_eq!(fit(300.0, 100.0, 1000.0), (400.0, 300.0));
        assert_eq!(fit(5000.0, 100.0, 1040.0), (1040.0, 940.0));
        assert_eq!(fit(5000.0, 100.0, 80.0), (80.0, 0.0));
    }

    #[test]
    fn scrolling_stays_inside_the_text() {
        assert_eq!(scroll_to(0.0, -20.0, 1000.0, 400.0), 0.0);
        assert_eq!(scroll_to(0.0, 20.0, 1000.0, 400.0), 20.0);
        assert_eq!(scroll_to(590.0, 20.0, 1000.0, 400.0), 600.0);
        assert_eq!(scroll_to(10.0, f32::INFINITY, 1000.0, 400.0), 600.0);
        assert_eq!(scroll_to(10.0, f32::NEG_INFINITY, 1000.0, 400.0), 0.0);
        assert_eq!(scroll_to(0.0, 20.0, 300.0, 400.0), 0.0, "short text does not scroll");
    }

    #[test]
    fn says_when_not_everything_is_shown() {
        let d = |v: &str| vec![("Command", "echo".to_string()), ("Text", v.to_string())];
        assert!(!cut(&d("short")));
        // The shape core's `short` makes for a long context value.
        assert!(cut(&d(&format!("{}... (500 characters)", "x".repeat(120)))));
        assert!(!cut(&d("Length: 500 characters")));
        assert!(cut(&d(&"y".repeat(MAX_VALUE + 1))));
        let full: Vec<_> = (0..20).map(|i| ("File", format!("f{i}.txt"))).collect();
        assert!(cut(&full), "core keeps at most 20 context entries");
        assert!(!cut(&full[..19]));
    }
}
