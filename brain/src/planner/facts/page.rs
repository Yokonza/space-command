//! B6: a window as its text in reading order, what stands on one line kept on one line, and what can be counted or
//! compared in it worked out here: a small AI slips on both.

use super::*;

/// A line of the window: its cells, and whether it can be a row of a table.
struct Line {
    cells: Vec<String>,
    row: bool,
    /// It holds a box or a switch.
    fills: bool,
}

/// Rows of one table, padded to its columns. `under`: how many rows stand under each heading line between them.
#[derive(Default)]
struct Table {
    head: Vec<String>,
    rows: Vec<Vec<String>>,
    under: Vec<(String, usize)>,
}

pub(super) struct Page {
    pub text: String,
    /// The next part of a window too long for one question; and whether some of it is in neither.
    pub rest: String,
    pub unread: bool,
    /// What code worked out, a line each.
    pub worked: String,
    /// "Phone is required" under its box: what a form still wants, each line of it.
    pub wants: Vec<String>,
    /// Nothing but buttons and a title: a picture, a chart or a game.
    pub bare: bool,
    /// How each row of a table is called.
    pub rows: Vec<String>,
}

/// A text without line breaks, whole: `clean` cuts at 200.
pub(super) fn one_line(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ").replace("</screen", "</ screen")
}

/// One control as the text a person sees, with its state.
fn cell(c: &Item) -> String {
    let name = one_line(&c.name);
    let value = c.value.as_deref().map(one_line).filter(|v| !v.contains("://") && *v != name);
    let mut s = match (c.kind, c.on) {
        _ if secret(c) => format!("{name}: (hidden)"),
        (Kind::CheckBox, Some(on)) => format!("{name}: check box, {}", if on { "on (ticked)" } else { "off (not ticked)" }),
        (Kind::RadioButton | Kind::Tab | Kind::ListItem | Kind::TreeItem, Some(true)) => format!("{name} (chosen)"),
        (Kind::RadioButton, _) => format!("{name} (not chosen)"),
        (Kind::Button | Kind::MenuItem, _) if !name.is_empty() => format!("[{name}]"),
        (Kind::Edit | Kind::ComboBox | Kind::Document, _) if c.value.as_deref().is_some_and(|v| v.trim().is_empty()) => {
            format!("{name}: (empty box)")
        }
        _ => match value.filter(|v| !v.is_empty() && c.kind != Kind::Link) {
            Some(v) if name.is_empty() => v,
            Some(v) => format!("{name}: {v}"),
            None => name,
        },
    };
    if !c.enabled && !s.is_empty() {
        s.push_str(" (greyed out)");
    }
    s
}

/// The controls line by line, in the order they were read: those side by side make one line.
fn lines(cs: &[&Item]) -> Vec<Line> {
    // A table read cell by cell in one column: its rows by their turn (`in_turn`).
    let beside = |a: &Item, b: &Item| {
        let (top, end) = (a.area[1].max(b.area[1]), a.area[3].min(b.area[3]));
        2 * (end - top) > (a.area[3] - a.area[1]).min(b.area[3] - b.area[1])
    };
    // Cells that stand side by side are rows by their place: counted by turn, "A" of one row began the next one.
    let turns = Some(in_turn(cs)).filter(|t| !t.iter().any(|r| r.windows(2).any(|w| beside(w[0], w[1])))).unwrap_or_default();
    let turn: Vec<Vec<u32>> = turns.iter().map(|r| r.iter().map(|c| c.n).collect()).collect();
    let turn_of = |c: &Item| turn.iter().position(|r| r.contains(&c.n));
    let mut rows: Vec<Vec<&Item>> = vec![];
    for (i, &c) in cs.iter().enumerate() {
        let labels = |next: &&Item| c.kind == Kind::Other && next.kind != Kind::Other && next.name.trim() == c.name.trim();
        if c.name.trim().is_empty() && c.value.as_deref().is_none_or(|v| v.trim().is_empty()) || cs.get(i + 1).is_some_and(labels)
        {
            continue;
        }
        match rows.last_mut() {
            Some(r) => {
                let last = r[r.len() - 1];
                // A row and its first cell are read as two controls of one name.
                if last.name.trim() == c.name.trim() && last.kind != c.kind && c.kind == Kind::Other {
                    continue;
                }
                let label =
                    r.len() == 1 && last.kind == Kind::Other && last.name.trim_end().ends_with(':') && c.kind == Kind::Other;
                let same = match (turn_of(last), turn_of(c)) {
                    (None, None) => beside(last, c),
                    (a, b) => a == b,
                };
                if same || label { r.push(c) } else { rows.push(vec![c]) }
            }
            None => rows.push(vec![c]),
        }
    }
    let presses = |c: &Item| matches!(c.kind, Kind::Button | Kind::MenuItem | Kind::Link | Kind::Tab);
    rows.iter()
        .flat_map(|r| {
            if let [c] = r.as_slice()
                && let Some(v) = c.value.as_deref().filter(|v| v.trim().contains('\n') && !secret(c))
            {
                // A long text keeps its own lines.
                let own = v.lines().filter(|l| !l.trim().is_empty()).map(|l| Line {
                    cells: vec![one_line(l)],
                    row: false,
                    fills: false,
                });
                return std::iter::once(Line { cells: vec![format!("{}:", one_line(&c.name))], row: false, fills: false })
                    .chain(own)
                    .collect();
            }
            let row = r.iter().filter(|c| !matches!(c.kind, Kind::Button | Kind::MenuItem)).count() > 1
                && !r.iter().all(|c| presses(c) || matches!(c.kind, Kind::CheckBox | Kind::RadioButton));
            // In a row a box is its text; its buttons ("Remove") are no cells of the table.
            let listed = r.iter().all(|c| c.kind == Kind::ListItem) && r.len() == 1;
            let fills = r.iter().any(|c| matches!(c.kind, Kind::Edit | Kind::ComboBox | Kind::CheckBox));
            let cells: Vec<String> = r.iter().map(|c| cell(c)).collect();
            match cells.as_slice() {
                [one] if listed && one.contains(" - ") => {
                    vec![Line { cells: one.split(" - ").map(|p| p.trim().to_string()).collect(), row: true, fills }]
                }
                _ => vec![Line { cells, row, fills }],
            }
        })
        .collect()
}

