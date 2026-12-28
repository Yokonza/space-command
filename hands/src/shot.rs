//! Pictures of the screen (protocol `Shot`). Our own windows are excluded by App (WDA_EXCLUDEFROMCAPTURE).

use sc_core::protocol::Area;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, RPC_E_CHANGED_MODE};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::StructuredStorage::PROPBAG2;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, STREAM_SEEK_END, STREAM_SEEK_SET};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_R4};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PWSTR, w};

pub struct Shot {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
    /// Exact screen rectangle pictured, left, top, right, bottom (see `to_screen`).
    pub source: [i32; 4],
}

fn clip(r: [i32; 4]) -> Option<[i32; 4]> {
    let (x, y) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN)) };
    let (cx, cy) = unsafe { (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) };
    let c = [r[0].max(x), r[1].max(y), r[2].min(x + cx), r[3].min(y + cy)];
    (c[2] > c[0] && c[3] > c[1]).then_some(c)
}

unsafe extern "system" fn add_monitor(_: HMONITOR, _: HDC, r: *mut RECT, list: LPARAM) -> BOOL {
    let (r, list) = unsafe { (&*r, &mut *(list.0 as *mut Vec<[i32; 4]>)) };
    list.push([r.left, r.top, r.right, r.bottom]);
    true.into()
}

/// Every monitor's screen pixels, in Windows' order. A picture is valid only while this stays the same.
pub fn monitors() -> Vec<[i32; 4]> {
    let mut list: Vec<[i32; 4]> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add_monitor), LPARAM(&mut list as *mut _ as isize)) };
    list
}

/// Screen pixels (left, top, right, bottom) of an area, or why it cannot be pictured.
/// Monitor 0 is the primary one, the rest follow in Windows' order.
pub fn area_rect(area: &Area) -> Result<[i32; 4], String> {
    match *area {
        Area::Screen { monitor } => {
            let mut list = monitors();
            // The primary monitor always has its top-left corner at (0, 0).
            list.sort_by_key(|r| (r[0], r[1]) != (0, 0));
            list.get(monitor as usize).copied().ok_or_else(|| format!("there is no monitor {monitor}"))
        }
        Area::Window(h) => {
            let hwnd = HWND(h as _);
            if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
                return Err("that window is gone".into());
            }
            let mut r = RECT::default();
            let dwm = unsafe {
                DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32)
            };
            if dwm.is_err() {
                unsafe { GetWindowRect(hwnd, &mut r) }.map_err(|_| "cannot find where that window is")?;
            }
            clip([r.left, r.top, r.right, r.bottom]).ok_or_else(|| "that window is not on the screen".into())
        }
        Area::Region(r) => {
            if r[2] <= r[0] || r[3] <= r[1] {
                return Err("the region is empty".into());
            }
            clip(r).ok_or_else(|| "the region is not on the screen".into())
        }
    }
}

/// Picture size: longest side at most `max_side` (0 = full size), each side rounded on its own.
fn picture_size(w: u32, h: u32, max_side: u32) -> (u32, u32) {
    let long = w.max(h);
    if max_side == 0 || long <= max_side {
        return (w, h);
    }
    let side = |v: u32| ((v as u64 * max_side as u64 * 2 + long as u64) / (2 * long as u64)).max(1) as u32;
    (side(w), side(h))
}

thread_local! {
    static WIC: Result<IWICImagingFactory, String> = unsafe {
        let hr = crate::com();
        if hr.is_err() && hr != RPC_E_CHANGED_MODE {
            Err(format!("picture setup failed: {}", hr.message()))
        } else {
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).map_err(|e| format!("picture setup failed: {}", e.message()))
        }
    };
}

