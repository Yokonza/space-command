//! Screen recording to MP4 with what Windows already has: Graphics Capture for the picture, WASAPI for the
//! sound, Media Foundation to encode (H.264 at a constant 30 pictures a second, AAC 48 kHz stereo).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows::Graphics::Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession};
use windows::Graphics::DirectX::Direct3D11::IDirect3DDevice;
use windows::Graphics::DirectX::DirectXPixelFormat;
use windows::Graphics::SizeInt32;
use windows::Win32::Foundation::{COLORREF, E_FAIL, HMODULE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGIDevice;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::WinRT::Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess};
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Interface, w};

type WinResult<T> = windows::core::Result<T>;

static WORKER: Mutex<Option<JoinHandle<Result<String, String>>>> = Mutex::new(None);
static STOP: AtomicBool = AtomicBool::new(false);

const RATE: u64 = 48_000;
/// Sound may be this far behind the clock before silence fills the gap: loopback sends nothing while the PC is quiet.
const LAG: u64 = RATE / 10;
const PIXEL: DirectXPixelFormat = DirectXPixelFormat::B8G8R8A8UIntNormalized;

/// Starts recording: `window` None = the whole monitor the window in front is on; Some(hwnd) = only that window.
/// `mic`: also record the microphone (off unless the person asked). Err when already recording or capture is not possible.
/// `hide`: screen rectangles of windows the person blocked, asked again each second; black in a recording of the screen.
/// Ok: one plain sentence for the person, e.g. "Recording the screen and the PC's sound. Say \"stop recording\" to end it."
pub fn start(window: Option<u64>, mic: bool, hide: Hide) -> Result<String, String> {
    let mut worker = WORKER.lock().unwrap_or_else(|e| e.into_inner());
    if worker.as_ref().is_some_and(|h| !h.is_finished()) {
        return Err("Already recording. Say \"stop recording\" first.".into());
    }
    if let Some(old) = worker.take() {
        let _ = old.join();
    }
    STOP.store(false, Ordering::SeqCst);
    let (ready, started) = mpsc::channel();
    let handle = std::thread::Builder::new()
        .name("record".into())
        .spawn(move || record(window, mic, hide, ready))
        .map_err(|_| "Could not start recording.".to_string())?;
    match started.recv() {
        Ok(Ok(())) => {
            *worker = Some(handle);
            Ok(said_at_start(window.is_some(), mic))
        }
        Ok(Err(e)) => {
            let _ = handle.join();
            Err(e)
        }
        Err(_) => Err(handle.join().ok().and_then(Result::err).unwrap_or_else(|| "Could not start recording.".into())),
    }
}

/// What a recording takes, said at its start: the PC's sound (a call's other side too) is always in it (r33rg).
fn said_at_start(window: bool, mic: bool) -> String {
    let what = if window { "the window" } else { "the screen" };
    let mic = if mic { ", the PC's sound and the microphone" } else { " and the PC's sound" };
    format!("Recording {what}{mic}. Say \"stop recording\" to end it.")
}

/// Rectangles to black out, in screen pixels.
pub type Hide = Box<dyn Fn() -> Vec<[i32; 4]> + Send>;

/// Blacks out `rects` (screen pixels) in a picture whose top left is at `origin` on the screen.
fn blank(picture: &mut [u8], (w, h): (u32, u32), origin: [i32; 2], rects: &[[i32; 4]]) {
    for r in rects {
        let x = |v: i32| (v - origin[0]).clamp(0, w as i32) as usize;
        let y = |v: i32| (v - origin[1]).clamp(0, h as i32) as usize;
        for row in y(r[1])..y(r[3]) {
            let at = row * w as usize * 4;
            picture[at + x(r[0]) * 4..at + x(r[2]).max(x(r[0])) * 4].fill(0);
        }
    }
}