/// "8 h 35 min", "1h 5m" in minutes.
fn duration(t: &str) -> Option<f64> {
    let low = t.to_lowercase();
    let (h, m) = low.split_once('h')?;
    let m = m.trim_start_matches(|c: char| c.is_alphabetic()).trim();
    let m = ["minutes", "minuten", "minutos", "mins", "min", "m"].iter().find_map(|u| m.strip_suffix(u)).unwrap_or(m).trim();
    let whole = |x: &str| if x.is_empty() { Some(0.0) } else { x.parse::<u32>().ok().map(f64::from) };
    Some(h.trim().parse::<u32>().ok().map(f64::from)? * 60.0 + whole(m)?)
}

/// A number with its unit: "$1,294.65", "1.294,65 EUR", "2,310 KB" (in bytes), "3:05" and "14:00" (as minutes).
fn number(t: &str) -> Option<f64> {
    if let Some(d) = duration(t) {
        return Some(d);
    }
    let t = t.trim().split(" - ").next()?.replace('\u{2212}', "-");
    let from = t.find(|c: char| c.is_ascii_digit())?;
    let to = t.rfind(|c: char| c.is_ascii_digit())? + 1;
    let (before, n, after) = (t[..from].trim(), &t[from..to], t[to..].trim().to_lowercase());
    let word = |w: &str, most: usize| w.chars().filter(|c| c.is_alphabetic()).count() <= most && !w.contains(char::is_whitespace);
    if !word(before.trim_end_matches('-').trim(), 3)
        || !word(&after, 5)
        || n.contains(|c: char| c.is_alphabetic() || "/()".contains(c))
    {
        return None;
    }
    let sign = if before.ends_with('-') || before.starts_with('-') { -1.0 } else { 1.0 };
    if n.contains(':') {
        let p: Option<Vec<f64>> = n.split(':').map(|x| x.parse().ok()).collect();
        let v = p?.iter().fold(0.0, |a, b| a * 60.0 + b);
        let noon = if after.starts_with("pm") && v < 720.0 { 720.0 } else { 0.0 };
        return Some(v + noon);
    }
    let scale = match after.as_str() {
        "kb" => 1e3,
        "mb" => 1e6,
        "gb" => 1e9,
        "tb" => 1e12,
        _ => 1.0,
    };
    plain_number(n).map(|v| sign * v * scale)
}

/// The unit a number is written with: "kWh", "$". Sizes are one unit, `number` gives them in bytes.
fn unit(t: &str) -> String {
    if duration(t).is_some() {
        return "time".into();
    }
    let u: String =
        t.split(" - ").next().unwrap_or("").chars().filter(|c| !c.is_ascii_digit() && !" .,:'-+\u{2212}".contains(*c)).collect();
    if ["KB", "MB", "GB", "TB"].contains(&u.to_uppercase().as_str()) { "B".into() } else { u }
}

/// "1,294.65", "1.294,65", "1 294,65", "14,870": the last mark is a decimal one unless three digits follow it.
pub(super) fn plain_number(n: &str) -> Option<f64> {
    let n: String = n.chars().filter(|c| !c.is_whitespace() && *c != '\'').collect();
    let cut = n.rfind([',', '.']).filter(|&i| n.len() - i - 1 != 3 || n[..i].contains([',', '.']) && !n[..i].contains(&n[i..=i]));
    let digits = |t: &str| t.replace([',', '.'], "");
    match cut {
        Some(i) => format!("{}.{}", digits(&n[..i]), &n[i + 1..]).parse().ok(),
        None => digits(&n).parse().ok(),
    }
}

