//! Pictures: shots of a window or area for the AI, and screenshots the person asked for.

use super::*;

/// A picture is valid only while its window, the monitors and the stop number are the same, and
/// for at most a minute (review 2).
pub(super) struct Picture {
    pub(super) id: String,
    pub(super) source: [i32; 4],
    pub(super) size: [u32; 2],
    /// The window that drew this picture: also for a crop of a window picture.
    pub(super) drawn_by: Option<u64>,
    /// Its whole rectangle then, separately from a crop's `source`.
    window_area: Option<[i32; 4]>,
    monitors: Vec<[i32; 4]>,
    taken: std::time::Instant,
    generation: u64,
}
const PICTURE_LIFE: Duration = Duration::from_secs(60);

impl Picture {
    pub(super) fn still_true(&self, generation: u64) -> Result<(), String> {
        if generation != self.generation {
            return Err("there was a stop, a lock or a screen change since that picture, so look again".into());
        }
        if self.taken.elapsed() > PICTURE_LIFE {
            return Err("that picture is more than a minute old, so look again".into());
        }
        if shot::monitors() != self.monitors {
            return Err("the screens changed since that picture, so look again".into());
        }
        match self.drawn_by.map(|w| shot::area_rect(&Area::Window(w))) {
            Some(Ok(now)) if Some(now) != self.window_area => Err("the window moved, look again".into()),
            Some(Err(_)) => Err("that window is gone".into()),
            _ => Ok(()),
        }
    }
}

impl Hands {
    pub(super) fn shot(&mut self, of: &Area, max_side: u32, png: bool) -> Result<Reply, String> {
        // r35e: a picture of a screen that is off is black.
        crate::awake::wake();
        let rect = shot::area_rect(of)?;
        let front = area(front());
        let window = match of {
            Area::Window(w) => Some(*w),
            _ => None,
        };
        match self.settings.send_screen {
            SendScreen::Never => return Err("you chose not to send pictures of the screen".into()),
            SendScreen::Window if window.is_none() && !inside(rect, front) => {
                return Err("you chose to send only the window in front".into());
            }
            _ => {}
        }
        // A crop inside the last window picture is drawn by that window too, so a window that came to the
        // front since then never shows in it (review 7 #1).
        let drawn_by = match (window, self.shots.back()) {
            (Some(w), _) => Some(w),
            (None, Some(last)) if last.drawn_by.is_some() && inside(rect, last.source) => {
                last.still_true(self.came)?;
                last.drawn_by
            }
            _ => None,
        };
        let private = self.private();
        if drawn_by.is_some_and(|w| private.iter().any(|p| p.window == w)) {
            return Err("this window is private: you blocked its program, or a password is being typed".into());
        }
        let mut grey: Vec<[i32; 4]> = private.iter().map(|w| w.area).collect();
        let s = match drawn_by {
            // The window draws itself whenever one of ours covers it, so ours never shows.
            Some(w) => shot::take_window(w, rect, max_side, png, &grey)?,
            None => {
                grey.extend(shot::own_rects(app()));
                shot::take(rect, max_side, png, &grey)?
            }
        };
        self.shot_count += 1;
        let id = format!("s{}", self.shot_count);
        let window_area = drawn_by.map(|w| shot::area_rect(&Area::Window(w))).transpose()?;
        self.shots.push_back(Picture {
            id: id.clone(),
            source: s.source,
            size: [s.width, s.height],
            drawn_by,
            window_area,
            monitors: shot::monitors(),
            taken: std::time::Instant::now(),
            generation: self.came,
        });
        if self.shots.len() > 8 {
            self.shots.pop_front();
        }
        Ok(Reply::Shot {
            shot: id,
            window,
            image: shot::base64(&s.bytes),
            mime: s.mime.into(),
            width: s.width,
            height: s.height,
            source: s.source,
            taken_ms: n_ms(),
        })
    }

