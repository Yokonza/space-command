//! Replies in another language (28 Dec): our own voices read only English, so Piper made 0.1 s of nothing from a Bangla
//! sentence. Such a sentence goes to Windows' own voice for its language; where there is none, that is said once.

use sc_voice::speak::{Speak, Windows};

/// The voices here that read English only. The person's own model and the services keep every sentence.
const ENGLISH: [&str; 5] =
    ["windows-voices", "piper-kristin-medium", "piper-lessac-medium", "piper-lessac-high", "kokoro-multi-lang-v1_1"];

const NO_VOICE: &str = "Windows has no voice for the language of this reply, so I show it and do not read it aloud. Windows Settings, Speech, has the voices you can add.";

type Open = Box<dyn FnMut(&str) -> Option<Box<dyn Speak>> + Send>;

pub struct Tongues {
    base: Box<dyn Speak>,
    /// The language in Settings, Voice, as it is now.
    language: Box<dyn Fn() -> String + Send>,
    /// The language of Windows, which the app follows.
    windows: String,
    /// Windows' voice for a language.
    open: Open,
    /// The language last asked for, and its voice.
    other: Option<(String, Option<Box<dyn Speak>>)>,
    note: Box<dyn Fn(&str) + Send>,
    told: bool,
}

/// `base` as it is, or with Windows' voices beside it when it reads only English.
pub fn beside(
    id: &str,
    base: Box<dyn Speak>,
    language: Box<dyn Fn() -> String + Send>,
    speed: f32,
    note: Box<dyn Fn(&str) + Send>,
) -> Box<dyn Speak> {
    let (kind, name) = id.split_once(':').unwrap_or((id, ""));
    if !ENGLISH.contains(&kind) {
        return base;
    }
    let name = name.to_string();
    let open: Open = Box::new(move |l| Some(Box::new(Windows::reading(l, &name, speed)?)));
    Box::new(Tongues { base, language, windows: short(&of_windows()).into(), open, other: None, note, told: false })
}

impl Speak for Tongues {
    fn speak(&mut self, text: &str, out: &mut dyn FnMut(&[f32], u32) -> bool) -> Result<(), String> {
        let latin = latin(text);
        let langs = languages(text, latin, &[(self.language)(), self.windows.clone()]);
        if langs.is_empty() {
            return self.base.speak(text, out);
        }
        for l in langs {
            if self.other.as_ref().is_none_or(|o| o.0 != l) {
                let voice = (self.open)(&l);
                self.other = Some((l, voice));
            }
            if let Some((_, Some(v))) = &mut self.other {
                return v.speak(text, out);
            }
        }
        if !std::mem::replace(&mut self.told, true) {
            (self.note)(NO_VOICE);
            self.base.speak(NO_VOICE, out)?;
        }
        // German with English sounds is still something to hear; of Bangla nothing is left.
        if latin { self.base.speak(text, out) } else { Ok(()) }
    }
}

fn short(tag: &str) -> &str {
    tag.split('-').next().unwrap_or(tag)
}

/// Most of the words are in Latin letters, or there are none: "YouTube открыт." is not, "Opened Отчёт.docx" is.
fn latin(text: &str) -> bool {
    let firsts =
        text.split(|c: char| c.is_whitespace() || c.is_ascii_punctuation()).filter_map(|w| w.chars().find(|c| c.is_alphabetic()));
    let (l, other): (Vec<char>, Vec<char>) = firsts.partition(|&c| c < LATIN_ENDS);
    other.is_empty() || l.len() > other.len()
}

const LATIN_ENDS: char = '\u{250}';

/// The languages `text` may be in, the likeliest for this person first; none: it stays with the English voice. In
/// Latin letters only a language of the person's own counts: "Playing La Vida Loca." is no Spanish reply.
fn languages(text: &str, latin: bool, own: &[String]) -> Vec<String> {
    // Names in Latin letters say nothing about the words around them.
    let text: String = text.chars().filter(|&c| latin || !c.is_alphabetic() || c >= LATIN_ENDS).collect();
    let mut found = detect(&text);
    if latin && found.first().is_none_or(|l| l == "en") {
        return vec![];
    }
    found.retain(|l| l != "en");
    // A word or two comes back with no language: then the letters tell.
    if found.is_empty() {
        let by_letters: &[&str] = match text.chars().find(|c| c.is_alphabetic()).map_or(0, |c| c as u32) {
            0x400..=0x52f => &["ru", "uk", "bg"],
            0x600..=0x6ff => &["ar", "fa", "ur"],
            0x900..=0x97f => &["hi", "mr"],
            0x980..=0x9ff => &["bn"],
            _ => &["und"],
        };
        found = by_letters.iter().map(|l| l.to_string()).collect();
    }
    let mut langs: Vec<String> = own.iter().filter(|l| found.contains(l)).cloned().collect();
    if !latin {
        langs.extend(found);
    }
    langs
}

