# Writing wordings for a PC voice/typing assistant (Windows)

The person talks or types to an assistant on their Windows PC. Some things they say are plain orders about the PC
itself (open/close/switch programs, sites, browser tabs and windows, search a site, ask what is open). Those are done
at once by fixed rules. Everything else ("not an order") goes to a full AI that reads the screen and thinks.

## This PC
Programs installed: Discord, Google Chrome, Microsoft Edge, Firefox, Adobe After Effects 2026, Codex, Claude, Spotify,
Notepad, Paint, Telegram Desktop, Visual Studio Code, Steam, Calculator, File Explorer, Settings, Task Manager, OBS Studio.
Browser profiles: Chrome: Light8BB, Chrome: Work, Edge: Personal.
Sites (not installed programs): YouTube, Gmail, Google, Facebook, Instagram, Reddit, Netflix, ChatGPT, GitHub, X (Twitter),
LinkedIn, WhatsApp, Amazon, Wikipedia, Google Maps, TikTok, Twitch, Pinterest, and other well-known sites.

## Output: one line per wording
`wording | expected`
The wording is exactly what the person typed or what speech-to-text wrote (keep typos, "um", missing punctuation,
voice-model mistakes such as "you to" for YouTube or "disk cord" for Discord). Never use the character `|` in a wording.

Expected is one of these (names exactly as in the lists above; sites by the name above):
- `open <Name>` e.g. `open Discord`, `open YouTube`, `open Google Chrome`; an address as given: `open github.com`
- `open <Name> @<Browser>/<Profile>` site or browser in a browser/profile: `open YouTube @Chrome/Light8BB`,
  `open Google Chrome @Chrome/Work`, browser only: `open Reddit @Edge/`
- `close <Name>`, `close this` (the window in front), `close browsers` (every browser), `close all` (every program),
  `close all but <Name>,<Name>`
- `kill <Name>` / `kill this`: force close, end task
- `restart <Name>`: close then open again
- `tab close` (the tab in front), `tab close <Site>` (the tab of that site), `tab new`, `tab next`, `tab previous`,
  `tab <n>` (go to tab number n), `tab reopen` (bring back the closed tab), `tab close-others`, `tab close-all`
- `window <Name> min|max|restore|left|right|front` and `window this ...`
- `tab close-all-but <Site>` (close every tab except that one)
- `tab shut <picks>` close the tabs picked, `tab keep <picks>` close every tab but those; picks joined by `,`: a number
  (`tab shut 3`, `tab keep 1,2`), `last`, `this` (the tab in front), `right` / `left` (the tabs right or left of the one
  in front), or words the tabs are about (`tab shut cats`, `tab shut YouTube`, `tab keep this,mail`)
- `say`: nothing done, one short question back (the words name no tab, as in "close a few tabs", or need a choice only
  the person can make)
- `open <Site|Browser> private` a private (incognito, InPrivate) window; `open <Site> window` a new window, not a tab;
  with a browser or profile: `open YouTube @Chrome/Work private`, `open Google Chrome @Chrome/ private`; a private
  window alone ("open a private window") is a key in the browser in front: `AI`
- `open <Name> web` the site of a program that is also installed: "open discord in the browser" -> `open Discord web`
- `play first`: press the first result (a video, a song) on the page in front, ads skipped; after an open:
  `open YouTube ; play first`
- `open <Site> @here` (in the browser window already open in front, its own profile, a new tab: "in the chrome I have open",
  "here", "in this browser")
- `power shutdown|restart|sleep|logout` (the PC itself); "shut down" alone is unclear: `which This PC / Space Command`
- `desktop` (show the desktop)
- `search <Site> <words>` e.g. `search YouTube lofi beats`, `search Google weather dhaka`, `search Amazon usb cable`,
  `search Google Maps dhanmondi`
- `play <words>` play on YouTube; `play <Site> <words>` on Spotify, YouTube Music or Netflix
- `ask open <Name>` (is X running/open?), `ask what` (what is open?), `ask browsers` (which browsers are open?),
  `ask tabs` (how many tabs?)
- Several orders in one go: join with ` ; ` e.g. `open Discord ; close Spotify`
- An order followed by work for the AI: `<orders> + AI` e.g. "open notepad and write hello" -> `open Notepad + AI`
- `AI`: not a plain PC order (questions, how-to, typing text, other tasks, settings like wifi/volume, unclear,
  "don't ..."). When a real person would not be sure what is meant, write `AI`.

Be honest and realistic: many ways real people say things, not textbook English. Do not invent new expected forms.