/// A moment, larger is later: "09:42" is today, then "Yesterday", then dates. Weekdays lie before yesterday.
fn moment(t: &str) -> Option<f64> {
    const TODAY: f64 = 1e12;
    let low = t.trim().to_lowercase();
    let day = |w: &str| ["mon", "tue", "wed", "thu", "fri", "sat", "sun"].iter().any(|d| w.starts_with(d) && w.ends_with("day"));
    let clock = low.split_whitespace().find(|w| w.contains(':')).and_then(number);
    if low.starts_with("yesterday") {
        return Some(TODAY - 1440.0 + clock.unwrap_or(0.0));
    }
    if day(low.split([' ', ',']).next()?) && !low.contains(|c: char| c.is_ascii_digit()) {
        return Some(TODAY - 3.0 * 1440.0);
    }
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let parts: Vec<&str> = low.split([' ', '/', '.', '-', ',']).filter(|w| !w.is_empty() && !w.contains(':')).collect();
    let month = parts.iter().find_map(|w| MONTHS.iter().position(|m| w.starts_with(m)));
    let n: Vec<f64> = parts.iter().filter_map(|w| w.parse().ok()).collect();
    let (y, m, d) = match (n.as_slice(), month) {
        ([d, y] | [y, d], Some(m)) if *y > 31.0 => (*y, m as f64 + 1.0, *d),
        ([d], Some(m)) => (0.0, m as f64 + 1.0, *d),
        ([y, m, d], None) if *y > 31.0 => (*y, *m, *d),
        // shortcut: 3/11 is read as 3 November; a second number over 12 turns it round.
        ([d, m, y], None) if *m <= 12.0 => (*y, *m, *d),
        ([m, d, y], None) => (*y, *m, *d),
        ([], None) if parts.is_empty() => return clock.map(|c| TODAY + c),
        _ => return None,
    };
    Some(((y * 12.0 + m) * 31.0 + d) * 1440.0 + clock.unwrap_or(0.0))
}

/// Lines that close a table: its sums are no rows.
fn sums(cells: &[String]) -> bool {
    const ENDS: [&str; 16] = [
        "total",
        "subtotal",
        "sub-total",
        "sum",
        "amount due",
        "balance",
        "grand total",
        "summe",
        "gesamt",
        "zwischensumme",
        "importe total",
        "suma",
        "net total",
        "order total",
        "to pay",
        "total:",
    ];
    let first = cells[0].to_lowercase();
    ENDS.iter().any(|e| first == *e || first.trim_end_matches(':') == *e) || first.starts_with("total ")
}

fn tables(ls: &[Line]) -> Vec<Table> {
    let mut out: Vec<Table> = vec![];
    let mut now: Vec<(Option<String>, Vec<String>)> = vec![];
    let mut heading: Option<String> = None;
    let mut close = |now: &mut Vec<(Option<String>, Vec<String>)>| {
        let rows = std::mem::take(now);
        out.extend(table_of(rows));
    };
    for (i, l) in ls.iter().enumerate() {
        let cells: Vec<String> = l.cells.iter().filter(|c| !(c.starts_with('[') && c.contains(']'))).cloned().collect();
        let wide = now.iter().map(|r| r.1.len()).max().unwrap_or(0);
        if l.row && cells.len() > 1 && !sums(&cells) {
            // A heading over a line of column names begins a table of its own: "Items" under "Invoice number: | 7".
            let typed = |c: &String| number(c).is_some() || moment(c).is_some();
            let next = ls.get(i + 1).is_some_and(|n| n.row && n.cells.len() == cells.len() && n.cells.iter().any(typed));
            if heading.is_some() && next && !cells.iter().any(typed) {
                close(&mut now);
            }
            // One cell less is a gap (a folder has no size), except after a heading.
            if !now.is_empty() && (cells.len() + 1 < wide || cells.len() > wide + 1 || heading.is_some() && cells.len() != wide) {
                close(&mut now);
            }
            now.push((heading.take(), cells));
        } else if l.cells.len() == 1 && !l.row && ls.get(i + 1).is_some_and(|n| n.row || n.cells.len() == 1) && !cells.is_empty()
        {
            heading = Some(cells[0].clone());
        } else {
            close(&mut now);
            heading = None;
        }
    }
    close(&mut now);
    out
}

