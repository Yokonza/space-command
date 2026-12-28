# Horizon: every control of the old window and its place now

`[x]` = it is there and was seen in a picture (`ui/shots/hz/`). `[ ]` = not yet.

## Window
- [x] Pages Home, Connections, Work, Memory, History -> the arc with the sun; arrow keys, mirrored in Arabic and Urdu
- [x] Pause / Resume, Settings -> top right
- [x] More: hide or show character, Shortcuts, Character and captions, Run setup again, About with the version -> the menu beside them
- [x] Status word (Ready, Paused, Waiting for your answer, No AI chosen) -> top left, beside the name
- [x] Status words Only this PC and Installed not tried: same place
- [x] Running step -> the same place; its Stop stands there on every page but Home, and over Home when something is open (Home has the Stop beside the box)
- [x] Minimise, Maximise, Close to tray, drag area -> top bar, also during setup (new: they were covered there)
- [x] Finish setting up: 3 steps, progress -> glass card over Recent on Home, a pill in a small window
- [x] Messages (toasts) with Dismiss and Undo -> glass, under the title bar (at the bottom they lay on the arc)
- [x] Deep links: #home #connections/<tab> #work/rows #memory #activity #settings/<section> #say

## Home
- [x] Greeting by the hour and the line under it
- [x] Living character: follows the pointer, shows the mood -> the ship
- [x] Composer: several lines, kept draft, words given back, Enter / Shift+Enter, Send off while paused ("Send (paused)"), stop words still go
- [x] Ask / Guide / Act with its line
- [x] Microphone: hold, press, talk freely; mouse and keys
- [x] Three examples by main use, What can I say? -> pills; the sheet with orders
- [x] Paused note with Resume
- [x] No AI chosen note with Choose an AI; the AI that downloads with its percent
- [x] Task: title, step x of y, each step with its mark, Stop -> the flight (1, few, 40 or an unknown number of steps)
- [x] Reply as it comes, long replies scroll
- [x] Ends: done and checked, done, answered, asked you, check it, failed, stopped, each with its own sign; receipt
- [x] Waiting for a yes -> the question, where to answer, Stop this task
- [x] New: Close puts an ended task away and brings the greeting back
- [x] Agent cards with Dismiss
- [x] Recent with outcome, All history, its empty line, receipt -> left wing
- [x] Your setup: Thinks, Hears, Speaks, Sees, Change AI, Change voice -> right wing
- [x] Today: tasks, spent of the limit, bar -> right wing
- [x] Under 1180 px or in a low window: both wings are pills that open the same content

## Connections
- [x] Line on who hears, answers, reads aloud and what it sees; what is missing
- [x] Apps, AI models, Voice, Agents; Services / On this PC; search; Show (all, ready, on this PC, needs attention); Grid / List
- [x] My accounts: Claude, ChatGPT: install, sign in, use
- [x] Cards with state, In use, Works on screen
- [x] Detail sheet: what it can do, fields, Make a key, More options, read-only tools, roles, model picks, live voice, Docs, Connect, Test, Reconnect, Try again, Disconnect, Remove
- [x] On this PC: already here, add your own model (folder), download, cancel, use, in use, fail with its ways out, details with facts, files and checks, delete
- [x] Nothing matches with Show all

## Work
- [x] Tasks with their steps, Stop, receipt; empty with Start a task
- [x] Scheduled with Cancel
- [x] Waiting for you
- [x] Routines: Show me once (record, stop, review, name, keep, save, replace, discard), run, try it, edit, for each row, continue, go on after, rows left and its buttons, delete with Undo
- [x] Sheets: edit a routine, a table for each row, receipt with timing, checks, steps, Save as routine

## Memory
- [x] Search, notes with source, scope, date, forget with Undo; empty, nothing matches, error
- [x] Remember a note (kept draft); Obsidian vault with Browse and Use this folder

## History
- [x] Requests by day with search and receipts; Speed; Cost with 14 days, limits; loading, empty, error

