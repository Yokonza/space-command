# Breaks one line of Hands at a time and checks that a test notices.
import subprocess,sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent)); from end_tree import end_tree  # noqa: E402
def run(cmd,timeout=300):
    """Runs cmd; on timeout kills the whole process tree, so a hung test never blocks the script."""
    p=subprocess.Popen(cmd,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,encoding="utf-8",errors="replace")
    try: return p.communicate(timeout=timeout)[0],p.returncode
    except subprocess.TimeoutExpired:
        end_tree(p.pid); p.communicate(); return "TIMED OUT",-1
M=[("hands/src/act.rs",a,b) for a,b in [
 ("if self.unknown.is_some() {","if false {"),
 ("if already {","if false {"),
 ("gives(&step.expect) < Proof::ResultChecked","false"),
 ("if !self.approvals.answer(q.id, yes, now) {","self.approvals.answer(q.id, true, now); if false {"),
 ("if control.seen != *agreed || !control.enabled {","if false {"),
 ("if !allowed {","if false {"),
 ("|| !allowed() {","{"),
 ("self.claim(2)","true"),
 ("Ok(Sent::Yes(None)) => StepResult::Unknown(","Ok(Sent::Yes(None)) => StepResult::DidNotHappen("),
 (".replace('\\n', \"\\r\\n\")",""),
 ("self.journal.settle(p.n, proof)?;",""),
 ("if let Some(r) = self.remembered(n, place, step) {","if false {"),
 ("if proof < p.need ||","if"),
 ("if !meant(&seen) {","if false {"),
]]+[("hands/src/routine.rs",a,b) for a,b in [
 ("task.outcome() != Outcome::Done","false"),
 ("keep_texts.then_some(v)","Some(v)"),
 ("seen.program == s.program && seen.window_class == s.window_class &&",""),
 ("&& seen.automation_id == s.automation_id",""),
 ("            self.next += 1;\n        }\n        while","        }\n        while"),
 ("if given.next().is_some() {","if false {"),
]]+[("hands/src/reader.rs",a,b) for a,b in [
 ("            1 => {","            1.. => {"),
 ("CreateAndCondition(&automation.ControlViewCondition()?, &on_screen)?","CreateAndCondition(&automation.ControlViewCondition()?, &automation.ControlViewCondition()?)?"),
 ("password: e.CachedIsPassword()?.as_bool()","password: false"),
]]+[("hands/src/act.rs",a,b) for a,b in [
 ("(self.stop.generation() != self.generation)","false"),
 ("let repeatable = matches!(step.action, Action::SetText(_) | Action::SetSwitch(_) | Action::Select);","let repeatable = true;"),
 ("self.did.push(did);\n                result.clone()","result.clone()"),
 ("self.unproven = Some(self.pending(n, did, need, None));","let _ = did;"),
 ("StepResult::Seen(p) if *p >= need =>","StepResult::Seen(p) if *p >= Proof::Sent =>"),
 ("if self.unproven.is_some() && matches!(rule(step, &seen), Rule::AlwaysAsk { .. }) {","if false {"),
 ("&& context(ui, window)? != then","&& false"),
 ("true => Some(context(ui, window)?),","true => Some((vec![], 0)),"),
 ("*(if unknown { &mut self.unknown } else { &mut self.unproven }) = None;","let _ = unknown;"),
 ("let _ = ShowWindow(h, SW_MINIMIZE);",""),
 ("self.journal.skip(self.current, step, seen, needs(step, seen), result.clone())?;",""),
 ("if crate::shot::pixels(*area).is_some_and(|now| now != *before) {","if true {"),
]]+[("hands/src/routine.rs",a,b) for a,b in [
 ("if tag != Some((self.id, self.next)) {","if false {"),
]]+[("hands/src/input.rs",a,b) for a,b in [
 ("sent.map_err(|_| Cut::Partly)?;","sent?;"),
 ("moved.map_err(|_| Cut::Partly)","moved"),
 ("if !tell_guard(\"+\") {","if false {"),
 ("if HELD.swap(false, SeqCst) {","if true {"),
]]+[("hands/src/shot.rs",a,b) for a,b in [
 ("covered(window, rect).then_some(window)","None"),
]]+[("hands/src/server.rs",a,b) for a,b in [
 ("p.still_true(self.stop.generation())?;",""),
 ("came != now\n        && ","false && "),
 ("if read != Some(*id) {","if false {"),
 ("fn may_act(&self) -> Result<(), String> {","fn may_act(&self) -> Result<(), String> {\n        #[allow(unreachable_code)]\n        return Ok(());"),
 ("SendScreen::Never => return Err(\"you chose not to send pictures of the screen\".into()),","SendScreen::Never => {}"),
 ("SendScreen::Window if window.is_none() && !inside(rect, front) =>","SendScreen::Window if false =>"),
 ("let Ok(app) = self.find_app(&app) else { return Ok(None) };","let app = self.find_app(&app)?;"),
 ("if ask.id <= last_id {","if false {"),
]]+[("hands/src/instant.rs",a,b) for a,b in [
 ("if ENGLISH_JOINS.iter().any(|j| lower.contains(j)) {","if false {"),
 ("(words(s) <= 3 && !s.contains(['.', '/', ':', '\\\\'])).then(|| Open(s.to_string()))","Some(Open(s.to_string()))"),
 ("|| ENGLISH_NOT_TYPING.iter().any(|w| lower.starts_with(w))",""),
]]+[("hands/src/hooks.rs",a,b) for a,b in [
 ("if now < since + HOLD_MS {","if false {"),
 ("c & (ALT | WIN) != 0","c & ALT != 0"),
 ("WM_DISPLAYCHANGE => true,","WM_DISPLAYCHANGE => false,"),
 ("            if self.pending.is_some_and(|p| p.1 & bit != 0) {\n                self.pending = None;\n            }\n",""),
 ("        // Any other key cancels a modifier-only shortcut, or ends it and goes through.\n        self.pending = None;\n",""),
]]+[("hands/src/pipe.rs",a,b) for a,b in [
 ("a.len() == b.len() && ",""),
 ("(Ok(p), Ok(m)) if p <= m =>","(Ok(p), Ok(m)) if p > m =>"),
]]+[("hands/src/approve.rs",a,b) for a,b in [
 ("!now.is_invalid() && now != before && now != me","now != before && now != me"),
 ("is_ok() && s.originId == IMO_HARDWARE","is_ok()"),
 ("let _ = unsafe { PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0)) };",""),
]]+[("core/src/rules.rs",a,b) for a,b in [
 ("                && !SERIOUS_PROGRAMS.contains(&program)\n",""),
 ("                && !has_word(&title, SERIOUS_TITLES) =>","                =>"),
 ("seen.window_title, seen.window, seen.process","seen.window_title, 0, 0"),
]]+[("core/src/journal.rs",a,b) for a,b in [
 ("Some(why) => Err(io::Error::other(format!(\"the journal could not be written earlier: {why}\"))),","Some(_) => Ok(()),"),
 (".replace(\"\\r\\n\", \"\\n\")",""),
 ("Outcome::Done if self.broken.is_some() => Outcome::Unknown,",""),
 ("if !open || proof < self.steps[n as usize].step.needs {","if !open {"),
 ("self.write(&Line::Skip { n, at, step: begun.clone(), result: result.clone() })?;","self.write(&Line::Begun(begun.clone()))?;"),
]]
ok=0
RUN=["powershell","-NoProfile","-ExecutionPolicy","Bypass","-File","dev.ps1","test","-p","sc-hands"]
if run(RUN,1800)[1]: sys.exit("the tests must pass before breaking anything")
if len(sys.argv)>1: M=[m for m in M if sys.argv[1] in m[0] or 'meant' in m[1]]
for f,a,b in M:
    p=Path(f);orig=p.read_text(encoding="utf-8");assert a in orig,a
    try:
        p.write_text(orig.replace(a,b,1),encoding="utf-8",newline="\n")
        pkg="sc-core" if f.startswith("core/") else "sc-hands"
        o,_=run(["powershell","-NoProfile","-ExecutionPolicy","Bypass","-File","dev.ps1","test","-p",pkg,"--lib","--tests"])
        s="TIMED OUT" if o=="TIMED OUT" else "caught" if "FAILED" in o else "did not build" if "could not compile" in o else "MISSED"
    finally: p.write_text(orig,encoding="utf-8",newline="\n")
    ok+=s=="caught"; print(f"{s:14}{a[:70]!r}",flush=True)
print(f"{ok}/{len(M)} caught")