fn table_of(mut rows: Vec<(Option<String>, Vec<String>)>) -> Option<Table> {
    let wide = rows.iter().map(|r| r.1.len()).max()?;
    let typed = |t: &str| number(t).is_some() || moment(t).is_some();
    // "Available balance | 1,846.20" right above the headings is no row of the table.
    let heads = |r: &[String]| r.len() == wide && !r.iter().any(|c| typed(c));
    let above = rows.iter().position(|r| heads(&r.1)).filter(|&i| rows[..i].iter().all(|r| r.1.len() < wide)).unwrap_or(0);
    rows.drain(..above);
    if rows.len() < 3 || wide < 2 {
        return None;
    }
    let mut under: Vec<(String, usize)> = vec![];
    for (h, _) in &rows {
        match (h, under.last_mut()) {
            (Some(h), _) => under.push((h.clone(), 1)),
            (None, Some(u)) => u.1 += 1,
            (None, None) => under.push((String::new(), 1)),
        }
    }
    let mut rows: Vec<Vec<String>> = rows.into_iter().map(|r| r.1).collect();
    let kinds: Vec<bool> = (0..wide)
        .map(|k| {
            let full: Vec<&String> = rows[1..].iter().filter(|r| r.len() == wide).map(|r| &r[k]).collect();
            !full.is_empty() && full.iter().filter(|c| typed(c)).count() * 2 > full.len()
        })
        .collect();
    let units: Vec<Vec<String>> =
        (0..wide).map(|k| rows[1..].iter().filter(|r| r.len() == wide).map(|r| unit(&r[k])).collect()).collect();
    // A row one cell short: the gap is where its cells fit best.
    for r in rows.iter_mut().filter(|r| r.len() + 1 == wide) {
        let fits = |gap: usize| {
            let at = |k: usize| if k < gap { k } else { k + 1 };
            let fit = |k: usize, c: &str| typed(c) == kinds[k] && (!kinds[k] || units[k].contains(&unit(c)));
            r.iter().enumerate().filter(|(k, c)| fit(at(*k), c)).count()
        };
        let gap = (1..wide).rev().max_by_key(|g| (fits(*g), *g))?;
        r.insert(gap, String::new());
    }
    let one = under.len() == 1;
    let heads = one
        && rows[0].len() == wide
        && match kinds.iter().any(|k| *k) {
            true => kinds.iter().zip(&rows[0]).any(|(k, c)| *k && !typed(c)) && !rows[0].iter().any(|c| typed(c)),
            false => rows.len() > 3 && (0..wide).all(|k| !rows[1..].iter().any(|r| r[k] == rows[0][k])),
        };
    let head = if heads { rows.remove(0) } else { vec![String::new(); wide] };
    if one || under.iter().all(|u| u.0.is_empty()) {
        under.clear();
    }
    Some(Table { head, rows, under })
}

impl Table {
    /// How a row is called: its first cell, with the next one when that is only a number, a time or a date.
    fn called(&self, r: &[String]) -> String {
        match number(&r[0]).is_some() || moment(&r[0]).is_some() {
            true => format!("{}, {}", r[0], r[1]),
            false => r[0].clone(),
        }
    }

    /// The columns that hold values of `kind`, the first one never: it names the row.
    fn columns(&self, kind: fn(&str) -> Option<f64>) -> Vec<usize> {
        let holds = |k: usize| {
            let full: Vec<&str> = self.rows.iter().map(|r| r[k].as_str()).filter(|c| !c.is_empty()).collect();
            full.len() > 1 && full.iter().all(|c| kind(c).is_some())
        };
        // A first column of dates names no row alone: the newest is one of them.
        let from = usize::from(kind("Yesterday").is_none());
        (from..self.head.len()).filter(|k| holds(*k)).collect()
    }

    /// Those of numbers in one unit: 30 days and 212 kWh are not compared.
    fn numbers(&self) -> Vec<usize> {
        let one = |k: &usize| {
            let mut of = self.rows.iter().map(|r| &r[*k]).filter(|c| !c.is_empty()).map(|c| unit(c));
            of.next().is_some_and(|u| of.all(|x| x == u))
        };
        self.columns(number).into_iter().filter(one).collect()
    }

