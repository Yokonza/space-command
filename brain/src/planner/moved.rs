//! Hands did nothing because the row it was to act in is gone or changed ("... read again"). The new reading may have a button
//! of the same name beside somebody else: it is used only when what stands beside it is what stood there, or when it is the one
//! row the person named.

use super::facts::{is_in, loses_work, words_of};
use super::*;

/// The control Hands did not use, and what stood beside it.
#[derive(Debug, Clone)]
pub(super) struct Was {
    name: String,
    kind: Kind,
    beside: Vec<String>,
}

/// The texts beside a control. A password is none.
fn texts(all: &[Item], c: &Item) -> Vec<String> {
    let of =
        |o: &&Item| [Some(o.name.trim()), o.value.as_deref().map(str::trim)].into_iter().flatten().map(clean).collect::<Vec<_>>();
    twins::beside(all, c).iter().filter(|o| !o.password).flat_map(of).filter(|t| !t.is_empty()).collect()
}

fn words(texts: &[String]) -> Vec<String> {
    texts.iter().flat_map(|t| words_of(t)).collect()
}

/// Sends, pays, deletes, saves or closes: any changed word beside it counts.
fn serious(name: &str) -> bool {
    answer::unasked(name, "").is_some() || sc_core::rules::changes(name) || loses_work(name)
}

impl Was {
    pub(super) fn of(s: Option<&Screen>, target: &Target) -> Option<Self> {
        let (s, Target::Number(n)) = (s?, target) else { return None };
        let c = s.controls.iter().find(|c| c.n == *n)?;
        Some(Self { name: c.name.clone(), kind: c.kind, beside: texts(&s.controls, c) })
    }

    pub(super) fn is(&self, other: &Was) -> bool {
        self.name == other.name && self.kind == other.kind
    }

    /// What stands beside it now is what stood there. For a step that does no harm other words may have changed, but no
    /// number and no word the order names.
    fn same(&self, now: &Was, order: &str) -> bool {
        let (old, new) = (words(&self.beside), words(&now.beside));
        if serious(&self.name) {
            return !old.is_empty() && old == new;
        }
        let digits = |w: &Vec<String>| w.iter().filter(|w| w.chars().any(|c| c.is_ascii_digit())).cloned().collect::<Vec<_>>();
        digits(&old) == digits(&new) && self.named(order).iter().all(|w| !old.contains(w) || new.contains(w))
    }

    /// The words of the order that are about a row, not about the control.
    fn named(&self, order: &str) -> Vec<String> {
        const NOT: &str = "row line beside next near the of der die das el la del";
        let own = words_of(&self.name);
        let ws = words_of(&plan::unquoted(order)).into_iter();
        ws.filter(|w| !own.contains(w) && !proven::SMALL.contains(&w.as_str()) && !is_in(NOT, w)).collect()
    }

    /// The control the step is for in this reading. None: another row is there now, or it is not clear which.
    pub(super) fn again(&self, s: &Screen, order: &str) -> Option<u32> {
        let all: Vec<(u32, Was)> = s
            .controls
            .iter()
            .filter_map(|c| Some((c.n, Was::of(Some(s), &Target::Number(c.n))?)))
            .filter(|x| self.is(&x.1))
            .collect();
        let one = |ok: &dyn Fn(&Was) -> bool| match all.iter().filter(|x| ok(&x.1)).collect::<Vec<_>>()[..] {
            [x] => Some(x.0),
            _ => None,
        };
        // Every word of the order that any of these rows had or has.
        let seen: Vec<String> = all.iter().map(|x| &x.1).chain([self]).flat_map(|w| words(&w.beside)).collect();
        let named: Vec<String> = self.named(order).into_iter().filter(|w| seen.contains(w)).collect();
        let has = |w: &Was| !named.is_empty() && named.iter().all(|n| words(&w.beside).contains(n));
        one(&|w| w.beside == self.beside && self.same(w, order)).or_else(|| one(&|w| self.same(w, order))).or_else(|| one(&has))
    }

    /// A step on number `at` of that name may go: it is that row, or the one the person named. A large AI sees the new list
    /// and may mean another row for what does no harm.
    pub(super) fn may_use(&self, at: u32, s: &Screen, order: &str, small: bool) -> bool {
        !small && !serious(&self.name) || self.again(s, order) == Some(at)
    }

    /// "I did not press Delete: beside it stood Anna, now Bob."
    pub(super) fn why(&self, s: Option<&Screen>) -> String {
        let said = |w: &Was| w.beside.join(", ").chars().take(60).collect::<String>();
        let now: Vec<Was> = s
            .iter()
            .flat_map(|s| s.controls.iter().filter_map(|c| Was::of(Some(s), &Target::Number(c.n))))
            .filter(|w| self.is(w))
            .collect();
        let name = clean(self.name.trim());
        let how = if matches!(self.kind, Kind::Edit | Kind::Document | Kind::ComboBox) { "write in" } else { "press" };
        match (&now[..], self.beside.is_empty()) {
            (_, true) => format!("I did not {how} {name}: the window changed since I read it."),
            ([one], _) if !one.beside.is_empty() => {
                format!("I did not {how} {name}: beside it stood {}, now {}.", said(self), said(one))
            }
            _ => format!("I did not {how} {name}: beside it stood {}, and I do not see that there any more.", said(self)),
        }
    }

    /// The same for the AI that chooses by number: which row it was, before it uses the new numbers.
    pub(super) fn tell(&self) -> String {
        let name = clean(self.name.trim());
        match self.beside.is_empty() {
            true => format!("The window changed around \"{name}\". Use it again only if it is still the one the person means."),
            false => format!(
                "The row of \"{name}\" is gone or changed. Beside it stood: {}. Use \"{name}\" again only where that same text stands \
                 beside it, or in the row the person named. If neither is there, press nothing and tell the person what changed.",
                info("window", &self.beside.join(", "))
            ),
        }
    }
}