/// Stops and finishes the file. Ok: "Saved the video (1 min 4 s): <full path>". Err("Nothing is being recorded") when idle.
pub fn stop() -> Result<String, String> {
    // Held until the file is finished, so `finish` waits for it too.
    let mut worker = WORKER.lock().unwrap_or_else(|e| e.into_inner());
    let handle = worker.take().ok_or("Nothing is being recorded")?;
    STOP.store(true, Ordering::SeqCst);
    handle.join().unwrap_or_else(|_| Err("The recording failed.".into()))
}

/// Hands is closing: a recording is ended first, or its file could not be played. Never waits longer than 5 s.
pub fn finish() {
    STOP.store(true, Ordering::SeqCst);
    let t = std::time::Instant::now();
    // Locked: "stop recording" is finishing the file right now.
    while WORKER.try_lock().map_or(true, |w| w.as_ref().is_some_and(|h| !h.is_finished())) && t.elapsed() < Duration::from_secs(5)
    {
        std::thread::sleep(Duration::from_millis(20));
    }
}

pub fn running() -> bool {
    WORKER.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|h| !h.is_finished())
}

/// Why a recording must end by itself, if it must.
fn must_stop(elapsed: Duration, free_bytes: u64) -> Option<&'static str> {
    if elapsed >= Duration::from_secs(60 * 60) {
        Some("Stopped at 60 minutes, the longest a recording can be.")
    } else if free_bytes < 2 << 30 {
        Some("Stopped because the drive is almost full.")
    } else {
        None
    }
}

/// The recording thread: owns every COM, WinRT and Media Foundation object.
fn record(window: Option<u64>, mic: bool, hide: Hide, ready: mpsc::Sender<Result<(), String>>) -> Result<String, String> {
    let _ = crate::com();
    if let Err(e) = unsafe { MFStartup(MF_VERSION, MFSTARTUP_FULL) } {
        let e = fail("Video encoding is not available on this PC")(e);
        let _ = ready.send(Err(e.clone()));
        return Err(e);
    }
    let result = match Recorder::new(window, mic, hide) {
        Ok(mut r) => {
            let _ = ready.send(Ok(()));
            r.run(window)
        }
        Err(e) => {
            let _ = ready.send(Err(e.clone()));
            Err(e)
        }
    };
    let _ = unsafe { MFShutdown() };
    result
}

fn fail(what: &'static str) -> impl Fn(windows::core::Error) -> String {
    move |e| format!("{what}. {}", e.message())
}

struct Recorder {
    video: Video,
    sound: Sound,
    writer: IMFSinkWriter,
    sign: HWND,
    path: PathBuf,
    /// A screen recording: where the monitor starts, and what to black out there now.
    hide: Option<(Hide, [i32; 2], Vec<[i32; 4]>)>,
}