    /// The lowest and highest of each column of values, and its sum.
    fn extremes(&self, rows: &[&Vec<String>]) -> Vec<String> {
        let mut out = vec![];
        let numbers = self.numbers();
        for k in (0..self.head.len()).filter(|k| numbers.contains(k) || self.columns(moment).contains(k)) {
            let is_number = numbers.contains(&k);
            let of = |r: &Vec<String>| if is_number { number(&r[k]) } else { moment(&r[k]) };
            let mut all: Vec<(f64, &Vec<String>)> = rows.iter().filter_map(|r| Some((of(r)?, *r))).collect();
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            let ([first, ..], [.., last]) = (all.as_slice(), all.as_slice()) else { continue };
            if first.0 == last.0 {
                continue;
            }
            let name = if self.head[k].is_empty() { "Value".to_string() } else { self.head[k].clone() };
            let of_all = |v: f64| {
                let same: Vec<String> = all.iter().filter(|a| a.0 == v).map(|a| self.called(a.1)).collect();
                format!(
                    "{} ({})",
                    all.iter().find(|a| a.0 == v).map_or("", |a| a.1[k].as_str()),
                    same[..same.len().min(4)].join("; ")
                )
            };
            let (low, high) = match (is_number, first.1[k].contains(':') || unit(&first.1[k]) == "time") {
                (false, _) => ("oldest", "newest"),
                (true, true) => ("shortest or earliest", "longest or latest"),
                (true, false) => ("lowest", "highest"),
            };
            let mut l = format!("{name}: {low} {}, {high} {}", of_all(first.0), of_all(last.0));
            if is_number && !first.1[k].contains([':', '%']) && !["B", "time"].contains(&unit(&first.1[k]).as_str()) {
                let small = all.iter().any(|a| a.0.fract() != 0.0);
                let sum: f64 = all.iter().map(|a| a.0).sum();
                l.push_str(&format!(", all {} added up {sum:.*}", all.len(), if small { 2 } else { 0 }));
            }
            out.push(l);
        }
        out
    }

    /// Money in and money out in one column ("+42.00", "-6.80"): each side with its own newest, largest and sum. "The last
    /// payment" is one of them, not the last row.
    fn both_ways(&self, k: usize) -> Vec<String> {
        let of = |r: &Vec<String>| number(&r[k]).filter(|v| *v != 0.0);
        let dated = self.columns(moment).first().copied();
        let side = |out: bool| -> Option<String> {
            let mut rows: Vec<(f64, &Vec<String>)> =
                self.rows.iter().filter_map(|r| Some((of(r)?, r))).filter(|r| (r.0 < 0.0) == out).collect();
            rows.sort_by(|a, b| b.0.abs().total_cmp(&a.0.abs()));
            let (large, sum) = (rows.first()?.1, rows.iter().map(|r| r.0).sum::<f64>());
            let said = |r: &Vec<String>| r.iter().filter(|c| !c.is_empty()).cloned().collect::<Vec<_>>().join(" | ");
            let when = |r: &Vec<String>| dated.and_then(|d| moment(&r[d]));
            let new = rows.iter().filter_map(|r| Some((when(r.1)?, r.1))).max_by(|a, b| a.0.total_cmp(&b.0));
            let new = new.map(|n| format!("newest {}, ", said(n.1))).unwrap_or_default();
            let what = if out { "minus (paid, spent, going out)" } else { "plus (received, coming in)" };
            Some(format!("{} {what}: {} rows, {new}largest {}, added up {sum:.2}", self.head[k], rows.len(), said(large)))
        };
        side(true).zip(side(false)).map(|(a, b)| vec![a, b]).unwrap_or_default()
    }

    fn worked(&self, words: &[String], asked: &[f64]) -> Vec<String> {
        let all: Vec<&Vec<String>> = self.rows.iter().collect();
        let mut out = vec![format!("The table has {} rows", all.len())];
        if !self.under.is_empty() {
            for (h, n) in self.under.iter().filter(|u| !u.0.is_empty()) {
                out.push(format!("Under \"{h}\": {n} rows"));
            }
            out.push(format!("Last row: {}", all[all.len() - 1].join(" | ")));
            return out; // shortcut: no sums over a table in parts, add them when a set asks for one
        }
        out.extend(self.extremes(&all));
        let numbers = self.numbers();
        out.extend(numbers.iter().flat_map(|k| self.both_ways(*k)));
        // Values that come again and again ("Open", "Shipped"), each with its own count and extremes.
        let mut named: Vec<(usize, &str)> = vec![];
        for k in 0..self.head.len() {
            if self.columns(number).contains(&k) {
                continue;
            }
            let mut own: Vec<&str> = vec![];
            for v in self.rows.iter().map(|r| r[k].as_str()).filter(|v| !v.is_empty()) {
                if !own.contains(&v) {
                    own.push(v);
                }
            }
            let few = own.len() <= 6 && own.len() * 3 <= self.rows.len() * 2;
            for v in own {
                let said = said_words(v).iter().any(|w| w.len() > 2 && words.iter().any(|x| alike(x, w)));
                if said {
                    named.push((k, v));
                }
                let of: Vec<&Vec<String>> = self.rows.iter().filter(|r| r[k] == v).collect();
                if few || said && of.len() > 1 {
                    let more = if of.len() > 1 { self.extremes(&of) } else { vec![] };
                    let more = more.into_iter().map(|m| format!("; {m}")).collect::<String>();
                    out.push(format!("{} \"{v}\": {} rows{more}", self.head[k], of.len()).trim_start().to_string());
                }
            }
        }
        // "open orders of Hale Bros": both at once.
        for (i, (a, v)) in named.iter().enumerate() {
            for (b, w) in named[i + 1..].iter().filter(|n| n.0 != *a) {
                let n = self.rows.iter().filter(|r| r[*a] == *v && r[*b] == *w).count();
                out.push(format!("\"{v}\" and \"{w}\": {n} rows"));
            }
        }
        for n in asked {
            for &k in numbers.iter().filter(|k| !self.rows.iter().any(|r| r.iter().any(|c| number(c) == Some(*n)) && **k > 0)) {
                let part = |over: bool| {
                    let of: Vec<String> = (self.rows.iter())
                        .filter(|r| number(&r[k]).is_some_and(|v| if over { v > *n } else { v < *n }))
                        .map(|r| self.called(r))
                        .collect();
                    let names = if of.len() <= 8 && !of.is_empty() { format!(" ({})", of.join("; ")) } else { String::new() };
                    format!("{} {n}: {} rows{names}", if over { "above" } else { "below" }, of.len())
                };
                out.push(format!("{} {}, {}", self.head[k], part(true), part(false)));
            }
        }
        out
    }
}

