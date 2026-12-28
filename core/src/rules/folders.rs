//! The folder rules: the person's own folders and what may be done in each (Always, Ask, Never).

use super::*;

/// Inside the person's own folder (USERPROFILE), but not its program data (AppData), except Temp.
/// Hands gives full paths with links resolved; anything else is outside.
pub fn in_user_folders(p: &std::path::Path) -> bool {
    let Some(home) = std::env::var_os("USERPROFILE") else { return false };
    let low = |p: &std::path::Path| p.to_string_lossy().to_lowercase().replace('/', "\\");
    let (home, p) = (low(home.as_ref()), low(p));
    let Some(rest) = p.strip_prefix(home.trim_end_matches('\\')).and_then(|r| r.strip_prefix('\\')) else { return false };
    let up = rest.split('\\').any(|c| c == ".." || c == ".");
    !rest.is_empty()
        && !up
        && ((!rest.starts_with("appdata\\") && rest != "appdata") || rest.starts_with("appdata\\local\\temp\\"))
}

/// Settings `privacy.folders`, `privacy.always`, `privacy.never`: what may be done in one folder (idea 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Access {
    Always,
    /// The default: one yes per folder and task.
    Ask,
    /// Not listed, read or touched.
    Never,
}

/// The person's usual folders, by name. They are Ask unless set otherwise.
pub const KNOWN_FOLDERS: [&str; 6] = ["Documents", "Desktop", "Downloads", "Pictures", "Music", "Videos"];

/// One list from the three settings. `never` wins over `always`; an added folder in neither is Ask.
pub fn folder_rules(added: &[String], always: &[String], never: &[String]) -> Vec<(String, Access)> {
    let mut out: Vec<(String, Access)> = never.iter().map(|f| (f.clone(), Access::Never)).collect();
    for (list, access) in [(always, Access::Always), (added, Access::Ask)] {
        for f in list {
            if !out.iter().any(|(g, _)| g.eq_ignore_ascii_case(f)) {
                out.push((f.clone(), access));
            }
        }
    }
    out
}

/// The setting for the deepest folder that holds `p`, with that folder's name as the person knows it.
/// A known folder is a name ("Documents"), also under OneDrive; others are full paths.
pub fn access(p: &std::path::Path, rules: &[(String, Access)]) -> Option<(String, Access)> {
    let unset = KNOWN_FOLDERS.iter().filter(|k| !rules.iter().any(|(f, _)| f.eq_ignore_ascii_case(k)));
    let all = rules.iter().cloned().chain(unset.map(|k| (k.to_string(), Access::Ask)));
    let p = low(p);
    let mut best: Option<(usize, String, Access)> = None;
    for (name, a) in all {
        for r in roots(&name) {
            if within(&p, &r) && best.as_ref().is_none_or(|b| r.len() > b.0) {
                best = Some((r.len(), name.clone(), a));
            }
        }
    }
    best.map(|(_, n, a)| (n, a))
}

/// A Never folder at or under `p`, so moving, renaming or deleting `p` would carry it along (review 9, #2).
pub fn never_under(p: &std::path::Path, rules: &[(String, Access)]) -> Option<String> {
    let p = low(p);
    rules
        .iter()
        .filter(|(_, a)| *a == Access::Never)
        .find(|(name, _)| roots(name).iter().any(|r| within(r, &p)))
        .map(|(name, _)| name.clone())
}

fn low(p: &std::path::Path) -> String {
    p.to_string_lossy().to_lowercase().replace('/', "\\").trim_end_matches('\\').to_string()
}

fn within(p: &str, root: &str) -> bool {
    p == root || p.strip_prefix(root).is_some_and(|rest| rest.starts_with('\\'))
}

/// Where a folder setting lives, lowercased: a known folder by name (also under OneDrive), others by full path.
fn roots(name: &str) -> Vec<String> {
    let home = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from);
    let roots = match (KNOWN_FOLDERS.iter().any(|k| k.eq_ignore_ascii_case(name)), &home) {
        (true, Some(h)) => vec![h.join(name), h.join("OneDrive").join(name)],
        (true, None) => vec![],
        (false, _) => vec![std::path::PathBuf::from(name)],
    };
    roots.iter().map(|r| low(r)).filter(|r| !r.is_empty()).collect()
}
