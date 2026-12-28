//! Screenshots the person asks for (r25b, protocol `Capture`): any part of the screen, saved as a PNG in Pictures
//! and put on the clipboard. Taking the picture is `shot::capture`; this file names, saves and copies it.

use std::path::{Path, PathBuf};

/// A half or quarter of `screen` (left, top, right, bottom), by its plain name.
pub fn part(name: &str, screen: [i32; 4]) -> Option<[i32; 4]> {
    let [l, t, r, b] = screen;
    let (mx, my) = (l + (r - l) / 2, t + (b - t) / 2);
    let name = name.trim().to_lowercase();
    let name = name.strip_prefix("the ").unwrap_or(&name).trim_end_matches(" of the screen");
    Some(match name.trim_end_matches(" half").trim_end_matches(" quarter") {
        "left" => [l, t, mx, b],
        "right" => [mx, t, r, b],
        "top" | "upper" => [l, t, r, my],
        "bottom" | "lower" => [l, my, r, b],
        "top left" | "upper left" => [l, t, mx, my],
        "top right" | "upper right" => [mx, t, r, my],
        "bottom left" | "lower left" => [l, my, mx, b],
        "bottom right" | "lower right" => [mx, my, r, b],
        _ => return None,
    })
}

/// A safe file name for `name`: letters, digits, spaces, dashes and underscores only, at most 80 characters.
/// No usable name: "Screenshot <ms>".
pub fn file_name(name: Option<&str>, ms: u64) -> String {
    let clean: String = name
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let clean: String = clean.chars().take(80).collect();
    // "nul" or "com1" is a device, not a file (review of r25b, #6).
    let up = clean.to_uppercase();
    let device = matches!(up.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((up.starts_with("COM") || up.starts_with("LPT")) && up.len() == 4 && up.ends_with(|c: char| c.is_ascii_digit()));
    if clean.is_empty() {
        format!("Screenshot {ms}")
    } else if device {
        format!("Screenshot {clean}")
    } else {
        clean
    }
}

/// The monitor (left, top, right, bottom) holding `point`.
pub fn screen_of(monitors: &[[i32; 4]], point: [i32; 2]) -> Option<[i32; 4]> {
    monitors.iter().copied().find(|m| (m[0]..m[2]).contains(&point[0]) && (m[1]..m[3]).contains(&point[1]))
}

/// The part of `control` inside `window`; None when nothing of it is.
pub fn inside_part(control: [i32; 4], window: [i32; 4]) -> Option<[i32; 4]> {
    let r = [control[0].max(window[0]), control[1].max(window[1]), control[2].min(window[2]), control[3].min(window[3])];
    (r[0] < r[2] && r[1] < r[3]).then_some(r)
}

/// Writes `png` as `<file>.png` in `dir`, never over an older file ("name 2.png" then). Returns the path.
pub fn save(dir: &Path, file: &str, png: &[u8]) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("I could not make the Pictures folder: {e}"))?;
    // `create_new`: a file made in between is never written over.
    let fail = |e: std::io::Error| format!("I could not save the screenshot: {e}");
    for n in 1..1000 {
        let path = dir.join(if n == 1 { format!("{file}.png") } else { format!("{file} {n}.png") });
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => return std::io::Write::write_all(&mut f, png).map(|_| path).map_err(fail),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(fail(e)),
        }
    }
    Err("too many screenshots have that name".into())
}

/// A device-independent bitmap (CF_DIB) of `bgr` rows (top row first, `w * 3` bytes each): a 40-byte header, then
/// the rows bottom first, each padded to 4 bytes.
pub fn dib(bgr: &[u8], w: u32, h: u32) -> Vec<u8> {
    let stride = (w * 3).next_multiple_of(4) as usize;
    let mut out = Vec::with_capacity(40 + stride * h as usize);
    for v in [40u32, w, h] {
        out.extend(v.to_le_bytes());
    }
    out.extend(1u16.to_le_bytes()); // planes
    out.extend(24u16.to_le_bytes()); // bits per pixel
    out.extend(0u32.to_le_bytes()); // no compression
    out.extend((stride as u32 * h).to_le_bytes());
    out.extend([0u8; 16]); // resolution and palette: none
    for row in bgr.chunks_exact(w as usize * 3).rev() {
        out.extend(row);
        out.resize(out.len() + stride - row.len(), 0);
    }
    out
}

/// Where screenshots go: Pictures\Space Command in the person's folder.
#[cfg(windows)]
pub fn pictures() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Pictures").join("Space Command")
}