/// Does another program's window cover part of `rect` above `window`? Hidden-from-capture windows
/// (ours) and the window's own popups do not count.
pub fn covered(window: u64, rect: [i32; 4]) -> bool {
    use windows::Win32::Graphics::Dwm::DWMWA_CLOAKED;
    let process = crate::reader::window_process(window);
    let mut h = HWND(window as *mut _);
    unsafe {
        while let Ok(above) = GetWindow(h, GW_HWNDPREV) {
            h = above;
            let (mut cloaked, mut affinity, mut r) = (0u32, 0u32, RECT::default());
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
            let _ = GetWindowDisplayAffinity(h, &mut affinity);
            if !IsWindowVisible(h).as_bool()
                || IsIconic(h).as_bool()
                || cloaked != 0
                || affinity == WDA_EXCLUDEFROMCAPTURE.0
                || crate::reader::window_process(h.0 as u64) == process
                || GetWindowRect(h, &mut r).is_err()
            {
                continue;
            }
            if r.left < rect[2] && r.right > rect[0] && r.top < rect[3] && r.bottom > rect[1] {
                return true;
            }
        }
    }
    false
}

/// Copies the screen pixels of `rect` into a WIC bitmap (24-bit BGR), `grey` rectangles filled flat grey.
/// With `window`, the window draws itself (PrintWindow), so a window covering it never shows.
unsafe fn grab(
    f: &IWICImagingFactory,
    rect: [i32; 4],
    grey: &[[i32; 4]],
    window: Option<u64>,
) -> windows::core::Result<IWICBitmap> {
    // PrintWindow draws the whole window from its outer corner, borders included.
    let mut outer = RECT { left: rect[0], top: rect[1], right: rect[2], bottom: rect[3] };
    if let Some(w) = window {
        unsafe { GetWindowRect(HWND(w as *mut _), &mut outer)? };
    }
    let (w, h) = (outer.right - outer.left, outer.bottom - outer.top);
    let stride = (w as u32 * 3 + 3) & !3;
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 24,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let mut bits = std::ptr::null_mut();
        let out = CreateDIBSection(Some(mem), &info, DIB_RGB_COLORS, &mut bits, None, 0).and_then(|bmp| {
            let old = SelectObject(mem, bmp.into());
            let drawn = match window {
                Some(win) => {
                    use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
                    // PW_RENDERFULLCONTENT (also windows drawn by the GPU) draws nothing into a
                    // 24-bit picture, so it draws into a screen-like one first.
                    let (dc, bmp) = (CreateCompatibleDC(Some(screen)), CreateCompatibleBitmap(screen, w, h));
                    let old = SelectObject(dc, bmp.into());
                    let r = match PrintWindow(HWND(win as *mut _), dc, PRINT_WINDOW_FLAGS(2)).as_bool() {
                        true => BitBlt(mem, 0, 0, w, h, Some(dc), 0, 0, SRCCOPY),
                        false => Err(windows::core::Error::from_thread()),
                    };
                    SelectObject(dc, old);
                    let _ = DeleteObject(bmp.into());
                    let _ = DeleteDC(dc);
                    r
                }
                None => BitBlt(mem, 0, 0, w, h, Some(screen), rect[0], rect[1], SRCCOPY),
            };
            let r = drawn.and_then(|_| {
                let _ = GdiFlush();
                let px = std::slice::from_raw_parts_mut(bits as *mut u8, (stride * h as u32) as usize);
                if window.is_none() {
                    for g in grey {
                        let (l, r) = ((g[0] - rect[0]).clamp(0, w) as usize, (g[2] - rect[0]).clamp(0, w) as usize);
                        for y in (g[1] - rect[1]).clamp(0, h)..(g[3] - rect[1]).clamp(0, h) {
                            let row = y as usize * stride as usize;
                            px[row + l * 3..row + r * 3].fill(0x80);
                        }
                    }
                }
                // Only the part of the window inside `rect`.
                let (dx, dy) = ((rect[0] - outer.left) as usize, (rect[1] - outer.top) as usize);
                let (cw, ch) = ((rect[2] - rect[0]) as u32, (rect[3] - rect[1]) as u32);
                let start = dy * stride as usize + dx * 3;
                f.CreateBitmapFromMemory(cw, ch, &GUID_WICPixelFormat24bppBGR, stride, &px[start..])
            });
            SelectObject(mem, old);
            let _ = DeleteObject(bmp.into());
            r
        });
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        out
    }
}