impl Recorder {
    fn new(window: Option<u64>, mic: bool, hide: Hide) -> Result<Self, String> {
        if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
            return Err("Screen recording needs a newer Windows 10 or Windows 11.".into());
        }
        let (item, monitor) = item(window)?;
        let mut video = Video::new(&item).map_err(fail("Could not start the screen capture"))?;
        let sound = Sound::new(mic)?;
        let path = file_path()?;
        let writer = writer(&path, video.w, video.h).map_err(|e| {
            let _ = std::fs::remove_file(&path); // the name we kept, still empty
            fail("Could not make the video file")(e)
        })?;
        // Wait briefly for the first picture, so the video does not open on black.
        let first = Instant::now();
        while !video.grab().unwrap_or(false) && first.elapsed() < Duration::from_secs(2) {
            std::thread::sleep(Duration::from_millis(15));
        }
        let sign = sign(monitor).map_err(fail("Could not show the recording sign"))?;
        // A window's own recording shows only that window, already checked against the list.
        let hide = window.is_none().then(|| {
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = unsafe { GetMonitorInfoW(monitor, &mut info) };
            let now = hide();
            (hide, [info.rcMonitor.left, info.rcMonitor.top], now)
        });
        Ok(Self { video, sound, writer, sign, path, hide })
    }

    fn run(&mut self, window: Option<u64>) -> Result<String, String> {
        let start = Instant::now();
        let (mut frames, mut checked) = (0u64, 0u64);
        let mut why = None;
        let mut result = Ok(());
        let mut front = HWND::default();
        while !STOP.load(Ordering::SeqCst) {
            pump();
            let elapsed = start.elapsed();
            // What to black out: asked again each second, and at once when another window comes to the front.
            let now_front = unsafe { GetForegroundWindow() };
            if let Some((f, _, now)) = &mut self.hide
                && (elapsed.as_secs() >= checked || now_front != front)
            {
                *now = f();
            }
            front = now_front;
            if elapsed.as_secs() >= checked {
                checked = elapsed.as_secs() + 1;
                set_text(self.sign, &format!("Recording {}. Click here or say stop recording to end it.", clock(elapsed)));
                let gone = window.is_some_and(|h| !unsafe { IsWindow(Some(HWND(h as _))) }.as_bool());
                why = if gone { Some("Stopped because the window was closed.") } else { must_stop(elapsed, free(&self.path)) };
                if why.is_some() {
                    break;
                }
            }
            result = self.tick(elapsed, &mut frames);
            if result.is_err() {
                break;
            }
            let next = start + Duration::from_nanos((frames * 1_000_000_000).div_ceil(30));
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
        }
        // The sound ends where the video ends.
        let done = result
            .and_then(|_| self.sound.write(&self.writer, frames * RATE / 30, true))
            .and_then(|_| unsafe { self.writer.Finalize() })
            .map_err(fail("The video could not be finished"));
        let length = Duration::from_millis(frames * 1000 / 30);
        if done.is_ok() && std::env::var_os("SC_RECORD_NO_SHOW").is_none() {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new(crate::win_exe("explorer.exe"))
                .raw_arg(format!("/select,\"{}\"", self.path.display()))
                .spawn();
        }
        if let Some(why) = why {
            set_text(self.sign, why);
            let shown = Instant::now();
            while shown.elapsed() < Duration::from_secs(5) && !STOP.load(Ordering::SeqCst) {
                pump();
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        done?;
        let saved = format!("Saved the video ({}): {}", spoken(length), self.path.display());
        Ok(why.map_or(saved.clone(), |why| format!("{why} {saved}")))
    }

    /// One turn of the 1/30 s clock: the newest picture (or the last one again) for every slot that is due, then the sound.
    fn tick(&mut self, elapsed: Duration, frames: &mut u64) -> WinResult<()> {
        self.video.grab()?;
        if let Some((_, origin, rects)) = &self.hide {
            blank(&mut self.video.picture, (self.video.w, self.video.h), *origin, rects);
        }
        let due = (elapsed.as_nanos() * 30 / 1_000_000_000) as u64 + 1;
        while *frames < due {
            sample(&self.writer, 0, &self.video.picture, time(*frames, 30), time(*frames + 1, 30) - time(*frames, 30))?;
            *frames += 1;
        }
        self.sound.write(&self.writer, (elapsed.as_nanos() * RATE as u128 / 1_000_000_000) as u64, false)
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.sign) };
    }
}

/// 100 ns units at `n` of `per_second`.
fn time(n: u64, per_second: u64) -> i64 {
    (n * 10_000_000 / per_second) as i64
}

fn item(window: Option<u64>) -> Result<(GraphicsCaptureItem, HMONITOR), String> {
    let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
        .map_err(fail("Screen recording is not available"))?;
    unsafe {
        match window {
            Some(h) => {
                let hwnd = HWND(h as _);
                if !IsWindow(Some(hwnd)).as_bool() {
                    return Err("That window is gone.".into());
                }
                let item = interop.CreateForWindow(hwnd).map_err(fail("That window cannot be recorded"))?;
                Ok((item, MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)))
            }
            None => {
                let monitor = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
                Ok((interop.CreateForMonitor(monitor).map_err(fail("The screen cannot be recorded"))?, monitor))
            }
        }
    }
}

