//! Text read from a window's picture with Windows' own OCR (Windows.Media.Ocr: local, nothing downloaded).
//! A fallback for windows whose controls have few or no names: canvas apps, remote desktops, PDFs, games.

use crate::reader::{Area, Control, program_of, window_class, window_process, window_title};
use sc_core::step::{Kind, Seen};
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

/// What an item read from a picture says in its `value`, so nobody takes it for a real control.
pub const MARK: &str = "read from a picture";

/// One piece of text and its screen box: left, top, right, bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub text: String,
    pub area: [i32; 4],
}

/// With fewer named controls than this, the window is read from its picture too.
const THIN: usize = 5;

/// Too few named controls to act on by name.
pub fn thin(controls: &[Control]) -> bool {
    controls.iter().filter(|c| !c.seen.name.trim().is_empty()).count() < THIN
}

/// The window's inside (no title bar or frame) in screen pixels.
pub fn client(window: u64) -> [i32; 4] {
    let (mut r, mut p) = (RECT::default(), POINT::default());
    unsafe {
        let _ = GetClientRect(HWND(window as *mut _), &mut r);
        let _ = ClientToScreen(HWND(window as *mut _), &mut p);
    }
    [p.x, p.y, p.x + r.right, p.y + r.bottom]
}

thread_local! {
    static ENGINE: Result<OcrEngine, String> =
        OcrEngine::TryCreateFromUserProfileLanguages().map_err(|_| "Windows has no OCR language installed".into());
}

/// The texts in `rect` (screen pixels) of `window`'s picture.
pub fn read(window: u64, rect: [i32; 4]) -> Result<Vec<Text>, String> {
    let (grey, w, h) = crate::shot::grey_window(window, rect)?;
    let lines = ENGINE.with(|e| {
        let engine = e.as_ref().map_err(Clone::clone)?;
        let words = || -> windows::core::Result<Vec<Vec<Text>>> {
            let data = DataWriter::new()?;
            data.WriteBytes(&grey)?;
            let bitmap =
                SoftwareBitmap::CreateCopyFromBuffer(&data.DetachBuffer()?, BitmapPixelFormat::Gray8, w as i32, h as i32)?;
            let result = engine.RecognizeAsync(&bitmap)?.join()?;
            // Boxes come in the picture turned until its text is level (Windows may see a slant in a sparse
            // picture), so each box's middle is turned back around the picture's middle.
            let angle = result.TextAngle().and_then(|a| a.Value()).unwrap_or(0.0).to_radians() as f32;
            let ((sin, cos), (cx, cy)) = (angle.sin_cos(), (w as f32 / 2.0, h as f32 / 2.0));
            let lines = result.Lines()?;
            (0..lines.Size()?)
                .map(|i| {
                    let words = lines.GetAt(i)?.Words()?;
                    (0..words.Size()?)
                        .map(|j| {
                            let word = words.GetAt(j)?;
                            let b = word.BoundingRect()?;
                            let (mx, my) = (b.X + b.Width / 2.0 - cx, b.Y + b.Height / 2.0 - cy);
                            let (x, y) = (cx + mx * cos - my * sin, cy + mx * sin + my * cos);
                            let (l, t) = ((x - b.Width / 2.0).floor() as i32, (y - b.Height / 2.0).floor() as i32);
                            let (r, b) = ((x + b.Width / 2.0).ceil() as i32, (y + b.Height / 2.0).ceil() as i32);
                            let area = [rect[0] + l, rect[1] + t, rect[0] + r, rect[1] + b];
                            Ok(Text { text: String::from_utf16_lossy(&word.Text()?), area })
                        })
                        .collect()
                })
                .collect()
        };
        words().map_err(|e| format!("reading the picture failed: {}", e.message()))
    })?;
    Ok(reading_order(lines.iter().flat_map(|l| group(l)).collect()))
}

