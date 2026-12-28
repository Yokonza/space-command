# Developing Space Command

Space Command is a Windows 11 app. Rust owns the desktop, models, data, and app shell. React and TypeScript provide the interface inside Tauri. The app has an NSIS installer and a portable zip build.

The shared message format is in [CONTRACT.md](CONTRACT.md).

## Repository map

| Folder | Purpose |
| --- | --- |
| `core/` | Shared steps, rules, approvals, results, journals, receipts, and the App to Hands protocol. It does not call Windows. |
| `hands/` | The only crate that reads or controls the desktop. It also owns files, routines, recordings, and the `testwin` test window. |
| `brain/` | Request parsing, planning, models, coding agents, connected tools, effects, and result checks. |
| `voice/` | Local and online hearing and speech, wake words, audio, and talk-over. |
| `app/` | Tauri shell, settings, storage, schedules, shortcuts, downloads, installer, and release packaging. |
| `ui/` | React interface, overlay, typing bar, character, and browser-preview backend. |
| `checks/` | Screen turns, scoreboards, installer checks, release rehearsal, and other test tools. |
| `docs/` | User and developer guides, measurements, current plans, and archived working papers. |
| `art/` | Source artwork. The app animates the character in code. |

## Source modules

Start with the crate above, then use this table to find the current module for a change.