/// Puts a CF_DIB picture on the clipboard, in place of what was there: the person asked for it.
#[cfg(windows)]
pub fn to_clipboard(dib: &[u8]) -> Result<(), String> {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    const CF_DIB: u32 = 8;
    let no = || "I saved it, but could not put it on the clipboard".to_string();
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, dib.len()).map_err(|_| no())?;
        let p = GlobalLock(mem) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err(no());
        }
        std::ptr::copy_nonoverlapping(dib.as_ptr(), p, dib.len());
        let _ = GlobalUnlock(mem);
        // Another program may hold the clipboard for a moment.
        let mut open = false;
        for _ in 0..20 {
            open = OpenClipboard(None).is_ok();
            if open {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if !open {
            let _ = GlobalFree(Some(mem));
            return Err(no());
        }
        let placed = EmptyClipboard().is_ok() && SetClipboardData(CF_DIB, Some(HANDLE(mem.0))).is_ok();
        let _ = CloseClipboard();
        if !placed {
            let _ = GlobalFree(Some(mem));
            return Err(no());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_and_quarters_of_the_screen() {
        let s = [0, 0, 1920, 1080];
        assert_eq!(part("right half", s), Some([960, 0, 1920, 1080]));
        assert_eq!(part("the left half of the screen", s), Some([0, 0, 960, 1080]));
        assert_eq!(part("top", s), Some([0, 0, 1920, 540]));
        assert_eq!(part("bottom half", s), Some([0, 540, 1920, 1080]));
        assert_eq!(part("Top Left", s), Some([0, 0, 960, 540]));
        assert_eq!(part("bottom right quarter", [-1920, 0, 0, 1080]), Some([-960, 540, 0, 1080]));
        assert_eq!(part("middle", s), None);
    }

    #[test]
    fn a_screenshot_name_is_a_safe_file_name() {
        assert_eq!(file_name(Some("YouTube: top video?"), 5), "YouTube top video");
        assert_eq!(file_name(Some(r"..\..\Windows\evil"), 5), "Windows evil");
        assert_eq!(file_name(Some("  "), 5), "Screenshot 5");
        assert_eq!(file_name(None, 7), "Screenshot 7");
        assert_eq!(file_name(Some(&"a".repeat(200)), 7).len(), 80);
        // Review of r25b, #6: device names are no files.
        assert_eq!(file_name(Some("nul"), 5), "Screenshot nul");
        assert_eq!(file_name(Some("Com1"), 5), "Screenshot Com1");
        assert_eq!(file_name(Some("Lpt9 notes"), 5), "Lpt9 notes");
    }

    /// Review of r25b: "the right half" is of the monitor the window in front is on.
    #[test]
    fn a_part_is_of_the_monitor_the_window_is_on() {
        let (left, right) = ([-1920, 0, 0, 1080], [0, 0, 2560, 1440]);
        assert_eq!(screen_of(&[right, left], [-500, 300]), Some(left));
        assert_eq!(screen_of(&[right, left], [100, 100]), Some(right));
        assert_eq!(screen_of(&[right, left], [9000, 100]), None);
    }

    /// Review of r25b, #2: only the part of a control inside its window.
    #[test]
    fn the_inside_part_of_a_control() {
        assert_eq!(inside_part([10, -40, 110, 60], [0, 0, 500, 400]), Some([10, 0, 110, 60]));
        assert_eq!(inside_part([450, 10, 600, 50], [0, 0, 500, 400]), Some([450, 10, 500, 50]));
        assert_eq!(inside_part([10, -90, 110, -10], [0, 0, 500, 400]), None, "out of sight");
    }

    #[test]
    fn a_name_in_use_gets_a_number() {
        let dir = std::env::temp_dir().join(format!("sc-capture-save-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(save(&dir, "x", b"1").unwrap(), dir.join("x.png"));
        assert_eq!(save(&dir, "x", b"2").unwrap(), dir.join("x 2.png"));
        assert_eq!(std::fs::read(dir.join("x.png")).unwrap(), b"1", "never over an older file");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_clipboard_bitmap_is_bottom_up_and_padded() {
        // 2x2: top row red, blue; bottom row green, white (blue, green, red order).
        let bgr = [0, 0, 255, 255, 0, 0, 0, 255, 0, 255, 255, 255];
        let d = dib(&bgr, 2, 2);
        assert_eq!(u32::from_le_bytes(d[0..4].try_into().unwrap()), 40);
        assert_eq!(i32::from_le_bytes(d[8..12].try_into().unwrap()), 2, "positive height: bottom row first");
        assert_eq!(u16::from_le_bytes(d[14..16].try_into().unwrap()), 24);
        assert_eq!(d.len(), 40 + 8 * 2, "each 6-byte row padded to 8");
        assert_eq!(&d[40..46], &bgr[6..12], "the bottom row comes first");
        assert_eq!(&d[48..54], &bgr[0..6]);
    }
}
