//! r39l: files in any words. The small AI only fills in what is asked (count, find, read, move ...) and which file,
//! folder and line; here that is checked against the person's words and the disk, and becomes a `Look` or a `FileOp`.
//! Names, numbers and contents in an answer always come from the disk, never from the AI.

use super::look::{entries, in_folder, name_of, path_in, sort_of};
use super::*;
use serde_json::{Value, json};
use std::path::Path;

pub const PROMPT: &str = "You turn what a person says about files on their PC into JSON steps. Fill in only what is said.
do:
- count, list, newest, oldest, biggest, smallest: about the files of a folder. newest is also \"last changed\", \"touched last\".
- find: where a file is. name: the words of its name.
- read: what is written in a file. part: all, line (n is which one), first or last (n is how many lines).
- move, copy, rename, delete: file is the file, into is the folder it goes to, name is its new name.
- new_folder: name is only the folder's name.
- other: it is not about files or folders on disk.
file: a name from the list, or newest, oldest, biggest, smallest. kind: any, or the kind said. \"dont count the
subfolders\" is still a count of files. Mostly one step; two orders are two steps, in the order said. The words may be
misspelt or Banglish: koyta, koto = how many; kothay = where; rakho, dao = put; notun = new; banao = make; muche = delete.

Files: a.txt; letter.docx; old/plan.txt
Folders: old; work
Said: how many of them are word files
{\"steps\": [{\"do\": \"count\", \"kind\": \"word\"}]}
Said: the leter should be in work, move it there and make a folder done
{\"steps\": [{\"do\": \"move\", \"file\": \"letter.docx\", \"into\": \"work\"}, {\"do\": \"new_folder\", \"name\": \"done\"}]}
Said: a.txt er 2 number line ta poro
{\"steps\": [{\"do\": \"read\", \"file\": \"a.txt\", \"part\": \"line\", \"n\": 2}]}
Said: where did my plan end up
{\"steps\": [{\"do\": \"find\", \"name\": \"plan\"}]}
Said: from today a.txt is called b.txt
{\"steps\": [{\"do\": \"rename\", \"file\": \"a.txt\", \"name\": \"b.txt\"}]}
Said: press the file button
{\"steps\": [{\"do\": \"other\"}]}";

const KINDS: [&str; 11] = ["any", "text", "pdf", "picture", "video", "music", "word", "excel", "powerpoint", "zip", "folder"];
const ENDS: [&str; 20] = [
    "txt", "md", "csv", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "jpg", "jpeg", "png", "json", "log", "zip", "mp3",
    "mp4", "rtf", "exe",
];
const BEST: [&str; 4] = ["newest", "oldest", "biggest", "smallest"];

/// The JSON the AI answers in.
pub fn schema() -> Value {
    let s = json!({"type": "string"});
    let step = |does: &[&str], more: Value| {
        let mut props = json!({"do": {"enum": does}});
        for (k, v) in more.as_object().into_iter().flatten() {
            props[k] = v.clone();
        }
        let need: Vec<String> = props.as_object().into_iter().flatten().map(|(k, _)| k.clone()).collect();
        json!({"type": "object", "properties": props, "required": need})
    };
    let any = [
        step(&["count", "list", "newest", "oldest", "biggest", "smallest"], json!({"kind": {"enum": KINDS}})),
        step(&["find", "new_folder"], json!({"name": s})),
        step(&["read"], json!({"file": s, "part": {"enum": ["all", "line", "first", "last"]}, "n": {"type": "integer"}})),
        step(&["move", "copy"], json!({"file": s, "into": s})),
        step(&["rename"], json!({"file": s, "name": s})),
        step(&["delete"], json!({"file": s})),
        step(&["other"], json!({})),
    ];
    json!({"type": "object", "properties": {"steps": {"type": "array", "minItems": 1, "maxItems": 4, "items": {"anyOf": any}}},
        "required": ["steps"]})
}

/// The folder the words are about and what is in it.
#[derive(Debug, Default)]
pub struct Place {
    pub dir: Option<PathBuf>,
    /// From `dir`: "draft.txt", "notes/meeting.txt".
    pub files: Vec<String>,
    pub folders: Vec<String>,
    /// The words without the folder's path.
    pub said: String,
}

#[derive(Debug, PartialEq)]
pub enum Told {
    Look(Look),
    Do(FileOp),
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// Letters to change, add or drop to make one word the other.
pub(crate) fn apart(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut last = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let new = (last + usize::from(x != *y)).min(row[j] + 1).min(row[j + 1] + 1);
            last = std::mem::replace(&mut row[j + 1], new);
        }
    }
    row[b.len()]
}

/// The same word, a slip in it allowed ("shoping", "bugdet"), or its longer form ("taxes" for "tax").
fn like(said: &str, own: &str) -> bool {
    // They name no file but one called just that: "the older one" is not theory.txt.
    #[rustfmt::skip]
    const PLAIN: [&str; 26] = [
        "the", "and", "for", "not", "all", "file", "files", "folder", "folders", "this", "that", "one", "ones", "from", "into",
        "but", "then", "delete", "remove", "move", "put", "copy", "rename", "call", "make", "new",
    ];
    let digits = |w: &str| w.chars().filter(char::is_ascii_digit).collect::<String>();
    let (n, m) = (said.chars().count(), own.chars().count());
    // report1 is no slip of report2.
    said == own
        || !PLAIN.contains(&said)
            && (digits(said) == digits(own) || digits(said).is_empty())
            && (n >= 3 && own.starts_with(said)
                || m >= 4 && said.starts_with(own)
                || n.min(m) >= 5 && apart(said, own) <= if n.min(m) == 5 { 1 } else { 2 })
}

const DELETE: [&str; 16] = [
    "delete",
    "remove",
    "recycle",
    "trash",
    "bin",
    "rid",
    "muche",
    "mucho",
    "throw",
    "erase",
    "fele",
    "felo",
    "মুছে",
    "মুছো",
    "ডিলিট",
    "ফেলে",
];
const COPY: [&str; 6] = ["copy", "copies", "duplicate", "backup", "copied", "কপি"];

/// The word said for a kind of file and its ending: "word" for docx, "photo" for png, "pdf" for pdf.
fn kind_is(said: &str, end: &str) -> bool {
    const KIND: [(&[&str], &[&str]); 8] = [
        (&["text"], &["txt"]),
        (&["pdfs"], &["pdf"]),
        (&["picture", "photo", "image", "pic"], &["png", "jpg", "jpeg", "gif", "webp", "bmp", "heic", "tif", "tiff"]),
        (&["video", "movie"], &["mp4", "mkv", "mov", "avi", "webm", "wmv"]),
        (&["music", "song", "audio"], &["mp3", "wav", "flac", "m4a", "ogg", "wma", "aac"]),
        (&["word"], &["doc", "docx"]),
        (&["excel", "spreadsheet"], &["xls", "xlsx"]),
        (&["powerpoint"], &["ppt", "pptx"]),
    ];
    let one = said.strip_suffix('s').unwrap_or(said);
    said == end || one == end || KIND.iter().any(|(w, e)| (w.contains(&said) || w.contains(&one)) && e.contains(&end))
}

/// Name and ending of the last part, in small letters.
fn parts(f: &str) -> (String, String) {
    let last = f.rsplit(['/', '\\']).next().unwrap_or(f).to_lowercase();
    last.rsplit_once('.').map_or((last.clone(), String::new()), |(a, e)| (a.into(), e.into()))
}

/// Sorts as people count: a run of digits is a number.
fn by_name(f: &str) -> Vec<(u64, char)> {
    let mut out: Vec<(u64, char)> = vec![];
    for c in f.to_lowercase().chars() {
        match (c.to_digit(10), out.last_mut()) {
            (Some(n), Some((all, '0'))) => *all = all.saturating_mul(10).saturating_add(n.into()),
            (Some(n), _) => out.push((n.into(), '0')),
            (None, _) => out.push((0, c)),
        }
    }
    out
}

/// Where the words of `name` stand in `said`, one after another.
fn runs(said: &[String], name: &[String], same: impl Fn(&str, &str) -> bool) -> Vec<std::ops::Range<usize>> {
    if name.is_empty() {
        return vec![];
    }
    let fits = |i: &usize| said[*i..].iter().zip(name).all(|(s, n)| same(s, n));
    (0..(said.len() + 1).saturating_sub(name.len())).filter(fits).map(|i| i..i + name.len()).collect()
}

/// r39u: an order that changes files, as it was said.
struct Order {
    said: Vec<String>,
    /// Which words of `said` are only where it goes or its new name.
    to: Vec<usize>,
    /// What the steps change, as on the list.
    acted: Vec<String>,
}

/// Words that may be about files on disk, though no fixed phrase knows them. Quoted text to write is no file.
pub fn about(request: &str) -> bool {
    const NOT: [&str; 9] = ["menu", "tab", "button", "explorer", "manager", "box", "page", "upload", "attach"];
    // A reason is for the AI to think about, no order and no look.
    if request.trim_start().to_lowercase().starts_with("why ") {
        return false;
    }
    if path_in(request).is_some() {
        return true;
    }
    let mut r = request.to_lowercase();
    for (a, b) in crate::effects::quoted(request).into_iter().rev() {
        if r.is_char_boundary(a) && r.is_char_boundary(b.min(r.len())) && !request[a..b].contains('.') {
            r.replace_range(a..b, "");
        }
    }
    let w: Vec<&str> = r.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric())).collect();
    let named = w.iter().any(|w| w.rsplit_once('.').is_some_and(|(n, e)| !n.is_empty() && ENDS.contains(&e)));
    let spoken = ["file", "files", "folder", "folders", "filer", "folderer", "subfolders", "documents", "downloads"];
    named || w.iter().any(|x| spoken.contains(x)) && !w.iter().any(|x| NOT.contains(x))
}

/// The folder named, looked into two levels deep. A folder set to Never is not listed.
pub fn place(request: &str, folders: &[(String, Access)]) -> Place {
    let mut p = Place { said: request.trim().into(), ..Default::default() };
    if let Some((start, end, path)) = path_in(request) {
        let file = path.is_file() || !path.is_dir() && path.extension().is_some();
        let name = if file { name_of(&path) } else { String::new() };
        p.dir = if file { path.parent().map(Path::to_path_buf) } else { Some(path) };
        p.said = format!("{}{}{}", &request[..start], if file { &name } else { "this folder" }, &request[end..]);
    } else if let Some((rest, dir)) = in_folder(request) {
        (p.dir, p.said) = (Some(dir), rest.trim().into());
    }
    let Some(d) = p.dir.as_ref().filter(|d| !look::closed(d, folders)) else { return p };
    let most = Duration::from_secs(1);
    let all = entries(d, folders, true, most).or_else(|| entries(d, folders, false, most)).unwrap_or_default();
    let mut all: Vec<(usize, SystemTime, String, bool)> = all
        .into_iter()
        .filter_map(|(f, dir)| {
            let rel = f.path.strip_prefix(d).ok()?.to_string_lossy().replace('\\', "/");
            let deep = rel.matches('/').count();
            (deep < 3).then_some((deep, f.modified, rel, dir))
        })
        .collect();
    // What the words name first, then what lies on top, then the newest.
    let said = words(&p.said);
    let hit = |n: &str| words(n).iter().any(|w| w.len() > 2 && said.iter().any(|s| like(s, w)));
    all.sort_by_key(|x| (!hit(&x.2), x.0, std::cmp::Reverse(x.1)));
    let mut most = [40, 40];
    all.retain(|x| {
        let left = &mut most[usize::from(x.3)];
        let keep = *left > 0;
        *left -= usize::from(keep);
        keep
    });
    // Listed by name, photo2 before photo10: "call them a, b and c" goes by that order.
    all.sort_by_cached_key(|x| (!hit(&x.2), x.0, by_name(&x.2)));
    for (_, _, name, dir) in all {
        if dir { &mut p.folders } else { &mut p.files }.push(name);
    }
    p
}

impl Place {
    /// What the AI is told.
    pub fn text(&self) -> String {
        let list = |v: &[String]| if v.is_empty() { "not known".into() } else { v.join("; ") };
        format!("Files: {}\nFolders: {}\nSaid: {}", list(&self.files), list(&self.folders), self.said)
    }

    /// The one of `all` a name means: itself, its last part, its name without the ending, else the only one like it.
    fn one<'a>(all: &'a [String], name: &str) -> Option<&'a String> {
        let n = name.trim().trim_end_matches(['/', '\\']).replace('\\', "/").to_lowercase();
        let last = |x: &str| x.rsplit('/').next().unwrap_or(x).to_lowercase();
        let stem = |x: &str| last(x).rsplit_once('.').map_or_else(|| last(x), |s| s.0.to_string());
        let only = |f: &dyn Fn(&String) -> bool| {
            let mut it = all.iter().filter(|x| f(x));
            it.next().filter(|_| it.next().is_none())
        };
        all.iter()
            .find(|x| x.to_lowercase() == n)
            .or_else(|| only(&|x| last(x) == n))
            .or_else(|| only(&|x| stem(x) == n))
            .or_else(|| {
                let own = words(&n);
                only(&|x| !own.is_empty() && own.iter().all(|w| words(&last(x)).iter().any(|o| like(w, o))))
            })
    }

    /// The person's words name it, slips allowed.
    fn named(&self, name: &str) -> bool {
        const ENDS: [&str; 6] = ["txt", "pdf", "docx", "the", "file", "folder"];
        let said = words(&self.said);
        let last = name.rsplit('/').next().unwrap_or(name);
        words(last).iter().any(|w| !ENDS.contains(&w.as_str()) && said.iter().any(|s| like(s, w)))
    }

    /// "write 'delete draft.txt' in sc board", "read draft.txt": nothing in it changes a file, whatever the AI made of it.
    fn only_words(&self) -> bool {
        const WRITE: [&str; 6] = ["write", "type", "say", "tell", "reply", "google"];
        const LOOK: [&str; 7] = ["read", "show", "open", "count", "find", "list", "search"];
        let w = words(&self.said);
        let first = w.iter().find(|x| *x != "please").map_or("", String::as_str);
        let one = !self.said.contains(',') && !w.iter().any(|x| ["and", "then", "er", "or"].contains(&x.as_str()));
        WRITE.contains(&first) || LOOK.contains(&first) && one
    }

    fn order(&self, steps: &[Value]) -> Order {
        let said = words(&self.said);
        let mut to = vec![];
        for s in steps {
            let name = s["into"].as_str().or_else(|| s["name"].as_str().filter(|_| s["do"] == "rename")).unwrap_or("");
            let own = words(name.strip_suffix(" folder").unwrap_or(name));
            let all = runs(&said, &own, like);
            let lead = |i: usize| {
                let w = said[..i].iter().rev().find(|w| !["the", "my", "a", "folder"].contains(&w.as_str()));
                w.is_some_and(|w| ["to", "into", "in", "inside", "under", "as", "called"].contains(&w.as_str()))
            };
            if let Some(r) = all.iter().rev().find(|r| lead(r.start)).or(all.last()) {
                to.extend(r.clone());
                to.extend(Some(r.end).filter(|&i| said.get(i).is_some_and(|w| w == "folder")));
            }
        }
        let acted = steps.iter().filter(|s| s["do"] != "new_folder").filter_map(|s| s["file"].as_str());
        let acted = acted.filter_map(|f| self.listed(f, &said)).cloned().collect();
        Order { said, to, acted }
    }

    /// What is on the list under the name the AI gave; a folder when "the notes folder" is said.
    fn listed(&self, name: &str, said: &[String]) -> Option<&String> {
        let folder = || Self::one(&self.folders, name);
        let is = folder().is_some_and(|f| self.says_folder(f, said));
        if is { folder() } else { Self::one(&self.files, name).or_else(folder) }
    }

    fn says_folder(&self, f: &str, said: &[String]) -> bool {
        let last = f.rsplit('/').next().unwrap_or(f);
        let at = |i: usize| said.get(i).is_some_and(|w| w == "folder");
        runs(said, &words(last), like)
            .iter()
            .any(|r| at(r.end) || r.start > 0 && at(r.start - 1) && said.get(r.start.wrapping_sub(2)).is_none_or(|w| w != "this"))
    }

    /// Which words said name `f` (its folders too), without where it goes.
    fn hits(&self, f: &str, o: &Order) -> Vec<usize> {
        let dir = self.folders.iter().any(|x| x == f);
        let (stem, end) = if dir { (f.to_lowercase(), String::new()) } else { parts(f) };
        let mut own = words(&stem);
        own.extend(words(f.rsplit_once('/').map_or("", |x| x.0)));
        let folder = dir && self.says_folder(f, &o.said);
        let is = |w: &String| own.iter().any(|x| like(w, x)) || !end.is_empty() && kind_is(w, &end) || folder && w == "folder";
        (0..o.said.len()).filter(|i| !o.to.contains(i) && is(&o.said[*i])).collect()
    }

    /// Words of the name not said at all, and those not said to the letter.
    fn missed(&self, f: &str, o: &Order) -> (usize, usize) {
        let dir = self.folders.iter().any(|x| x == f);
        let whole = if dir { f.to_lowercase() } else { format!("{} {}", f.rsplit_once('/').map_or("", |x| x.0), parts(f).0) };
        let said: Vec<&String> = (0..o.said.len()).filter(|i| !o.to.contains(i)).map(|i| &o.said[i]).collect();
        let own = words(&whole);
        let without = |t: &dyn Fn(&str, &str) -> bool| own.iter().filter(|x| !said.iter().any(|w| t(w, x))).count();
        (without(&like), without(&|a, b| a == b))
    }

    /// Where the whole name with its ending is said, not as a part of a longer name on the list.
    fn whole(&self, f: &str, o: &Order) -> Vec<std::ops::Range<usize>> {
        let last = |x: &str| words(x.rsplit('/').next().unwrap_or(x));
        let at = |x: &str| runs(&o.said, &last(x), |a, b| a == b);
        if parts(f).1.is_empty() {
            return vec![];
        }
        let longer: Vec<_> = self.files.iter().filter(|g| last(g).len() > last(f).len()).flat_map(|g| at(g)).collect();
        let free = |r: &std::ops::Range<usize>| {
            !r.clone().any(|i| o.to.contains(&i)) && !longer.iter().any(|l| l.start <= r.start && r.end <= l.end)
        };
        at(f).into_iter().filter(free).collect()
    }

    /// The first run of words that says the file's own name.
    fn at(&self, f: &str, o: &Order) -> Option<std::ops::Range<usize>> {
        if let Some(r) = self.whole(f, o).first() {
            return Some(r.clone());
        }
        let own = words(&parts(f).0);
        // "IMG_001 is the cat, IMG_002 the dog": its own words, not the first "img".
        let own_run =
            runs(&o.said, &own, |a, b| a == b).into_iter().find(|r| own.len() > 1 && !r.clone().any(|i| o.to.contains(&i)));
        if own_run.is_some() {
            return own_run;
        }
        let hits = self.hits(f, o);
        let start = *hits.iter().find(|&&i| own.iter().any(|x| like(&o.said[i], x)))?;
        let end = (start..o.said.len()).find(|i| !hits.contains(i)).unwrap_or(o.said.len());
        Some(start..end)
    }

    /// "the three .md files", "all pdfs": just as many as said lie there, and the steps take every one.
    fn all_of_a_kind(&self, f: &str, o: &Order) -> bool {
        const BUT: [&str; 13] = [
            "except",
            "excluding",
            "without",
            "not",
            "don",
            "dont",
            "never",
            "skip",
            "besides",
            "unless",
            "but",
            "chara",
            "bade",
        ];
        const COUNT: [&str; 9] = ["two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
        let (end, dir) = (parts(f).1, f.rsplit_once('/').map(|x| x.0));
        let Some(kind) = o.said.iter().enumerate().find(|(i, w)| !o.to.contains(i) && !end.is_empty() && kind_is(w, &end)) else {
            return false;
        };
        let mut same = self.files.iter().filter(|g| g.rsplit_once('/').map(|x| x.0) == dir && kind_is(kind.1, &parts(g).1));
        let n = same.clone().count();
        // The count stands before the kind: "the three .md files".
        let said = o.said[..kind.0].iter().rev().take(3).any(|w| {
            w == "all" || w == "every" || w.parse() == Ok(n) || COUNT.iter().position(|c| c == w).is_some_and(|i| i + 2 == n)
        });
        said && same.all(|g| o.acted.contains(g)) && !o.said.iter().any(|w| BUT.contains(&w.as_str()))
    }

    /// The words mean this one and no other on the list as well.
    fn sure(&self, f: &str, o: &Order) -> bool {
        let Some(at) = self.at(f, o) else { return self.all_of_a_kind(f, o) };
        let (hits, whole) = (self.hits(f, o), !self.whole(f, o).is_empty());
        let word = |i: usize| o.said.get(i).map_or("", String::as_str);
        if !whole {
            // "invoice 2023" is not invoice-2024.txt.
            let number = |i: usize| {
                !hits.contains(&i) && !o.to.contains(&i) && !word(i).is_empty() && word(i).bytes().all(|b| b.is_ascii_digit())
            };
            if number(at.end) || at.start > 0 && number(at.start - 1) {
                return false;
            }
            // Another name with its ending is said: "draft.pdf" is not draft.txt.
            let own = words(f.rsplit('/').next().unwrap_or(f));
            let mut i = 0;
            for t in self.said.split_whitespace() {
                let t = t.trim_matches(|c: char| !c.is_alphanumeric());
                let w = words(t);
                let r = i..i + w.len();
                i = r.end;
                let end = parts(t).1;
                let named = (2..=5).contains(&end.len()) && end.chars().all(char::is_alphanumeric) && t.len() > end.len() + 1;
                if named && r.contains(&at.start) && !(w.len() == own.len() && w.iter().zip(&own).all(|(a, b)| like(a, b))) {
                    return false;
                }
            }
        }
        // "in the notes folder", "notes theke": it lies there.
        let dirs = words(if self.folders.iter().any(|x| x == f) { f } else { f.rsplit_once('/').map_or("", |x| x.0) });
        let known = |w: &str| self.folders.iter().any(|g| words(&parts(g).0).iter().any(|x| x == w));
        for i in 0..o.said.len() {
            let from = ["in", "from", "inside", "under"].contains(&word(i));
            let j = if from { (i + 1..).find(|&j| !["the", "my", "folder"].contains(&word(j))).unwrap_or(i) } else { i };
            let there = from && (word(j + 1) == "folder" || known(word(j))) || word(i + 1) == "theke" && known(word(i));
            if there && word(j) != "this" && !o.to.contains(&j) && !at.contains(&j) && !dirs.iter().any(|d| like(word(j), d)) {
                return false;
            }
        }
        #[rustfmt::skip]
        const MANY: [&str; 12] = ["both", "all", "every", "each", "two", "three", "four", "shob", "sob", "gula", "gulo", "duita"];
        let plural = |w: &str| w.len() > 3 && w.ends_with('s') && !words(f).iter().any(|x| x == w);
        let many = o.said.iter().any(|w| MANY.contains(&w.as_str())) || hits.iter().any(|&i| plural(word(i)));
        let mine = self.missed(f, o);
        let last = |x: &str| x.rsplit('/').next().unwrap_or(x).to_lowercase();
        let others = self.files.iter().chain(&self.folders);
        !others.filter(|g| *g != f && (!whole || last(g) == last(f)) && !(many && o.acted.contains(g))).any(|g| {
            let theirs = self.hits(g, o);
            hits.iter().all(|i| theirs.contains(i)) && !(hits.len() == theirs.len() && mine < self.missed(g, o))
        })
    }

    /// "everything but draft.txt", "don't delete draft.txt", "draft.txt chara", "draft.txt no wait", "never mind".
    fn kept(&self, f: &str, o: &Order, does: &str) -> bool {
        const VERBS: [&str; 8] = ["move", "put", "copy", "rename", "call", "stick", "drop", "send"];
        const NOT: [&str; 10] = ["except", "excluding", "without", "not", "don", "dont", "never", "skip", "besides", "unless"];
        let Some(at) = self.at(f, o) else { return false };
        let w: Vec<&str> = o.said.iter().map(String::as_str).collect();
        let ends: [&[&str]; 9] = [
            &["don", "t"],
            &["dont"],
            &["never", "mind"],
            &["nevermind"],
            &["leave", "it"],
            &["forget", "it"],
            &["cancel", "that"],
            &["cancel", "it"],
            &["no"],
        ];
        if at.end < w.len() && ends.iter().any(|e| w.ends_with(e)) {
            return true;
        }
        let next = w[at.end..].iter().find(|x| !["ta", "file", "ke", "the"].contains(*x));
        if next
            .is_some_and(|x| ["chara", "charao", "bade", "rekhe", "na", "no", "wait", "sorry", "stays", "ছাড়া", "বাদে"].contains(x))
            || w[at.end..].windows(2).any(|p| ["koro", "korbe", "korben", "korio", "koren"].contains(&p[0]) && p[1] == "na")
            || w[at.end..].iter().any(|x| ["korona", "koriona"].contains(x))
        {
            return true;
        }
        for k in (0..at.start).rev() {
            if DELETE.contains(&w[k]) || VERBS.contains(&w[k]) {
                return w[k.saturating_sub(2)..k].iter().any(|x| ["don", "dont", "not", "never"].contains(x));
            }
            if w[k] == "but" {
                return w[..k].iter().any(|x| ["all", "everything", "anything", "every", "nothing"].contains(x));
            }
            if ["and", "then"].contains(&w[k]) || ["need", "want", "use"].iter().any(|n| w[k].starts_with(n)) {
                return false;
            }
            // "leave draft.txt where it is but put a copy in old".
            let stays = w[k] == "keep" && does == "delete" || w[k] == "leave" && does != "copy";
            if NOT.contains(&w[k]) || stays {
                return true;
            }
        }
        false
    }

    /// "the last line of draft.txt", "hi from draft.txt", "draft.txt er sesh line": something in the file.
    fn inside(&self, f: &str, o: &Order) -> bool {
        let Some(at) = self.at(f, o) else { return false };
        let w: Vec<&str> = o.said.iter().map(String::as_str).collect();
        let small = |x: &&str| ["the", "my", "file", "folder", "document", "called", "named"].contains(x);
        let mut before = w[..at.start].iter().rev().skip_while(|x| small(x));
        let lead = before.next().is_some_and(|x| ["of", "from", "in", "inside"].contains(x));
        let whole = |x: &&str| ["rid", "all", "both", "name"].contains(x) || COPY.contains(x);
        let mut next = w[at.end..].iter().skip_while(|x| ["ta", "file"].contains(*x));
        lead && !before.next().is_some_and(whole)
            || next.next().is_some_and(|x| ["er", "theke", "s"].contains(x)) && !next.take(2).any(|x| COPY.contains(x))
    }

    /// The newest, oldest, biggest or smallest of the kind said, when that is said and only one is.
    fn best(&self, name: &str, d: &Path, o: &Order, folders: &[(String, Access)]) -> Result<PathBuf, String> {
        let which = || Err(format!("Which file in {} do you mean? Please say its name.", name_of(d)));
        let own: &[&str] = match name {
            "newest" => &["newest", "latest", "last", "recent", "newer", "notun", "youngest"],
            "oldest" => &["oldest", "old", "older", "purono", "earliest", "first"],
            "biggest" => &["biggest", "largest", "big", "bigger", "boro", "heaviest", "large", "longest"],
            _ => &["smallest", "small", "smaller", "choto", "tiniest", "lightest", "littlest", "shortest"],
        };
        let Some(at) = o.said.iter().position(|w| own.contains(&w.as_str())) else { return which() };
        const SEVERAL: [&str; 12] =
            ["two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "second", "third", "few"];
        let several = |w: &String| {
            SEVERAL.contains(&w.as_str()) || w.starts_with(|c: char| ('2'..='9').contains(&c) || c == '1' && w.len() > 1)
        };
        if o.said[at.saturating_sub(1)..(at + 2).min(o.said.len())].iter().any(several) {
            return which();
        }
        let all: Vec<_> =
            entries(d, folders, false, look::SLOW).unwrap_or_default().into_iter().filter(|x| !x.1).map(|x| x.0).collect();
        let end = |p: &Path| p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        // A kind said, there or not: "the oldest pdf" is never a picture.
        let kind = (0..o.said.len()).filter(|i| !o.to.contains(i)).map(|i| o.said[i].as_str()).find(|w| {
            let w = w.strip_suffix('s').unwrap_or(w);
            KINDS[1..10].contains(&w)
                || ["photo", "image", "movie", "song", "spreadsheet"].contains(&w)
                || all.iter().any(|f| end(&f.path) == w)
        });
        let all = all.into_iter().filter(|f| kind.is_none_or(|k| kind_is(k, &end(&f.path))));
        let best = match name {
            "newest" => all.max_by_key(|f| f.modified),
            "oldest" => all.min_by_key(|f| f.modified),
            "biggest" => all.max_by_key(|f| f.bytes),
            _ => all.min_by_key(|f| f.bytes),
        };
        best.map(|f| f.path).ok_or_else(|| format!("There are no {} files in {}.", kind.unwrap_or("such"), name_of(d)))
    }

    /// The file an order changes. None: it is about something in the file; Err: one short question.
    fn changed(&self, name: &str, does: &str, o: &Order, folders: &[(String, Access)]) -> Result<Option<PathBuf>, String> {
        if let (Some(d), true) = (&self.dir, BEST.contains(&name)) {
            return self.best(name, d, o, folders).map(Some);
        }
        let listed = self.listed(name, &o.said).cloned();
        // With no folder named only a whole name will do.
        let there = listed.is_some();
        let f = listed.unwrap_or_else(|| name_of(Path::new(name)));
        // "empty the old folder": the folder itself stays.
        let empties = self.folders.contains(&f) && o.said.iter().any(|w| ["empty", "clear", "clean"].contains(&w.as_str()));
        if does != "rename" && (empties || self.inside(&f, o)) {
            return Ok(None);
        }
        let whole = if self.dir.is_some() { there } else { !self.whole(&f, o).is_empty() };
        if !name.is_empty() && (self.kept(&f, o, does) || !whole || !self.sure(&f, o)) {
            let like: Vec<String> =
                self.files.iter().chain(&self.folders).filter(|g| !self.hits(g, o).is_empty()).take(5).cloned().collect();
            let does = if does == "delete" { "delete" } else { "take" };
            return Err(match like.is_empty() {
                true => format!("Which file should I {does}?"),
                false => format!("Which file should I {does}: {}?", like.join(", ")),
            });
        }
        match (&self.dir, name.is_empty()) {
            (Some(d), false) => Ok(Some(d.join(f.replace('/', "\\")))),
            // Never a path of the AI's own.
            _ => self.file(&f, false, folders).map(Some),
        }
    }

    /// A file said by its whole name, or a second folder, that no step takes care of: asked, never "done" without it.
    fn left_out(&self, o: &Order, all: &[Told]) -> Option<String> {
        let last = |x: &str| x.rsplit('/').next().unwrap_or(x).to_lowercase();
        let done = |g: &String| {
            o.acted.iter().any(|a| last(a) == last(g))
                || all.iter().any(|t| match t {
                    Told::Look(Look { ask: Ask::Read(p, _), .. }) => name_of(p).to_lowercase() == last(g),
                    Told::Look(Look { ask: Ask::Named(n), .. }) => n.to_lowercase() == last(g),
                    _ => false,
                })
        };
        if let Some(g) = self.files.iter().find(|g| !self.whole(g, o).is_empty() && !done(g) && !self.kept(g, o, "delete")) {
            return Some(format!("What should I do with {}?", last(g)));
        }
        let (.., p) = path_in(&self.said)?;
        let used = all.iter().any(|t| match t {
            Told::Do(FileOp::Move { into, .. } | FileOp::Copy { into, .. }) => into
                .to_string_lossy()
                .trim_end_matches('\\')
                .eq_ignore_ascii_case(p.to_string_lossy().replace('/', "\\").trim_end_matches('\\')),
            _ => false,
        });
        (!used).then(|| format!("What should I do in {}?", p.display()))
    }

    /// The file meant, as a full path; Err: one short question.
    fn file(&self, name: &str, asks: bool, folders: &[(String, Access)]) -> Result<PathBuf, String> {
        let which = |n: &str| match self.files.is_empty() {
            true => format!("Which file do you mean by \"{n}\"?"),
            false => format!("Which file do you mean: {}?", self.files.iter().take(5).cloned().collect::<Vec<_>>().join(", ")),
        };
        if name.trim().is_empty() {
            return Err(which("it"));
        }
        if let (Some(d), true) = (&self.dir, BEST.contains(&name)) {
            let all = entries(d, folders, false, look::SLOW).unwrap_or_default();
            let all = all.into_iter().filter(|x| !x.1).map(|x| x.0);
            let best = match name {
                "newest" => all.max_by_key(|f| f.modified),
                "oldest" => all.min_by_key(|f| f.modified),
                "biggest" => all.max_by_key(|f| f.bytes),
                _ => all.min_by_key(|f| f.bytes),
            };
            return best.map(|f| f.path).ok_or_else(|| format!("There are no files in {}.", name_of(d)));
        }
        let listed = Self::one(&self.files, name).or_else(|| if asks { None } else { Self::one(&self.folders, name) });
        match (&self.dir, listed) {
            (Some(d), Some(f)) if self.named(f) => Ok(d.join(f.replace('/', "\\"))),
            (Some(_), _) => Err(which(name)),
            (None, _) if !self.named(name) => Err(which(name)),
            (None, _) => the_file(Path::new(name.trim()), None, folders),
        }
    }

    /// The folder something goes to: one there, one made just before, or a usual one. Err: one short question.
    fn into(&self, name: &str, made: &[PathBuf], o: &Order) -> Result<PathBuf, String> {
        let name = name.trim().trim_end_matches(['/', '\\']);
        let bare = name.strip_suffix(" folder").unwrap_or(name);
        if let Some(m) = made.iter().find(|m| name_of(m).eq_ignore_ascii_case(bare)) {
            return Ok(m.clone());
        }
        if let (Some(d), Some(f)) = (&self.dir, Self::one(&self.folders, bare))
            && self.named(f)
        {
            // "the trip folder" with two of them: which one is asked.
            let free = Order { said: o.said.clone(), to: vec![], acted: vec![] };
            let (hits, mine) = (self.hits(f, &free), self.missed(f, &free));
            let twin = self.folders.iter().find(|g| {
                let theirs = self.hits(g, &free);
                *g != f
                    && hits.iter().all(|i| theirs.contains(i))
                    && !(hits.len() == theirs.len() && mine < self.missed(g, &free))
            });
            return match twin {
                Some(g) => Err(format!("Which folder should it go to: {f} or {g}?")),
                None => Ok(d.join(f.replace('/', "\\"))),
            };
        }
        // A whole path only as it was said.
        let typed = |p: &Path| !bare.contains(':') || !runs(&o.said, &words(&p.to_string_lossy()), |a, b| a == b).is_empty();
        match super::folder(bare).filter(|p| p.is_absolute() && self.named(&name_of(p)) && typed(p)) {
            Some(p) => Ok(p),
            None if bare.is_empty() => Err("Which folder should it go to?".into()),
            None => Err(format!("There is no folder {bare} there. Which folder should it go to?")),
        }
    }

    /// The AI's steps as looks and file actions. None: it is not about files; Err: one short question or why not.
    pub fn told(&self, out: &Value, asks: bool, folders: &[(String, Access)]) -> Option<Result<Vec<Told>, String>> {
        let steps = out["steps"].as_array()?;
        if steps.is_empty() || steps.iter().any(|s| s["do"] == "other") {
            return None;
        }
        if self.dir.as_ref().is_some_and(|d| look::closed(d, folders)) {
            return Some(Err(look::NEVER.into()));
        }
        let (mut all, mut made) = (vec![], vec![]);
        // "drop a copy in old, all in D:\\work" makes no folder "all": only when making one is said.
        const MAKE: [&str; 12] =
            ["make", "create", "new", "set", "add", "need", "want", "banao", "baniye", "notun", "build", "start"];
        let makes = words(&self.said).iter().any(|w| MAKE.contains(&w.as_str()));
        let order = self.order(steps);
        for s in steps.iter().filter(|s| makes || s["do"] != "new_folder") {
            match self.step(s, asks, folders, &made, &order) {
                Ok(Some(t)) => {
                    if let Told::Do(FileOp::NewFolder { path }) = &t {
                        made.push(path.clone());
                    }
                    if !all.contains(&t) {
                        all.push(t);
                    }
                }
                Ok(None) => return None,
                Err(q) => return Some(Err(q)),
            }
        }
        if all.iter().any(|t| matches!(t, Told::Do(_)))
            && let Some(q) = self.left_out(&order, &all)
        {
            return Some(Err(q));
        }
        if all.is_empty() { None } else { Some(Ok(all)) }
    }

    fn step(
        &self,
        s: &Value,
        asks: bool,
        folders: &[(String, Access)],
        made: &[PathBuf],
        o: &Order,
    ) -> Result<Option<Told>, String> {
        let t = |k: &str| s[k].as_str().unwrap_or("").trim();
        let any = || sort_of(&["file"]).expect("files are a kind");
        // r39w: "how many files are in the notes folder": that folder, not the one around it.
        let inner = |f: &&String| {
            runs(&o.said, &words(f.rsplit('/').next().unwrap_or(f)), |a, b| a == b).iter().any(|r| {
                let near = |i: usize, l: &[&str]| o.said.get(i).is_some_and(|w| l.contains(&w.as_str()));
                near(r.end, &["folder"]) || r.start > 0 && near(r.start - 1, &["inside", "in"])
            })
        };
        let mut all = self.folders.iter().filter(inner);
        let one = all.next().filter(|_| all.next().is_none());
        let dir = self.dir.as_ref().map(|d| one.map_or(d.clone(), |f| d.join(f.replace('/', "\\"))));
        let look = |ask, sort| {
            let dir = if matches!(ask, Ask::Named(_) | Ask::Read(..)) { self.dir.clone() } else { dir.clone() };
            Ok(Some(Told::Look(Look { ask, sort, dir, inside: self.deep() })))
        };
        let does = t("do");
        // A question changes nothing: where the file is, is its answer.
        let does = if asks && ["move", "copy", "rename", "delete", "new_folder"].contains(&does) { "find" } else { does };
        if ["move", "copy", "rename", "delete", "new_folder"].contains(&does) && self.only_words() {
            return Ok(None);
        }
        let ask = match does {
            "count" => Ask::Count,
            "list" => Ask::List,
            "newest" => Ask::Newest,
            "oldest" => Ask::Oldest,
            "biggest" => Ask::Biggest,
            "smallest" => Ask::Smallest,
            "find" => {
                let name = if t("name").is_empty() { t("file") } else { t("name") };
                // A name on the list is it; else the words said for it ("tax" of "the tax thing").
                let name = match Self::one(&self.files, name).filter(|f| self.named(f)) {
                    Some(f) => f.rsplit('/').next().unwrap_or(f).to_string(),
                    None => {
                        const NOT: [&str; 7] = ["file", "files", "folder", "the", "my", "thing", "a"];
                        let w: Vec<String> = words(name).into_iter().filter(|w| !NOT.contains(&w.as_str())).collect();
                        w.join(" ")
                    }
                };
                // "which file did i touch last": no name in it, the newest is meant.
                let last = ["last", "latest", "newest", "recent", "recently", "notun"];
                if self.dir.is_some()
                    && Self::one(&self.files, &name).is_none()
                    && words(&self.said).iter().any(|w| last.contains(&w.as_str()))
                {
                    return look(Ask::Newest, any());
                }
                if name.is_empty() || !self.named(&name) {
                    return Ok(None);
                }
                return look(Ask::Named(name), any());
            }
            "read" => {
                let n = s["n"].as_u64().unwrap_or(1).clamp(1, 1000) as usize;
                let lines = match t("part") {
                    // r39w: a number that is no line's ("for week 3") reads the whole file.
                    "line"
                        if s["n"].as_u64().is_some_and(|n| n > 0)
                            && o.said.iter().any(|w| like(w, "line") || w == "row" || w.starts_with("লাইন")) =>
                    {
                        Lines::At(n)
                    }
                    "first" => Lines::First(n),
                    "last" => Lines::Last(n),
                    _ => Lines::All,
                };
                return look(Ask::Read(self.file(t("file"), true, folders)?, lines), any());
            }
            "move" | "copy" => {
                // "put a copy of draft.txt in old": the file itself stays where it is.
                let own = words(t("file"));
                let says = |l: &[&str]| o.said.iter().any(|w| l.contains(&w.as_str()) && !own.contains(w));
                // "but keep the one that is there": the file stays where it is, so a copy goes.
                let kept =
                    |w: &[String]| ["keep", "leave"].contains(&w[0].as_str()) && ["one", "original"].contains(&w[2].as_str());
                let copies = says(&COPY) || o.said.windows(3).any(kept);
                let does = if does == "move" && copies && !says(&["move"]) { "copy" } else { does };
                // r39w: and a copy only when one is said, or the file is to stay.
                let stays = says(&COPY) || says(&["leave", "keep", "stay", "also", "too", "another"]);
                // r39zd: and only when a word says so: "back up draft.txt to old", "paste it" never take the file away.
                let goes = says(&["move", "put", "shift", "stick", "drop", "throw", "place", "sorao", "rakho"])
                    && !says(&["back", "paste", "clone", "spare"]);
                let does = if does == "copy" && !stays && goes { "move" } else { does };
                let Some(path) = self.changed(t("file"), does, o, folders)? else { return Ok(None) };
                let into = self.into(t("into"), made, o)?;
                let op = match does {
                    "move" => FileOp::Move { path, into, replace: false },
                    _ => FileOp::Copy { path, into, replace: false },
                };
                return Ok(Some(Told::Do(op)));
            }
            "rename" => {
                let Some(path) = self.changed(t("file"), does, o, folders)? else { return Ok(None) };
                let mut to = self.new_name(t("name"), &name_of(&path))?;
                // "call it plan": it keeps its ending.
                if let (None, Some(e)) = (Path::new(&to).extension(), path.extension()) {
                    to = format!("{to}.{}", e.to_string_lossy());
                }
                return Ok(Some(Told::Do(FileOp::Rename { path, to })));
            }
            "delete" => {
                if !o.said.iter().any(|w| DELETE.contains(&w.as_str())) {
                    return Ok(None);
                }
                let path = self.changed(t("file"), does, o, folders)?;
                return Ok(path.map(|path| Told::Do(FileOp::Recycle { path, permanent: false })));
            }
            "new_folder" => {
                let name = self.new_name(t("name"), "")?;
                let Some(d) = &self.dir else { return Err("Where should I make the folder?".into()) };
                // "a folder trips in the notes folder": inside that one.
                let lead = |i: usize| {
                    let w = o.said[..i].iter().rev().find(|w| !["the", "my", "folder"].contains(&w.as_str()));
                    w.is_some_and(|w| ["in", "inside", "under"].contains(&w.as_str()))
                };
                let said = |g: &&String| {
                    let own = words(g.rsplit('/').next().unwrap_or(g));
                    runs(&o.said, &own, |a, b| a == b).iter().any(|r| lead(r.start) && !o.to.contains(&r.start))
                };
                let within: Vec<&String> = self.folders.iter().filter(said).collect();
                let path = match within[..] {
                    [] => d.join(name),
                    [g] => d.join(g.replace('/', "\\")).join(name),
                    _ => return Err("Which folder should it be made in?".into()),
                };
                return Ok(Some(Told::Do(FileOp::NewFolder { path })));
            }
            _ => return Ok(None),
        };
        if self.dir.is_none() {
            return Err("Which folder do you mean?".into());
        }
        let kind = match (does, t("kind")) {
            (_, "folder") => sort_of(&["folders"]),
            (_, k) => {
                // The kind said, when the AI missed it or gave another; r39s: any ending is a kind ("csv files").
                let ending = |w: &str| ENDS.contains(&w).then(|| sort_of(&[&format!(".{w}"), "files"]))?;
                let said = words(&self.said);
                let mut said = said.iter().filter_map(|w| sort_of(&[w.as_str(), "files"]).or_else(|| ending(w))).peekable();
                let own = sort_of(&[k, "files"]);
                let first = said.peek().cloned();
                if own.is_some() && said.any(|s| Some(s) == own) { own } else { first.or(own) }
            }
        };
        look(ask, kind.unwrap_or_else(any))
    }

    /// The folders inside count only when that is said, and not when they are said to be left out.
    fn deep(&self) -> bool {
        let w = words(&self.said);
        let has = |l: &[&str]| w.iter().any(|x| l.contains(&x.as_str()));
        let inside =
            has(&["subfolder", "subfolders", "everywhere", "altogether"]) || self.said.to_lowercase().contains("folders inside");
        inside && !has(&["not", "dont", "don", "only", "just", "without", "no", "na", "except", "ignore", "directly", "skip"])
    }

    /// A new name only in the person's own words.
    fn new_name(&self, name: &str, old: &str) -> Result<String, String> {
        let name = name.trim().trim_matches(['"', '\'', '/', '\\']);
        let said = words(&self.said);
        let own = words(name);
        // The ending may be added by the AI.
        let own = match name.rsplit_once('.') {
            Some((_, e)) if own.len() > 1 && !said.contains(&e.to_lowercase()) => &own[..own.len() - 1],
            _ => &own[..],
        };
        // "to .txt", "add _2026": the rest of the name is the old one's.
        let kept = words(old);
        let fits = own.iter().all(|w| said.contains(w) || kept.contains(w)) && own.iter().any(|w| said.contains(w));
        let fits = fits && name != old;
        let bad = name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']);
        if fits && !bad { Ok(name.into()) } else { Err("What name should it get?".into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sc-told-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(d.join("notes")).unwrap();
        for f in ["draft.txt", "budget.txt", "notes/meeting.txt", "Work plan.docx"] {
            std::fs::write(d.join(f), "one\ntwo").unwrap();
        }
        d
    }

    #[test]
    fn the_ais_steps_are_held_to_the_words_and_the_disk() {
        let d = stage("steps");
        let run = |said: &str, steps: Value| {
            place(&said.replace("{d}", &d.display().to_string()), &[]).told(&json!({"steps": steps}), false, &[])
        };
        let one = |said: &str, step: Value| match run(said, json!([step])) {
            Some(Ok(mut v)) => v.remove(0),
            other => panic!("{said}: {other:?}"),
        };
        let mv = Told::Do(FileOp::Move { path: d.join("draft.txt"), into: d.join("notes"), replace: false });
        assert_eq!(one("stick the drafft in notes in {d}", json!({"do": "move", "file": "draft.txt", "into": "notes"})), mv);
        // r39s: "how many csv files" is never answered with all files.
        let kind = |said: &str, k: &str| match one(said, json!({"do": "count", "kind": k})) {
            Told::Look(l) => l.sort,
            other => panic!("{other:?}"),
        };
        assert_eq!(Some(kind("how many csv files in {d}", "any")), sort_of(&[".csv", "files"]));
        assert_eq!(Some(kind("how many csv files in {d}", "excel")), sort_of(&[".csv", "files"]));
        assert_eq!(Some(kind("how many files in {d}", "any")), sort_of(&["files"]));
        assert_eq!(Some(kind("koyta chobi ache in {d}", "picture")), sort_of(&["pictures"]));
        // Its own pick is asked about, never done.
        assert!(
            matches!(run("move it to notes in {d}", json!([{"do": "move", "file": "draft.txt", "into": "notes"}])), Some(Err(q)) if q.starts_with("Which file"))
        );
        assert!(matches!(
            run("move draft.txt to trips in {d}", json!([{"do": "move", "file": "draft.txt", "into": "notes"}])),
            Some(Err(_))
        ));
        assert!(matches!(run("new folder in {d}", json!([{"do": "new_folder", "name": "Stuff"}])), Some(Err(_))));
        assert_eq!(run("draft.txt in {d} looks good", json!([{"do": "delete", "file": "draft.txt"}])), None);
        assert_eq!(run("press the file button", json!([{"do": "other"}])), None);
        let to = |x: &str| Told::Do(FileOp::Rename { path: d.join("Work plan.docx"), to: x.into() });
        assert_eq!(
            one("call the plan in {d} trip", json!({"do": "rename", "file": "Work plan.docx", "name": "trip"})),
            to("trip.docx")
        );
        // Made and used in one breath.
        let both = run(
            "set up trips in {d} and put draft.txt in it",
            json!([{"do": "new_folder", "name": "trips"}, {"do": "move", "file": "draft.txt", "into": "trips"}]),
        );
        let trips = d.join("trips");
        let want = vec![
            Told::Do(FileOp::NewFolder { path: trips.clone() }),
            Told::Do(FileOp::Move { path: d.join("draft.txt"), into: trips, replace: false }),
        ];
        assert_eq!(both, Some(Ok(want)));
        let copy = json!({"do": "copy", "file": "draft.txt", "into": "notes"});
        let extra = run("copy draft.txt in notes, all in {d}", json!([copy.clone(), {"do": "new_folder", "name": "all"}]));
        assert!(matches!(extra, Some(Ok(v)) if v.len() == 1));
        // r39zd: a backup leaves the file where it is.
        let cp = Told::Do(FileOp::Copy { path: d.join("draft.txt"), into: d.join("notes"), replace: false });
        for said in ["back up draft.txt to notes in {d}", "paste draft.txt into notes in {d}"] {
            assert_eq!(one(said, copy.clone()), cp, "{said}");
        }
        assert_eq!(one("put draft.txt in notes in {d}", copy.clone()), mv);
        // r39zd: one line asked for, never the whole file aloud.
        for said in ["read row 2 of draft.txt in {d}", "draft.txt er 2 নম্বর লাইন poro in {d}"] {
            let read = one(said, json!({"do": "read", "file": "draft.txt", "part": "line", "n": 2}));
            assert!(matches!(&read, Told::Look(Look { ask: Ask::Read(_, Lines::At(2)), .. })), "{said}: {read:?}");
        }
        // A question never acts.
        let p = place(&format!("where was draft.txt moved in {}", d.display()), &[]);
        let asked = p.told(&json!({"steps": [{"do": "move", "file": "draft.txt", "into": "notes"}]}), true, &[]);
        assert!(matches!(asked, Some(Ok(v)) if matches!(&v[0], Told::Look(Look { ask: Ask::Named(n), .. }) if n == "draft.txt")));
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// r39zj, seen in the real app: "the three .md files" are those when there are just three and all are taken.
    #[test]
    fn files_named_only_by_their_kind() {
        let d = std::env::temp_dir().join(format!("sc-told-kind-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        // Written so that the newest is not the last by name.
        for f in [
            "photo1.jpg",
            "photo10.jpg",
            "photo3.jpg",
            "photo2.jpg",
            "b.md",
            "a.md",
            "c.md",
            "IMG_002.png",
            "IMG_001.png",
            "keep.txt",
        ] {
            std::fs::write(d.join(f), "x").unwrap();
            std::thread::sleep(Duration::from_millis(15));
        }
        let at = |said: &str| place(&said.replace("{d}", &d.display().to_string()), &[]);
        let photos: Vec<String> = at("name the photos in {d}").files.into_iter().filter(|f| f.starts_with("photo")).collect();
        assert_eq!(
            photos,
            ["photo1.jpg", "photo2.jpg", "photo3.jpg", "photo10.jpg"],
            "a list in its order, for the AI to pair up"
        );
        let run = |said: &str, does: &str, all: &[(&str, &str)]| {
            let steps: Vec<Value> = all.iter().map(|(f, t)| json!({"do": does, "file": f, "name": t})).collect();
            at(said).told(&json!({"steps": steps}), false, &[])
        };
        let ok = |r: Option<Result<Vec<Told>, String>>, n: usize| matches!(r, Some(Ok(v)) if v.len() == n);
        let md = [("a.md", "a.txt"), ("b.md", "b.txt"), ("c.md", "c.txt")];
        assert_eq!(run("change the three .md files in {d} to .txt", "rename", &md).map(|r| r.map(|v| v.len())), Some(Ok(3)));
        assert!(ok(run("turn all .md files in {d} into .txt files, just rename", "rename", &md), 3));
        assert!(ok(run("delete all .md files in {d}", "delete", &md), 3));
        let img = [("IMG_001.png", "cat.png"), ("IMG_002.png", "dog.png")];
        assert!(ok(run("in {d}: IMG_001 is the cat, IMG_002 the dog. name the files that way", "rename", &img), 2));
        // Not all of them, another number, or one kept: asked, as before.
        for (said, does, all) in [
            ("change the three .md files in {d} to .txt", "rename", &md[..2]),
            ("change the two .md files in {d} to .txt", "rename", &md[..]),
            ("change the .md file in {d} to .txt", "rename", &md[..1]),
            ("don't delete all .md files in {d}", "delete", &md[..]),
            ("delete all .md files in {d} except the first", "delete", &md[..]),
        ] {
            assert!(!matches!(run(said, does, all), Some(Ok(_))), "{said}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn only_words_about_files_go_there() {
        for yes in
            ["stick draft.txt inside notes", r"D:\a er koyta file", "which files did i change", "my downloads folder is full"]
        {
            assert!(about(yes), "{yes}");
        }
        for no in [
            "press the file menu",
            "open file explorer",
            "write 'the file is ready' in sc board",
            "open github.com",
            "put 12.5 in the total box",
            "turn on dark mode",
            "why is budget.txt so long",
        ] {
            assert!(!about(no), "{no}");
        }
    }
}