    /// A screenshot the person asked for (r25b): any part of the screen, saved as a PNG and put on the clipboard.
    /// The picture never goes to the AI, so the "what it may see" setting does not stop it; our own windows never show
    /// and blocked programs are grey, as in every picture.
    /// `drawn_by`: a task's region, drawn by its own window when another covers it (review of r25b, #3).
    /// `persons`: their own order, not a step the AI chose.
    pub(super) fn capture(
        &mut self,
        area: &Capture,
        name: Option<&str>,
        drawn_by: Option<u64>,
        persons: bool,
    ) -> Result<Reply, String> {
        // A half or quarter is of the monitor the window in front is on (review of r25b).
        let screen = || {
            let r = shot::area_rect(&Area::Window(front())).ok();
            r.and_then(|r| crate::capture::screen_of(&shot::monitors(), [r[0] / 2 + r[2] / 2, r[1] / 2 + r[3] / 2]))
                .map_or_else(|| shot::area_rect(&Area::Screen { monitor: 0 }), Ok)
        };
        let (rect, window) = match area {
            Capture::Screen => (shot::virtual_screen(), None),
            Capture::Monitor(n) => (shot::area_rect(&Area::Screen { monitor: *n })?, None),
            Capture::Window { window, title } => {
                let w = match (window, title) {
                    (Some(w), _) => *w,
                    (None, Some(t)) => {
                        let found: Vec<Win> =
                            windows().into_iter().filter(|w| sc_core::rules::title_names(&w.title, t)).collect();
                        match found.as_slice() {
                            [w] => w.window,
                            [] => return Err(format!("no open window is called \"{t}\"")),
                            _ => {
                                return Err(format!(
                                    "{} windows are called \"{t}\", so I took none. Say its title more exactly",
                                    found.len()
                                ));
                            }
                        }
                    }
                    (None, None) => front(),
                };
                (shot::area_rect(&Area::Window(w))?, Some(w))
            }
            Capture::Region { x, y, w, h } => {
                (shot::area_rect(&Area::Region([*x, *y, x.saturating_add(*w), y.saturating_add(*h)]))?, drawn_by)
            }
            Capture::Control { window, name } => {
                let w = window.unwrap_or_else(front);
                if self.private().iter().any(|p| p.window == w) {
                    return Err("that window is private: you blocked its program, or a password is being typed".into());
                }
                let all = self.reader.read(w, READ_LIMIT).map_err(|e| say(&e))?;
                let c = one_named(&all, name).ok_or_else(|| format!("I found no single control called \"{name}\" there"))?;
                // Only the part inside the window (review of r25b, #2).
                let (a, o) = (c.area, shot::area_rect(&Area::Window(w))?);
                let r = crate::capture::inside_part([a.left, a.top, a.right, a.bottom], o)
                    .ok_or_else(|| format!("\"{name}\" is not in sight there"))?;
                (shot::area_rect(&Area::Region(r))?, Some(w))
            }
            Capture::Part(p) => {
                (crate::capture::part(p, screen()?).ok_or_else(|| format!("I do not know the part \"{p}\""))?, None)
            }
        };
        let private = self.private();
        // A window drawn by PrintWindow gets no grey, so a private one is refused, as in `shot` (review of r25b, #1).
        if window.is_some_and(|w| private.iter().any(|p| p.window == w)) {
            return Err("that window is private: you blocked its program, or a password is being typed".into());
        }
        let mut grey: Vec<[i32; 4]> = private.iter().map(|w| w.area).collect();
        grey.extend(ours_covered(app(), persons, || {
            let front = unsafe { GetForegroundWindow() }.0 as u64;
            crate::reader::window_process(front) == app()
                && self.reader.run(READ_LIMIT, |ui| ui.focused_password()).unwrap_or(true)
        }));
        let (png, bgr, width, height) = shot::capture(rect, &grey, window)?;
        let path = crate::capture::save(&pictures(), &crate::capture::file_name(name, n_ms()), &png)?;
        drop(png);
        let path = path.to_string_lossy().to_string();
        let dib = crate::capture::dib(&bgr, width, height);
        drop(bgr);
        crate::capture::to_clipboard(&dib).map_err(|e| format!("{e}. It is at {path}"))?;
        Ok(Reply::Captured { path, width, height })
    }
}

/// Our own windows as grey in a saved picture. With "show in captures" on, the person's own picture shows them as they
/// are, unless a key is being typed there (28 Dec); with it off Windows leaves them out and nothing is covered.
fn ours_covered(app: u32, persons: bool, key_typed: impl FnOnce() -> bool) -> Vec<[i32; 4]> {
    if persons && !key_typed() { vec![] } else { shot::own_rects(app) }
}

/// The window a crop `r` is cut from: the one the last picture (`last`: its screen rectangle and window) was of,
/// when `r` lies inside it. A picture of the whole screen or a region names none.
pub(super) fn crop_source(r: [i32; 4], last: Option<([i32; 4], Option<u64>)>) -> Option<u64> {
    last.filter(|(source, _)| inside(r, *source)).and_then(|(_, by)| by)
}

/// Is rectangle `r` inside `o`? Both left, top, right, bottom.
pub(super) fn inside(r: [i32; 4], o: [i32; 4]) -> bool {
    r[0] >= o[0] && r[1] >= o[1] && r[2] <= o[2] && r[3] <= o[3]
}

/// Where screenshots are saved: Pictures\Space Command, or `SC_PICTURES` for tests.
fn pictures() -> PathBuf {
    std::env::var_os("SC_PICTURES").map(PathBuf::from).unwrap_or_else(crate::capture::pictures)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "Show in captures" on: our window was grey in the person's own screenshot too.
    #[test]
    fn our_window_is_grey_for_the_ai_only() {
        use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_POPUP, WS_VISIBLE};
        let (me, at) = (std::process::id(), [-20_000, -20_000, -19_900, -19_950]);
        // SAFETY: a window of this test, far off every screen, destroyed at the end.
        unsafe {
            let (class, style) = (windows::core::w!("STATIC"), WS_POPUP | WS_VISIBLE);
            let h = CreateWindowExW(WS_EX_NOACTIVATE, class, None, style, at[0], at[1], 100, 50, None, None, None, None).unwrap();
            assert!(!ours_covered(me, true, || false).contains(&at), "the person's own picture shows it");
            assert!(ours_covered(me, true, || true).contains(&at), "a key is being typed");
            assert!(ours_covered(me, false, || false).contains(&at), "the AI never sees it");
            let _ = DestroyWindow(h);
        }
    }

    #[test]
    fn a_crop_is_invalid_after_its_source_window_moves() {
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos, WS_EX_NOACTIVATE, WS_POPUP,
        };
        let h = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE,
                windows::core::w!("STATIC"),
                windows::core::w!("SC crop move"),
                WS_POPUP,
                10,
                10,
                100,
                100,
                None,
                None,
                None,
                None,
            )
        }
        .unwrap();
        let area = shot::area_rect(&Area::Window(h.0 as u64)).unwrap();
        let picture = Picture {
            id: "crop".into(),
            source: [15, 15, 20, 20],
            size: [5, 5],
            drawn_by: Some(h.0 as u64),
            window_area: Some(area),
            monitors: shot::monitors(),
            taken: std::time::Instant::now(),
            generation: 0,
        };
        assert!(picture.still_true(0).is_ok());
        unsafe { SetWindowPos(h, None, 30, 30, 100, 100, SWP_NOZORDER | SWP_NOACTIVATE) }.unwrap();
        assert!(picture.still_true(0).unwrap_err().contains("moved"));
        let _ = unsafe { DestroyWindow(h) };
    }
}