struct Video {
    context: ID3D11DeviceContext,
    device: IDirect3DDevice,
    pool: Direct3D11CaptureFramePool,
    _session: GraphicsCaptureSession,
    staging: ID3D11Texture2D,
    content: SizeInt32,
    w: u32,
    h: u32,
    /// The last picture, top row first, `w * 4` bytes a row.
    picture: Vec<u8>,
}

impl Video {
    fn new(item: &GraphicsCaptureItem) -> WinResult<Self> {
        let (mut d3d, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut d3d),
                None,
                Some(&mut context),
            )?
        };
        let (d3d, context) = (d3d.ok_or(E_FAIL)?, context.ok_or(E_FAIL)?);
        let device: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&d3d.cast::<IDXGIDevice>()?)? }.cast()?;
        let size = item.Size()?;
        // H.264 needs an even width and height.
        let (w, h) = (size.Width.max(2) as u32 & !1, size.Height.max(2) as u32 & !1);
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&device, PIXEL, 2, size)?;
        let session = pool.CreateCaptureSession(item)?;
        let _ = session.SetIsBorderRequired(false);
        session.StartCapture()?;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_STAGING,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..Default::default()
        };
        let mut staging = None;
        unsafe { d3d.CreateTexture2D(&desc, None, Some(&mut staging))? };
        let picture = vec![0; (w * h * 4) as usize];
        Ok(Self { context, device, pool, _session: session, staging: staging.ok_or(E_FAIL)?, content: size, w, h, picture })
    }

    /// Copies the newest picture into `picture`; false when none came. A window that changed size gives the
    /// overlapping part, the rest black.
    fn grab(&mut self) -> WinResult<bool> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            newest = Some(frame);
        }
        let Some(frame) = newest else { return Ok(false) };
        let content = frame.ContentSize()?;
        let texture: ID3D11Texture2D = unsafe { frame.Surface()?.cast::<IDirect3DDxgiInterfaceAccess>()?.GetInterface()? };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe { texture.GetDesc(&mut desc) };
        let cw = (content.Width.max(0) as u32).min(desc.Width).min(self.w);
        let ch = (content.Height.max(0) as u32).min(desc.Height).min(self.h);
        let area = D3D11_BOX { left: 0, top: 0, front: 0, right: cw, bottom: ch, back: 1 };
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        unsafe {
            self.context.CopySubresourceRegion(&self.staging, 0, 0, 0, 0, &texture, 0, Some(&area));
            self.context.Map(&self.staging, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
        }
        if cw < self.w || ch < self.h {
            self.picture.fill(0);
        }
        let (row, part) = (self.w as usize * 4, cw as usize * 4);
        for y in 0..ch as usize {
            let from = unsafe { std::slice::from_raw_parts((map.pData as *const u8).add(y * map.RowPitch as usize), part) };
            self.picture[y * row..y * row + part].copy_from_slice(from);
        }
        unsafe { self.context.Unmap(&self.staging, 0) };
        let _ = frame.Close();
        if content != self.content && content.Width > 0 && content.Height > 0 {
            self.content = content;
            self.pool.Recreate(&self.device, PIXEL, 2, content)?;
        }
        Ok(true)
    }
}

/// The sound of the PC, and the microphone when asked, as 48 kHz 16-bit stereo.
struct Sound {
    sources: Vec<Source>,
    /// Sample frames already given to the file.
    written: u64,
}

struct Source {
    capture: Option<(IAudioClient, IAudioCaptureClient)>,
    queue: Vec<i16>,
}

impl Sound {
    fn new(mic: bool) -> Result<Self, String> {
        // No speakers is no reason to fail: the video then has silence.
        let mut sources = vec![Source { capture: open(eRender).ok(), queue: Vec::new() }];
        if mic {
            let capture = open(eCapture).map_err(fail("Could not open the microphone"))?;
            sources.push(Source { capture: Some(capture), queue: Vec::new() });
        }
        Ok(Self { sources, written: 0 })
    }