unsafe fn encode(f: &IWICImagingFactory, src: &IWICBitmapSource, w: u32, h: u32, png: bool) -> windows::core::Result<Vec<u8>> {
    unsafe {
        let stream = SHCreateMemStream(None).ok_or_else(windows::core::Error::from_thread)?;
        let enc = f.CreateEncoder(if png { &GUID_ContainerFormatPng } else { &GUID_ContainerFormatJpeg }, std::ptr::null())?;
        enc.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let (mut frame, mut bag) = (None, None);
        enc.CreateNewFrame(&mut frame, &mut bag)?;
        let (frame, bag) = (frame.unwrap(), bag.unwrap());
        if !png {
            let opt = PROPBAG2 { pstrName: PWSTR(w!("ImageQuality").0 as _), ..Default::default() };
            let inner = VARIANT_0_0 { vt: VT_R4, Anonymous: VARIANT_0_0_0 { fltVal: 0.85 }, ..Default::default() };
            let q = VARIANT { Anonymous: VARIANT_0 { Anonymous: std::mem::ManuallyDrop::new(inner) } };
            bag.Write(1, &opt, &q)?;
        }
        frame.Initialize(&bag)?;
        frame.SetSize(w, h)?;
        let mut fmt = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut fmt)?;
        frame.WriteSource(src, std::ptr::null())?;
        frame.Commit()?;
        enc.Commit()?;
        let mut len = 0u64;
        stream.Seek(0, STREAM_SEEK_END, Some(&mut len))?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut out = vec![0u8; len as usize];
        stream.Read(out.as_mut_ptr() as _, len as u32, None).ok()?;
        Ok(out)
    }
}

/// The window property that says which part of a window of ours shows (the overlay is mostly see-through).
pub const SHOWS: windows::core::PCWSTR = w!("SpaceCommand.Shows");

/// Screen rectangle packed into a window property: four 16-bit numbers. An empty one ([-1; 4]) means nothing shows.
pub fn pack(r: [i32; 4]) -> isize {
    r.iter().fold(0u64, |a, &v| (a << 16) | (v as i16 as u16 as u64)) as isize
}
pub fn unpack(p: isize) -> [i32; 4] {
    let p = p as u64;
    [48, 32, 16, 0].map(|s| (p >> s) as u16 as i16 as i32)
}

/// App's windows that may show in recordings (setting `privacy.show_in_capture`): Hands still leaves
/// them out of its own pictures, as grey. A window marked with `SHOWS` gives the part that shows.
pub fn own_rects(app: u32) -> Vec<[i32; 4]> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
        all.into_iter()
            .filter(|&h| {
                let mut affinity = 0u32;
                let _ = GetWindowDisplayAffinity(h, &mut affinity);
                app != 0
                    && crate::reader::window_process(h.0 as u64) == app
                    && IsWindowVisible(h).as_bool()
                    && !IsIconic(h).as_bool()
                    && affinity != WDA_EXCLUDEFROMCAPTURE.0
            })
            .filter_map(|h| {
                let shows = GetPropW(h, SHOWS);
                if !shows.0.is_null() {
                    return Some(unpack(shows.0 as isize)).filter(|r| r[2] > r[0] && r[3] > r[1]);
                }
                let mut r = RECT::default();
                GetWindowRect(h, &mut r).ok().map(|_| [r.left, r.top, r.right, r.bottom])
            })
            .collect()
    }
}

/// Takes a picture of `rect` (screen pixels). `png`: lossless and never scaled (`max_side` ignored).
/// Otherwise JPEG, scaled so its longest side is at most `max_side` (0 = full size).
/// `grey`: screen rectangles filled flat grey (0x80) first, such as blocked programs and password windows.
pub fn take(rect: [i32; 4], max_side: u32, png: bool, grey: &[[i32; 4]]) -> Result<Shot, String> {
    take_from(rect, max_side, png, grey, None)
}

