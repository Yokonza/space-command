mod common;
use common::TestWindow;
use sc_core::protocol::Area;
use sc_hands::shot::{area_rect, take};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::UI::Shell::SHCreateMemStream;

#[test]
fn small_region_becomes_a_jpeg_or_png() {
    sc_hands::init();
    let primary = area_rect(&Area::Screen { monitor: 0 }).unwrap();
    assert_eq!((primary[0], primary[1]), (0, 0));
    let rect = area_rect(&Area::Region([0, 0, 64, 48])).unwrap();
    assert_eq!(rect, [0, 0, 64, 48]);
    for (max, w, h) in [(0, 64, 48), (128, 64, 48), (32, 32, 24), (10, 10, 8)] {
        let s = take(rect, max, false, &[]).unwrap();
        assert_eq!((s.width, s.height, s.source, s.mime), (w, h, rect, "image/jpeg"));
        assert_eq!(&s.bytes[..2], &[0xFF, 0xD8]);
        assert_eq!(&s.bytes[s.bytes.len() - 2..], &[0xFF, 0xD9]);
    }
    let s = take(rect, 8, true, &[]).unwrap();
    assert_eq!((s.width, s.height, s.source, s.mime), (64, 48, rect, "image/png"));
    assert_eq!(&s.bytes[..4], &[0x89, 0x50, 0x4E, 0x47]);
    assert!(area_rect(&Area::Region([10, 10, 10, 20])).is_err());
    assert!(area_rect(&Area::Region([-100000, 0, -99000, 10])).is_err());
    assert!(area_rect(&Area::Screen { monitor: 99 }).is_err());
    assert!(area_rect(&Area::Window(0)).is_err());
}

#[test]
fn grey_covers_blocked_parts() {
    sc_hands::init();
    let rect = [0, 0, 40, 30];
    let s = take(rect, 0, true, &[[-5, -5, 20, 50], [20, 0, 100, 30]]).unwrap();
    assert!(decode(&s.bytes, 40, 30).iter().all(|&b| b.abs_diff(0x80) <= 1));
}

fn decode(bytes: &[u8], w: u32, h: u32) -> Vec<u8> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let f: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
        let stream = SHCreateMemStream(Some(bytes)).unwrap();
        let dec = f.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand).unwrap();
        let frame = dec.GetFrame(0).unwrap();
        let conv = f.CreateFormatConverter().unwrap();
        conv.Initialize(&frame, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)
            .unwrap();
        let mut px = vec![0u8; (w * h * 3) as usize];
        conv.CopyPixels(std::ptr::null(), w * 3, &mut px).unwrap();
        px
    }
}

/// Review 2: when another program's window covers the wanted one, the picture still shows only the
/// wanted window. Our second test window stands in for the other program.
#[test]
fn a_covering_window_never_shows() {
    if common::no_turn() {
        return;
    }
    let under = TestWindow::open("under", &["--canvas"]);
    let over = TestWindow::open("over", &["--top", "--many", "400"]);
    std::thread::sleep(std::time::Duration::from_millis(300));
    let rect = area_rect(&Area::Window(under.handle)).unwrap();
    assert!(sc_hands::shot::covered(under.handle, rect));
    let started = std::time::Instant::now();
    let s = sc_hands::shot::take_window(under.handle, rect, 0, true, &[]).unwrap();
    println!("picture of a covered window: {} ms", started.elapsed().as_millis());
    let px = decode(&s.bytes, s.width, s.height);
    // The middle of the white canvas, in window pixels: client (210, 370) plus the frame.
    let mut origin = windows::Win32::Foundation::POINT { x: 210, y: 370 };
    let _ = unsafe {
        windows::Win32::Graphics::Gdi::ClientToScreen(windows::Win32::Foundation::HWND(under.handle as *mut _), &mut origin)
    };
    let (x, y) = ((origin.x - rect[0]) as u32, (origin.y - rect[1]) as u32);
    for (dx, dy) in [(0, 0), (4, 0), (0, 4), (6, 6)] {
        let i = (((y + dy) * s.width + x + dx) * 3) as usize;
        assert_eq!(&px[i..i + 3], &[255, 255, 255], "the covering window shows at {x},{y}");
    }
    drop(over);
}