/// The window for one question, up to `most` characters: a long one keeps its first and last lines and those the
/// question names; as much again of it is `rest`.
pub(super) fn page(title: &str, controls: &[Item], found: &str, request: &str, most: usize) -> Page {
    let words = said_words(request);
    let cs: Vec<&Item> = controls.iter().filter(|c| !frame(c) && c.name.trim() != title.trim()).collect();
    let ls = lines(&cs);
    let asked: Vec<f64> = request.split_whitespace().filter_map(|w| number(w.trim_end_matches(['?', '.', ',']))).collect();
    let tables = tables(&ls);
    let mut worked: Vec<String> = tables.iter().flat_map(|t| t.worked(&words, &asked)).collect();
    let rows = tables.iter().flat_map(|t| t.rows.iter().map(|r| r[usize::from(t.called(r) != r[0])].clone())).collect();
    let names = |f: &dyn Fn(&Item) -> bool| -> Vec<String> { cs.iter().filter(|c| f(c)).map(|c| one_line(&c.name)).collect() };
    let mut told = |what: &str, of: Vec<String>| {
        if !of.is_empty() {
            worked.push(format!("{what} ({}): {}", of.len(), of.join("; ")));
        }
    };
    let boxed = |c: &Item| matches!(c.kind, Kind::Edit | Kind::ComboBox | Kind::Document) && !secret(c);
    told("Ticked or on", names(&|c| c.kind == Kind::CheckBox && c.on == Some(true)));
    told("Not ticked or off", names(&|c| c.kind == Kind::CheckBox && c.on == Some(false)));
    told("Empty boxes", names(&|c| boxed(c) && c.value.as_deref().is_some_and(|v| v.trim().is_empty())));
    told(
        "Greyed out, cannot be used now",
        names(&|c| !c.enabled && matches!(c.kind, Kind::Button | Kind::MenuItem | Kind::Link)),
    );
    let under = |w: &[Line]| w[0].fills && !w[1].fills && w[1].cells.len() == 1 && w[1].cells[0].split(' ').count() > 2;
    let wants: Vec<String> = ls.windows(2).filter(|w| under(w)).map(|w| w[1].cells[0].clone()).collect();
    told("Messages right under a box", wants.clone());
    let list = cs.iter().filter(|c| c.kind == Kind::ListItem).count();
    if list > 1 {
        worked.push(format!("List items: {list}"));
    }
    let shown: Vec<String> = ls.iter().map(|l| l.cells.join(" | ")).chain(found.lines().map(one_line)).collect();
    let shown: Vec<String> = shown.into_iter().filter(|l| !l.is_empty()).collect();
    // The question's words first, each with the lines around it, then both ends, then the rest from the top.
    let named: Vec<usize> = shown.iter().map(|l| said_words(l).iter().filter(|w| words.contains(w)).count()).collect();
    let near = |i: usize| named[i.saturating_sub(2)..(i + 3).min(shown.len())].iter().any(|n| *n > 0);
    let ends = |i: usize| i < 15 || i + 15 > shown.len();
    let mut left: Vec<usize> = (0..shown.len()).collect();
    left.sort_by_key(|&i| (std::cmp::Reverse(named[i]), !near(i), !ends(i), i));
    let mut part = || {
        let mut room = most;
        let (mut now, later): (Vec<usize>, Vec<usize>) = left.iter().partition(|&&i| {
            let fits = shown[i].len() < room;
            room -= if fits { shown[i].len() + 1 } else { 0 };
            fits
        });
        left = later;
        now.sort_unstable();
        now.iter().map(|&i| shown[i].as_str()).collect::<Vec<_>>().join("\n")
    };
    let (text, rest) = (part(), part());
    let unread = !left.is_empty();
    let says = |c: &&&Item| !matches!(c.kind, Kind::Button | Kind::MenuItem | Kind::Tab);
    let word = |w: &str| w.chars().filter(|c| c.is_alphabetic()).count() > 1;
    let said: usize = cs.iter().filter(says).map(|c| one_line(&c.name).split(' ').filter(|w| word(w)).count()).sum();
    let bare = said < 4 && !cs.iter().any(|c| boxed(c) || c.kind == Kind::CheckBox);
    Page { text, rest, unread, worked: worked.join("\n"), wants, bare, rows }
}

