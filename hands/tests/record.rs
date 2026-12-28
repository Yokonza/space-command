//! Screen test of `record`: records our own test window for 3 s, then reads the MP4 back with Media Foundation.
mod common;

use common::TestWindow;
use sc_core::protocol::Area;
use sc_hands::record;
use std::time::Duration;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{HSTRING, Interface};

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const AUDIO: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;

#[test]
#[ignore]
fn three_seconds_of_the_test_window_play_back_the_right_way_up() {
    if common::no_turn() {
        return;
    }
    let w = TestWindow::open("record", &["--top"]);
    let dir = w.folder.join("videos");
    // Set before the recording thread starts; no other test runs in this program.
    unsafe {
        std::env::set_var("SC_RECORD_DIR", &dir);
        std::env::set_var("SC_RECORD_NO_SHOW", "1");
    }
    std::thread::sleep(Duration::from_millis(500));
    let rect = sc_hands::shot::area_rect(&Area::Window(w.handle)).unwrap();
    let said = record::start(Some(w.handle), false, Box::new(Vec::new)).unwrap();
    println!("{said}");
    assert!(record::running());
    assert!(record::start(None, false, Box::new(Vec::new)).is_err(), "a second recording must not start");
    std::thread::sleep(Duration::from_millis(1500));
    let (_, shot, sw, sh) = sc_hands::shot::capture(rect, &[], Some(w.handle)).unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    let saved = record::stop().unwrap();
    println!("{saved}");
    assert!(!record::running());
    assert_eq!(record::stop(), Err("Nothing is being recorded".into()));
    let path = saved.rsplit_once(": ").unwrap().1.to_string();

    let v = read(&path);
    println!(
        "window {}x{}, video {}x{} at {} fps, {} pictures, {:.2} s, audio {}",
        rect[2] - rect[0],
        rect[3] - rect[1],
        v.size.0,
        v.size.1,
        v.fps,
        v.frames,
        v.seconds,
        v.audio
    );
    assert_eq!(v.size, (((rect[2] - rect[0]) & !1) as u32, ((rect[3] - rect[1]) & !1) as u32));
    assert!((v.fps - 30.0).abs() < 0.01 && (v.frames as f64 / v.seconds - 30.0).abs() < 1.0);
    assert!((2.5..=4.5).contains(&v.seconds));
    assert!(v.audio);

    // The decoded picture must match the window as it is, not as it is flipped.
    let (fw, fh) = (v.size.0.min(sw) as usize, v.size.1.min(sh) as usize);
    let grey_shot = |x: usize, y: usize| {
        let p = &shot[(y * sw as usize + x) * 3..];
        (p[0] as i32 + p[1] as i32 + p[2] as i32) / 3
    };
    let grey_video = |x: usize, y: usize| {
        let p = &v.picture[y * v.size.0 as usize * 4 + x * 4..];
        (p[0] as i32 + p[1] as i32 + p[2] as i32) / 3
    };
    let (mut upright, mut flipped) = (0i64, 0i64);
    for y in (0..fh).step_by(2) {
        for x in (0..fw).step_by(2) {
            upright += (grey_shot(x, y) - grey_video(x, y)).abs() as i64;
            flipped += (grey_shot(x, y) - grey_video(x, fh - 1 - y)).abs() as i64;
        }
    }
    let n = ((fw / 2) * (fh / 2)) as i64;
    println!("mean difference: upright {}, flipped {}", upright / n, flipped / n);
    assert!(upright / n < 20 && upright * 2 < flipped, "the video is upside down or wrong");
    std::fs::remove_file(&path).unwrap();
}

struct Read {
    size: (u32, u32),
    fps: f64,
    frames: u64,
    seconds: f64,
    audio: bool,
    /// Picture 30, top row first, `width * 4` bytes a row.
    picture: Vec<u8>,
}

fn read(path: &str) -> Read {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1).unwrap();
        let attributes = attributes.unwrap();
        attributes.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1).unwrap();
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), &attributes).unwrap();
        let native = reader.GetNativeMediaType(VIDEO, 0).unwrap();
        let size = native.GetUINT64(&MF_MT_FRAME_SIZE).unwrap();
        let size = ((size >> 32) as u32, size as u32);
        let rate = native.GetUINT64(&MF_MT_FRAME_RATE).unwrap();
        let fps = (rate >> 32) as f64 / (rate as u32) as f64;
        let audio = reader.GetNativeMediaType(AUDIO, 0).and_then(|t| t.GetMajorType()).is_ok_and(|m| m == MFMediaType_Audio);
        let rgb = MFCreateMediaType().unwrap();
        rgb.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
        rgb.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).unwrap();
        reader.SetCurrentMediaType(VIDEO, None, &rgb).unwrap();
        reader.SetStreamSelection(AUDIO, false).unwrap();
        let (mut frames, mut end, mut picture) = (0u64, 0i64, Vec::new());
        loop {
            let (mut flags, mut at, mut sample) = (0u32, 0i64, None);
            reader.ReadSample(VIDEO, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample)).unwrap();
            if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                break;
            }
            let Some(sample) = sample else { continue };
            frames += 1;
            end = at + sample.GetSampleDuration().unwrap_or(0);
            if frames == 30 {
                let stride = reader.GetCurrentMediaType(VIDEO).and_then(|t| t.GetUINT32(&MF_MT_DEFAULT_STRIDE)).ok();
                picture = top_down(&sample, size, stride.map(|s| s as i32));
            }
        }
        let _ = MFShutdown();
        Read { size, fps, frames, seconds: end as f64 / 1e7, audio, picture }
    }
}

/// The picture in `sample`, top row first, whichever way round the decoder stored it. Without a 2D buffer the
/// stride says the way round; RGB with no stride is bottom-up in Media Foundation.
unsafe fn top_down(sample: &IMFSample, (w, h): (u32, u32), stride: Option<i32>) -> Vec<u8> {
    unsafe {
        let buffer = sample.GetBufferByIndex(0).unwrap();
        let (mut first, mut pitch) = (std::ptr::null_mut(), 0i32);
        let flat = buffer.cast::<IMF2DBuffer>().map(|b| b.Lock2D(&mut first, &mut pitch).map(|_| b));
        let two_d = flat.ok().and_then(Result::ok);
        if two_d.is_none() {
            buffer.Lock(&mut first, None, None).unwrap();
            pitch = stride.unwrap_or(-(w as i32 * 4));
            if pitch < 0 {
                first = first.offset(-pitch as isize * (h as isize - 1));
            }
        }
        println!("decoded rows: {} stride {pitch}", if two_d.is_some() { "2D buffer" } else { "plain buffer" });
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h as isize {
            out.extend_from_slice(std::slice::from_raw_parts(first.offset(y * pitch as isize), w as usize * 4));
        }
        match two_d {
            Some(b) => b.Unlock2D().unwrap(),
            None => buffer.Unlock().unwrap(),
        }
        out
    }
}