/// Windows' own language detection (on this PC, some microseconds): the likeliest first.
fn detect(text: &str) -> Vec<String> {
    use windows::Win32::Globalization::*;
    static SERVICE: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let service = *SERVICE.get_or_init(|| {
        let mut id = ELS_GUID_LANGUAGE_DETECTION;
        let o = MAPPING_ENUM_OPTIONS { Size: size_of::<MAPPING_ENUM_OPTIONS>(), pGuid: &mut id, ..Default::default() };
        let (mut list, mut n) = (std::ptr::null_mut(), 0);
        // SAFETY: Windows fills the two; the one service it finds is kept as long as the app runs.
        let r = unsafe { MappingGetServices(Some(&o), &mut list, &mut n) };
        if r.is_ok() && n > 0 { list as usize } else { 0 }
    });
    let wide: Vec<u16> = text.encode_utf16().collect();
    if service == 0 || wide.is_empty() {
        return vec![];
    }
    let mut bag = MAPPING_PROPERTY_BAG { Size: size_of::<MAPPING_PROPERTY_BAG>(), ..Default::default() };
    // SAFETY: the service is never freed; the names (a list of UTF-16 strings, `dwDataSize` bytes) are copied before the
    // bag is.
    unsafe {
        if MappingRecognizeText(service as *const _, &wide, 0, None, &mut bag).is_err() {
            return vec![];
        }
        let names = match bag.prgResultRanges.as_ref() {
            Some(r) if !r.pData.is_null() => {
                String::from_utf16_lossy(std::slice::from_raw_parts(r.pData as *const u16, r.dwDataSize as usize / 2))
            }
            _ => String::new(),
        };
        let _ = MappingFreePropertyBag(&bag);
        names.split('\0').filter(|l| !l.is_empty()).map(|l| short(l).to_string()).collect()
    }
}

/// The language Windows shows itself in, such as "de-DE".
fn of_windows() -> String {
    use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};
    let mut buf = [0u16; 85];
    // SAFETY: fills our buffer, at most its length.
    let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut buf), 0) };
    String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    type Log = Arc<Mutex<Vec<String>>>;
    struct Fake(&'static str, Log);
    impl Speak for Fake {
        fn speak(&mut self, text: &str, _: &mut dyn FnMut(&[f32], u32) -> bool) -> Result<(), String> {
            self.1.lock().unwrap().push(format!("{}: {text}", self.0));
            Ok(())
        }
    }

    /// Who read each sentence with `language` in Settings and Windows in `windows`, on a PC with German and Hindi voices.
    fn read(language: &'static str, windows: &str, said: &[&str]) -> Vec<String> {
        let log = Log::default();
        let (voices, notes) = (log.clone(), log.clone());
        let mut t = Tongues {
            base: Box::new(Fake("piper", log.clone())),
            language: Box::new(move || language.into()),
            windows: windows.into(),
            open: Box::new(move |l| {
                let name = [("de", "german"), ("hi", "hindi")].iter().find(|v| v.0 == l)?.1;
                Some(Box::new(Fake(name, voices.clone())))
            }),
            other: None,
            note: Box::new(move |n| notes.lock().unwrap().push(format!("note: {n}"))),
            told: false,
        };
        for s in said {
            t.speak(s, &mut |_, _| true).unwrap();
        }
        log.lock().unwrap().clone()
    }

    #[test]
    fn a_reply_is_read_by_a_voice_of_its_language() {
        assert_eq!(read("en", "en", &["यूट्यूब खोल दिया।", "One moment."]), ["hindi: यूट्यूब खोल दिया।", "piper: One moment."]);
        assert_eq!(
            read("de", "en", &["Ich habe YouTube geöffnet.", "Done."]),
            ["german: Ich habe YouTube geöffnet.", "piper: Done."]
        );
        assert_eq!(read("en", "en", &["YouTube खोला।"]), ["hindi: YouTube खोला।"]);
        // Detect in Settings and a German Windows.
        assert_eq!(read("auto", "de", &["Es ist halb sechs."]), ["german: Es ist halb sechs."]);
    }

    #[test]
    fn with_no_voice_for_it_that_is_said_once() {
        let (note, said) = (format!("note: {NO_VOICE}"), format!("piper: {NO_VOICE}"));
        assert_eq!(read("bn", "en", &["আমি ইউটিউব খুলেছি।", "আর কিছু?"]), [note.clone(), said.clone()]);
        assert_eq!(read("en", "en", &["Готово.", "YouTube открыт."]), [note.clone(), said.clone()]);
        assert_eq!(read("fr", "en", &["J'ai ouvert YouTube."]), [note, said, "piper: J'ai ouvert YouTube.".into()]);
    }

    #[test]
    fn names_in_an_english_sentence_change_no_voice() {
        for s in [
            "Playing La Vida Loca.",
            "Opened বাংলা.docx",
            "Playing आज फिर by Arijit Singh.",
            "Volume 40%.",
            "It is 5:30.",
            "Playing Für Elise by Beethoven.",
        ] {
            assert_eq!(read("en", "en", &[s]), [format!("piper: {s}")]);
        }
    }

    #[test]
    fn a_voice_that_reads_more_than_english_keeps_every_sentence() {
        let log = Log::default();
        for id in ["elevenlabs", "C:\\my voices\\piper-de"] {
            let mut v =
                beside(id, Box::new(Fake("own", log.clone())), Box::new(|| "bn".into()), 1.0, Box::new(|_| panic!("no note")));
            v.speak("আমি ইউটিউব খুলেছি।", &mut |_, _| true).unwrap();
        }
        assert_eq!(log.lock().unwrap().len(), 2);
    }
}