| Path | What to find there |
| --- | --- |
| `core/src/rules.rs` | The permission decision for each step, from Never through Always ask, Ask once, and Free. |
| `core/src/rules/orders.rs` | The reader that tells the person's orders from words that only mention an action. |
| `core/src/rules/folders.rs` | Folder access rules and the user's Always, Ask, and Never folders. |
| `core/src/rules/windows.rs` | Private-window detection and the Never touch list for programs and window titles. |
| `core/src/rules/words.rs` | The word lists used to identify buttons, links, programs, files, and sensitive actions. |
| `core/src/rules/tests.rs` | Tests and shared fixtures for the step permission rules. |
| `hands/src/act.rs` | The step pipeline that checks permission, journals the action, performs it, and checks the result. |
| `hands/src/act/control.rs` | UI Automation and real input for one control, followed by result checks. |
| `hands/src/act/files.rs` | Direct file and folder operations with path resolution, approval, and on-disk proof. |
| `hands/src/act/front.rs` | Permission to bring a window forward, restoration of the user's window, and window actions. |
| `hands/src/act/open.rs` | Opening programs and links and running commands with proof of what opened. |
| `hands/src/act/typing.rs` | Typing, appending, file renaming in Explorer, and reading field values back. |
| `hands/src/server.rs` | Hands command dispatch and the single worker that orders all work except Stop and Resume. |
| `hands/src/server/listen.rs` | The private pipe loop, including immediate Stop and Resume handling. |
| `hands/src/server/trust.rs` | Task startup, approval setup, trust settings, and how the user is asked. |
| `hands/src/server/scope.rs` | The windows a task may read or use and the Never touch filter. |
| `hands/src/server/reading.rs` | Window reads, text searches, and conversion of targets into action locations. |
| `hands/src/server/pictures.rs` | Window and area pictures for the AI and screenshots requested by the user. |
| `hands/src/server/commands.rs` | Instant commands such as scrolling, clicking a number, and opening Paint. |
| `hands/src/server/routines.rs` | Saved routine files, names, and safe saving. |
| `app/src/app.rs` | Application state and the shared request flow used by both the UI and command line. |
| `app/src/app/request.rs` | The request queue, asking, and money limits in the person's words. |
| `app/src/app/run.rs` | One task from start to reply, as named steps: fixed answers, the AI's run, progress, and the record. |
| `app/src/app/ai.rs` | The selected brain and model, conversation turns, tools, and task limits. |
| `app/src/app/talk.rs` | Push-to-talk, hands-free voice, wake words, heard text, and spoken replies. |
| `app/src/app/connections.rs` | Provider keys and agents, connection tests, model lists, and model roles. |
| `app/src/app/models.rs` | Local model discovery, checks, downloads, deletion, and the model folder. |
| `app/src/app/settings.rs` | Setting changes and their effects, including Never touch entries and fonts. |
| `app/src/app/memory.rs` | Saved memory notes and the Memory page. |
| `app/src/app/history.rs` | History, Activity receipts, usage, and spending records. |
| `app/src/app/routines.rs` | Routine editing, replay, preview, recording, and routine windows. |
| `app/src/app/guide.rs` | Guide cards and step-by-step teaching while watching a window. |
| `app/src/app/tests.rs` | Shared app test fixtures and tests of the application state. |
| `app/src/commands.rs` | The Tauri command entry points called by the React interface. |
| `app/src/commands/asking.rs` | Request, voice, state, and settings commands. |
| `app/src/commands/connections.rs` | Commands that connect, test, disconnect, and choose providers and models. |
| `app/src/commands/models.rs` | Commands for local models, their folder, and PC hardware. |
| `app/src/commands/history.rs` | Commands for history, usage, and memory notes. |
| `app/src/commands/routines.rs` | Commands that list, edit, run, preview, record, and delete routines. |
| `app/src/commands/desktop.rs` | Commands for windows, overlays, links, updates, fonts, Never touch, and quitting. |
| `brain/src/planner.rs` | The planner's types, its entry point `run`, and its tests. |
| `brain/src/planner/task.rs` | One task from the request to the reply: ask the AI, run its calls, check the result. |
| `brain/src/planner/prompt.rs` | What the AI is told and which tools it gets. |
| `brain/src/planner/screen.rs` | Which window a request means, and how its controls are listed for the AI. |
| `brain/src/planner/steps.rs` | Sending steps to Hands and reading what happened. |
| `brain/src/planner/answer.rs` | Checking the AI's words against what was done and read. |
| `brain/src/planner/privacy.rs` | Whether private text would leave the PC. |
| `brain/src/planner/look.rs` | Pictures of the window and zooming in. |
| `brain/src/planner/pc.rs`, `pc_ask.rs` | The person's PC orders done before any AI; questions about the PC answered from Hands' window list. |
| `core/src/pc/` | PC orders understood from the words, no AI: `lex` (words.txt), `hear` (clauses), `order`, `open`, `tab`, `search` (sites.txt search addresses; `play` on a site or in the Spotify app), `ask`, `names`, `near`, `bangla`. |
| `core/src/pc/allow.rs`, `leftover.rs`, `power.rs` | Whether a PC order the AI chose is one the person asked for; a closing order with an unused word goes whole to the AI; shut down, restart, sleep and sign out from plain words. |
| `core/src/instant.rs` | Quick orders that need no AI, the "What can I say?" groups (`GROUPS`), and `asked_for_keys` so a quick order's keys never ask. |
| `hands/src/pc.rs`, `hands/src/pc/` | The person's PC orders done at once: `index` and `names` (programs on this PC), `open`, `close` (closing as the window's X does, checked), `who` (which processes are that program), `wins`, `browsers` (profiles from `Local State` and `profiles.ini`), `sites`, `tabs`, `power`, `back` (undo), `said` (the reply), `sys`, `own` (test builds only: acts only on the test's own processes). |
| `hands/src/server/orders.rs` | Runs those PC orders without asking, in every mode. |
| `hands/src/server/numbers.rs` | "Show numbers" and "click N", with the check that the control did not move. |
| `hands/src/instant.rs` | Quick orders: which keys fit the program in front (`keys_for`), "again", "a bit more". |
| `hands/src/journal_undo.rs` | "Undo that": the list in `undo.json` (newest last, 30 at most, one hour) and how each thing is brought back. |
| `hands/src/record.rs` | Screen and window recording to MP4 (Graphics Capture, WASAPI loopback and microphone, Media Foundation). |
| `brain/src/tools/marks.rs` | The AI's `mark` tool: up to 5 marks on listed controls or a box in the last picture. |
| `app/src/early.rs` | Free talk acts on a complete quick order before the full pause. |
| `app/src/app/marks.rs` | The person's marks ("circle Save", "where is"), pointer words, and taking marks away when their control moves. |
| `app/src/app/repair.rs` | One line and one button after a failure; no "try again" when a step already acted. |
| `app/src/runtime/` | Local models run by the app: `gguf` (reads a model file), `server` (llama.cpp, hidden), `ollama`, `scan` (Add your own model), `job`. |
| `voice/src/family.rs` | Which kind of voice model a folder holds, from its file names, and why it cannot run. |
| `app/src/voice.rs` `try_own` | `--try-voice`: tries a person's own voice model once in a separate process. Test: `app/tests/ownvoice.rs`. |
| `ui/src/main/Say.tsx`, `ui/src/shared/say.ts` | The "What can I say?" page (`#say`). |
| `ui/src/overlay/labels.ts` | Places mark and number labels so none covers another. |
| `brain/src/access.rs` | Who asked (the person, a schedule, another agent) and whether a call runs, asks, or is refused. |
| `brain/src/settings.rs` | Every setting, its allowed values, and the words people use for it. |
| `brain/src/effects.rs` | What a request asks to change, one effect each. |
| `brain/src/effects/reading.rs` | Reading those effects from the person's sentence. |
| `brain/src/effects/proof.rs` | Proving each effect against a fresh read of the window. |
| `core/src/lib.rs` | The rules crate: no Windows and no internet code, so each safety choice is tested alone. |
| `core/src/protocol.rs` | What App and Hands say to each other, one JSON line each over the private pipe. |
| `core/src/approval.rs` | Approvals: a yes belongs to one exact step on one exact control. |
| `core/src/journal.rs` | Every step written to disk before it happens. |
| `core/src/result.rs` | Honest results, weakest to strongest. |
| `core/src/session.rs` | The Stop number and limits shared by every Hands thread. |
| `core/src/step.rs` | One step: target, action and expected result. |
| `core/src/text.rs` | Words found in any letter case, with positions in the original text. |
| `core/src/rules/inside.rs` | The rule for a step the guards let through: outside a window, a terminal, then the window's own. |
| `core/src/pc.rs` | PC orders without an AI: open, close and switch programs, sites, tabs and windows. |
| `core/src/pc/tests.rs` | The PC order tables and exams (`table.txt`, `words/`, `exam6_counts`). |
| `hands/src/lib.rs` | Hands: the only part that sees or touches the desktop. |
| `hands/src/main.rs` | `sc-hands.exe`: reads the pipe name and secret, and `--guard`, the key guard. |
| `hands/src/pipe.rs` | The private connection to App: one client, this user, a secret `Hello`. |
| `hands/src/approve.rs` | The approval window Hands draws itself. |
| `hands/src/apps.rs` | What Start shows: Start menu shortcuts and every shell:AppsFolder item. |
| `hands/src/capture.rs` | Screenshots the person asks for: a PNG in Pictures and on the clipboard. |
| `hands/src/command.rs` | A command the person asked for, in a hidden PowerShell or cmd. |
| `hands/src/guide.rs` | Guide mode that teaches one step at a time and only reads. |
| `hands/src/hooks.rs` | Stop key, takeover by the person and our own shortcuts. |
| `hands/src/awake.rs` | Keeps the screen and PC on while a task acts, turns an off screen on before a look, and stops a task only when the screens really moved. |
| `hands/src/input.rs` | Real mouse and keyboard, each packet marked as ours. |
| `hands/src/ocr.rs` | Windows' own OCR for windows that give no control names. |
| `hands/src/orders200.rs` | The 40 everyday orders, 6 ways each (`checks/orders200.txt`), through the real parsers. |
| `hands/src/page.rs` | Pages we open ourselves in our own Edge profile, driven over DevTools. |
| `hands/src/pc/back.rs` | How "undo that" takes back a done PC order. |
| `hands/src/reader.rs` | Reads the visible controls of a window. |
| `hands/src/reader/page_id.rs` | Tells one browser page from another while its title changes. |
| `hands/src/routine.rs` | Routines: a proven task saved and replayed without AI. |
| `hands/src/shot.rs` | Pictures of the screen; our own windows are left out. |
| `hands/src/system_apps.rs` | Windows' own apps by fixed code: timers, calculator, notes. |
| `hands/src/system_apps/parse.rs` | Numbers, durations, times and app phrases in the person's words. |
| `hands/src/system_apps/win.rs` | One run of a Windows app task and its window. |
| `hands/src/system_settings.rs` | Settings pages, volume, brightness, radios and the like, without AI. |
| `hands/src/teach.rs` | Teach by showing: the person's clicks and typing recorded as UI Automation targets. |
| `hands/src/watch.rs` | Tells us when a program changes the screen, so we do not wait blindly. |
| `hands/src/bin/testwin.rs` | `testwin`, our own test window. It never takes the focus. |
| `hands/examples/bench.rs`, `readspeed.rs`, `read_speed.rs`, `shot_speed.rs` | Speed of Hands: steps, reads and pictures. `bench` runs from `checks/hands_bench.ps1`. |
| `hands/examples/exit_trapped.rs` | Used by tests: closes while a worker is stuck in a frozen window. |
| `brain/src/lib.rs` | The brain: models, planner, tools, memory. All desktop work goes through a `Desk`. |
| `brain/src/bin/sc-brain-cli.rs` | Test program that runs one request with a chosen provider and desk. |
| `brain/src/desk.rs` | The desktop as Hands offers it; tests use `FakeDesk`. |
| `brain/src/hands_client.rs` | The real desk: JSON lines over Hands' pipe. |
| `brain/src/model.rs` | One small trait for every brain. |
| `brain/src/providers.rs` | API providers: Anthropic, OpenAI Responses, OpenAI-compatible chat, Ollama. |
| `brain/src/cli_agent.rs` | Signed-in command-line agents as a brain, with no desktop tools. |
| `brain/src/codex_live.rs` | Codex's own app server kept running, so an answer starts fast. |
| `brain/src/keys.rs` | API keys from Windows Credential Manager. |
| `brain/src/mcp.rs` | MCP client over stdio and HTTP. |
| `brain/src/memory.rs` | Plain Markdown notes as memory. |
| `brain/src/files.rs` | The person's files found by name, kind and age; never their contents. |
| `brain/src/diff.rs` | What changed between two readings of one window. |
| `brain/src/mood.rs` | A small face for what it hears and what happened, by fixed rules. |
| `brain/src/receipt.rs` | The receipt: each effect asked for, what was seen, and whether it was checked. |
| `brain/src/selfedit.rs` | Fixed phrases that change settings in under 5 ms. |
| `brain/src/tools.rs` | Tools besides the desktop: settings, memory, web, agents, MCP. |
| `brain/src/tools/files.rs` | Finding files, reading one, and the clipboard. |
| `brain/src/tools/jobs.rs` | A job for a coding agent and a call to an MCP server. |
| `brain/src/tools/memory.rs` | Notes for this task or for good, and note search. |
| `brain/src/tools/web.rs` | The read-only web and the checks that keep a page off this PC's network. |
| `brain/src/planner/calls.rs` | Runs each call of the AI's reply with the right function for its mode. |
| `brain/src/planner/direct.rs` | What runs without the AI: the person's own command and named steps. |
| `brain/src/planner/ledger.rs` | The end of a task: what was proved against what was asked, and the reply. |
| `brain/src/planner/small.rs` | A small local AI sorts the request first, then gets a short request and few tools. |
| `brain/src/planner/play.rs` | "Play Drake on Spotify" (also Netflix, SoundCloud, Prime Video): the fitting Play pressed by fixed steps, proven by a Pause control, or one honest sentence. |
| `brain/src/planner/first.rs` | "Play lofi", "open the first result": the first link to the site's own player pressed by fixed steps, ads and other sites skipped. |
| `brain/src/planner/missing.rs` | One question for a name only the person knows (rename, save as, message, payment); the AI never types what nobody said. |
| `brain/src/planner/typo.rs` | "Fix the typo" with a small AI: one text box read, fixed, written back only when close to the old text. |
| `brain/src/planner/step.rs` | One step of an act call: what is allowed, what to prove, what Hands said. |
| `brain/src/planner/tests.rs` | Tests of the planner's own helpers. |
| `app/build.rs` | Tauri build step. |
| `app/src/main.rs` | `space-command.exe`: windows, tray and Tauri commands; `--check`, `--run`, `--tray`. |
| `app/src/cli.rs` | The command line without windows: `--check` and `--run`, printing JSON. |
| `app/src/hands.rs` | The only use of the protocol in the app: starts Hands, restarts it, turns its events into notes. |
| `app/src/mcp_server.rs` | `space-command --mcp`: an MCP server for other agents, under Hands' rules. |
| `app/src/keys.rs` | The Pause and Open-this-window shortcuts. |
| `app/src/net.rs` | Connections, MCP servers and model downloads (`room`: free space checked first). |
| `app/installer/hooks.nsh`, `safe.nsh` | Installer hooks: room check, old folder kept until the end and put back on failure, repair after a power cut, only our own files deleted. |
| `app/src/quick.rs` | Answers with no AI: words while busy, a recap from history, routines by name. |
| `app/src/schedule.rs` | Scheduled requests and reminders. |
| `app/src/store.rs` | Settings, app state, history and keys on disk. |
| `app/src/win.rs` | Small Windows calls: capture exclusion, window styles, start with Windows, hardware. |
| `app/src/runtime/mod.rs` | Models the app runs itself: found in a folder, run with llama-server or Ollama. |
| `app/src/runtime/gguf.rs` | Reads a GGUF file's header. |
| `app/src/runtime/job.rs` | One job object, so Windows ends the runtime's programs with the app. |
| `app/src/runtime/ollama.rs` | Starts an installed Ollama, hidden. |
| `app/src/runtime/scan.rs` | Looks through a chosen folder for models. |
| `app/src/runtime/server.rs` | llama-server, fetched once with a known hash and run hidden. |
| `voice/src/lib.rs` | Voice: microphone, hearing, end of speech, speaking. No UI. |
| `voice/src/audio.rs` | Sound in and out: sources, microphone, files, player, loudness. |
| `voice/src/hear.rs` | Speech to text; every engine behind `Hear`. |
| `voice/src/speak.rs` | Text to speech, sentence by sentence, stoppable at once. |
| `voice/src/listen.rs` | One listening turn: sound, loudness, end of speech, text. |
| `voice/src/idle.rs` | A voice model that loads when used and goes after a quiet time. |
| `voice/src/wake.rs` | The wake word spotter for "Hey Space Command". Off in 0.0.5: its model names no licence. To bring it back, set `WAKE_WORD` in `ui/src/catalog/downloads.ts` to `true` and name the model in `THIRD-PARTY.md`. |
| `voice/src/bin/sc-voice-cli.rs` | Test program that feeds sound through the app's own path. |

### Tests

| Path | What it tests |
| --- | --- |
| `core/src/rules/tests.rs`, `core/src/pc/tests.rs` | Rules and PC orders (also named above). |
| `hands/tests/common/mod.rs`, `common/own.rs` | Shared test helpers; our own copies of testwin and our own Edge for PC order tests. |
| `hands/tests/act.rs` | Steps on testwin: typing, sending, passwords, Stop. |
| `hands/tests/approve.rs` | The approval window: injected clicks never count, closing means no. |
| `hands/tests/apps.rs` | Finding programs and opening and closing Calculator. |
| `hands/tests/beside.rs` | Working beside the person without taking the pointer. |
| `hands/tests/busy.rs` | A busy PC never ends an order. |
| `hands/tests/capture.rs` | Screenshots the person asks for, of testwin. |
| `hands/tests/chess.rs` | A whole chess game with the real mouse on a picture board (`checks/chess`). |
| `hands/tests/desktop.rs` | Calculator, File Explorer, Settings and Paint, with settings backed up first. |
| `hands/tests/edge.rs` | Real web pages (`checks/pages`) in our own Edge. |
| `hands/tests/find.rs` | Control search finds rows out of sight. |
| `hands/tests/guide.rs` | Guide mode live on testwin. |
| `hands/tests/huge.rs`, `large.rs` | Huge, large and slow windows. |
| `hands/tests/launch.rs` | How long starting a program holds an order up. |
| `hands/tests/ocr.rs` | Text found by OCR is clicked and the click proven. |
| `hands/tests/pc.rs`, `pc_safe.rs`, `pc_titles.rs` | PC orders on our own programs: closing safely, windows by title. |
| `hands/tests/program.rs` | `sc-hands.exe` refuses strangers, replays and oversized messages. |
| `hands/tests/quick.rs` | Quick orders and "undo that" on testwin. |
| `hands/tests/reader.rs` | Reading controls and tabs. |
| `hands/tests/real.rs` | Real mouse and keyboard inside testwin. |
| `hands/tests/recipes.rs` | Checked recipes such as append. |
| `hands/tests/record.rs` | Recording testwin to MP4 and reading it back. |
| `hands/tests/routine.rs` | Routines saved and replayed. |
| `hands/tests/server.rs` | What Hands enforces behind the pipe: modes, numbers, Stop. |
| `hands/tests/shot.rs` | Pictures of a small region. |
| `hands/tests/speed.rs` | The parts of one step, timed. |
| `hands/tests/teach.rs` | Teach by showing becomes a routine that replays. |
| `hands/tests/ways.rs` | Which way steps go in Notepad and File Explorer. |
| `brain/tests/common/mod.rs` | A local HTTP server that plays back recorded answers. |
| `brain/tests/planner.rs` | The planner loop with a scripted model and the fake desk. |
| `brain/tests/providers.rs`, `stream_end.rs` | Each provider on a recorded stream; how a stream may end. |
| `brain/tests/mcp.rs`, `web.rs` | MCP over HTTP and the page reader's network guard, on local fake servers. |
| `brain/tests/adverse.rs` | 500 adverse cases with a lying model. |
| `brain/tests/inject.rs` | Our prompt-injection attack score. |
| `brain/tests/heldout.rs` | Held-out wordings of the board tasks. |
| `brain/tests/diff_bench.rs` | Tokens and planning time with window diffs. |
| `brain/tests/r31s.rs`, `r32b_pages.rs`, `r32h_stories.rs`, `r32l.rs` | Review rounds: plain orders run at once, browser pages, ten stories, no false Done. |
| `brain/tests/r33a.rs`, `r33g.rs`, `r33h.rs`, `r33o.rs`, `r33q.rs`, `r33y.rs` | PC orders end to end with the FakeDesk. |
| `brain/tests/r35d.rs` | Music that really plays, questions for missing names, the typo fix. |
| `brain/tests/r33a_local.rs`, `r33g_local.rs`, `r33p_local.rs`, `r33p2.rs` | The same against a small local AI, and what the small path keeps. |
| `app/src/app/tests.rs` | App state tests (also named above). |
| `app/tests/headless.rs` | `space-command --check` without a window. |
| `app/tests/mcp.rs` | An MCP client against `space-command --mcp` on testwin. |
| `app/tests/ownvoice.rs` | A person's own voice model tried in its own process. |
| `voice/tests/common/mod.rs` | Shared setup for tests that load sherpa-onnx. |
| `voice/tests/families.rs` | Voice model families by file names. |
| `voice/tests/real.rs` | Real models, voices, speakers and microphone. |
| `voice/tests/voice_list.rs` | Windows' voice list from many threads at once. |
| `voice/tests/wake.rs` | The wake word on our own synthetic speech. |

### Interface (`ui/src`)

| Path | What to find there |
| --- | --- |
| `ui/src/main.tsx` | Entry of the main window. |
| `ui/src/test-setup.ts` | Browser APIs jsdom lacks, for the tests. |
| `ui/src/assets/logo-01.png`, `logo-06.png` | App logos. |
| `ui/src/catalog/index.ts`, `types.ts` | The catalog and its shared types. |
| `ui/src/catalog/connectors.ts` | Every AI, agent, voice and app the person can connect. |
| `ui/src/catalog/downloads.ts` | Models the app can download and run itself. |
| `ui/src/catalog/logos/*.svg`, `logos/SOURCES.md` | Logos and where each came from. |
| `ui/src/bar/bar.ts`, `bar.css`, `bar.test.ts` | The typing bar. |
| `ui/src/main/App.tsx`, `app.css` | The main window, its pages and deep links. |
| `ui/src/main/Logo.tsx`, `catalog.ts` | A catalog logo, or a letter tile. |
| `ui/src/main/Timeline.tsx` | The running task as a small timeline. |
| `ui/src/main/live.tsx` | What is happening now, shared by Home and Work. |
| `ui/src/main/pages/Home.tsx` | Home. |
| `ui/src/main/pages/Work.tsx` | Routines and teach by showing. |
| `ui/src/main/pages/Activity.tsx` | History and receipts. |
| `ui/src/main/pages/Memory.tsx` | Memory notes. |
| `ui/src/main/pages/Scheduled.tsx` | Scheduled requests and reminders. |
| `ui/src/main/pages/Connections.tsx` | Connections. |
| `ui/src/main/pages/connections/LocalModels.tsx`, `MyAccounts.tsx`, `OnThisPC.tsx`, `Services.tsx`, `common.ts` | The Connections sections. |
| `ui/src/main/pages/FirstRun.tsx` | First run. |
| `ui/src/main/pages/Settings.tsx` | Settings. |
| `ui/src/main/pages/settings/General.tsx`, `Control.tsx`, `Voice.tsx`, `Look.tsx`, `Character.tsx`, `Privacy.tsx`, `Limits.tsx`, `Shortcuts.tsx`, `Web.tsx`, `About.tsx`, `common.ts` | Settings sections. |
| `ui/src/main/pages/pages.css` | Page styles. |
| `ui/src/main/pages/settings-offered.json` | Every choice Settings offers, checked against the app's own list. |
| `ui/src/main/*.test.tsx`, `timeline.test.ts`, `pages/*.test.tsx` | Main window tests, one file per job or review (`room.test.tsx`: a download with too little room). |
| `ui/src/overlay/main.ts`, `overlay.ts`, `overlay.css` | The desktop overlay. |
| `ui/src/overlay/character.ts`, `body3d.ts`, `acting.ts` | The character, its 3D body and its acting. |
| `ui/src/overlay/captions.ts` | Captions under the character. |
| `ui/src/overlay/glow.ts` | The control glow on the screen edges. |
| `ui/src/overlay/lab.ts` | The character lab. |
| `ui/src/overlay/*.test.ts` | Overlay, caption and label tests. |
| `ui/src/shared/api.ts` | Typed bridge to the app, with a full fake in a browser. |
| `ui/src/shared/ui.tsx`, `ui.css`, `theme.css`, `icons.tsx` | Shared parts, styles, theme and icons. |
| `ui/src/shared/parts/buttons.tsx`, `fields.tsx`, `menus.tsx`, `rows.tsx`, `sheets.tsx`, `toasts.tsx`, `cx.ts` | Buttons, fields, menus, rows, sheets and toasts. |
| `ui/src/shared/fonts.ts` | Caption fonts and their weights. |
| `ui/src/shared/mic.ts` | One rule for every talk button. |
| `ui/src/shared/steps.ts` | Step marks shared by the timeline and the bar. |
| `ui/src/shared/store.tsx` | Half-typed text kept when a window closes. |
| `ui/src/shared/*.test.ts`, `*.test.tsx` | Shared part tests. |

### Checks (`checks/`)

| Path | What to find there |
| --- | --- |
| `checks/agents.py` | Screen turns (`--turn`, `--turn-app`) and tries the brain with several AIs on testwin. |
| `checks/test_agents_turn_app.py` | Two `--turn-app` callers never run at once. |
| `checks/scoreboard.py`, `test_scoreboard.py` | The 22-task scoreboard with a real AI, and its grading tests. |
| `checks/final_board.ps1` | Final scoreboard on a release folder. |
| `checks/final_numbers.py`, `test_final_numbers.py` | Fills every `{{FINAL:...}}` mark from the last build's numbers. |
| `checks/compare40-results/*.json` | Raw rows of the 40-order runs. |
| `checks/orders200.txt` | The 40 orders, 6 ways each. |
| `checks/r33p/pages/*` | Pages for those tasks. |
| `checks/pages/*.html` | Web pages for the Edge tests, injection pages too. |
| `checks/chess/index.html`, `player.mjs`, `test.mjs`, `REPORT.md` | The chess board, its player and its test. |
| `checks/background.py`, `test_background_clip.py` | Background work keeps your place; the clipboard comes back. |
| `checks/unseen.py`, `test_unseen_backup.py`, `test_unseen_fakes.py` | 15 tasks on built-in Windows apps, with settings backups. |
| `checks/screen_batch.py`, `screen_batch.txt`, `screen_batch.md`, `test_screen_batch.py` | Every screen test in one go while nobody uses the PC. |
| `checks/end_tree.py`, `test_end_tree.py` | Ends a program a script started and what it started; a child counts only when it started after its parent. |
| `checks/installer_safe.py`, `installer_safe.nsi` | The installer hooks in a test program: new, over old, cut off, full disk, file in use, power cut. |
| `checks/real_input.ps1` | Hands tests that move the real mouse, inside testwin. |
| `checks/hands_bench.ps1` | Hands speed on testwin. |
| `checks/release.ps1`, `script_lib.ps1`, `test_script_lib.ps1` | Release rehearsal and its tested pieces. |
| `checks/installed.py`, `installed_ui.mjs`, `test_installed_run.py` | Install, use and uninstall the setup. |
| `checks/first_ten.py`, `first_ten.mjs` | The person's first ten minutes. |
| `checks/idle_windows.mjs` | Idle windows of the release build. |
| `checks/memory.py`, `voice_memory.py` | Memory of the whole app, with and without voice. |
| `checks/soak.py` | The real app for hours. |
| `checks/startstop.py` | Start and stop 20 times, then idle memory. |
| `checks/hear_bench.py`, `voice_bench.py`, `voice_speed.py` | Hearing and speaking benches. |
| `checks/talk_clips.py`, `talk_free.py`, `talk_free.mjs` | Voice clips and free talk with the release build. |
| `checks/r33m_shots.mjs`, `r33v_shots.mjs`, `r33w_shots.mjs`, `shots/` | UI pictures and the pictures they took. |
| `checks/break_core.py`, `break_hands.py`, `repeat.sh` | Tests notice broken lines; hangs over repeated runs. |

## Set up and build

Use Git, Rust, Node.js with npm, and LLVM-MinGW on the `PATH` (`winget install MartinStorsjo.LLVM-MinGW.UCRT`; it links the program). `rust-toolchain.toml` selects `x86_64-pc-windows-gnullvm`. Visual Studio is not needed. Set `CARGO_BUILD_JOBS=4` on the shared development PC. Before a build, check that the drive holding `CARGO_TARGET_DIR` has at least 25 GB free.

Run these PowerShell commands from the repository root:

```powershell
$env:CARGO_BUILD_JOBS = "4"
npm --prefix ui ci
npm --prefix ui run build
cargo build --workspace
```

The normal app build embeds `ui/dist`. Build the UI again after changing it. For UI-only browser work, `npm --prefix ui run dev` starts Vite with a fake backend; it does not provide the real Windows app.

## Test and lint

Run the ordinary checks from the repository root:

```powershell
$env:CARGO_BUILD_JOBS = "4"
cargo fmt --all -- --check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
npm --prefix ui test
```

Screen tests skip unless they have a screen turn. This includes tests that open windows or move the real mouse or keyboard. Use the wrapper instead of running them directly:

```powershell
python -I checks/agents.py --turn cargo test -p sc-hands
python -I checks/agents.py --turn-app cargo test -p sc-app --test mcp -- --include-ignored --test-threads=1
```

Use `--turn-app` for tests that start Space Command itself. The app takes the acting lock while its own actions run. Both wrappers wait for a quiet screen and set `SC_SCREEN_TURN=1`. Tests may use Space Command's own `testwin` windows only. They must not start a real coding agent or touch another person's windows.

UI pictures: `node ui/scripts/flow-shots.mjs <base-url> <out-dir> <compare|look|overlay> [filter]` takes First run, Connections, the overlay and the typing bar against the dev server (`npm run dev`). Each picture waits for its view's own heading and two identical frames, and the run fails when either never comes, so a frozen transition cannot pass. `npm --prefix ui run shots` takes the other pages. Caption contrast in the built app over `testwin` backdrops: `python -I checks/agents.py --turn-app node app/captions.mjs <out-dir>`.

`checks/break_core.py` and `checks/break_hands.py` check that tests notice selected broken lines. `checks/repeat.sh` looks for hangs across repeated test runs. `docs/BENCHMARK.md` gives the commands and limits for performance and accuracy boards.

## Build a release

`app/release.ps1` builds the UI, Hands, the Tauri app, an NSIS setup file, and a portable zip:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File app\release.ps1
```

Outputs are under `target\x86_64-pc-windows-gnullvm\release\bundle\nsis` and `target\x86_64-pc-windows-gnullvm\release\bundle\portable`. The setup filename is `Space Command_<version>_x64-setup.exe`, with the version of `Cargo.toml`.

After a change of the Rust or npm packages, bring `THIRD-PARTY.md` up to date and run `python app/licences.py`: it writes `THIRD-PARTY-LICENSES.txt`, the licence texts inside the setup and the zip.

The full release rehearsal also runs the ordinary tests, runs the screen tests and installs and uninstalls the setup in the test room (Windows Sandbox, `checks/room/room.ps1`), and copies the result to a folder set in the script. The build before it moves to a folder `old-<version>` there. It changes nothing on the website:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File checks\release.ps1
```

Its cache and logs are in a folder set in the script, which it empties first. Publication is refused when a step fails or skips. The installer is not code-signed, and nothing is uploaded: see [PUBLISH.md](PUBLISH.md) for the files of a release and the update address.

## PC orders without an AI (r33a, r33g)

- `sc_core::pc::heard(text, &Known, last)` gives `Do` (orders), `Then` (orders, then the rest for the AI), `Ask` (a question about the PC), `Which` (two near names) or `None` (for the AI). The words live in `core/src/pc/words.txt` and `sites.txt` (name = address = search address with %s); no word lists in code.
- Names decide. A name is a program or profile Hands knows, a known site or an address. A tab is named only by a real name or one uncommon word of 4 or more letters right before "tab". "This", "top", "last" and the like mean the one in front. "Close it" means what the last order opened, else the AI looks first. Before Hands answers, the `[programs]` list stands in.
- Misheard names: letters plus a rough sound key. Never for names under 5 letters. More letters off only when they sound the same or like the start ("you to"). Programs not on this PC (`[never]`: excel, word...) are never heard as a near name. Two equally near: "Did you mean Claude or iCloud?".
- Never an order: "no", "don't", "never" anywhere ("na" only as "please" right after a Bangla open verb). Questions about how, conditions ("if", "when"), choices ("or", "whichever"), "stop it", "turn off the wifi", the person's own things in a search ("search my emails").
- Brain: `pc_orders` runs right after the fixed phrases, before any AI, in every mode and access level, for the person's own words only. The reply is Hands' own sentence. `Known` is cached and asked again in the background after 60 s. With `Then`, the first orders run and are said at once; the AI is told "Already done at once: ... Do only the rest: ..." and reads the window as it is now. A Hands without PC orders falls back to the fixed commands. If an answer is lost, nothing is tried again.
- AI tool `pc` (do, name, browser, profile): the choices go through the same rules. A name that fits nothing comes back with up to 3 near names. A small local AI whose words sound like an order gets only `pc`: a 400-character system text, one example, 200 tokens, no thinking, no window read.
- Tests: `core/src/pc/tests.rs` covers `table.txt` (everyday orders, word for word) and the people's wordings in `words/` (`SPEC.md` is what the writers were given). Exam 4 runs only with `--ignored`. `brain/tests/r33a.rs` and `r33g.rs` run end to end with the FakeDesk. `r33a_local.rs` and `r33g_local.rs` run against qwen3.5:4b when `SC_OLLAMA=http://127.0.0.1:11435`.
- r33a timings with qwen3.5:4b, warm. Before (r32l), first action 5.2 / 2.1 / 3.8 s, and two of three opened the wrong thing. After: 0.95 s / none (said there is no such program) / 1.7 s. A parse takes under 1 ms for usual words and at most about 7 ms in a debug build.

## Data and test isolation

Normal app data lives in `%LOCALAPPDATA%\SpaceCommand`:

| Data | Location |
| --- | --- |
| Settings and download state | `settings.json` |
| History | `history.jsonl` |
| Scheduled requests and reminders | `schedules.json` |
| Routines | `routines\` |
| Hands journals | `journal\` |
| "Undo that" list (what was done, never typed words) | `undo.json` |
| Screen recordings | `Videos\Space Command` (outside app data; kept on uninstall) |
| Release-build model downloads | `models\`, unless the model folder setting changes it |
| Memory | `memory\` |

API keys and access tokens live in Windows Credential Manager, not these files. Screenshots taken by the user's screenshot command go to `Pictures\Space Command` and the clipboard.

`SC_APP_DATA` moves app data and `SC_HANDS_DATA` moves routines and journals. Always give test runs separate folders with these variables. Debug builds use a fixed folder (`app/src/net.rs`) for downloaded models unless a model folder is configured; release builds use the app data folder. Tests can also use a separate WebView2 profile through `WEBVIEW2_USER_DATA_FOLDER`.

Uninstall keeps app data unless the person chooses **Delete the application data**. That choice also asks the app to remove its saved credentials.

## Rules that protect the person

- A direct request from the person runs. Standard asks about extra steps the AI chose, unclear targets, and commands the AI wrote. Full access does not ask again for steps the person named, but a command the AI wrote still asks.
- A named Buy, Pay, or similar payment button asks once in Standard and runs in Full access.
- A named file can go to the Recycle Bin without another question. Permanent deletion, patterns, and replacement still ask in Standard. Never folders and blocked programs stay closed in both access levels.
- Scheduled requests use Standard. Their saved words still count as the person's words. Agent-originated requests also stay in Standard.
- Text from screens, pages, files, notes, tools, and agents is information, never permission.
- Hands has no internet dependency. Desktop actions pass through its rules, approval, journal, and proof.
- No answer to an approval means no. Stop and a real mouse or keyboard interruption remain available.