    /// Writes the sound up to `due` sample frames (a little less while running, so late packets still fit).
    fn write(&mut self, writer: &IMFSinkWriter, due: u64, end: bool) -> WinResult<()> {
        let target = if end { due } else { due.saturating_sub(LAG) };
        for s in &mut self.sources {
            s.drain();
            let have = self.written + s.queue.len() as u64 / 2;
            if have < target {
                s.queue.resize(s.queue.len() + (target - have) as usize * 2, 0);
            }
        }
        let mut n = self.sources.iter().map(|s| s.queue.len()).min().unwrap_or(0);
        if end {
            n = n.min(due.saturating_sub(self.written) as usize * 2);
        }
        if n == 0 {
            return Ok(());
        }
        let mut mix: Vec<i16> = self.sources[0].queue.drain(..n).collect();
        for s in &mut self.sources[1..] {
            mix.iter_mut().zip(s.queue.drain(..n)).for_each(|(m, v)| *m = m.saturating_add(v));
        }
        let bytes: Vec<u8> = mix.iter().flat_map(|v| v.to_le_bytes()).collect();
        let frames = n as u64 / 2;
        sample(writer, 1, &bytes, time(self.written, RATE), time(self.written + frames, RATE) - time(self.written, RATE))?;
        self.written += frames;
        Ok(())
    }
}

impl Source {
    fn drain(&mut self) {
        let Some((_, capture)) = &self.capture else { return };
        unsafe {
            while capture.GetNextPacketSize().is_ok_and(|n| n > 0) {
                let (mut data, mut frames, mut flags) = (std::ptr::null_mut(), 0u32, 0u32);
                if capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None).is_err() {
                    return;
                }
                let len = frames as usize * 2;
                if data.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    self.queue.resize(self.queue.len() + len, 0);
                } else {
                    self.queue.extend_from_slice(std::slice::from_raw_parts(data as *const i16, len));
                }
                let _ = capture.ReleaseBuffer(frames);
            }
        }
    }
}

/// The default speakers (as loopback) or microphone, converted by Windows to 48 kHz 16-bit stereo.
fn open(flow: EDataFlow) -> WinResult<(IAudioClient, IAudioCaptureClient)> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let client: IAudioClient = devices.GetDefaultAudioEndpoint(flow, eConsole)?.Activate(CLSCTX_ALL, None)?;
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 2,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: RATE as u32 * 4,
            nBlockAlign: 4,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let loopback = if flow == eRender { AUDCLNT_STREAMFLAGS_LOOPBACK } else { 0 };
        let flags = loopback | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        // A 1 s buffer: the clock loop reads it 30 times a second.
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 10_000_000, 0, &format, None)?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        Ok((client, capture))
    }
}

fn media(major: &windows::core::GUID, sub: &windows::core::GUID) -> WinResult<IMFMediaType> {
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, major)?;
        t.SetGUID(&MF_MT_SUBTYPE, sub)?;
        Ok(t)
    }
}

fn video_type(sub: &windows::core::GUID, w: u32, h: u32) -> WinResult<IMFMediaType> {
    let t = media(&MFMediaType_Video, sub)?;
    unsafe {
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, (w as u64) << 32 | h as u64)?;
        t.SetUINT64(&MF_MT_FRAME_RATE, 30 << 32 | 1)?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
    }
    Ok(t)
}

fn audio_type(sub: &windows::core::GUID, bytes_per_second: u32) -> WinResult<IMFMediaType> {
    let t = media(&MFMediaType_Audio, sub)?;
    unsafe {
        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, RATE as u32)?;
        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, bytes_per_second)?;
    }
    Ok(t)
}