/// A picture of `rect`, the part of `window` on the screen. When another program's window covers
/// part of it, the window draws itself instead, so the covering window never shows (review 2).
pub fn take_window(window: u64, rect: [i32; 4], max_side: u32, png: bool, grey: &[[i32; 4]]) -> Result<Shot, String> {
    take_from(rect, max_side, png, grey, covered(window, rect).then_some(window))
}

fn take_from(rect: [i32; 4], max_side: u32, png: bool, grey: &[[i32; 4]], window: Option<u64>) -> Result<Shot, String> {
    if rect[2] <= rect[0] || rect[3] <= rect[1] {
        return Err("the area is empty".into());
    }
    let (sw, sh) = ((rect[2] - rect[0]) as u32, (rect[3] - rect[1]) as u32);
    let (width, height) = picture_size(sw, sh, if png { 0 } else { max_side });
    WIC.with(|f| {
        let f = f.as_ref().map_err(Clone::clone)?;
        let bytes = unsafe {
            grab(f, rect, grey, window).and_then(|bmp| {
                let src: IWICBitmapSource = if (width, height) == (sw, sh) {
                    bmp.into()
                } else {
                    let s = f.CreateBitmapScaler()?;
                    s.Initialize(&bmp, width, height, WICBitmapInterpolationModeFant)?;
                    s.into()
                };
                encode(f, &src, width, height, png)
            })
        }
        .map_err(|e| format!("picture failed: {}", e.message()))?;
        Ok(Shot { bytes, mime: if png { "image/png" } else { "image/jpeg" }, width, height, source: rect })
    })
}

/// Every monitor together, screen pixels (left, top, right, bottom).
pub fn virtual_screen() -> [i32; 4] {
    let (x, y) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN)) };
    let (cx, cy) = unsafe { (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) };
    [x, y, x + cx, y + cy]
}

/// A full-size picture of `rect` for a screenshot (r25b): the PNG, and the same pixels as rows of blue, green, red
/// (top row first, `width * 3` bytes each) for the clipboard. With `window`, drawn as `take_window` draws it.
pub fn capture(rect: [i32; 4], grey: &[[i32; 4]], window: Option<u64>) -> Result<(Vec<u8>, Vec<u8>, u32, u32), String> {
    if rect[2] <= rect[0] || rect[3] <= rect[1] {
        return Err("the area is empty".into());
    }
    // Drawn by the window itself, only its own part can be (review of r25b, #2: a part sticking out panicked).
    let rect = match window {
        Some(win) => crate::capture::inside_part(rect, area_rect(&Area::Window(win))?).ok_or("that part is not in the window")?,
        None => rect,
    };
    let (w, h) = ((rect[2] - rect[0]) as u32, (rect[3] - rect[1]) as u32);
    let mut bgr = vec![0u8; (w * h * 3) as usize];
    let drawn = window.filter(|&win| covered(win, rect));
    WIC.with(|f| {
        let f = f.as_ref().map_err(Clone::clone)?;
        unsafe {
            grab(f, rect, grey, drawn).and_then(|b| {
                b.CopyPixels(std::ptr::null(), w * 3, &mut bgr)?;
                encode(f, &b.into(), w, h, true)
            })
        }
        .map(|png| (png, bgr, w, h))
        .map_err(|e| format!("picture failed: {}", e.message()))
    })
}

