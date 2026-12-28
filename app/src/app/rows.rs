//! Rows (A8): a routine once for each row of a table, copied or from a .csv. "Row N began" is safely on disk before
//! anything of it is done, and its end after; a row that began and has no end may be done, so only the person decides
//! about it. On disk are marks of rows, never their text, so after a restart the table is copied again.

use super::*;
use crate::hands::Fail;
use crate::store::StepLine;

/// A spoken order over more rows than this opens the sheet first, with their number. Start runs them all.
const MANY: usize = 1000;
const NO_TABLE: &str = "There is no table. Copy its rows first, with the row of names.";

/// A table as copied from Excel, Sheets or a browser (tabs), or a .csv: each row as long as the longest one.
fn parse(text: &str) -> Result<Vec<Vec<String>>, String> {
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().find(|l| !l.trim().is_empty()).ok_or(NO_TABLE)?;
    // The sign between cells: a tab when there is one, else the one the first line has most.
    let count = |c: char| first.split('"').step_by(2).map(|out| out.matches(c).count()).sum::<usize>();
    let sep = if first.contains('\t') {
        '\t'
    } else if count(';') > count(',') {
        ';'
    } else {
        ','
    };
    let (mut rows, mut row, mut rest, mut wide) = (vec![], vec![], text, 0);
    loop {
        // A quote opens a cell only when its closing one ends it; else it is a letter like any other.
        let quoted = rest.strip_prefix('"').and_then(|r| {
            let mut at = 0;
            loop {
                at += r[at..].find('"')?;
                if r[at + 1..].starts_with('"') {
                    at += 2;
                    continue;
                }
                let after = &r[at + 1..];
                return (after.is_empty() || after.starts_with([sep, '\r', '\n']))
                    .then(|| (r[..at].replace("\"\"", "\""), after));
            }
        });
        let (cell, after) = quoted.unwrap_or_else(|| {
            let end = rest.find([sep, '\r', '\n']).unwrap_or(rest.len());
            (rest[..end].to_string(), &rest[end..])
        });
        row.push(cell.trim().to_string());
        if let Some(more) = after.strip_prefix(sep) {
            rest = more;
            continue;
        }
        let cells = row.len();
        while row.last().is_some_and(|c| c.is_empty()) {
            row.pop();
        }
        if !row.is_empty() {
            if rows.is_empty() {
                wide = cells;
            }
            rows.push(std::mem::take(&mut row));
        }
        rest = after.strip_prefix("\r\n").or_else(|| after.strip_prefix(['\r', '\n'])).unwrap_or(after);
        if rest.is_empty() {
            break;
        }
    }
    if rows.is_empty() {
        return Err(NO_TABLE.into());
    }
    // A comma inside a cell without quotes would move every cell after it into the wrong field.
    if let Some(i) = rows.iter().position(|r| r.len() > wide) {
        return Err(format!("Line {} has {} cells, but the first line has {wide}. I ran nothing.", i + 1, rows[i].len()));
    }

    rows.iter_mut().for_each(|r| r.resize(wide, String::new()));
    Ok(rows)
}

/// The column whose name is this field's; two of them is none.
fn column(head: &[String], field: &str) -> Option<usize> {
    let mut it = head.iter().enumerate().filter(|(_, c)| c.to_lowercase() == field.trim().to_lowercase());
    it.next().filter(|_| it.next().is_none()).map(|(i, _)| i)
}

/// The rows a run gets: for each, its number in the table and each asked field's text as Hands takes it.
#[derive(Clone)]
struct Sheet {
    name: String,
    rows: Vec<(usize, Vec<String>)>,
}

impl Sheet {
    /// `map`: the column of each field. A row with nothing in any of them is no row.
    fn new(name: &str, table: &[Vec<String>], head: bool, fields: &[String], map: &[usize]) -> Self {
        let rows = table.iter().skip(head as usize).enumerate();
        let rows = rows.filter(|(_, r)| map.iter().any(|&c| !r[c].is_empty()));
        let texts = |r: &Vec<String>| fields.iter().zip(map).map(|(f, &c)| format!("{f}: {}", r[c])).collect();
        Self { name: name.into(), rows: rows.map(|(i, r)| (i + 1, texts(r))).collect() }
    }