/// Setting `privacy.show_in_capture`: App's windows show in recordings, but never in Hands' pictures.
#[test]
fn our_windows_are_grey_in_hands_pictures_when_they_may_be_recorded() {
    if common::no_turn() {
        return;
    }
    use sc_hands::shot::{SHOWS, own_rects, pack, unpack};
    use windows::Win32::Foundation::{HANDLE, HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, RemovePropW, SetPropW};
    assert_eq!(unpack(pack([-1920, 0, 2560, 1440])), [-1920, 0, 2560, 1440]);
    assert_eq!(own_rects(0), Vec::<[i32; 4]>::new());
    let w = TestWindow::open("own-rects", &[]);
    let h = HWND(w.handle as *mut _);
    let pid = sc_hands::reader::window_process(w.handle);
    let mut r = RECT::default();
    unsafe { GetWindowRect(h, &mut r) }.unwrap();
    assert!(own_rects(pid).contains(&[r.left, r.top, r.right, r.bottom]), "the whole window, when it says nothing");
    // A see-through window names the part that shows; an empty part means none.
    unsafe { SetPropW(h, SHOWS, Some(HANDLE(pack([10, 20, 110, 220]) as *mut _))) }.unwrap();
    assert_eq!(own_rects(pid), vec![[10, 20, 110, 220]]);
    unsafe { SetPropW(h, SHOWS, Some(HANDLE(pack([-1; 4]) as *mut _))) }.unwrap();
    assert!(own_rects(pid).is_empty(), "an empty part masks nothing");
    let _ = unsafe { RemovePropW(h, SHOWS) };
    let s = take([r.left, r.top, r.left + 40, r.top + 30], 0, true, &own_rects(pid)).unwrap();
    assert!(decode(&s.bytes, 40, 30).iter().all(|&b| b.abs_diff(0x80) <= 1), "grey in our picture");
}

/// Review 7 #1: a crop of a window picture (zoom) comes from that window, never from the screen: a look-alike
/// window that came to the front after the picture does not show in it.
#[test]
fn a_crop_of_a_window_picture_never_shows_a_window_that_came_in_front() {
    if common::no_turn() {
        return;
    }
    use sc_core::protocol::{Cmd, HandsSettings, Mode, Reply, SendScreen};
    let under = TestWindow::open("twin a", &["--canvas"]);
    let (tell, _) = std::sync::mpsc::channel();
    let mut h = sc_hands::server::Hands::new(std::sync::Arc::new(sc_core::session::Control::default()), tell);
    h.handle(Cmd::Settings(HandsSettings {
        stop_key: String::new(),
        talk_key: String::new(),
        bar_key: String::new(),
        blocked_programs: vec![],
        takeover: true,
        others_input: false,
        undo_in_memory: false,
        mode: Mode::Act,
        send_screen: SendScreen::Screen,
        pointer_ms: 40,
        limits: Default::default(),
        trust: sc_core::rules::Trust::EachApp,
        folders: vec![],
    }))
    .unwrap();
    h.handle(Cmd::Shot { of: Area::Window(under.handle), max_side: 0, png: true }).unwrap();
    let over = TestWindow::open("twin b", &["--top", "--many", "400"]);
    std::thread::sleep(std::time::Duration::from_millis(300));
    // The middle of the white canvas: client (210, 370), a 16 px square around it.
    let mut p = windows::Win32::Foundation::POINT { x: 210, y: 370 };
    let _ = unsafe {
        windows::Win32::Graphics::Gdi::ClientToScreen(windows::Win32::Foundation::HWND(under.handle as *mut _), &mut p)
    };
    assert!(sc_hands::shot::covered(under.handle, [p.x - 8, p.y - 8, p.x + 8, p.y + 8]), "the twin must cover it");
    let r = h.handle(Cmd::Shot { of: Area::Region([p.x - 8, p.y - 8, p.x + 8, p.y + 8]), max_side: 0, png: true }).unwrap();
    let Reply::Shot { image, width, height, .. } = r else { panic!("{r:?}") };
    let px = decode(&unbase64(&image), width, height);
    assert!(px.iter().all(|&b| b == 255), "the window in front shows in the crop");
    drop(over);
}

fn unbase64(s: &str) -> Vec<u8> {
    let v =
        |c: u8| b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().position(|&a| a == c).unwrap() as u32;
    let mut out = vec![];
    for q in s.as_bytes().chunks(4) {
        let n = q.iter().filter(|&&c| c != b'=').count();
        let bits = q.iter().take(n).enumerate().fold(0u32, |a, (i, &c)| a | v(c) << (18 - 6 * i));
        out.extend(&bits.to_be_bytes()[1..n]);
    }
    out
}
