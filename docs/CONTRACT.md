# Contract between the parts

```
ui/ (React)  <-- Tauri commands + events -->  app/ (sc-app, Rust: windows, tray, store)
                                               |-- brain/ (sc-brain: models, planner, agents, memory)
                                               |-- voice/ (sc-voice: microphone, hearing, speaking)
                                               `-- private pipe --> sc-hands.exe (hands/: the desktop)
```

App ↔ Hands: `core/src/protocol.rs`.

## Windows (made by `app/`)

| Label | Page | Notes |
|---|---|---|
| `main` | `index.html` | 70% of the screen, centred, no system frame, own title bar, remembers size. Closing it goes to the tray |
| `overlay` | `overlay.html` | Transparent, above everything, clicks pass through, covers the work area. The page calls `overlay_hot([x,y,w,h]|null)` for the part that must receive the mouse (character, buttons) |
| `bar` | `bar.html` | Typing box, 460 wide, opens on the shortcut |

## Commands: UI → app (`invoke`)

`state() -> AppState` · `set(path, value)` one setting, e.g. `set("overlay.background","glass")` · `ask(text)` · `stop()` · `pause(on)` · `hide_character(on)` · `talk(down)` · `quit()`
`connect(id, fields)` saves keys safely and tests them, returns `{ok, message}`; fields not sent keep their saved values · `fields(id)` returns the saved non-secret fields (never keys) · `disconnect(id)` · `test(id)`
`models(provider)` · `download(id)` · `cancel_download(id)` · `delete_model(id)` · `choose(role, id)` where role is `brain | vision | hear | speak | code`; it refuses an id the catalog does not allow for that role (a connection's `roles`, a download's own `role`, nothing with `unsupported`). `vision` is the model that looks at pictures of the window for the brain (the brain then gets its words); `code` is the agent that takes coding jobs
`history(query)` · `receipt(task)` · `routines()` · `run_routine(name)` · `save_routine(task,name)` · `delete_routine(name)`
`memory_list(query)` · `memory_save(note)` · `memory_delete(id)` · `mics()` · `overlay_hot(rect)` · `open_main(page)` · `say(text)` · `usage()` · `never_touch()` · `check_updates()` · `update_ready()` · `update_now()` · `find_models()` · `models_folder()` · `set_models_folder(path)` · `open_models_folder()`

Every command returns a plain result or a short English sentence as the error.

Result shapes and argument names are the ones in `ui/src/shared/api.ts`; the app follows them exactly. `set("first_run", bool)` is allowed for the UI, never for the AI. `hardware() -> {ram_mb, gpu, vram_mb, cpu}` feeds the store. `open_docs(url)` opens a catalog link in the browser (https only). `font_import(name, data)` saves a loaded font file (.ttf, .otf, .woff, .woff2, plain file name, at most 10 MB) into the app's `fonts` folder and returns its family name; `fonts() -> {name, data}[]` gives every saved font, and every window registers them at start.

## Events: app → UI (`listen`)

`state` (whole AppState after any change) · `mood` `{mood, until_ms?}` · `level` 0..1 microphone loudness, 30 per second while listening · `speak_level` 0..1 speech loudness, 30 per second while speaking · `heard` `{text, final}` · `reply` `{id, text, done}` streamed · `task` `{id,title,status,step,steps,detail,waiting,proven?,outcome?,checks?}`, `status`: `running | waiting | done | asked | failed | stopped` · `asking` `{title}|null` · `control` `{on, label, area}` while it controls the PC · `download` `{id, done, total, status}` · `numbers` `[{n,area}]|null` (no longer sent; the overlay still accepts it) · `guide` `{area, pointer, label, i, of}|null` while Guide mode teaches a step (highlight, arrow from the pointer, label), read only in the window the AI planned in · `open_page` page name · `toast` `{text, kind}` · `dictation` `{on, text}`

`asked` (r38b): the request ran no step and ended in a question back ("Which window do you mean?"). It is not done and not failed; `outcome` is then `Explained`, and the UI shows "Asked you". History stores `Asked` for it.
`dictation` (r36o): `on`: what is heard is written as text, not taken as a request. `text`: why words wait ("Waiting: Chrome is in front. It goes on in Notepad"), else empty; never the dictated words. `{on: false, text: "..."}`: dictation ended and some words still wait for their window (at most 2 minutes, then a `reply` gives them back). Sent only when one of the two changed.
`toast.text` is shown in the person's language when it is in `ui/src/lang/said.ts`; `node checks/lang.mjs missing` names a toast written in `app/src` that is not. Replies and questions back are shown as written.

`control.area` and each `numbers[].area` are `[x,y,w,h]` rectangles in overlay CSS pixels, in the same coordinate space as `overlay_hot`.

`mood`: `hidden idle arriving listening thinking speaking searching acting asking happy paused worried curious surprised sleepy proud confused laughing sad focused leaving`

## Starting Hands

App starts `sc-hands.exe` and writes two lines to its standard input: the pipe name `\\.\pipe\space-command-<16+ random letters or digits>` and a secret of at least 32 characters. Hands makes the pipe, App connects within 30 s and sends `Hello`. Message ids must rise. App hides its typing bar before `Instant` and calls `AllowSetForegroundWindow(hands pid)`. All App windows use WDA_EXCLUDEFROMCAPTURE, which is also how Hands skips them.

`Instant { text, window }` (r21a, review 16 #1): `window` is optional. Some: the task's own window; Hands acts only there, and only if it is still the same window it gave out (same thread, process and process start), never in the window in front; otherwise it refuses. None (left out): the person's own command, acted on in the window in front. Every Instant Brain sends during a task carries the task's window.

## Keys

Windows Credential Manager, generic credential `SpaceCommand/<connection id>`, UTF-8. With more than one secret field: `SpaceCommand/<connection id>/<field key>`. An app's access token (GitHub, Linear, Notion) is such a key and is sent to its server as `Authorization: Bearer <token>`.

## AppState (TypeScript is the source; Rust mirrors it)

```ts
type Status = "ready"|"installed"|"limited"|"setup"|"offline"|"reconnect"|"testing" // installed: an agent found on this PC that has not answered a request yet
interface AppState {
  version: string; paused: boolean; hidden: boolean; controlling: boolean; first_run: boolean
  locale: string                    // Windows regional format, such as "en-GB"
  roles: Record<"brain"|"vision"|"hear"|"speak"|"code", string|null>   // connection or model id
  connections: Record<string, {status: Status; message: string; tested?: string; account?: string}>
  downloads: Record<string, {done:number; total:number; status:"downloading"|"installing"|"ready"|"failed"; message?:string}>   // installing: also the checksum check after each start; only "ready" can be chosen or run
  settings: Settings
}
interface Settings {
  look: { theme:"system"|"light"|"dark"|"purple"; glass:boolean; glass_strength:number; accent:string; scale:number; font:string; density:"cosy"|"compact" }
  overlay: { replies:boolean; background:"none"|"glass"|"dark"; text_size:number; font:string; weight:number; color:"auto"|"light"|"dark"; animation:"soft"|"fade"|"type"|"blur"|"none"; lines:number; character_size:number; expressive:"full"|"gentle"|"still"; x:number; y:number; glow:boolean; glow_color:string; voice_lines:boolean; hide_when_idle:boolean }
  voice: { mic:string|null; mode:"hold"|"toggle"|"hands_free"; language:string; speak_replies:boolean; speed:number; volume:number; terms:string[]; live:""|"openai-live"|"gemini-live" }
  keys: { talk:string; bar:string; stop:string; pause:string; show:string }
  control: { mode:"ask"|"guide"|"act"; trust:"serious"|"each_app"|"always"; access:"standard"|"full"; takeover:boolean; others_input:boolean; blocked:string[]; max_steps:number; max_replies:number }
  motion: "full"|"gentle"|"off"
  general: { start_with_windows:boolean; notifications:boolean; sounds:boolean; keep_history_days:number; light:"auto"|"on"|"off"; keep_ready?:"auto"|"on"|"off"; wake_for_tasks?:boolean }
  limits: { daily_usd:number; task_usd:number }
  privacy: { device_only:boolean; send_screen:"never"|"window"|"screen"; show_in_capture:boolean }
  memory: { vault:string|null; folders:string[] }
}
```

**The AI can change the app itself.** `set(path, value)` is also a tool for the brain: "hide your text background" → `overlay.background=none`; "stay as only a logo" → `overlay.replies=false`. Common phrases are matched by fixed code, so they take milliseconds. Safety settings (`Who::Words` in `brain/src/settings.rs`) change only by your click or your own words, never by a web page, a scheduled job or another agent; `Who::Click` settings need your click.

Defaults: talk `ctrl+alt+space` (Ctrl+Win is offered, with a check because Wispr Flow uses it), bar `alt+shift+space`, stop `ctrl+alt+backspace`, control trust `serious`, access `standard`, max_steps 60, max_replies 30 (Full access: at least 400 and 200). Access `full` sends Hands trust `full`: no approval question from our rules (a delete still goes to the Recycle Bin; what the rules refuse, such as payments, password fields and administrator windows, stays refused) and tasks get `reach: any`. A window the person names in the request is the task's in every mode.

`set("models_dir", path)` chooses where downloaded models are stored. It is for the UI, never for the AI.

## Added on 17 December (Hands)

- `StopBy::System`: the screen locked, the PC slept, or the screens changed.
- `Proof::Opened`: Windows accepted a link the person asked for; where it went was not seen.
- Approval details can start with `Warning`: "I cannot see who this goes to".
- `Read` lists no scroll bar parts and no title bar buttons; `Item.password` marks a box only the person may fill.
- A plain, not serious press with `Expect::Nothing` is done when it was sent; the receipt names it as not checked.
- App command `hush()`: silences speech only. `mics()` returns the voice crate's device names.
- App event `card` `{title, text}`: a background agent job finished; shown as a card and kept in history. Its words are not proof.
- Brain tools `find_files` (names, sizes, dates in the home folders; never contents) and `read_clipboard` are offered only when the request asks for them.
- App commands `copy(text)` (puts text on the clipboard; for the overlay, whose window may not take focus) and `quit()`.
- `general.start_with_windows` is false by default; only the person turns it on (setup's last step or Settings).
- `general.light`: "auto" (default; on with 8 GB of memory or less), "on" or "off". On: WebView2 starts with `--disable-gpu` (about 130 MB less, measured). Read at start only.

## Added on 17 December (round 11, app)

- `task.proven`: only on events for a step Hands ran (detail like "Press Save"). True when Hands proved it with more than `Sent` or `Opened`. Absent on stages that are not actions.
- `task.waiting`: requests in line behind this one, from any window or voice. The running task's event is sent again when a request joins the line.
- App command `open_bar()`: shows the typing bar (a click on the logo). Paused: a toast says so instead.
- `privacy.show_in_capture` (off): our windows show in screen recordings and sharing. Hands' own pictures still leave them out (grey).
- A request that starts "In <Window name>, ..." acts only in that window: it is brought to the front first, and if it is not open or does not come to the front, nothing acts.

## Added on 17 December (round 15, Hands)

- `find {window, text, kind?, within?, max?}` -> `found {read, window, matches, more}`: read-only search of one window by part of a name or value, any case, also rows out of sight (virtual lists by exact name). Each match is an `Item` plus `cells` (its row's texts) and `shown`. In Act mode the first match out of sight is scrolled into view; `n` > 0 means it is in the fresh reading `read` and can be acted on by number. Ask and Guide never scroll. Private windows are refused like `Read`.
- Step actions `Append(text)` (adds at the end, on a new line when the field holds text; the old text must still be there) and `Rename {from, to}` (File Explorer windows only, target `Where::Window`; the exact file, never over another; both names checked on disk). Both prove `ResultChecked` themselves; `expect` may be `Nothing`.

## Added on 18 December (brains with a model)

- `choose(role, id)` refuses a model connection without a model (`"openai"` alone): the role value is `"<connection>:<model>"`, the model from `models(provider)` or typed by hand. Agents may still be chosen without a model.
- Catalog downloads may carry `ollama: "<name>"` (for example `qwen3.5:4b`) and no files. `download(id)` then asks the local Ollama (the `ollama` connection's address, else its default) to pull it through `/api/pull`; the `download` event's `total` can be 0 until Ollama reports sizes. It is `ready` only when Ollama's `/api/tags` lists it; `cancel_download` stops the pull; `delete_model` removes it from Ollama. At start each kept one is checked against `/api/tags`.
- `choose(role, <that download id>)` stores the role value `"ollama:<name>"`, the brain Ollama runs.
- A failure message that starts with `Ollama is ` means Ollama itself is not installed or not running; the UI then offers https://ollama.com/download through `open_docs`.
- "Fits this PC" uses `hardware()` (`ram_mb`, `vram_mb`), not the browser's memory hint.

## Added on 18 December (Hands file steps, research idea 4)
`Action::File(FileOp)` in `core/src/step.rs`, sent as `{"do": {"File": {"Move": {"path": ..., "into": ...}}}}`; backward compatible. `FileOp` = `Rename{path,to}` | `Move{path,into}` | `Copy{path,into}` (one file) | `NewFolder{path}` | `Recycle{path}` (Recycle Bin only, never permanent). Hands answers with the usual `Reply::Step`, proven on disk. Rules (`core/src/rules.rs`): Recycle always asks; a path outside the person's user folders (`rules::in_user_folders`) asks; a runnable new name asks.

## Added on 18 December (folder access and "Show me once", research ideas 5 and 8)
- `HandsSettings.folders: [(path or known name, "always"|"ask"|"never")]` (serde default `[]`), built by `rules::folder_rules`. Settings `privacy.folders` (added paths), `privacy.always`, `privacy.never`: `string[]`, default `[]`, protected (only the person sets them). Never: not listed, read or touched by file steps or the finder; Ask (default): once per folder per task; Always: no question except Recycle.
- Hands `Cmd::Record {on}` → `Reply::Recorded {steps, fields, left_out, window}`; `Cmd::SaveRecording {name, fields, keep}`. App commands `record(on) -> Recorded | null` and `save_recording(name, fields, keep, replace)`; `save_routine` also takes `replace`. Without `replace` an existing name is refused; with it the new routine is written under a spare name and renamed over the old one, which survives any failure. A routine file may have `fields: string[]`. Password boxes are never recorded; typed text is not kept unless `keep`.

## Added on 18 December (receipt per requested effect)
Optional `checks: [{effect, seen, status}]` on the History Done record, the `receipt` reply and the final `task` event; `status` is `"checked" | "not_checked" | "failed" | "not_done"`. `effect` is worded as the request ("Press Send"), never past tense. Cleared with the request text when history keeps 0 days.

## Added on 18 December (target lock)
Event app → UI `target {id, title}`: while a task runs, the window (for Edge, the tab title) it is bound to; the bar shows "Working in: <title>". If that window closes or another tab shows, the task stops and says so.

## Added on 18 December (recording safety, review 9 rank 1)
- Recording ends, keeping nothing, on any Stop/pause, a change to Nothing or to blocked programs, and when the Show me once page unmounts or the main window closes. Record is refused under Nothing and while paused.
- `HandsSettings.undo_in_memory` (serde default `false`): the undo list stays in memory only, nothing of it on disk. True when `general.keep_history_days` is 0. Switched on, its files are deleted; switched off again, only what is done from then on is written.
- `Cmd::CanUndo` -> `Reply::CanUndo {what: string|null, at}`: what "undo that" would take back now (not what cannot come back, not older than an hour); `at` in seconds since 1970. `Cmd::ForgetUndo` -> `Reply::Done`: the undo list goes from memory and disk. Both are the person's only, never open to an agent over MCP. App commands `undo_offered(what, at)` (takes back exactly that; something newer is offered instead) , `forget_history()` and `first_order()` (what setup tries first); events `undo` `{what, at}|null` after a person's order that can be taken back, and `forgotten` `null`.
- `Replay.from` (serde default none): begin at this step, counted from 1 like `Halted.step`, for a run that halted before a restart. A number outside the routine is refused; a replay kept in Hands' memory wins. `Halted.step` stays the number in the whole routine; `Replayed.last` counts the steps of this task.
- `Replay.texts`: one "Field: text" per field; a single asked field may be plain text; unnamed texts for two or more fields are refused.
- `Cmd::Record { on, keep }`: `on: false, keep: false` ends any recording and drops its steps (`Reply::Done`); `Cmd::RecordState` answers `Reply::Answer(on)` without ending it. App: `record_state() -> bool`; `record_end` drops. The Show me once page asks `record_state` when it mounts (showing Stop if on) and calls `record_end` when it unmounts.

## Added on 18 December (window ownership, review 9b new 1)
`Win.ours: bool` (serde default false): true only for a window of a program Hands started itself (our own Edge). The planner follows a page opened in the background only into a window with `ours` true.

## Added on 19 December (window following, review 18 #1)
`Reply::Opened { window: NewWindow, reply }`, `NewWindow { window, process, created }` (process start, Windows file time). Hands wraps its usual `Reply::Step` or `Reply::Instant` answer in it only when it proved the window the step opened or switched to: a launch's window that was not open before (or whose process started after the launch), a link's new browser window or our own Edge's page, a checked switch. `Reply::opened()` unwraps it. A task follows exactly this window, never the one in front; with no `Opened` it stays in its window and asks the person. A new variant, not a field: `Step` and `Instant` are one-value variants, so a field would change their JSON. Older receivers that do not know it see an unknown answer.

## Added on 19 December (task window lists, review 19)
`Cmd::Scope { task, window: Option<u64>, reach }` opens a task's window list: the window the person named or was in when the task began (`None`: empty). `Cmd::In { task, ask }` sends a `Read`, `Find`, `Shot`, `Instant` or `Windows` for that task. Hands keeps the list (window, process, process start) and checks every `Step`/`Replay` of a scoped task and every `In` command against it in one place: a window not on the list, a reused window number, or no window (the one in front) is refused. Only `Scope` and a window proven new by the task's own launch or open (`Reply::Opened`) add to it; `Switch` brings forward only a listed window; a `Shot` is of a listed window or a region cut from the last picture of one; a `Windows` sent `In` lists only the task's windows it still owns (blocked programs hidden). The planner sends `Scope` before its first read and makes its final check read before `End`. A link's title change in a browser proves the open only when that browser window is listed. `End` closes the list. Commands not sent `In` a task (the person's own) are unchanged. `Cmd::inner()` unwraps `In`. `Act::Copy { window, read, target, append }` (H10) writes the whole text of a control of `window` into the step's own `target`; the source is read right before under this same check and every other rule of a reading, never from a password box, an empty one is refused, the proof is that both are the same, and the text goes neither into the answer nor the receipt. `Cmd::Asked { task, words, away }` (r26a; r31) is sent once right after `Begin`. Full access counts only for a task that has these words and not `away` (a scheduled job, whose own words still count as the person's); a task without them (MCP) runs in Standard. `Event::Locked { on }` says the PC was locked or unlocked. The words: the person's own words for the task (the request without its "do not" clauses), never the AI's or a page's text; Hands keeps them in memory with the task's approvals, never in a journal. `rules::rule_asked` lets exactly what they name through: a named button, key, file or text does not ask; the refusals that only stop the AI going further (Windows-key shortcuts, F12 and DevTools keys, Ctrl+Shift+Esc, the Run box, developer tools, macros) are free when named; payments, administrator windows and security programs ask once in Standard; in Full nothing named asks. Ctrl+Alt+Delete, passwords and terminal typing stay refused. The person's own `Instant` (not sent `In` a task) acts in every mode and carries its text as its words. `reach` (default `listed`) widens it (r25a): `screen` also allows a `Shot` of the whole screen or any region (the person named the screen, "the right side of the screen"); `any` (setting `control.access` "full") allows any open window but blocked programs, a `Windows` lists them all, and pictures of the whole screen. Blocked programs and the window with a password field in focus stay out of reads and pictures at every level. An administrator window (r42) is one whose program runs higher than the person's others, or whose rights Windows does not let us read; with User Account Control off every program runs high and none is higher, so only the unreadable ones count.

## Added on 19 December (screenshots, r25b)
`Cmd::Capture { area: Capture, name: Option<String> }` with `Capture` = `Screen` | `Monitor(n)` | `Window { window, title }` | `Region { x, y, w, h }` | `Control { window, name }` | `Part("right half" | "top left" | ...)`. Hands saves a PNG to `%USERPROFILE%\Pictures\Space Command\<name or time>.png`, puts the picture on the clipboard (CF_DIB) and answers `Reply::Captured { path, width, height }`. Our own windows never show; blocked programs are grey. Sent `In` a task, only the task's own windows (a window, a control in one, or a region inside one) may be captured.

## Added on 19 December (refusal audit A rows, r26b)
`Action::RunCommand { command, folder, by_person, cmd, timeout_s }`: a hidden PowerShell (`cmd`: cmd.exe), stopped after `timeout_s` (0: 60 s, at most 3600). Only `by_person` runs (the planner sets it from the person's words, never the AI); Standard shows it and asks, Full runs it. The answer is `Reply::Ran { code, output, saved, reply }` (output at most 20,000 characters; `saved` is the file with all of it). `Action::OpenApp { path, by_person }`: a full path runs that program; a terminal or a program under Program Files or Windows the person named opens without a question, another exe they named asks once. A terminal on the task's list takes keys (ask once) and typed text (shown, asked each time). `FileOp::Move/Copy { replace }`, `Recycle { permanent }`, new `Write { path, text, append }`; a `*` or `?` in the last name is a pattern; Copy takes folders. Each of these asks in Standard. `HandsSettings.limits { hold_s: 60, controls: 10000 }` (setting `limits`). A task whose `reach` is `screen` or `any` may also `Capture` the screen, a monitor or a part of it.

## Added on 19 December (r26b review)
`Cmd::Scope` gains `named: bool` (default false): the person named `window`. Only that window counts as a terminal they asked for. `RunCommand { by_person: true }` means the person asked to run something; Hands checks their words (`Cmd::Asked`): a command they wrote out runs free in Full, one the AI chose shows and asks in every mode.

## Added on 22 December (PC orders, r33b and r33i)
`Cmd::Pc(pc::Pc)` -> `Reply::Pc(pc::PcDone { done, said, near })`: the person's own order about the PC (open, close, windows, sites, tabs; types in `core/src/pc.rs`), done at once, never asked about and never refused in any mode; the Never touch list still counts and a Stop ends its keys. `near`: the close names when several fit or none does. Every order is one journal step: a start is "started" until its window is seen, then settled; a program whose windows closed and that ends on its own gets a later line. `Cmd::Known` -> `Reply::Known { programs, profiles }`: what can be opened, and browser profiles as "Chrome: Work". `Event::Pc(PcDone)`: a later word, such as "X did not open a window" (shown as a toast). Closing never ends a window that shows (any kind, a save question too); a program is ended only when it kept its windows hidden (the tray) after being asked as Windows asks at sign-out, or with `force`, and then never another program it started. An app inside a host program (Store app, web app, script) is closed by its window only. Sites: only http and https addresses reach a browser; names of sites are turned into addresses by `core/src/pc/sites.txt`, the one table.

### PC orders, the types (r33q)
`Pc` (`core/src/pc.rs`): `Open { what, place }`, `Close { what, force }`, `Window { what, to }`, `Tab { to, browser }`, `Power(Power)`, `Field(FieldOrder)`.
`What`: `This` (the window in front), `App(name)`, `Site(address)`, `Browsers`, `Everything { but }`. r33y: `App(name)` may be a window's whole title ("SC Notes"): Hands first looks for a window of the person's with that title (a program whose own name it is stays the program), then for a program. `WindowTo`: Front, Smallest, Largest, Normal, Left (left half), Right (right half), NextScreen (r33y: the same place on the next screen; with one screen Hands says so); Front on a program that does not run starts it ("switch to X"). The parent agreed to add the halves; they were there as Left and Right, so NextScreen was added instead.
`Place { browser, profile }`: empty is the browser and profile used last; `profile: "other"` is the one not used last; `profile: "here"` is a new tab in the browser window in front (else the one last in front), in that browser's own data folder (`--user-data-dir` of its process) and the profile it used last (else its `--profile-directory`), through its own exe; never a new or Guest profile.
`TabTo`: New, Close, CloseOthers, CloseAll, Reopen, Next, Previous, At(n), Named(s), CloseNamed(s), `CloseAllBut(s)`: every tab of the browser window in front whose title lacks `s`, each closed and checked; no tab has `s`: nothing closes and the answer says so; more than 5 closed: the answer says how many and that "reopen the tab I closed" (or "undo that") brings them back one by one (the browser's own key).
r35a: `Place` gains `private` and `window` (both `#[serde(default)]`, so older JSON reads as before). `private`: a private window with each browser's own switch (Chrome, Brave, Vivaldi `--incognito`; Edge `--inprivate`; Firefox `-private-window`; Opera `--private`), in the profile named; `window`: a new window (`--new-window`, Firefox `-new-window`), not a tab. `Open { what: App(browser), place }` with a profile, `private` or `window` opens a new window of that browser there (before r35a the profile was not used). `What::Site` for a name that is also an installed program ("open discord in the browser") is the site's address.
`TabTo::Shut { keep, tabs: Vec<TabPick> }`: in the browser window in front, the tabs picked (`keep: false`), or every tab but them (`keep: true`), each closed and checked; the answer says how many ("Closed 2 tabs."). `TabPick`: `At(n)` from 1, `Last`, `This` (the tab in front), `Named(words)` (every tab whose title fits), `Right`, `Left` (every tab right or left of the one in front). r35m: `End(n)`, the last n tabs; more than are open closes nothing and the answer says how many are open. Only tabs that can be selected count (a group header is no tab). A pick that fits no tab closes nothing and the answer lists the open tabs. `Heard::Say(sentence)` (brain side): nothing done, one short sentence ("Which tabs? ...") for words that name no tab ("close a few tabs") or ask for what a browser does itself ("close chrome but keep my tabs").
`Field(FieldOrder)` (r36o): the text box that has the cursor, in the window in front; only on the person's own words, never from an AI's `pc` call. `Start`: dictation begins, this box's window is the one the words go to. `Write { text }`: dictated words at the cursor; not done: `said` is why it waits and `near` holds one text, the words still to write (send exactly that again). `Back`: "scratch that", the piece written last goes out again. `Marked`: the marked text comes back in `said`; with nothing marked, all of the box and `near` is `["all"]`. `Replace { text }`: goes in place of the text `Marked` gave, only if it is still there and marked. Never touch, private windows and password boxes count here too. The words are never in a log or the journal (`Debug` prints only how many characters).
`Power`: Shutdown and Restart (`shutdown /s|/r /t 10`, no `/f`: unsaved work keeps Windows' own question), Sleep and Logout (after 5 s), Cancel (`shutdown /a`, or the waiting one dropped). The answer says the wait and "Say stop to cancel."; "stop", "cancel", "wait" within 15 s, Escape twice and the stop key cancel it. Only from the person's own words heard by the rules: never from an AI's `pc` call, a schedule, an agent or a page.
`Known { programs, profiles, windows }`: what can be opened, and profiles as "Chrome: Work"; r33y: `windows`, the titles of the person's windows open now (the brain adds them from `Cmd::Windows`; not on the wire). `Heard` (brain side): `Do(orders)`, `Then(orders, rest for the AI)`, `Ask(question)`, `Which(a, b)` ("Did you mean a or b?"; "shut down" alone: "This PC" or "Space Command").
r35e: setting `general.wake_for_tasks` (default false, only a click changes it): a waitable timer wakes the PC for the next scheduled request; reminders never wake it. A locked PC holds a request until unlock. r35m: a private order (`Place.private`) is never opened in a normal window; a program asked for privately is refused in one sentence.
r35j: the undo journal (`hands/src/journal_undo.rs`, Hands only, not on the wire) keeps `Undo::Keys { window, who, keys, title, text }`; `text` is a hash of the box's text just after our typing (never the words). If the text changed since, Ctrl+Z is not pressed and the answer offers "press control z".
A test build of Hands (feature `own-only`, never in a release) reaches only the processes listed in the file `SC_OWN_PIDS` names, what they started and what Hands started.

## Added on 23 December (updates, r36n and r39e)
`check_updates() -> string`: looks now and says in one line what it found. `update_ready()`: `{version, notes}` (at most 3 lines) when a new version waits to go in; `{off: "..."}` when this build cannot look for updates, with the reason to show ("Updates start when Space Command is published."); `null` when it can and none is ready. `update_now()`: quits, puts it in and starts it; refuses with one sentence while a task, a recording or a job due soon would be cut off, or when none is ready.