    /// Each row's mark. The same row twice in one table is two rows, so each has its count too.
    fn marks(&self, key: &str) -> Vec<String> {
        use sha2::Digest;
        let mut seen = HashMap::new();
        let mark = |texts: &Vec<String>| {
            let hash = sha2::Sha256::digest(json!([key, texts]).to_string());
            let hash: String = hash[..16].iter().map(|b| format!("{b:02x}")).collect();
            let n = seen.entry(hash.clone()).and_modify(|n| *n += 1).or_insert(1);
            format!("{hash}-{n}")
        };
        self.rows.iter().map(|(_, t)| t).map(mark).collect()
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Ledger {
    /// Mixed into every mark, so the marks alone say nothing about a text. It lies in the same file as they do: whoever
    /// can read this file can read the person's documents too.
    key: String,
    /// By the routine's name in small letters, as file names are the same in any case.
    lists: BTreeMap<String, List>,
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct List {
    /// How many rows of the last table are not done. 0: it is finished.
    left: usize,
    /// The row that began and has no end: its number in the table and its mark. It may be done.
    began: Option<(usize, String)>,
    /// The row the list stopped before, as nothing of it could be done: its number and its mark.
    #[serde(default)]
    bad: Option<(usize, String)>,
    /// The rows of this table the person leaves out. Forgotten when it ends, so a later start tries them again.
    #[serde(default)]
    out: BTreeMap<String, usize>,
    /// The marks of rows done, each with when. A finished table's go with the history.
    done: BTreeMap<String, String>,
}

/// What is known of the tables in this run of the app. The texts are here only.
#[derive(Default)]
pub(super) struct Rows {
    /// Chosen in Work, for the run that starts now.
    next: Option<Sheet>,
    /// The table that stopped, to go on with.
    rest: Option<Sheet>,
    /// The routine whose columns the person is asked for.
    ask: Option<String>,
    /// A table whose rows were all done before, for the one button "Do them again".
    again: Option<Sheet>,
}

fn file(dir: &Path) -> PathBuf {
    dir.join("rows.json")
}

/// A file that cannot be read is not an empty one: rows it holds could run twice.
fn load(dir: &Path) -> Result<Ledger, String> {
    let damaged =
        "The list of rows already done cannot be read, so I ran nothing. Delete my history in Settings starts a new list.";
    match std::fs::read(file(dir)) {
        Ok(b) => serde_json::from_slice(&b).map_err(|_| damaged.into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Ledger { key: crate::hands::secret(40), ..Default::default() }),
        Err(_) => Err(damaged.into()),
    }
}

fn save(dir: &Path, l: &Ledger) -> Result<(), String> {
    let bytes = serde_json::to_vec(l).map_err(|e| e.to_string())?;
    store::write_safely(&file(dir), &bytes).map_err(|e| format!("The list of rows could not be saved: {}", store::plain_io(&e)))
}

impl App {
    /// Marks go with the history: those older than `days` (0: all, "Delete my history"). An unfinished table keeps its
    /// own, or its rows could run twice.
    pub(super) fn prune_rows(&self, days: u64) -> Result<(), String> {
        let _one = lock(&self.rows);
        if !file(&self.dir).exists() || days > 0 && load(&self.dir).is_err() {
            return Ok(());
        }
        let old = store::iso(std::time::SystemTime::now() - Duration::from_secs(days * 86400));
        let mut l = load(&self.dir).unwrap_or_default();
        for r in l.lists.values_mut().filter(|r| r.left == 0 && r.began.is_none()) {
            r.done.retain(|_, when| *when > old);
        }
        l.lists.retain(|_, r| r.left > 0 || r.began.is_some() || !r.done.is_empty());
        match l.lists.is_empty() {
            true => std::fs::remove_file(file(&self.dir)).map_err(|e| store::plain_io(&e)),
            false => save(&self.dir, &l),
        }
    }

    /// Reads the list, changes this routine's part and saves it. Not saved: nothing changed.
    fn list<T>(&self, name: &str, change: impl FnOnce(&mut List) -> T) -> Result<T, String> {
        let _one = lock(&self.rows);
        let mut l = load(&self.dir)?;
        let out = change(l.lists.entry(name.to_lowercase()).or_default());
        save(&self.dir, &l)?;
        Ok(out)
    }

    /// The key of the marks, on disk before the first mark is made with it.
    fn rows_key(&self) -> Result<String, String> {
        let _one = lock(&self.rows);
        let l = load(&self.dir)?;
        if !file(&self.dir).exists() {
            save(&self.dir, &l)?;
        }
        Ok(l.key)
    }

    /// The fields a routine asks for each time, which a table can fill.
    fn asked_fields(&self, name: &str) -> Result<Vec<String>, String> {
        let asked: Vec<_> =
            self.load_routine(name)?.field_list().into_iter().filter(|f| f.value.is_none()).map(|f| f.name).collect();
        if asked.is_empty() {
            return Err(format!("{name} asks for no text, so a table has nothing to fill. Turn on Ask each time in Edit first."));
        }
        Ok(asked)
    }

    /// The sheet's table. `text`: a file's; None: what the person copied. `head`: the first line is names; None: it is
    /// when a field has one of them. `map`: the column of each field; None: by name.
    pub fn rows_look(
        &self,
        name: &str,
        text: Option<String>,
        head: Option<bool>,
        map: Option<Vec<Option<usize>>>,
    ) -> Result<Value, String> {
        let fields = self.asked_fields(name)?;
        let text = text.or_else(crate::win::clipboard_text).unwrap_or_default();
        let table = parse(&text)?;
        let by_name: Vec<_> = fields.iter().map(|f| column(&table[0], f)).collect();
        let head = head.unwrap_or_else(|| by_name.iter().any(Option::is_some));
        let wide = table[0].len();
        let map = map.filter(|m| m.len() == fields.len()).unwrap_or(if head { by_name } else { vec![None; fields.len()] });
        let map: Vec<_> = map.into_iter().map(|c| c.filter(|c| *c < wide)).collect();
        let whole: Option<Vec<usize>> = map.iter().copied().collect();
        let (mut rows, mut done, mut last) = (table.len() - head as usize, 0, None);
        if let Some(m) = whole {
            let (sheet, l) = (Sheet::new(name, &table, head, &fields, &m), load(&self.dir)?);
            rows = sheet.rows.len();
            if let Some(r) = l.lists.get(&name.to_lowercase()) {
                let when: Vec<_> = sheet.marks(&l.key).iter().filter_map(|m| r.done.get(m).cloned()).collect();
                (done, last) = (when.len(), when.into_iter().max());
            }
        }
        let columns: Vec<_> = (0..wide)
            .map(|c| {
                let sample = table.get(head as usize).map_or("", |r| r[c].as_str());
                json!({"name": if head { table[0][c].as_str() } else { "" }, "sample": sample.chars().take(60).collect::<String>()})
            })
            .collect();
        Ok(
            json!({"text": text, "head": head, "columns": columns, "fields": fields, "map": map, "rows": rows, "done": done, "last": last, "presses": self.pressed(name)?}),
        )
    }

    /// Start in the sheet: the run is a request like any other, with its line, Stop and History. `again`: the rows done
    /// before too.
    pub async fn rows_start(&self, name: &str, text: &str, head: bool, map: Vec<usize>, again: bool) -> Result<(), String> {
        let (fields, table) = (self.asked_fields(name)?, parse(text)?);
        if map.len() != fields.len() || map.iter().any(|&c| c >= table[0].len()) {
            return Err("Choose a column for each field first.".into());
        }
        let sheet = Sheet::new(name, &table, head, &fields, &map);
        self.start_rows(sheet, again).await
    }

    /// The one button after "All rows were done".
    pub async fn rows_again(&self) -> Result<(), String> {
        let sheet = lock(&self.rows).again.take().ok_or("Copy the table again and choose For each row.")?;
        self.start_rows(sheet, true).await
    }

    async fn start_rows(&self, sheet: Sheet, again: bool) -> Result<(), String> {
        if again {
            let marks = sheet.marks(&self.rows_key()?);
            // Not while a row waits for the person's answer: this start is refused then, and must change nothing.
            self.list(&sheet.name, |l| l.done.retain(|m, _| l.began.is_some() || !marks.contains(m)))?;
        }

        let order = format!("run {} for each row", sheet.name);
        lock(&self.rows).next = Some(sheet);
        self.ask(&order).await
    }

    /// The table of "run X for each row" said or typed: what is copied, when every field has a column of its name.
    /// Else the sheet opens for the person to choose.
    fn copied_rows(&self, name: &str, copied: &str) -> Result<Sheet, String> {
        let (fields, table) = (self.asked_fields(name)?, parse(copied)?);
        let map: Option<Vec<_>> = fields.iter().map(|f| column(&table[0], f)).collect();
        // The sheet is the one yes for all rows, where a step of them would ask.
        let look = map.is_some() && (table.len() > MANY + 1 || self.row_would_ask(name)?);
        if let Some(map) = map.filter(|_| !look) {
            return Ok(Sheet::new(name, &table, true, &fields, &map));
        }
        lock(&self.rows).ask = Some(name.into());
        self.ui.show_main("work/rows");
        self.ui.emit("rows", Value::Null);
        if look {
            return Err(format!("Look at the table and what {name} presses in Work, then press Start. Nothing ran yet."));
        }
        Err(format!("The table has no column for each field of {name} by name. Choose them in Work, then press Start."))
    }

    /// The buttons and keys of every row.
    fn pressed(&self, name: &str) -> Result<Vec<String>, String> {
        let title = self.routine_place(name).map(|w| w.1).unwrap_or_default();
        Ok(routines::presses(&self.load_routine(name)?, &title))
    }

    /// A step of it sends, deletes, pays or else would ask, by Hands' own rules and the access chosen now.
    fn row_would_ask(&self, name: &str) -> Result<bool, String> {
        use sc_core::rules::{Asked, Rule, Trust, rule_asked};
        let (title, trust) = (self.routine_place(name).map(|w| w.1).unwrap_or_default(), crate::hands::trust(&self.settings()));
        let steps = routines::as_seen(&self.load_routine(name)?, &title);
        Ok(trust != Trust::Full && steps.iter().any(|(s, w)| rule_asked(s, w, trust, &Asked::default()) != Rule::Free))
    }

    /// Which routine's sheet opens now, asked once.
    pub fn rows_asked(&self) -> Option<String> {
        lock(&self.rows).ask.take()
    }

    /// For the routine's line in Work: the row that may be done, the one it stopped before and how many are left.
    pub(super) fn rows_state(&self, name: &str) -> Value {
        let l = load(&self.dir).unwrap_or_default();
        l.lists.get(&name.to_lowercase()).filter(|r| r.left > 0 || r.began.is_some()).map_or(
            Value::Null,
            |r| json!({"left": r.left, "unsure": r.began.as_ref().map(|b| b.0), "bad": r.bad.as_ref().map(|b| b.0)}),
        )
    }

    /// Runs the routine for each row not done yet, in order, and stops at the first one that does not end well.
    pub(super) async fn each_row(
        &self,
        job: &mut run::Running,
        name: &str,
        origin: Origin,
    ) -> Result<(String, &'static str), String> {
        if origin != Origin::Person {
            return Err("Only you can start a table, because it is what you copied.".into());
        }
        let stop = lock(&self.cancel).clone();
        let chosen = lock(&self.rows).next.take_if(|s| s.name == name);
        let sheet = match chosen {
            Some(s) => s,
            None => self.copied_rows(name, &crate::win::clipboard_text().unwrap_or_default())?,
        };
        let marks = sheet.marks(&self.rows_key()?);
        let of = sheet.rows.len();
        let key = self.list(name, |l| match &l.began {
            Some((n, _)) => Err(*n),
            None => {
                l.out.retain(|m, _| marks.contains(m) && !l.done.contains_key(m));
                l.left = marks.iter().filter(|m| !l.done.contains_key(*m) && !l.out.contains_key(*m)).count();
                Ok((l.done.clone(), l.out.clone()))
            }
        })?;
        lock(&self.rows).rest = Some(sheet.clone());
        let (before, out) = key.map_err(|n| {
            format!("Row {n} of {name} began before and may already be done. Look, then choose in Work, Routines what is true.")
        })?;
        let last = marks.iter().filter_map(|m| before.get(m)).max().map(|w| day_said(w)).unwrap_or_default();
        let todo: Vec<_> =
            sheet.rows.iter().cloned().zip(marks).filter(|(_, m)| !before.contains_key(m) && !out.contains_key(m)).collect();
        let (all, skipped) = (todo.len(), of - todo.len());
        if all == 0 && out.is_empty() {
            let mut rows = lock(&self.rows);
            (rows.rest, rows.again) = (None, Some(sheet));
            job.next = Some(json!({"line": "These rows are all done.", "button": "Do them again", "action": "rows_again"}));
            return Ok((format!("All {of} rows were done on {last}. Do them again?"), "Explained"));
        }
        for (i, ((n, texts), mark)) in todo.into_iter().enumerate() {
            let so_far = format!("{i} of {all} rows are done.");
            if stop.as_ref().is_some_and(|s| s.is_on()) {
                return Err(format!("Stopped before row {n}. {so_far}"));
            }
            self.row_line(job, (i + 1, all), n);
            self.list(name, |l| (l.bad, l.began) = (None, Some((n, mark))))
                .map_err(|e| format!("Row {n} was not started. {e} {so_far}"))?;
            let t = Instant::now();
            let r = self.replay_as(name, texts, false, origin, true).await;
            let outcome = match &r {
                Ok(()) => "Applied",
                Err(f) if f.may_be_done => "Unknown",
                Err(_) => "Partial",
            };
            job.record.steps.push(StepLine { text: format!("Row {n}"), outcome: outcome.into(), ms: ms(t) });
            if let Err(f) = r {
                if f.may_be_done {
                    return Err(format!("Stopped at row {n}, which may be done: {} {so_far}", f.why));
                }
                // Nothing of it was done. It goes on from the list, not from the routine's own Continue, which would not
                // write the row down.
                self.end_halted(Some(name)).await;
                self.list(name, |l| l.bad = l.began.take())?;
                return Err(format!("Stopped before row {n}: {} {so_far}", f.why));
            }
            self.row_done(name).map_err(|e| format!("Row {n} is done, but I could not write that down. {e}"))?;
        }
        lock(&self.rows).rest = None;
        self.list(name, |l| l.out.clear())?;
        // With History off nothing of a finished table is kept either.
        let _ = self.prune_rows(self.history_days());
        if !out.is_empty() {
            let mut rows: Vec<_> = out.values().copied().collect();
            rows.sort_unstable();
            let rows: Vec<_> = rows.iter().map(usize::to_string).collect();
            let (row, were) = if rows.len() == 1 { ("row", "was") } else { ("rows", "were") };
            return Ok((
                format!("{name}: {} of {of} rows are done, {row} {} {were} left out.", of - rows.len(), rows.join(", ")),
                "Applied",
            ));
        }
        let left_out = if skipped > 0 { format!(" {skipped} were done before and were left out.") } else { String::new() };
        Ok((format!("{name} finished for {all} rows.{left_out}"), "Applied"))
    }

    /// The row that began is done.
    pub(super) fn row_done(&self, name: &str) -> Result<(), String> {
        self.list(name, |l| {
            if let Some((_, mark)) = l.began.take() {
                l.done.insert(mark, store::now());
                l.left = l.left.saturating_sub(1);
            }
        })
    }

    /// The person says what is true of the row that may be done: it is, or it runs again. Then the rest goes on.
    pub async fn row_choose(&self, name: &str, done: bool) -> Result<(), String> {
        self.end_halted(Some(name)).await;
        match done {
            true => self.row_done(name)?,
            false => self.list(name, |l| l.began = None)?,
        }
        self.rows_go_on(name).await
    }

    /// "Leave row N out": the row the list stopped before is not done, and the rest goes on.
    pub async fn row_leave(&self, name: &str) -> Result<(), String> {
        self.list(name, |l| {
            if let Some((n, mark)) = l.bad.take() {
                l.out.insert(mark, n);
                l.left = l.left.saturating_sub(1);
            }
        })?;
        self.rows_go_on(name).await
    }

    /// The rows left of the table that stopped, while the app still has it.
    pub async fn rows_go_on(&self, name: &str) -> Result<(), String> {
        let (left, out) = self.list(name, |l| (l.left, !l.out.is_empty()))?;
        let rest = lock(&self.rows).rest.take_if(|s| s.name.to_lowercase() == name.to_lowercase());
        match rest {
            _ if left == 0 && !out => Ok(()),
            Some(sheet) => self.start_rows(sheet, false).await,
            None if left == 0 => self.list(name, |l| l.out.clear()),
            None => {
                self.toast("Copy the table again and choose For each row. The rows already done are left out.", "info");
                Ok(())
            }
        }
    }

    /// "End this list": nothing of it goes on. The row that may be done counts as done, so it never runs by itself.
    pub async fn rows_end(&self, name: &str) -> Result<(), String> {
        self.end_halted(Some(name)).await;
        self.row_done(name)?;
        self.list(name, |l| {
            (l.left, l.bad) = (0, None);
            l.out.clear();
        })?;
        lock(&self.rows).rest.take_if(|s| s.name.to_lowercase() == name.to_lowercase());
        self.prune_rows(self.history_days())
    }

    /// The routine is gone, and what was noted of its tables with it.
    pub(super) fn drop_rows(&self, name: &str) {
        if load(&self.dir).is_ok_and(|l| l.lists.contains_key(&name.to_lowercase())) {
            let _ = self.list(name, |l| *l = List::default());
        }
    }
}

/// "12 December", on this PC's clock.
fn day_said(when: &str) -> String {
    const MONTHS: &str = "January February March April May June July August September October November December";
    use crate::schedule::Zone;
    let day = store::local_day(when, &|t| crate::schedule::Here.local(t)).unwrap_or_default();
    let part = |at: usize| day.get(at..at + 2).and_then(|d| d.parse::<usize>().ok()).unwrap_or(1);
    format!("{} {}", part(8), MONTHS.split(' ').nth(part(5) - 1).unwrap_or_default())
}

impl From<String> for Fail {
    fn from(why: String) -> Self {
        Self { why, may_be_done: false }
    }
}
impl From<Fail> for String {
    fn from(f: Fail) -> Self {
        f.why
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::*;

    #[test]
    fn a_table_is_read_as_excel_and_a_csv_write_it() {
        let t = |s: &str| parse(s).unwrap();
        assert_eq!(
            t("City\tNote\r\nDhaka\t\"two\nlines, \"\"here\"\"\"\r\n\r\nKhulna\t\r\n"),
            [["City", "Note"], ["Dhaka", "two\nlines, \"here\""], ["Khulna", ""]]
        );
        assert_eq!(t("\u{feff}City;Price\nDhaka;1,5\n"), [["City", "Price"], ["Dhaka", "1,5"]]);
        assert_eq!(t("\"Dhaka, BD\",x"), [["Dhaka, BD", "x"]]);
        assert_eq!(t("City\nDhaka"), [["City"], ["Dhaka"]]);
        assert_eq!(t("Tel\tCity\n0171\t\"Dhaka\"")[1], ["0171", "Dhaka"], "a .csv with tabs; zeros stay");
        // Quotes that are part of the words stay; one that never closes takes no other row with it.
        assert_eq!(t("Say\n\"Hi\" she said\n\"open\nlast"), [["Say"], ["\"Hi\" she said"], ["\"open"], ["last"]]);
        assert_eq!(t("City\t\nDhaka\tno name above"), [["City", ""], ["Dhaka", "no name above"]]);
        assert!(parse("City,Note\nDhaka, BD,x").unwrap_err().starts_with("Line 2 has 3 cells"));
        for none in ["", " \n ", ",,,\n,,"] {
            assert_eq!(parse(none).unwrap_err(), NO_TABLE);
        }
        assert_eq!(t(&"x\n".repeat(5000)).len(), 5000, "no table is too long");
    }

    const TABLE: &str = "City\tExtra\nDhaka\t1\nKhulna\t2\nDhaka\t3\nSylhet\t4\n";

    /// What a stand-in for Hands did, by text, and when it goes silent: before or after the Nth message's work.
    #[derive(Default)]
    struct Did {
        rows: Vec<String>,
        messages: usize,
        silent: Option<(usize, bool)>,
        /// The test is past the silent part.
        over: bool,
        /// What the replay of this text answers, once.
        odd: Option<(&'static str, Reply)>,
        /// The person's words, as Hands got them.
        words: Vec<String>,
        /// The first row takes until this is off.
        hold: bool,
    }

    fn app_in(dir: &Path) -> Arc<App> {
        app_with(dir, Box::new(NoUi))
    }
    fn app_with(dir: &Path, ui: Box<dyn Ui>) -> Arc<App> {
        let a = App::at(dir.to_path_buf(), ui, Box::new(Mute));
        a.edit(|s| {
            s.state.first_run = false;
            store::set_setting(&mut s.state.settings, "control.mode", json!("act")).unwrap();
        });
        a
    }

    async fn hands_for(a: &App, did: &Arc<Mutex<Did>>) {
        let did = did.clone();
        fake_hands(a, move |cmd| {
            let dead = {
                let mut d = lock(&did);
                d.messages += 1;
                d.silent.filter(|s| d.messages >= s.0)
            };
            let last = dead.is_some_and(|(n, after)| after && lock(&did).messages == n);
            let r = match cmd {
                _ if dead.is_some() && !last => Err("gone".into()),
                Cmd::Routines => Ok(Reply::Routines(vec!["Form".into()])),
                Cmd::Asked { words, .. } => {
                    lock(&did).words.push(words);
                    Ok(Reply::Done)
                }
                Cmd::Windows => Ok(Reply::Windows(vec![sc_core::protocol::Win {
                    window: 7,
                    title: "Form".into(),
                    program: "notepad.exe".into(),
                    front: true,
                    administrator: false,
                    area: [0, 0, 1, 1],
                    ours: false,
                }])),
                Cmd::Replay { texts, from, .. } => {
                    let mut d = lock(&did);
                    match d.odd.take_if(|o| texts.first().is_some_and(|t| t.ends_with(o.0)) && from.is_none()) {
                        Some((_, r)) => Ok(r),
                        None => {
                            d.rows.push(texts.join("|"));
                            Ok(Reply::Replayed { last: 1 })
                        }
                    }
                }
                Cmd::End { .. } => Ok(Reply::Ended { outcome: sc_core::result::Outcome::Done, receipt: String::new() }),
                _ => Ok(Reply::Done),
            };
            while lock(&did).hold && !lock(&did).rows.is_empty() {
                std::thread::sleep(Duration::from_millis(1));
            }
            // The app ends here: nothing it would do after this answer happens.
            while dead.is_some() && !lock(&did).over {
                std::thread::sleep(Duration::from_millis(1));
            }
            r
        })
        .await;
    }

    fn form(dir: &Path) {
        let step = json!({"place": {"Control": {"kind": "Edit", "name": "City", "automation_id": ""}}, "program": "notepad.exe",
            "window_class": "W", "automation_id": "", "step": {"action": {"SetText": ""}, "expect": {"TextIs": ""}}, "texts": [0, 0]});
        let form = json!({"name": "Form", "values": [null], "fields": ["City"], "steps": [step.clone(), step]});
        std::fs::create_dir_all(dir.join("routines")).unwrap();
        std::fs::write(dir.join("routines").join("Form.json"), form.to_string()).unwrap();
    }

    fn fresh(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sc-rows-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        form(&dir);
        dir
    }

    fn last(a: &App) -> (String, Vec<(String, String)>) {
        let d = a.history.all()[0].clone();
        (d.outcome, d.steps.into_iter().map(|s| (s.text, s.outcome)).collect())
    }
    fn unsure(a: &App) -> Option<u64> {
        a.rows_state("Form")["unsure"].as_u64()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn each_row_runs_once_and_the_same_table_later_leaves_them_out() {
        let dir = fresh("once");
        let (a, did) = (app_in(&dir), Arc::new(Mutex::new(Did::default())));
        hands_for(&a, &did).await;
        a.rows_start("Form", TABLE, true, vec![0], false).await.unwrap();
        let four = ["City: Dhaka", "City: Khulna", "City: Dhaka", "City: Sylhet"];
        assert_eq!(std::mem::take(&mut lock(&did).rows), four, "two equal rows are two rows");
        let (outcome, steps) = last(&a);
        assert_eq!((outcome.as_str(), steps.len(), steps[3].0.as_str()), ("Applied", 4, "Row 4"));
        assert_eq!(a.rows_state("Form"), Value::Null, "finished");
        // Later, with a new row, after a restart, in another order.
        let b = app_in(&dir);
        hands_for(&b, &did).await;
        let more = "City\nSylhet\nBogra\nDhaka\nKhulna\nDhaka";
        let look = b.rows_look("form", Some(more.into()), None, None).unwrap();
        assert_eq!(
            (&look["rows"], &look["done"], &look["head"], &look["map"]),
            (&json!(5), &json!(4), &json!(true), &json!([0]))
        );
        b.rows_start("Form", more, true, vec![0], false).await.unwrap();
        assert_eq!(std::mem::take(&mut lock(&did).rows), ["City: Bogra"]);
        b.rows_start("Form", more, true, vec![0], false).await.unwrap();
        assert!(lock(&did).rows.is_empty() && last(&b).0 == "Explained");
        b.rows_again().await.unwrap();
        assert_eq!(std::mem::take(&mut lock(&did).rows).len(), 5, "the one button does them all again");
        assert!(b.rows_again().await.is_err(), "pressed twice it does nothing more");
        b.rows_start("Form", TABLE, true, vec![0], true).await.unwrap();
        assert_eq!(std::mem::take(&mut lock(&did).rows), four, "the person asked for them again");
        let disk = std::fs::read_to_string(file(&dir)).unwrap();
        assert!(!disk.contains("Dhaka") && !disk.contains("City"), "{disk}");
        b.forget_history().await.unwrap();
        assert!(!file(&dir).exists(), "a finished table goes with the history");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Seen in the room: the person pressed Stop in the middle of a table, and it ended as "Failed".
    #[tokio::test(flavor = "multi_thread")]
    async fn stop_in_the_middle_of_a_table_is_no_failure() {
        let (dir, got) = (fresh("stopped"), Arc::new(Mutex::new(vec![])));
        let (a, did) = (app_with(&dir, Box::new(Rec(got.clone()))), Arc::new(Mutex::new(Did { hold: true, ..Did::default() })));
        hands_for(&a, &did).await;
        let me = a.clone();
        let run = tokio::spawn(async move { me.rows_start("Form", TABLE, true, vec![0], false).await });
        assert!(soon(|| !lock(&did).rows.is_empty()).await, "row 1 began");
        let me = a.clone();
        let stop = tokio::spawn(async move { me.stop().await });
        assert!(soon(|| lock(&a.cancel).as_ref().is_some_and(|c| c.is_on())).await);
        lock(&did).hold = false;
        let _ = run.await.unwrap();
        stop.await.unwrap();
        assert_eq!(lock(&did).rows.len(), 1, "no row after Stop");
        assert_eq!(last(&a), ("Canceled".into(), vec![("Row 1".into(), "Applied".into())]));
        let end = lock(&got).iter().rev().find(|e| e.starts_with("task ")).cloned().unwrap();
        assert!(end.contains("\"stopped\"") && end.contains("Canceled"), "{end}");
        assert!(end.contains("\"step\":2"), "row 1 is done, so the page must not mark it as the one that stopped: {end}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The app ends at every message to Hands, before and after Hands did it. Whatever the person then finds true, no
    /// row is done twice and none is left out.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_row_is_never_done_twice_wherever_the_app_ends() {
        let mut asked = 0;
        for at in 1.. {
            let mut reached = false;
            for after in [false, true] {
                let dir = fresh(&format!("end-{at}-{after}"));
                let did = Arc::new(Mutex::new(Did::default()));
                let a = app_in(&dir);
                hands_for(&a, &did).await;
                (lock(&did).messages, lock(&did).silent) = (0, Some((at, after)));
                let run = tokio::spawn(async move { a.rows_start("Form", TABLE, true, vec![0], false).await });
                while !run.is_finished() && lock(&did).messages < at {
                    tokio::time::sleep(Duration::from_millis(2)).await;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
                reached |= !run.is_finished();
                run.abort();
                let _ = run.await;
                lock(&did).over = true;
                let rows = lock(&did).rows.clone();
                // Started again, with the person's answer from what they see.
                let did = Arc::new(Mutex::new(Did { rows, ..Default::default() }));
                let b = app_in(&dir);
                hands_for(&b, &did).await;
                let before = lock(&did).rows.len();
                b.rows_start("Form", TABLE, true, vec![0], false).await.unwrap();
                if let Some(n) = unsure(&b) {
                    asked += 1;
                    assert_eq!(lock(&did).rows.len(), before, "nothing runs before the answer ({at}, {after})");
                    b.row_choose("Form", before as u64 >= n).await.unwrap();
                }
                assert_eq!(lock(&did).rows, ["City: Dhaka", "City: Khulna", "City: Dhaka", "City: Sylhet"], "({at}, {after})");
                assert_eq!(b.rows_state("Form"), Value::Null);
                let _ = std::fs::remove_dir_all(dir);
            }
            if !reached {
                assert!(at > 20 && asked >= 8, "{at} messages, {asked} answers");
                break;
            }
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_row_that_stops_ends_the_run_and_the_rest_goes_on() {
        use sc_core::result::StepResult;
        let halt = |step, why| Some(("Khulna", Reply::Halted { step, why }));
        let dir = fresh("stops");
        let said = Arc::new(Mutex::new(vec![]));
        let (a, did) = (app_with(&dir, Box::new(Rec(said.clone()))), Arc::new(Mutex::new(Did::default())));
        hands_for(&a, &did).await;
        let start = async || a.rows_start("Form", TABLE, true, vec![0], true).await.unwrap();
        let rows = || std::mem::take(&mut lock(&did).rows);
        let all = ["City: Dhaka", "City: Khulna", "City: Dhaka", "City: Sylhet"];

        // Nothing of row 2 was done: it is not a question, and no Continue of its own could do it beside the list.
        lock(&did).odd = halt(1, StepResult::DidNotHappen("no such box".into()));
        start().await;
        assert_eq!((rows(), unsure(&a), a.rows_state("Form")["left"].as_u64()), (vec![all[0].into()], None, Some(3)));
        assert!(lock(&a.halted).is_none());
        assert_eq!(last(&a).1[1], ("Row 2".into(), "Partial".into()));
        a.rows_go_on("Form").await.unwrap();
        assert_eq!(rows(), all[1..]);

        // Row 2 never works: left out, and named at the end. A restart in between forgets nothing of it.
        lock(&did).odd = halt(1, StepResult::DidNotHappen("no such box".into()));
        start().await;
        assert_eq!((rows().len(), a.rows_state("Form")["bad"].as_u64()), (1, Some(2)));
        lock(&did).odd = Some(("Sylhet", Reply::Halted { step: 1, why: StepResult::DidNotHappen("no such box".into()) }));
        a.row_leave("Form").await.unwrap();
        assert_eq!((rows(), a.rows_state("Form")["bad"].as_u64()), (vec![all[2].into()], Some(4)));
        let b = app_in(&dir);
        hands_for(&b, &did).await;
        b.row_leave("Form").await.unwrap();
        assert_eq!(b.rows_state("Form"), Value::Null, "none is left");
        a.rows_start("Form", TABLE, true, vec![0], false).await.unwrap();
        assert_eq!(rows(), [all[1], all[3]], "a later start tries them again");
        lock(&did).odd = halt(1, StepResult::DidNotHappen("no such box".into()));
        start().await;
        a.row_leave("Form").await.unwrap();
        assert!(lock(&said).iter().any(|s| s.contains("Form: 3 of 4 rows are done, row 2 was left out.")));
        assert_eq!(rows().len(), 3);

        // It stopped midway: it goes on in its own run, is then done, and the rest follows.
        lock(&did).odd = halt(2, StepResult::DidNotHappen("no such box".into()));
        start().await;
        assert_eq!((rows().len(), unsure(&a)), (1, Some(2)));
        start().await;
        assert!(rows().is_empty(), "the list waits for the answer");
        a.continue_routine("Form", None).await.unwrap();
        assert_eq!(rows(), all[1..]);
        assert_eq!(a.rows_state("Form"), Value::Null);

        // Nobody can say whether step 1 worked: only the person does, and "Delete my history" keeps the question.
        lock(&did).odd = halt(1, StepResult::Unknown("no answer".into()));
        start().await;
        a.forget_history().await.unwrap();
        assert_eq!((rows().len(), unsure(&a)), (1, Some(2)));
        a.row_choose("Form", true).await.unwrap();
        assert_eq!(rows(), all[2..], "the person said row 2 is done");

        // A list that cannot be written or read: no row starts.
        std::fs::write(file(&dir), "{").unwrap();
        assert!(a.rows_start("Form", TABLE, true, vec![0], false).await.is_ok());
        assert!(rows().is_empty() && last(&a).0 == "Partial");
        a.forget_history().await.unwrap();
        std::fs::create_dir_all(dir.join("rows.tmp")).unwrap();
        let _ = a.rows_start("Form", TABLE, true, vec![0], false).await;
        assert!(rows().is_empty(), "a row that cannot be written down does not start");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn saved(steps: Value) -> Routine {
        let step = |s: &Value| {
            json!({"place": {"Control": {"kind": "Button", "name": s[0], "automation_id": ""}}, "program": s[2], "window_class": "W",
                "automation_id": "", "step": {"action": s[1], "expect": "Nothing"}, "texts": []})
        };
        let steps: Vec<_> = steps.as_array().unwrap().iter().map(step).collect();
        serde_json::from_value(json!({"name": "Form", "values": [], "steps": steps})).unwrap()
    }

    /// The lead's rule for A8: the routine's own presses are the words of the person who starts it, judged here by Hands' real
    /// rules. What pays asks for each row, what is not in the routine asks, and so does all of it for another agent.
    #[test]
    fn its_own_presses_do_not_ask_and_all_else_does() {
        use sc_core::approval::{Approvals, Gate};
        use sc_core::rules::{Asked, Trust};
        let app = "c:\\program files\\shop\\shop.exe";
        let r = saved(
            json!([["Send", "Press", app], ["Buy now", "Press", app], ["", {"Keys": "ctrl+enter"}, app], ["", {"Keys": "win+r"}, app]]),
        );
        let words = format!("{}run the routine Form", routines::own_words(&r, "Shop"));
        assert_eq!(words, "press \"Send\". press \"Buy now\". press \"ctrl enter\". run the routine Form", "win+r stays closed");
        // Each row is a task of its own, so each has approvals of its own.
        let gate = |i: usize, name: Option<&str>, words: &str| {
            let (step, mut seen) = routines::as_seen(&r, "Shop").remove(i);
            seen.name = name.map_or(seen.name, String::from);
            let mut a = Approvals::default();
            (a.trust, a.asked) = (Trust::Serious, Asked(words.into()));
            match a.check(&step, &seen, Instant::now()) {
                Gate::Go => "goes",
                Gate::Ask(_) => "asks",
                Gate::Refused(_) => "refused",
            }
        };
        let own = |i| gate(i, None, &words);
        assert_eq!((own(0), own(2)), ("goes", "goes"));
        assert_eq!((own(1), own(1)), ("asks", "asks"), "a payment, in each row");
        assert_eq!((gate(0, None, ""), gate(2, None, "")), ("asks", "asks"), "another agent sends no words");
        assert_eq!(gate(0, Some("Delete"), &words), "asks", "not in the routine");
        // A name with quotes in it stays one name.
        let odd = saved(json!([["Send\" \npress \"Delete", "Press", app]]));
        assert_eq!(routines::own_words(&odd, "").matches('"').count(), 2);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn said_in_standard_the_sheet_is_the_one_yes() {
        let dir = fresh("yes");
        let (a, did) = (app_in(&dir), Arc::new(Mutex::new(Did::default())));
        hands_for(&a, &did).await;
        let access = |v: &str| a.edit(|s| store::set_setting(&mut s.state.settings, "control.access", json!(v)).unwrap());
        access("standard");
        assert!(a.copied_rows("Form", TABLE).is_ok(), "it only writes, so nothing would ask");
        let f = dir.join("routines").join("Form.json");
        let mut form: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
        let send = json!({"place": {"Control": {"kind": "Button", "name": "Send", "automation_id": ""}}, "program": "notepad.exe",
            "window_class": "W", "automation_id": "", "step": {"action": "Press", "expect": "Nothing"}, "texts": []});
        form["steps"].as_array_mut().unwrap().push(send);
        std::fs::write(&f, form.to_string()).unwrap();
        assert!(a.copied_rows("Form", TABLE).err().unwrap().contains("press Start"));
        assert_eq!(a.rows_asked().as_deref(), Some("Form"));
        assert_eq!(a.rows_look("Form", Some(TABLE.into()), None, None).unwrap()["presses"], json!(["Send"]));
        a.rows_start("Form", TABLE, true, vec![0], false).await.unwrap();
        let words = std::mem::take(&mut lock(&did).words);
        assert!(words.len() == 4 && words.iter().all(|w| w == "press \"Send\". run the routine Form"), "{words:?}");
        // One ordinary run by the person has them too; a schedule keeps its plain words, another agent has none.
        for (origin, want) in [(Origin::Person, Some("press")), (Origin::Schedule, Some("Form")), (Origin::Agent, None)] {
            a.replay("Form", vec!["Dhaka".into()], false, origin).await.unwrap();
            let words = std::mem::take(&mut lock(&did).words);
            assert_eq!(words.first().map(|w| w.contains("press")), want.map(|w| w == "press"), "{origin:?}");
        }
        access("full");
        assert!(a.copied_rows("Form", TABLE).is_ok(), "Full starts at once");
        let many = format!("City\n{}", "Dhaka\n".repeat(1001));
        assert!(a.copied_rows("Form", &many).err().unwrap().contains("press Start"), "over 1000 rows are looked at first");
        assert_eq!(a.rows_look("Form", Some(many), None, None).unwrap()["rows"], 1001);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_list_that_is_ended_or_old_goes_and_an_unfinished_one_stays() {
        use sc_core::result::StepResult;
        let dir = fresh("ends");
        let (a, did) = (app_in(&dir), Arc::new(Mutex::new(Did::default())));
        hands_for(&a, &did).await;
        lock(&did).odd = Some(("Khulna", Reply::Halted { step: 1, why: StepResult::Unknown("no answer".into()) }));
        a.rows_start("Form", TABLE, true, vec![0], false).await.unwrap();
        a.prune_rows(0).unwrap();
        assert_eq!(unsure(&a), Some(2), "not finished, so it stays");
        a.rows_end("Form").await.unwrap();
        assert_eq!((a.rows_state("Form"), lock(&a.halted).is_none()), (Value::Null, true));
        a.rows_go_on("Form").await.unwrap();
        assert_eq!(lock(&did).rows, ["City: Dhaka"]);
        // The same table later: the row that may be done still does not run by itself.
        a.rows_start("Form", TABLE, true, vec![0], false).await.unwrap();
        assert_eq!(lock(&did).rows, ["City: Dhaka", "City: Dhaka", "City: Sylhet"]);
        a.prune_rows(30).unwrap();
        assert!(file(&dir).exists());
        let text = std::fs::read_to_string(file(&dir)).unwrap().replace(&store::now()[..4], "2001");
        std::fs::write(file(&dir), text).unwrap();
        a.prune_rows(30).unwrap();
        assert!(!file(&dir).exists(), "older than the history is kept");
        // History off: nothing of a finished table is kept.
        a.edit(|s| store::set_setting(&mut s.state.settings, "general.keep_history_days", json!(0)).unwrap());
        a.rows_start("Form", TABLE, true, vec![0], false).await.unwrap();
        assert!(!file(&dir).exists());
        assert_eq!(day_said("2026-12-12T12:00:00Z"), "12 December");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_words_name_a_routine_and_nothing_more() {
        let names = ["Form".to_string(), "Bench Note".to_string()];
        let said = |t| crate::quick::for_each_row(t, &names);
        for t in [
            "run Bench Note for each row",
            "Do bench note for every row of the table I copied.",
            "run the routine Bench Note for each row in the clipboard",
        ] {
            assert_eq!(said(t).as_deref(), Some("Bench Note"), "{t}");
        }
        for t in ["run Form", "run Form for each row and close it", "run Other for each row", "run Form with Hi for each row"] {
            assert_eq!(said(t), None, "{t}");
        }
    }
}