## Settings (panel; the ship sits on its edge)
- [x] General: start with Windows, notifications, sounds, scheduled, wake, updates, history days, delete history, light mode, keep ready, models folder, animation
- [x] Voice: microphone, talk mode, live voice, language and its fix, wake word with download, phrases, keep every word, aloud, typed, speed, volume, sample, words to know
- [x] Shortcuts: talk key, bar, stop, pause, open, dictation and off
- [x] Look: language, theme as a picture with Day, Dusk, Night, and System (stored as light, purple, dark), glass, strength, accent (first = the sky's own sun), size, spacing, font, find fonts, load a file
- [x] Privacy, Control and safety, Character and captions with preview, Web, Limits, About with check, report, setup again

## First run
- [x] Try it, Access, Choose an AI, Voice, Make it yours; downloads line; Back, Skip, Continue / Download, Set up later, Try on desktop, Open workspace -> a flight with one point for each step

## Small windows of their own
- [x] Bar: modes, microphone, answer, buttons -> new skin only
- [x] Overlay and captions: new skin only

## Loading and states
- [x] First paint in the theme's sky colour; the dawn only at a real start of the app (`window.__start`), not when the window is made again; a key or click ends it
- [x] Quiet shapes after 150 ms on History, Speed, Cost, Memory, Routines, receipt
- [x] Error with Try again on the same

## Markers that checks outside ui/ look for
Checked by `node scripts/markers.mjs` (exit 1 if one is gone).
- Setup: `[aria-label="Set up Space Command"]`, `.fr-try` with its buttons, `.fr-foot` with Continue, "Set up later", radio "Coding agent on this PC", group "Coding agents on this PC" with group "Claude Code"
- Window: `nav.side` with Home, Connections, Work, Memory, History; `.tb-dot`; `.setup-i` (`.done`); `.kv` with Thinks (from 1180 x 640 on; in a smaller window it is under the "Today" pill); `textarea[aria-label="Ask Space Command"]`
- Connections: radiogroups "Kind" and "Where it runs", `.srow`, `.row`, `.scrim`, `.sheet-actions`, `.cs-roles`, `.cs-msg`, "More options"
- Settings: nav "Settings sections", radiogroups "Theme" and "Usual mode", switch "Glass", "Caption font", "Caption text size"
- Changed: `nav.side button[aria-label="Settings"]` -> `.top button[aria-label="Settings"]`; Theme "Light", "Purple", "Dark" -> "Day", "Dusk", "Night"
- Already out of date before Horizon: `nav.side` "Activity" -> "History"; `button[aria-label^="Ollama"]`, `button[aria-label^="Claude Code"]` on the cards -> `.ccard:has-text("...")`

## Decisions
- The answer, the question, the step words and both sides of Home stand on glass in every theme, never on a shade.
- At the end the points, the word and the count come from one source (`endPoints` in `src/shared/steps.ts`): the receipt's list, or the steps when there is none.
- One end, one word: Home, Recent, History, Work, the receipt and the bar ask `taskPill` (`src/main/endword.test.tsx`). "Done, not all checked" when a result could not be read; "Partly done" only when a part was checked, else "Failed", as the app says "Partial" for both.
- The still picture rises in 0.3 s out of the dark start, where no moving sky does; with animation off at once.
- A stall (a game took the graphics card) ends the live sky for this start only; two starts in a row are remembered for a week (`sc.stall`, `src/main/horizon/stage.test.ts`). No frame counts while another program has the keyboard.
- The ship and the still picture wait at most 0.3 s for the app to name the PC; what it said is kept (`sc.pc`), so later starts do not wait.
- Setup names the model it would download above the button.
- The two Latin fonts are preloaded.
- Cost: the highest day fills the height; the limit is a line when it is at most twice the highest day. Arrow keys go from day to day.
- `scripts/ship.mjs`: the ship rests on nothing one can click, in 7 window sizes, and the rule for the dawn.
- Steps on the way: every label that fits is shown; pointing at a step, or Tab and the arrow keys, names it with its state (a ring is "done, not checked"); the receipt says it too.
- The ship is worried after a failure, confused when the result is unsure, happy only when all was checked.
- A slow PC: the sky gets less sharp and takes longer steps through the clouds, in the end it is the still picture. Never back up in the same run (`scripts/weak.mjs`). It keeps that step for the next start; after 7 days or with another graphics card one step better gets a try.
- Light mode (on, or auto with 8 GB or less): no moving sky is made, and the glass has no blur (`scripts/cpu.mjs`). The ship stands at its new place at once.
- The stored font "Geist" is the default of every install, so for the app it means its own font (Hanken Grotesk, headings Geologica). For captions Geist stays Geist.
- The stored accent #5751DC is the default too, so it means the sky's own sun. A new violet (#7048E8) keeps that colour in the list.
- Where the title bar is close (a high sheet, a low window) the ship sits in the middle, so it never covers the window's buttons.
- Large text in the smallest window (under 420 px of height): the ship goes up into the title bar and the words get its room.
- The clouds are built after the first paint, so the words do not wait for them.
- Checks: `scripts/contrast.mjs` (words against what is behind them), `scripts/walk.mjs` (keyboard, cut words in 15 languages), `scripts/rest.mjs` (cost at rest and at work), `scripts/start.mjs` (start time, lost graphics), `scripts/horizon.mjs` (pictures, reports overlaps).
- Glass now lets the sky through, not the desktop: the window is no longer see-through.