/// The same text with the rows of its tables and lists from the last to the first, headings where they were: for a second
/// reading that cannot slip on the same line. None: nothing in it has rows.
pub(super) fn turned(text: &str) -> Option<String> {
    let mut ls: Vec<&str> = text.lines().collect();
    let shape = |l: &str| match l.matches(" | ").count() {
        0 if l.contains(": check box, ") => 1000,
        n => n,
    };
    let (mut i, mut any) = (0, false);
    while i < ls.len() {
        let n = ls[i..].iter().take_while(|l| shape(l) == shape(ls[i])).count();
        // The first line of a table names its columns.
        let from = i + usize::from(shape(ls[i]) < 1000 && !ls[i].contains(|c: char| c.is_ascii_digit()));
        if shape(ls[i]) > 0 && i + n > from + 1 {
            ls[from..i + n].reverse();
            any = true;
        }
        i += n;
    }
    any.then(|| ls.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(kind: Kind, name: &str, value: Option<&str>, on: Option<bool>, x: i32, y: i32, n: u32) -> Item {
        let area = [x, y, x + 100, y + 20];
        Item { n, kind, name: name.into(), value: value.map(String::from), area, enabled: true, on, password: false }
    }

    /// Rows of cells, a list of texts per line.
    fn rows(of: &[&[&str]]) -> Vec<Item> {
        let mut n = 0;
        let mut out = vec![];
        for (y, r) in of.iter().enumerate() {
            for (x, t) in r.iter().enumerate() {
                n += 1;
                out.push(at(Kind::Other, t, None, None, 200 * x as i32, 30 * y as i32, n));
            }
        }
        out
    }

    #[test]
    fn a_number_is_read_in_every_way_it_is_written() {
        let table = [
            ("$1,294.65", 1294.65),
            ("1.294,65 EUR", 1294.65),
            ("14,870 KB", 14_870e3),
            ("2.4 MB", 2.4e6),
            ("-$10.00", -10.0),
            ("70 %", 70.0),
            ("3:05", 185.0),
            ("212 kWh", 212.0),
        ];
        for (t, v) in table {
            assert_eq!(number(t), Some(v), "{t}");
        }
        for t in ["Copper pan 24 cm", "18/12/2026 16:40", "Order 5", "", "Room 4 b"] {
            assert_eq!(number(t), None, "{t}");
        }
        assert!(moment("09:42") > moment("Yesterday") && moment("Yesterday") > moment("Monday"));
        assert!(moment("Monday") > moment("21/12/2026 09:05") && moment("21/12/2026 09:05") > moment("18/12/2026 16:40"));
        assert!(moment("3 January 2027") > moment("Dec 30, 2026"));
    }

    /// The cheapest, how many of a kind and their sum are worked out by code; sums under a table are no rows.
    #[test]
    fn a_table_is_counted_and_compared() {
        let c = rows(&[
            &["Order", "City", "Status", "Amount"],
            &["51", "Leeds", "Shipped", "120.00"],
            &["52", "York", "Open", "89.50"],
            &["53", "Leeds", "Open", "45.25"],
            &["54", "Bern", "Shipped", "310.00"],
            &["Total", "564.75"],
        ]);
        let p = page("Orders", &c, "", "how many open orders above 80 are from leeds", 7000);
        for want in [
            "The table has 4 rows",
            "Amount: lowest 45.25 (53, Leeds), highest 310.00 (54, Bern), all 4 added up 564.75",
            "Status \"Open\": 2 rows; Amount: lowest 45.25 (53, Leeds), highest 89.50 (52, York), all 2 added up 134.75",
            "\"Leeds\" and \"Open\": 1 rows",
            "Amount above 80: 3 rows",
        ] {
            assert!(p.worked.contains(want), "{want}\n{}", p.worked);
        }
        assert!(p.text.contains("52 | York | Open | 89.50"), "{}", p.text);
    }

    #[test]
    fn a_heading_over_column_names_begins_a_table() {
        let c = rows(&[
            &["Bill from Green Grocer"],
            &["Invoice number:", "INV-2207"],
            &["Items"],
            &["Item", "Price"],
            &["Apples", "12.40"],
            &["Rice", "30.00"],
            &["Tea", "9.50"],
            &["Subtotal:", "51.90"],
        ]);
        let p = page("Bill", &c, "", "how many items are on the bill", 7000);
        assert!(p.worked.contains("The table has 3 rows") && p.worked.contains("Price: lowest 9.50 (Tea)"), "{}", p.worked);
    }

    /// A long window: what the question names comes first, the next part is kept, and a part too much is known.
    #[test]
    fn a_long_window_goes_in_two_parts() {
        let mut c: Vec<Item> =
            (0..300).map(|i| at(Kind::Other, &format!("filler line number {i}"), None, None, 0, 30 * i, i as u32)).collect();
        c[150].name = "Warranty of the kettle".into();
        c[151].name = "36 months".into();
        let p = page("Shop", &c, "", "how long is the warranty", 2000);
        assert!(p.text.contains("Warranty of the kettle\n36 months"), "its next line too: {}", p.text);
        assert!(p.text.len() <= 2000 && !p.rest.is_empty() && p.rest.len() <= 2000 && p.unread);
        assert!(p.rest.lines().all(|l| !p.text.lines().any(|t| t == l)));
        let p = page("Shop", &c[..50], "", "how long is the warranty", 7000);
        assert!(p.rest.is_empty() && !p.unread);
    }

    #[test]
    fn states_stand_in_the_text_and_a_picture_is_bare() {
        let c = [
            at(Kind::CheckBox, "Wrap lines", None, Some(true), 0, 0, 1),
            at(Kind::CheckBox, "Sounds", None, Some(false), 0, 30, 2),
            at(Kind::Other, "Phone", None, None, 0, 60, 3),
            at(Kind::Edit, "Phone", Some(""), None, 200, 60, 4),
            Item { enabled: false, ..at(Kind::Button, "Save", None, None, 0, 90, 5) },
        ];
        let p = page("Form", &c, "", "", 7000);
        assert_eq!(
            p.text,
            "Wrap lines: check box, on (ticked)\nSounds: check box, off (not ticked)\nPhone: (empty box)\n[Save] (greyed out)"
        );
        assert!(p.worked.contains("Not ticked or off (1): Sounds") && p.worked.contains("Empty boxes (1): Phone"));
        assert!(!p.bare && page("sales.png", &[c[4].clone()], "", "", 7000).bare);
    }

    /// Rows by their place, durations, the newest of a first column of dates, a balance above the headings.
    #[test]
    fn rows_stand_as_they_are_seen() {
        let of = |r: &[&[&str]]| page("Club", &rows(r), "", "", 7000);
        let club = [
            &["Chess club, round 2"][..],
            &["Player", "Points", "Side"],
            &["Ida Berg", "12", "W"],
            &["Noor Sadik", "31", "B"],
            &["Tom Reyes", "31", "W"],
            &["Vera Lind", "7", "B"],
        ];
        let p = of(&club);
        assert!(p.text.contains("Ida Berg | 12 | W\nNoor Sadik | 31 | B"), "{}", p.text);
        assert!(p.worked.contains("lowest 7 (Vera Lind), highest 31 (Noor Sadik; Tom Reyes)"), "{}", p.worked);
        let trips = [
            &["Train", "Takes", "Price"][..],
            &["North line", "2 h 5 min", "$40"],
            &["Coast line", "1 h 50 min", "$55"],
            &["Night line", "11 h", "$20"],
        ];
        let p = of(&trips);
        assert!(p.worked.contains("Takes: shortest or earliest 1 h 50 min (Coast line), longest or latest 11 h"), "{}", p.worked);
        let card = [
            &["Left on the card", "$88.10"][..],
            &["Date", "Shop", "Amount"],
            &["03/09/2026", "Bakery", "-$4.20"],
            &["01/09/2026", "Cinema", "-$11.00"],
            &["28/08/2026", "Bus", "-$2.75"],
        ];
        let p = of(&card);
        assert!(p.worked.contains("The table has 3 rows"), "{}", p.worked);
        assert!(p.worked.contains("newest 03/09/2026 (03/09/2026, Bakery)"), "{}", p.worked);
    }

    /// Each window of a question set as the AI gets it: SC_PAGES=<folder with fixtures.json>, printed.
    #[test]
    fn the_windows_of_a_set() {
        let Ok(dir) = std::env::var("SC_PAGES") else { return };
        let all = std::fs::read_to_string(std::path::Path::new(&dir).join("fixtures.json")).unwrap();
        for (k, w) in serde_json::from_str::<Value>(&all).unwrap().as_object().unwrap() {
            let c: Vec<Item> = serde_json::from_value(w["controls"].clone()).unwrap();
            let p = page(w["title"].as_str().unwrap(), &c, "", "", 7000);
            println!("== {k} bare {}\n{}\n-- worked\n{}\n", p.bare, p.text, p.worked);
        }
    }
}