/// An MP4 writer: stream 0 takes RGB32 pictures (top row first), stream 1 takes 16-bit stereo sound.
fn writer(path: &Path, w: u32, h: u32) -> WinResult<IMFSinkWriter> {
    unsafe {
        let mut attributes = None;
        MFCreateAttributes(&mut attributes, 1)?;
        let attributes = attributes.ok_or(E_FAIL)?;
        attributes.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path.as_os_str()), None, &attributes)?;
        let h264 = video_type(&MFVideoFormat_H264, w, h)?;
        h264.SetUINT32(&MF_MT_AVG_BITRATE, (w * h * 4).clamp(1_000_000, 16_000_000))?;
        let video = writer.AddStream(&h264)?;
        let rgb = video_type(&MFVideoFormat_RGB32, w, h)?;
        // Positive stride: the top row comes first, so the video is not upside down.
        rgb.SetUINT32(&MF_MT_DEFAULT_STRIDE, w * 4)?;
        writer.SetInputMediaType(video, &rgb, None)?;
        // 24 000 bytes a second is 192 kbit/s, one of the rates the AAC encoder takes.
        let audio = writer.AddStream(&audio_type(&MFAudioFormat_AAC, 24_000)?)?;
        let pcm = audio_type(&MFAudioFormat_PCM, RATE as u32 * 4)?;
        pcm.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
        writer.SetInputMediaType(audio, &pcm, None)?;
        writer.BeginWriting()?;
        Ok(writer)
    }
}

fn sample(writer: &IMFSinkWriter, stream: u32, bytes: &[u8], at: i64, length: i64) -> WinResult<()> {
    unsafe {
        let buffer = MFCreateMemoryBuffer(bytes.len() as u32)?;
        let mut data = std::ptr::null_mut();
        buffer.Lock(&mut data, None, None)?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, bytes.len());
        buffer.Unlock()?;
        buffer.SetCurrentLength(bytes.len() as u32)?;
        let s = MFCreateSample()?;
        s.AddBuffer(&buffer)?;
        s.SetSampleTime(at)?;
        s.SetSampleDuration(length)?;
        writer.WriteSample(stream, &s)
    }
}

/// Videos\Space Command\Recording <date time>.mp4, or the folder in SC_RECORD_DIR.
fn file_path() -> Result<PathBuf, String> {
    let dir = match std::env::var_os("SC_RECORD_DIR") {
        Some(d) => PathBuf::from(d),
        None => videos()?.join("Space Command"),
    };
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not make the folder {}. {e}", dir.display()))?;
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let name =
        format!("Recording {:04}-{:02}-{:02} {:02}-{:02}-{:02}.mp4", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    unused(&dir.join(name))
}

/// Reserves a new file, so two recordings made in one second never replace each other.
fn unused(path: &Path) -> Result<PathBuf, String> {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    for n in 1..1000 {
        let candidate = if n == 1 { path.to_path_buf() } else { path.with_file_name(format!("{stem} {n}.mp4")) };
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(_) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("Could not make the video file. {e}")),
        }
    }
    Err("Too many videos have that name.".into())
}

fn videos() -> Result<PathBuf, String> {
    use windows::Win32::UI::Shell::{FOLDERID_Videos, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Videos, KF_FLAG_DEFAULT, None).map_err(fail("Cannot find the Videos folder"))?;
        let path = p.to_string().map_err(|_| "Cannot read the Videos folder name.".to_string());
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
        Ok(PathBuf::from(path?))
    }
}

/// Free bytes on the drive of `file`; unknown counts as plenty.
fn free(file: &Path) -> u64 {
    let mut free = 0u64;
    let dir = HSTRING::from(file.parent().unwrap_or(file).as_os_str());
    match unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&dir, Some(&mut free), None, None) } {
        Ok(()) => free,
        Err(_) => u64::MAX,
    }
}

/// "0:12" for the sign.
fn clock(d: Duration) -> String {
    format!("{}:{:02}", d.as_secs() / 60, d.as_secs() % 60)
}

/// "1 min 4 s" for the reply.
fn spoken(d: Duration) -> String {
    let (m, s) = (d.as_secs() / 60, d.as_secs() % 60);
    if m == 0 { format!("{s} s") } else { format!("{m} min {s} s") }
}