/// Top to bottom, and left to right within a row: texts whose middles are within half a text's height.
pub fn reading_order(mut texts: Vec<Text>) -> Vec<Text> {
    let mid = |t: &Text| t.area[1] + t.area[3];
    texts.sort_by_key(mid);
    let mut out: Vec<Text> = vec![];
    let mut row = 0;
    for t in texts {
        let starts = out.get(row).is_none_or(|r: &Text| mid(&t) - mid(r) > r.area[3] - r.area[1]);
        if starts {
            row = out.len();
        }
        let at = row + out[row..].iter().take_while(|o| o.area[0] <= t.area[0]).count();
        out.insert(at, t);
    }
    out
}

/// Words of one line, joined into texts. A gap wider than the line is tall starts a new text:
/// two buttons side by side are two things to click, not one.
pub fn group(line: &[Text]) -> Vec<Text> {
    let tall = line.iter().map(|w| w.area[3] - w.area[1]).max().unwrap_or(0);
    let mut out: Vec<Text> = vec![];
    for w in line {
        match out.last_mut() {
            Some(t) if w.area[0] - t.area[2] <= tall => {
                t.text = format!("{} {}", t.text, w.text);
                t.area = [t.area[0].min(w.area[0]), t.area[1].min(w.area[1]), t.area[2].max(w.area[2]), t.area[3].max(w.area[3])];
            }
            _ => out.push(w.clone()),
        }
    }
    out
}

/// Texts as controls of `window`, leaving out text that a named control in `read` already covers.
pub fn controls(window: u64, texts: Vec<Text>, read: &[Control]) -> Vec<Control> {
    let named = |p: [i32; 2]| {
        read.iter().any(|c| {
            let a = c.area;
            // The window itself or a pane filling it says nothing about this text.
            let small = (a.right - a.left) * (a.bottom - a.top) < 200 * 200;
            small && !c.seen.name.trim().is_empty() && (a.left..a.right).contains(&p[0]) && (a.top..a.bottom).contains(&p[1])
        })
    };
    let process = window_process(window);
    let (program, administrator) = program_of(process);
    let (title, class) = (window_title(window), window_class(window));
    texts
        .into_iter()
        .filter(|t| !named([(t.area[0] + t.area[2]) / 2, (t.area[1] + t.area[3]) / 2]))
        .map(|t| Control {
            seen: Seen {
                program: program.clone(),
                process,
                window,
                window_title: title.clone(),
                window_class: class.clone(),
                kind: Kind::Other,
                name: t.text,
                automation_id: String::new(),
                runtime_id: vec![],
                password: false,
                administrator,
                in_start_menu: false,
            },
            area: Area { left: t.area[0], top: t.area[1], right: t.area[2], bottom: t.area[3] },
            enabled: true,
            on: None,
            can_press: false,
            can_write: false,
            value: Some(MARK.into()),
            picture: true,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(text: &str, l: i32, r: i32) -> Text {
        Text { text: text.into(), area: [l, 10, r, 30] }
    }

    #[test]
    fn words_far_apart_on_one_line_are_separate_texts() {
        let line = [t("Save", 0, 50), t("as", 58, 80), t("Open", 200, 250), t("Close", 400, 460)];
        let got: Vec<_> = group(&line).into_iter().map(|t| (t.text, t.area[0], t.area[2])).collect();
        assert_eq!(got, [("Save as".into(), 0, 80), ("Open".into(), 200, 250), ("Close".into(), 400, 460)]);
        assert!(group(&[]).is_empty());
        let slanted = [Text { text: "b".into(), area: [50, 102, 60, 120] }, Text { text: "a".into(), area: [0, 104, 10, 122] }];
        let below = Text { text: "c".into(), area: [0, 130, 10, 148] };
        let order: Vec<_> =
            reading_order(vec![below, slanted[0].clone(), slanted[1].clone()]).into_iter().map(|t| t.text).collect();
        assert_eq!(order, ["a", "b", "c"]);
    }
}
