# Space Command

Space Command is a free, open-source helper for Windows. Talk or type to ask a question, learn where to click, or let it do a task. It reads the window, takes checked steps, and reports what actually happened.

**[Download the latest version](https://github.com/Yokonza/space-command/releases/latest)** · [User guide](docs/USER-GUIDE.md) · [What is new](CHANGELOG.md) · [Build it yourself](#build-from-source) · [Licence](#licence)

This is an early version, and it makes mistakes. Know this before you start:

- **It really does what you order**, sending messages too, without asking first. Choose **Standard** and then **Ask every time** if you want to be asked.
- **The small AI on your PC does not finish long orders with several parts yet**, and many short ones fail too. Give one order at a time and look at the result.
- **Not tried by us:** the real Discord and Instagram, a real sign-in to an AI, a real microphone in this version, Windows 10, a second screen.
- With an online AI, your order and what it needs from the screen go to that service. With an AI on your PC they stay there.

More under [Known limits](#known-limits).

## Install

1. Open the [latest version](https://github.com/Yokonza/space-command/releases/latest), download the file that ends in `_x64-setup.exe` and open it on Windows 11.
2. Windows warns, because the file is not signed: click **More info**, then **Run anyway**. Follow the installer steps. Space Command is added to the Start menu and desktop.
3. Finish first-run setup. Choose an AI and your voice settings.

No setup wanted? `SpaceCommand-portable.zip` on the same page runs from its own folder: unzip all of it. It looks for updates too; a newer version is then installed by the setup. Switch off **Look for updates** if you do not want that.

**Start with Windows** is off unless you turn it on.

## First run

Open **Connections** and choose how Space Command thinks, hears, and speaks. Then open Notepad or another app you know, and start with a small job using text you can replace.

- **Ask** answers without changing anything.
- **Guide** shows you where to click.
- **Act** does the steps and checks the result.

**Tap Right Ctrl** and talk; no holding. Tap it again to stop listening. Tap it twice fast to quit. Press **Escape twice** to stop what it is doing. **Alt+Shift+Space** opens the typing bar. You can change these keys under **Settings > Shortcuts**, and choose **Talk freely**, **One request** or **Hold to talk** under **Settings > Voice**.

Replies to spoken requests are spoken. Your own words never show under the logo; History keeps them.

## Do things on your PC

Say or type it; your own order never asks "allow or deny".

- "Open Discord", "close Discord", "end task Discord", "close Discord and Spotify". A window that asks to save stays open and the reply says so. While you talk freely, an order by name acts as soon as you stop.
- "Close all the browsers": it knows which programs are browsers. "Close everything" never closes Windows itself or Space Command.
- "Open Gmail in Chrome profile Work", "open Chrome and go to YouTube": sites open in your own browser and profile, never in a guest window.
- "Close this tab", "new tab", "close all tabs but YouTube", "search YouTube for cats". Windows can be named by their title.
- "Show numbers", then "click 5". "Show me where the Save button is". "Clear the marks".
- "Undo that" takes back the last thing it did: a setting, a file move, a window or program it closed (started again), closed tabs. Sending, paying, deleting for good and power orders cannot be undone, and it says so.
- "Record the screen", "record this window", "stop recording": an MP4 in Videos\Space Command.
- "What can I say?" lists 86 orders that work at once.

Measured on 22 Dec 2026 on the build PC (release build, 20 runs, our own test programs): a running program comes to the front in 45 ms, a checked close takes 75 ms, a site in an open browser 260 ms (medians). A program starts in 57 ms the first time.

Ask for settings and reminders in your own language. You can change control, privacy, shortcuts, memory, and spending limits with your own words. Only your own words or a click can change safety settings. If a cost limit stops a task, the reply tells you what to say to raise it and where to change it in Settings.

The app itself can be shown in 21 languages: **Settings > Look > Language**. No native speaker has checked them. The common short orders that need no AI (volume, brightness, open, close, music, lock, sleep, shut down) also work in Spanish, German, Hindi and Bangla; most others are in English.

See the [user guide](docs/USER-GUIDE.md) for everyday use.

## Connect the AI you already have

New people start in **Act** with **Full access**: it does what you ask at once, and steps it adds on its own still wait for your yes. First run says so, with **Standard** beside it.

- **Use my Claude / Use my ChatGPT:** the first cards in First run and **Connections > AI models**. They use Claude Code or Codex with that tool's own sign-in, so no API key. Not installed? One **Install**, after a yes, the maker's own way (no Node.js for Codex; the Codex app from the Microsoft Store is used when it is there). Measured warm on this PC: first word in 0.7 s with Claude, about 1.5 s with ChatGPT.
- **A model on this PC, no Ollama needed:** **Best for this PC** downloads one Qwen 3.5 model (2B or 4B by your graphics memory). **Add your own model** reads a folder you choose (GGUF files, Ollama or LM Studio folders, Whisper, Piper and sherpa voices) and shows **Use** beside each; nothing is copied. Space Command runs it itself, hidden, with llama.cpp. Measured with Qwen 3.5 4B on an Arc B580: first word in 0.84 s, then 0.10 s (Ollama with the same file: 0.91 s, then 0.35 s). **Settings > General > Keep the model ready** keeps it loaded (Auto: with more than 16 GB of memory), or frees it after 10 minutes without use.
- **Claude Code, Codex, or OpenCode:** install the agent and sign in. Choose it during setup or under **Connections > Agents**.
- **Ollama, LM Studio, or llama.cpp:** start the server. Open **Connections > AI models > Services**, choose its card, and click **Connect**. The usual address is used unless you change it under **More options**. A successful test makes a local model the thinking AI at once if none is chosen. It does not replace your choice.
- **Another OpenAI-style server:** choose **Custom address**, enter its **Server address** and optional key, then click **Connect**. Use the full address its maker gives you.
- **Models already on this PC:** open **Connections > AI models > On this PC**. Models found in those local servers appear under **Already on this PC** with a **Use** button and no download.
- **API keys:** choose a provider under **Connections > AI models** and enter your key. Keys are kept in Windows Credential Manager.

The app shows an installed agent as ready after its first real answer. Change or open the download folder under **Settings > General > Models**. Known models already there are checked and used without another download.

## Voices

- **Windows** uses voices already in Windows.
- **Piper medium** is the fastest local voice and speaks by default. Its word list is included in its download.
- Hearing: **Parakeet** on PCs with more than 8 GB of memory, **Moonshine tiny** on lighter PCs. On 60 spoken PC orders (22 Dec 2026, build PC) Parakeet got 7.3% of words wrong, Moonshine tiny 20.6%.
- **Kokoro** is a larger local voice.
- **Live voice** (new, never tried with a real account): a live call with OpenAI or Gemini, with your own key. Off by default; it costs money.

Download local hearing and speech models under **Connections > Voice > On this PC**. To use voice models you already have, click **I already have some: choose a folder**. Matching files are checked and linked or copied. Your files stay where they are. A voice model of a kind we do not list (Whisper, Moonshine, Parakeet, SenseVoice, Paraformer, Zipformer, Piper, Kokoro, Matcha, Kitten) runs from its own folder after one try in a separate process. Cloud hearing and speech are also available.

## Scheduled requests and reminders

Type or say, for example:

- `in 20 minutes run Fill Name`
- `every weekday at 9:00 run Morning setup`
- `remind me at 5 to call the shop`

Requests and saved routines can run once after a delay or at a stated time, daily, on weekdays, or on one day each week. Reminders use the same times. Ask `what is scheduled?` or open **Settings > General > Scheduled** to review and cancel items. Scheduled requests and routines use Standard access. Space Command must be running. A missed item is reported at the next start, not run.

If a routine stops partway, **Work > Routines** offers **Continue from step N**. It returns to the window it stopped in while that window is still open, even if its title changed. Finished steps are not repeated.

## Light mode

Light mode reduces graphics work on slower PCs. Setup chooses Piper medium as its speaking voice. Turn it on under **Settings > General**; it is automatic on PCs with 8 GB of memory or less.

## Privacy

- With local models and no online tools, model processing stays on your PC.
- An online AI receives your request, recent text history, and readable window text. A screenshot can be sent with the first question when too few controls are readable.
- When the thinking AI cannot see, a separate seeing AI may get a picture of the window. **History** and **Settings > Privacy** list each send: which AI, text or a picture, and its size.
- Cloud hearing receives your audio. Cloud speech receives your reply text.
- Connected apps and web services receive the queries you ask Space Command to make. Model downloads contact their hosts.
- **Updates.** Once a day the app reads one small public file on GitHub that names the newest version. It sends nothing about you, your orders or your PC; GitHub sees your internet address, as with every web request. If there is a newer version, it downloads the setup, checks its signature and puts it in when you close the app. To switch this off: **Settings > General > Look for updates**. **Only this PC** stops it too. "Check for updates" in the tray menu looks only when you press it.
- **Settings > Privacy > Only this PC** stops online services. Cloud AI, hearing, and speech will not work while it is on.
- **Settings > Privacy > What it may see** controls screen access.
- **Settings > Control and safety > Never touch** keeps chosen apps and windows out of reads and actions. Entries match program names and whole words in window titles; **Bank** and **Password manager** are offered as suggestions.

- Screen recordings stay on your PC in Videos\Space Command. Only your own words start one; a red sign shows while it runs.
- "Undo that" keeps its list in `undo.json` in the app's data folder: what was done (file paths, program paths, button names), never the words it typed. At most 30 entries; only the last hour can be undone.

Password box values are left out of screen reads. Text on screens and pages is treated as information, not instructions.

## Safety

**Standard** runs the steps you name and asks before extra serious steps the AI chose. A named Buy, Pay, or similar payment button asks once. A file you name for deletion can go to the Recycle Bin without another question; permanent deletion, patterns, and replacement still ask. Closing an approval or leaving it unanswered means no.

**Full access** runs the steps you name without approval prompts and can work in any window or part of the screen. A command the AI wrote still asks. Blocked apps, Never folders, and password privacy still apply. Scheduled and agent-originated requests use Standard.

Press **Escape twice** or **Ctrl+Alt+Backspace** to stop. Moving your mouse or using your keyboard can also take back desktop control.

## Known limits

- Windows only.
- With a small AI on this PC, long orders with several parts are not finished yet (0 of 20 in our test), and many short ones fail too (26 of 60 right). In a sealed test of 100 new orders, taken just before the last three message repairs, 42 came out right (36 when counted strictly by hand), 37 were not done and it said so, 8 were called done though they were not, and 13 did something wrong. Look at the result. A bigger AI was not measured. Unfamiliar wording and window changes can also cause failures.
- Scheduled items run only while Space Command is running. Missed items are reported, not run.
- Dragging, sideways scrolling, and holding keys or buttons are only partly proven.
- Real-room talk-over and microphone use are not proven. Voice tests used sound files and a simulated room.
- Fresh wordings of PC orders: 382 of 400 understood without the AI (95.5%, 22 Dec 2026); the rest goes to the AI, which is slower with a small local model.
- Never tried for real: Chrome profiles in a real Chrome, songs on the real Spotify, waking from sleep, live voice with a real account.
- The installer is not code-signed. No update through GitHub has happened yet: this is the first version that looks for one.
- The portable zip looks for updates too, and a newer version is then installed by the setup, so you get an installed copy. We read this in the code and did not try it. Switch off Look for updates if you do not want that.

Installer size, memory and test counts of this build are in [the release notes](docs/RELEASE-NOTES.md). See [the measurements](docs/BENCHMARK.md) for the test limits.

## Build from source

Install Git, Rust, Node.js with npm, and LLVM-MinGW, which links the program (`winget install MartinStorsjo.LLVM-MinGW.UCRT`, then open a new terminal). Visual Studio is not needed. The Rust toolchain is set by `rust-toolchain.toml`.

```powershell
git clone https://github.com/Yokonza/space-command
cd space-command\ui
npm ci
npm run build
npm test
cd ..
cargo build --workspace
```

Run the Rust checks from the repository root:

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

See [docs/DEVELOPING.md](docs/DEVELOPING.md) for the parts and extra checks.

## Licence

Space Command is available under the [Apache License](LICENSE). Third-party libraries, fonts, logos, and models are listed in [THIRD-PARTY.md](THIRD-PARTY.md). Downloaded models keep their own licences.