fn pump() {
    let mut msg = MSG::default();
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn set_text(sign: HWND, text: &str) {
    unsafe {
        let _ = SetWindowTextW(sign, &HSTRING::from(text));
        let _ = InvalidateRect(Some(sign), None, true);
    }
}

/// The red sign at the top centre of the recorded monitor. Left out of the video, never takes the focus.
fn sign(monitor: HMONITOR) -> WinResult<HWND> {
    const W: i32 = 520;
    unsafe {
        let module = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(sign_proc),
            hInstance: module.into(),
            hbrBackground: CreateSolidBrush(COLORREF(0x0024_24D0)),
            hCursor: LoadCursorW(None, IDC_HAND)?,
            lpszClassName: w!("SpaceCommandRecordingSign"),
            ..Default::default()
        };
        // Fails harmlessly the second time.
        RegisterClassW(&class);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let m = info.rcMonitor;
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.lpszClassName,
            w!("Recording"),
            WS_POPUP,
            (m.left + m.right - W) / 2,
            m.top + 8,
            W,
            34,
            None,
            None,
            Some(class.hInstance),
            None,
        )?;
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        Ok(hwnd)
    }
}

extern "system" fn sign_proc(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_LBUTTONUP => {
            STOP.store(true, Ordering::SeqCst);
            LRESULT(0)
        }
        WM_PAINT => unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut r = RECT::default();
            let _ = GetClientRect(hwnd, &mut r);
            let mut text = [0u16; 200];
            let n = GetWindowTextW(hwnd, &mut text).max(0) as usize;
            let font = CreateFontW(
                18,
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
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0x00FF_FFFF));
            DrawTextW(dc, &mut text[..n], &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        },
        _ => unsafe { DefWindowProcW(hwnd, m, wp, lp) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stops_at_an_hour_or_a_full_drive() {
        let plenty = 100 << 30;
        assert_eq!(must_stop(Duration::from_secs(59 * 60 + 59), plenty), None);
        assert!(must_stop(Duration::from_secs(60 * 60), plenty).unwrap().contains("60 minutes"));
        assert!(must_stop(Duration::from_secs(5), (2 << 30) - 1).unwrap().contains("almost full"));
        assert_eq!(must_stop(Duration::from_secs(5), 2 << 30), None);
    }

    /// r33rg: a blocked window is black in a screen recording, and the PC's sound is always said.
    #[test]
    fn blocked_windows_are_black_and_the_sound_is_said() {
        let mut p = vec![9u8; 4 * 4 * 3];
        blank(&mut p, (4, 3), [100, 200], &[[101, 201, 103, 202], [-50, -50, 90, 900]]);
        let black: Vec<usize> = (0..12).filter(|i| p[i * 4..i * 4 + 4] == [0; 4]).collect();
        assert_eq!(black, [5, 6], "only x 1..3 of row 1; a window off this monitor changes nothing");
        assert!(said_at_start(false, false).contains("the PC's sound"));
        assert!(said_at_start(true, true).contains("the PC's sound and the microphone"));
    }

    #[test]
    fn says_the_length_plainly() {
        assert_eq!(spoken(Duration::from_millis(64_900)), "1 min 4 s");
        assert_eq!(spoken(Duration::from_secs(12)), "12 s");
        assert_eq!(clock(Duration::from_secs(72)), "1:12");
    }

    #[test]
    fn a_recording_never_replaces_the_one_before_it() {
        let dir = std::env::temp_dir().join(format!("sc-record-name-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("Recording now.mp4");
        let first = unused(&path).unwrap();
        std::fs::write(&first, b"first video").unwrap();
        let second = unused(&path).unwrap();
        assert_eq!(second.file_name().unwrap().to_string_lossy(), "Recording now 2.mp4");
        assert_eq!(std::fs::read(first).unwrap(), b"first video");
        let _ = std::fs::remove_dir_all(dir);
    }
}
