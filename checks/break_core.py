# Breaks one line at a time and checks that a test notices.
import subprocess,sys
from pathlib import Path
sys.path.insert(0, str(Path(__file__).parent)); from end_tree import end_tree  # noqa: E402
def run(cmd,timeout=300):
    """Runs cmd; on timeout kills the whole process tree, so a hung test never blocks the script."""
    p=subprocess.Popen(cmd,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,encoding="utf-8",errors="replace")
    try: return p.communicate(timeout=timeout)[0],p.returncode
    except subprocess.TimeoutExpired:
        end_tree(p.pid); p.communicate(); return "TIMED OUT",-1
M={
"core/src/rules.rs":[('if seen.administrator {','if false {'),('|| has_word(&title, MACROS)',''),('0x200B..=0x200F | 0x202A','0x202A'),("if host.contains('@') {","if false {"),('if seen.password ||','if'),("Ok(_) if url.contains(['?', '#', '%'])","Ok(_) if false"),("!TERMINALS.contains(&app)","true"),(".trim_end_matches(['.', ' '])","")],
"core/src/approval.rs":[("&& yes.step == *step",""),("&& yes.seen == *seen",""),("&& now < yes.expires",""),("!yes || now >= q.expires","!yes"),("self.exact.take()","self.exact.clone()"),("take_if(|q| q.id == id)","take()"),("        self.exact = None;\n","")],
"core/src/result.rs":[("*p >= self.needs","true"),("planned > 0 && good == planned","good > 0"),("if steps.iter().any(unsure)","if false")],
"core/src/session.rs":[("self.number.load(SeqCst) == t.0","true"),("self.failures >= TRIES_WITHOUT_PROGRESS","false"),("self.steps_left == 0","false")],
"core/src/journal.rs":[("good_end = end;","good_end = bytes.len();"),("file.try_lock()","Ok::<(), std::fs::TryLockError>(())"),("Mark::of(&text) == *mark","true")],
}
alive=0;n=0
for f,ms in M.items():
    if len(sys.argv)>1 and sys.argv[1] not in f: continue
    p=Path(f);orig=p.read_text(encoding="utf-8")
    body,sep,tests=orig.partition("#[cfg(test)]")
    try:
        for a,b in ms:
            assert a in body,(f,a); n+=1
            p.write_text(body.replace(a,b,1)+sep+tests,encoding="utf-8",newline="\n")
            out,_=run(["powershell","-NoProfile","-ExecutionPolicy","Bypass","-File","dev.ps1","test","-p","sc-core","-q"])
            state="TIMED OUT" if out=="TIMED OUT" else "caught" if "FAILED" in out else ("did not build" if "could not compile" in out else "MISSED")
            alive+=state!="caught"; print(f"{state:14}{f.split('/')[-1]}: {a[:60]!r}")
    finally: p.write_text(orig,encoding="utf-8",newline="\n")
print(f"{n-alive}/{n} caught")