/// Grey pixels (one byte each, rows of `width`) of `rect`, the part of `window` on the screen, for OCR.
/// Drawn like `take_window`, so a window covering it never shows.
pub fn grey_window(window: u64, rect: [i32; 4]) -> Result<(Vec<u8>, u32, u32), String> {
    if rect[2] <= rect[0] || rect[3] <= rect[1] {
        return Err("the area is empty".into());
    }
    let (w, h) = ((rect[2] - rect[0]) as u32, (rect[3] - rect[1]) as u32);
    let mut bgr = vec![0u8; (w * h * 3) as usize];
    WIC.with(|f| {
        let f = f.as_ref().map_err(Clone::clone)?;
        unsafe {
            grab(f, rect, &[], covered(window, rect).then_some(window))
                .and_then(|b| b.CopyPixels(std::ptr::null(), w * 3, &mut bgr))
        }
        .map_err(|e| format!("picture failed: {}", e.message()))
    })?;
    // Luma from blue, green, red.
    let grey =
        bgr.as_chunks::<3>().0.iter().map(|p| ((p[0] as u32 * 29 + p[1] as u32 * 150 + p[2] as u32 * 77) >> 8) as u8).collect();
    Ok((grey, w, h))
}

/// The screen pixel under the centre of picture pixel (x, y) of a `size` picture of `source`.
/// Each axis on its own: left + floor((x + 0.5) * source_width / width), in exact integer math.
pub fn to_screen(source: [i32; 4], size: [u32; 2], x: i32, y: i32) -> [i32; 2] {
    let f = |lo: i32, hi: i32, n: u32, v: i32| lo + ((2 * v as i64 + 1) * (hi - lo) as i64).div_euclid(2 * n as i64) as i32;
    [f(source[0], source[2], size[0], x), f(source[1], source[3], size[1], y)]
}

/// Standard base64 with padding, no line breaks.
pub fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

/// Raw pixels of a small screen area, to see whether something changed. None if Windows refuses.
pub fn pixels(rect: [i32; 4]) -> Option<Vec<u8>> {
    use windows::Win32::Graphics::Gdi::*;
    let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
    if w <= 0 || h <= 0 {
        return None;
    }
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bmp.into());
        let copied = BitBlt(dc, 0, 0, w, h, Some(screen), rect[0], rect[1], SRCCOPY).is_ok();
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut out = vec![0u8; (w * h * 4) as usize];
        SelectObject(dc, old);
        let rows = GetDIBits(dc, bmp, 0, h as u32, Some(out.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        (copied && rows == h).then_some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_rfc4648() {
        for (i, o) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(i.as_bytes()), o);
        }
    }

    #[test]
    fn every_picture_pixel_maps_inside_and_back() {
        // Physical monitor sizes at 100, 125, 150, 200 and 250 percent, plus odd ones.
        let sizes = [(1920, 1080), (2400, 1350), (2880, 1620), (3840, 2160), (4800, 2700), (1080, 1920), (1001, 999), (3, 1000)];
        let corners = [(0, 0), (-1920, 0), (-2560, -200), (1920, -200), (-4800, 300)];
        for (w, h) in sizes {
            for max in [1440, 1280, 768, 0] {
                let (pw, ph) = picture_size(w, h, max);
                assert!(pw <= w && ph <= h && pw > 0 && ph > 0 && (max == 0 || pw.max(ph) <= max), "{w}x{h} max {max}");
                for (l, t) in corners {
                    check([l, t, l + w as i32, t + h as i32], [pw, ph]);
                }
            }
        }
    }

    /// Every picture pixel centre lands inside the source, in order, edges near the edges,
    /// and the centre of that screen pixel maps back to the same picture pixel.
    fn check(src: [i32; 4], size: [u32; 2]) {
        for a in 0..2 {
            let (lo, hi, n) = (src[a], src[a + 2], size[a] as i32);
            let step = (hi - lo) as f64 / n as f64;
            let mut last = lo - 1;
            for p in 0..n {
                let sp = to_screen(src, size, p, p)[a];
                assert!(sp >= lo && sp < hi && sp > last, "{src:?} {size:?} pixel {p}");
                let back = ((sp - lo) as f64 + 0.5) * n as f64 / (hi - lo) as f64;
                assert_eq!(back.floor() as i32, p, "{src:?} {size:?} pixel {p}");
                last = sp;
            }
            assert!(to_screen(src, size, 0, 0)[a] - lo <= step as i32);
            assert!(hi - 1 - to_screen(src, size, n - 1, n - 1)[a] <= step as i32);
        }
    }
}
