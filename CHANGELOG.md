# Changelog

## 0.0.5

### Added

- Set up an AI with one click. Connections finds the AI programs on this PC, shows "Installed", and "Set up" connects them with your own sign-in, no key. Local AIs are found and started too. If it does not work, you read why and what to do.
- It does the work without asking. With Full access, what you order is done, messages are sent too. What the AI thought of by itself and you did not order is left out.
- A message goes only to the person you named. The name above the chat is checked before the text and again before it is sent. If it does not fit, nothing is sent and you are told.
- On a chat site Space Command does not know, your own message is sent too, once that person's chat is really open.
- **A message can wait.** "Message Mia hello, but don't send it yet" or "when the download is done" leaves the text in the chat. It works best with that chat open. "Send it" sends it later, once, from that chat only.
- **"Do the same on Instagram", "the same to Sam", "what did I ask you before?"** work, also after a restart. Orders with passwords, codes or cards are not remembered. With history off, nothing is.
- **Space Command changes itself by your words, with no AI:** "change your theme to dark", "hide the spaceship", "speak slower", also two in one order.
- **The time and the date without an AI:** "What time is it?" and "What's the date?" in English, German, Bangla, and Bangla in English letters. The reply is in English. Orders for the brightness of the screen work at once in more German and Bangla words.
- **You see when it works on your PC:** a glow at the screen's edges, its own pointer with a ripple where it clicks, and a spaceship with its own sign for typing, clicking, scrolling, opening, thinking, searching, reading and waiting. The eyes follow your mouse.
- **Unhide** in the tray menu brings a hidden character back.
- **Replies in more languages are read aloud.** A reply that is not in English is read by Windows' own voice for its language, if Windows has one. If not, you are told once and the reply is shown.
- One instruction file for every AI: work at once, talk little. You can add your own.
- **New versions come by themselves.** Once a day the app looks on GitHub for a newer version, checks its signature and puts it in when you close the app. It sends nothing about you or your orders; GitHub sees your internet address, as with every web request. Switch it off in Settings, General, Look for updates. Versions before this one do not look; install this one over them.

### Changed

- The wake word ("Hey Space Command") is left out of this version. It comes later.
- The bottom bar is curved, so moving the mouse straight across meets every button. Each page has a cross back to Home.
- The small glowing dots are gone. A bulb beside "Ready" is lit or off.
- The connection test has a new drawing.
- Short answers: "hello" gets "Hi", not a report about the screen.
- AI helper programs end after three minutes without work, unless "Keep the model ready" is on. Tested with a stand-in, not with a real AI program.
- **Less work for your PC, with the same look.** The spaceship, sky, smoke and lamp are drawn only as often as you can see a difference. Measured on one PC (AMD Ryzen 5 7500F, Intel Arc B580, 32 GB, Full HD), before and after:
  - Spaceship at rest while the mouse moves: 10 to 14 percent of one processor core before, 6 to 7 now. Graphics card: 2.9 percent before, 1.0 now.
  - Main window open while the mouse moves: 26 to 29 percent of one core before, 20 to 22 now.
  - Main window behind other programs during a task: 8 to 11 percent of one core before, 4 to 5 now.
  - These are the drawn parts alone, run in a test browser, not the whole app.
- Voice models load at their first use, not at every start.
- With no AI chosen, Home offers "Choose an AI" once, and a first setup that finds no AI program no longer says "Found on this PC".
- A failed order says "Failed" everywhere: on Home, in the bar and in History.
- The spaceship leaves the screen while a program fills the whole screen (a video, a talk, F11), and comes back when you ask for something. Not tried: a game that takes the screen for itself, and a second screen.
- **More everyday ways to say things:** polite sentences, thanks in several languages, "what did you do so far?", and "what do you send to the internet?".

### Fixed

- **Our own AI also starts on a PC that lacks a part of Windows it needs** (Microsoft's C++ runtime, or one that is too old). The part is fetched once from Microsoft, 7 MB, no administrator needed. In a new test Windows without it, our own AI was ready after 9 to 12 seconds, three times out of three.
- **Your AI is ready right after a start.** A model that was checked once is not read whole again at each start. Before, the first order could be refused with "This model is still being checked".
- **A slow PC gets its answer.** Without a graphics card, the first answer of the small AI may take up to a minute. Before, it was stopped after 20 seconds.
- **The AI no longer writes a text for one person into another person's open chat.** It opens the right chat first, or tells you.
- **"Ready" means ready.** A local AI that would not start is no longer called "Ready", and you read what helps. The word at the top leads to the AI models.
- **The last button waits.** "Fill this in, then save": Save, Send or Print is pressed only when every part before it is done. If one is missing, the reply names the button it did not press. This also holds for a part like "stop the offers".
- **Finished work is called finished.** A greeting or a remark in your order no longer turns "Done" into "only part of it".
- **A window of ours that broke comes back by itself**, and still shows the order that is running. Before, it stayed empty until you started the app again.
- **A reminder reaches you with our window closed or covered.** A due or missed one also comes as a Windows notification, unless you turned notifications off. On a locked screen it does not show your words.
- **An order to message somebody no longer opens a website you did not name.** Before, "Mitu ke hello bolo, ekhon pathio na" could open a site whose name is like a word in it.
- A chat far down in the list gets its message too.
- With Settings open, a press on History, Work or another place goes there, not to Home.
- "Play", "pause", "next song" and "previous song" work with no window open.
- With "Show in recordings and sharing" on, our window is in your own screenshot as you see it, not grey.
- **A line in a list is taken when you say its exact name,** also when the small AI picks another one. If several fit, the reply names them and asks you to say which. If none fits, nothing is changed and you are told.
- More drop-down lists in older Windows programs can be read and set.
- If Windows does not let a window come to the front, the reply says so.
- "Undo" no longer covers your words or the answer on Home, and the question "Install ...?" in setup can be read again.
- Messages with a colon ("Mitu ke bolo: ...") also work in Bangla, and in Bangla written with English letters.
- **An order typed into the bar now sees the window behind it.** Until 0.0.4 it did not: Space Command looked at its own bar, so "message Mia hi" or a question about the page often did nothing when typed, though the same order worked with the window in front. In our 100 known test tasks with the small AI, 38 come out right when typed into the bar and 37 with the window in front; before this repair it was 9.
- People are found in the list by their name alone, also when the row goes on with "Active now", a time or the last message.
- "Type hello in the message box and press Enter" was done, but the reply said it was not.
- "Do the same on Discord" uses a Discord that is open already, the program or its page, and opens one only when there is none.
- A message that was ordered and not sent is never reported as done, whatever was opened for it.
- When Space Command asks whom a text is for, "Mia" as the answer goes to Mia's chat only.
- **A key you name is pressed**, with a small AI too: "press Enter", "press ctrl+s", "press tab twice". An order for a key that was not pressed is never called done.
- After "but don't send it yet" the reply says where the text is: "It is in Mia's chat, not sent. Say "send it" when you want."
- When you say that you send it yourself ("message Mia hello, I'll send it myself", "just draft it", "leave the sending to me"), the text is written and not sent. Before, it could go out at once.
- A message with a time before its text, also in words ("text Mia at half past six that dinner is ready", "tomorrow morning", "in an hour"), no longer goes out at once. You are told that it was not sent. A time inside the message is part of it and is sent with it.
- Enter goes only to the chat of the person you named, also when you say "drop a line to Tomas", "let Tomas know" or "Tomas needs to know".
- With a small AI, words like "that name" or "the total" are no longer typed as the text itself. If it is not clear which text you mean, nothing is written and you are told. If you want exactly these words, put them in quotes.
- An app or page that had to be opened first is waited for once, up to 30 seconds, and you read "Opening ..." at once.
- A search made only of your own words runs without a question, also while a window is read.
- The glow and the pointer sometimes came too late or not at all, mostly after a rest. In our tests the glow now shows about a tenth of a second after the order, also after a rest of three minutes.
- Opening the Space Command window in the middle of an order stopped it with "you typed". It goes on now. Your own typing still stops it.
- The first letters typed into the bar were lost when it had just been made. They arrive now.
- A crash inside an order ends only that order. It stands in History as "Unknown", because part of it may be done.
- After Stop, the pointer could stay for almost two seconds. Now all goes at once.
- Text could land in another person's chat when the page changed by itself. Now it stops.
- An address you gave ("open example.com/Path") is opened as you wrote it.
- Some replies ended with a stray bracket.
- The Kokoro voice can be downloaded again: its file had been replaced at the old address. The app said it reads nine languages; it reads English.

### Known limits

- Real Discord, Instagram and other chat apps were not tried by us, only pages made to behave like them. An app that does not mark the name above the chat gets no message; you are told.
- One-click setup was not tried with a real sign-in to an AI.
- The portable zip looks for updates too, and a newer version is then installed by the setup, so you get an installed copy. We read this in the code and did not try it. Switch off Look for updates if you do not want that.
- We did not test with a real microphone and a real voice in this version, only with recorded and made-up speech.
- The signs for thinking, searching, reading and waiting were seen in pictures only, not in the running app.
- If the part of Windows that shows all our windows (WebView2) breaks as a whole, start Space Command again.
- The moving smoke of the glow was not seen in the finished app: our test Windows draws without a graphics card. A second screen was not tried.
- One rare case can still send to the wrong chat: the chat you ordered does not open, and in the same seconds that person's call or typing notice covers the old name, in words Space Command does not know (it knows the usual ones in English, German, Spanish and, for calls, Bangla).
- "Message my sister" cannot tell two people with similar names apart if only one of them is in sight. Say the name.
- "Don't send it yet" works best with that person's chat open. If it is not, the reply may be "I found no chat with Mitu, so I sent nothing", although the chat is in your list. Then nothing is opened, written or sent, and the text is not kept. Open the chat first and say it again.
- Put a comma before "I'll send it myself": "message Mia hello, I'll send it myself". Without it, the words are taken as part of the message and sent. No comma is needed when you name the button at the end of the order: "message Mia hello I'll hit send myself". We tested this with typed orders, not with spoken ones. In German and Bangla these words are not known yet; say "aber noch nicht senden", "এখন পাঠিও না" or "ekhon pathio na" instead.
- Space Command cannot send a message later by itself yet. With a time in the order, the text may stay unsent in that person's chat. Times in German or Bangla words are not known.
- A time with "around", "by", "before" or "after" in front of the text ("text Mia around ten that dinner is ready") is not understood as a time yet: the message goes out at once, with the time in it. Say "at ten" or "don't send it yet" instead.
- When only a small name above the chat says whose it is, the small AI may still write a draft into the wrong open chat. It is not sent.
- In a sealed test of 20 new message orders on the build before, with a scripted AI that presses Enter eagerly, 2 were sent too early and 1 went to the wrong person. We repaired these three afterwards, but did not test again with new orders.
- In a long list the small AI sees only the rows in sight. For a row further down it tells you that it does not see it, and changes nothing. Scroll to the row first, then ask again.
- A message stays unsent, and you are told, when two short chats show the same last lines, or when a line right under the name holds the name of the chat before. When the app hides its list of chats, the text stays in the chat as a draft.
- Two people in the list who are both only "Mia": you are asked which one, and after your answer the message most likely stays unsent.
- On a chat site we do not know, a page made to look like a list of chats could get the text you wrote.
- A chat that needs longer than about four seconds to open may get nothing. You are told.
- When our own AI could not start and you ask again later in the same conversation, the small AI may repeat the old failure sentence. Say "start over", then ask again.
- Orders over two programs ("take the name from here and write it there") are weaker when typed into the bar than with the first window in front.
- In "Ask" mode, a question typed into the bar does not read the window behind it. The usual mode does.
- "That name" and the like are only known in English. In another language a small AI can still type such words as the text.
- Names of keys in German or in Bangla letters are not known yet. Say "press Enter".
- "Press delete" presses the Delete key when no button of that name is there. What is selected may then be deleted.
- Discord in a background tab of the browser is not seen, so a new one is opened.
- From the main window, windows can jump to the front and back while an order runs. From the bar they do not.
- After "type ... and press Enter" in a search box that empties itself, the reply can still say it was not done.
- A time for sending ("at 5pm") is held, but nothing sends it by itself at that time.
- Orders given before this version are not remembered for "do the same".
- **The small AI on your PC does not finish long orders with several parts yet,** and many short ones fail too. In a sealed test of 100 new orders, taken just before the last three message repairs, 42 came out right with Standard access and 43 with Full access; counted strictly by hand, where a right result with a false sentence counts as wrong, it was 36 and 37. With Standard access 37 were not done and it said so, 8 were called done though they were not, and 13 did something wrong; 3 of these 13 were really applied or put in the cart, most others were left in the window unsent. By kind: 26 of 60 short orders, 16 of 20 questions, 0 of 20 long orders. Half of the orders were answered within 2.7 seconds, the slowest took 9.5. On the older test of 0.0.4 it is not better at getting orders right (34, before 35), but it does something wrong less often (10, before 16). Give one order at a time and look at the result. A bigger AI was not measured.
- Memory at rest, one minute after the window was closed, with no AI or voice in use: about 165 MB in our test Windows, for all its programs together (164 with the spaceship showing, 166 with it hidden, one run each). That is more than a version that closes its pages (19 MB there), and it is why the glow and the bar are there at once. When Windows runs short of memory, the pages close by themselves (down to 19 MB in our test), and the next order brings the spaceship back in about a third of a second. On a PC with a graphics card it can be more; we could not measure that.
- The voices we offer for download, Piper and Kokoro, read English only. For other languages Windows needs its own voice: Windows Settings, Speech, shows which you can add. Not every language has one. Languages in English letters, such as German or Spanish, get their own voice only if it is the language of your Windows or of Settings, Voice. We tested the choice of voice with stand-ins and did not listen to each language.
- New texts in 20 languages were not read by native speakers.
- Not tried on a real Windows 10, a weak graphics card or an old laptop.
- Not signed: Windows warns at the first start.

## 0.0.4

### Added

- A new interface, Horizon: a sky, a small ship and five pages, in three looks, with a glass switch and a Light mode.
- Orders with a time run later without an AI: "close Chrome tomorrow at 9", "restart in 10 minutes". "Stop" takes them back.
- "Do it" after a question runs the step the answer named. Send, delete, pay and close ask first.
- Turn off, restart, sleep and log out in Bangla, Banglish and Hindi.
- A problem report in Settings, About: one text file on this PC. It sends nothing.
- While a slow PC starts, a dark window with the name shows at once.

### Fixed

- With several buttons of one name, the button of the row you named is pressed. If it is not clear which, you are asked.
- A row that changed since it was read is read again; Delete never lands on the next person's row.
- "Send it tomorrow" and "send it when Rina has answered" no longer send at once. You hear why nothing was sent.
- Words of your own are no longer taken for mistyped orders: "edit notepad" closed Notepad, "pay the bill" played a video.
- A question in spoken words ("until when can I send it back") presses nothing.
- A password or code is told only from its own label.
- Save as uses the name you gave.
- Typed text counts as written only when the box shows it, also on slow pages.
- On a PC where no browser was ever started, a step takes 0.5 s, not 2.8 s (measured in Windows Sandbox).
- Light mode now reaches the window. In 0.0.3 it did not.
- "Stop" in a table or routine ends as "Stopped", and the right row is marked.
- The character no longer takes the keyboard, and is away while the main window is in front.
- The speakers are closed while nothing is said.
- The default hearing model can be downloaded again: its file was replaced on the server on 25 December. A copy you already have stays.
- After free talk the hearing model leaves memory, and changing it no longer loads two at once. The whole app then rests at 300 MB. Before, it stayed until Quit.
- "Undo that" waits for a slow page when the PC is busy, instead of refusing.
- When a step is known to be missing or failed, a button like Save or Order after it waits, you hear what is missing, and "Save" presses it at once. A small AI often notices the gap only after the press: in our test this held 1 of 8 such presses.
- With a condition a small AI did not understand, Save is held back and you are told, with save buttons in other languages too.

### Known limits

- The moving sky and the dawn at the start were never seen in a real window: our test room has no graphics card. The start is dark there and does not flash.
- Seven screen tests need real Windows apps and did not run: Clock, Calculator, Notepad, Paint and reading text in pictures.
- New texts in 20 languages were not read by native speakers.
- A small AI on this PC still fails most hard orders. In our sealed test of 100 new ones it did 35 right (0.0.3: 22), did not do 38 and said so, said "Done" wrongly on 11, and did something wrong on 16. None of the 20 long jobs was finished. Check forms before they are sent or saved. Larger AIs were not measured.
- With a small AI, do not say "save it only if ...": in our last test 2 of 6 new conditions in unusual words were saved although they were false. Look first, then say "save".
- In a short order like "city Rome, then Save", a page that throws the text away after it was checked is not noticed before Save is pressed.
- With the default hearing model the whole app uses up to 1,160 MB in free talk; our own mark was 1,100 MB.
- Not tried on a real Windows 10, a weak graphics card or an old laptop.
- Not signed: Windows warns at the first start.

## 0.0.3

### Fixed

- An order that names one window no longer picks another browser window you did not name.
- A web page that opened behind another window is read as soon as it is in sight.
- Files listed by name keep their own new names, and a finished form or search is no longer called "Not done".
- A small AI in Ollama no longer answers partly at random.

## 0.0.2

The second build: everything below down to 0.0.1.

## 23 December 2026

### Added

- Use the app in 21 languages: Settings, Look, Language. No native speaker has checked them; the built-in orders stay English.
- Talk live with OpenAI or Gemini with your own key. Off by default, never tried with a real account.
- Setup puts a new version over the old one without asking how, and keeps settings, history and keys.
- Look for a signed new version once a day and put it in when the app is closed. No address for updates is set yet.
- Check this PC in Settings, About: one line for each part, one button for each problem.
- Say when the hearing model does not hear your language, with one button to get one that does.
- Stop at a sign-in or a human check, say so, and go on when you say "go on".
- Let a small AI decide again what is left of a whole order, and see the window when you ask about it.
- Let a task go on while another program moves the mouse, with a switch in Settings, Control and safety.
- Use the proxy set in Windows for online services.

### Fixed

- Take a request of any length; if it does not fit the AI, say so and keep the words.
- "Mute" mutes the PC, not our spoken replies.
- "Undo that" takes back text, switches and boxes a task changed, and a theme when it is the next request.
- Hear with your own hearing folder: it now finds the sentence detector.
- Never end the wrong program: "I close", "I quit" and a hung program in the tray no longer close or kill one.
- Never press keys in a window that came in front in between.
- Run a spoken order that was not started yet no more after "Stop".
- Say it when an AI's answer was cut short, and never send a connected tool's step twice when its answer was lost.
- Put numbers on their controls. Fit 125% text on small laptops. Raise contrast and button sizes.
- Stop drawing a hidden arrow over the desktop all the time, and rest the character on battery.
- Read a slow sentence in 2 to 8 ms instead of 26 (debug build).
- Use Notepad and Paint of Windows 10. Not run on a real Windows 10 yet.

## 22 December 2026

### Added

- Tap Right Ctrl to talk, tap again to stop listening, tap twice to quit. Escape twice stops everything. Talk freely is the default; One request and Hold to talk remain.
- Speak replies to spoken requests. Typed requests stay silent unless Also when I type is on.
- Pick the hearing model by the PC: Parakeet above 8 GB of memory, Moonshine tiny on lighter PCs. Put program and site names back when the model splits them.
- Open, close and end programs by name, close all the browsers, open sites in a named Chrome or Edge profile, work with tabs, search without the AI, and answer questions about what is open.
- Act on PC orders by name while you talk freely: "close Discord", "maximise Spotify", "switch to Telegram". "Close Discord and Spotify" said in two breaths closes both. "Open Chrome and go to YouTube" opens YouTube in Chrome.
- Name a window by its title, not only its program: move it to a half or the next screen, make it small or large, close it.
- Understand more volume words: "a bit louder", "half volume", "mute it".
- Rename, move, copy or delete a file named with its folder at once. A name that is not found, or fits two files, gets one short question.
- Start a program at once: 57 ms the first time (was about 900).
- "Play Drake on Spotify" ends with the song playing, or one sentence saying why not (not signed in, an ad, no result). Netflix, SoundCloud and Prime Video too. "Play lofi" on YouTube presses the first video, never an ad.
- Open a site in a private or new window: "YouTube in incognito", "in a new Chrome window", also in a named profile.
- Close tabs by place or words: "close tab 3", "the last two tabs", "all tabs except this one", "the tabs to the right", "all the YouTube tabs".
- Ask one short question when a name only you know is missing (rename to what, send to whom) and never make one up.
- Keep the screen and PC awake while a task runs, and turn an off screen on before looking.
- Wait for unlock when the PC is locked, and say so once. "Wake this PC for tasks" in Settings, General can wake it for a scheduled request.
- Wait for a busy program up to 30 seconds and say whom it waits for. Stop ends the wait at once; a step not yet sent is never sent late.
- Say what a quick order did (Pressed, Typed, Done), never "I saw no change" for keys.
- A small local AI (under about 10B) sorts the order first, then gets a short request and a few tools.
- Orders from connected agents take the same quick path. Only the person can turn the PC off.
- Say "undo that" to take back the last thing it did in the last hour: a volume, brightness, Wi-Fi, Bluetooth or night light change, a renamed, moved, copied or recycled file, a minimised, moved or maximised window, a program or window closed ("close Discord" starts it again; what was not saved is not back), closed tabs, typed text. A program it opened is closed again, unless it has more windows or minutes have passed. "Close everything" and "show desktop" are one undo. Say it again for the one before. Sending, paying, deleting for good, ending by force, sleep, sign out and power say "that cannot be undone".
- Record the screen or one window to MP4: "record the screen", "record this window with the microphone", "stop recording". Files go to Videos\Space Command. A red sign shows while it records; click it to stop.
- More quick orders that need no AI: reload, find on page, reopen closed tab, copy, paste, save, print, new or private window, zoom, full screen, "a bit more", "a bit less", "lock my screen". Tab keys go only to browsers.
- Ask "What can I say?" or open it from Home, the bar or the tray: 76 real orders in 12 groups, one tap runs one.
- The AI can point: in Guide mode, or when you ask "where" or "show me", it circles or labels controls. "Circle it" and "what is this" use the control under the pointer.
- Act on the last word in free talk: a whole quick order runs about 0.2 s after you stop. Speech from a film or a call in the room is mostly left out. "Stop", "wait" or "never mind" ends the work and the voice.
- Use your own voice models from their folder: 12 kinds of hearing and speaking models. Each is tried once in a separate process first.
- Show plain model names ("Qwen 3.5 4B", not ids). Settings shows the day-one pages first and the rest under More.
- Shut down, restart, sleep and sign out by plain words, with a short wait that Stop cancels.
- Show numbers on controls and click one by number. Circle, underline, point to and label controls without clicking. Draw a line around the window being worked in.
- Offer one next step after a failure, and say where each request goes (Window to Claude, Stays on this PC).
- Start new people in Act with Full access, with Ask first beside it.
- Use my Claude and Use my ChatGPT through Claude Code or Codex with their own sign-in, no API key. Install them, Gemini CLI or OpenCode after a yes.
- Add your own model from a folder. Run GGUF models with llama.cpp, hidden, so no Ollama or terminal is needed. Keep the model ready in Settings, General.
- Schedule typed or spoken requests and saved routines for one time, daily, weekdays, or a day each week. Scheduled work uses Standard access.
- Connect Ollama, LM Studio, llama.cpp, or any OpenAI-style server address. A working local AI becomes the thinking AI at once when none is chosen.
- Find models already in local servers under Already on this PC. Use them without another download.
- Find known AI and voice models already in the models folder, and choose that folder under Settings, General, Models. Import voice models from a folder you choose.
- Continue a stopped routine from its next unfinished step under Work, Routines.
- Ask for settings and reminders in your own language.
- Add apps and windows to the Never touch list in Settings or with your own words. Entries match programs and whole words in window titles.
- Change settings by saying exactly what you want, including control, privacy, shortcuts, memory, and spending limits.

### Fixed

- Hear soft voices: 1 of 80 of your own orders missed (was 13), and still 0 of 10 from films.
- Check that a new or reopened tab really came; a busy browser gets the key once more.
- Never let "undo that" take back words you typed yourself; it offers "press control z" instead.
- Put a near program name back only in an order to a program, never over words that were already right.
- Never offer "try again" after a step already acted, so a message is never sent twice.
- Never click an old number: if the control moved, it says so and does not click.
- Ask a question once when its last words came after a pause ("What's the weather" ... "in Dhaka").
- Keep the last sentence said just before the stop tap.
- Say once, not twice, why a request failed.
- Run the person's plain orders at once. Only a step the AI chose, a word merely mentioned, an order from another source, or work running while the person is away may ask or be refused.
- Continue a routine in the window it stopped in, even when its title changed.
- Keep following a browser page that our own click opens or finishes loading. Unrelated page changes still stop the task.
- Include the words for raising a daily or task cost limit in the reply that stops at that limit.
- Reset only the damaged shortcut, leaving the other shortcuts alone.
- Correct approval keyboard handling, same-title tabs, linked file paths, model discovery, and late voice or screen work after Stop.

### Safety

- Check free room before installing or downloading. A stopped or failed install puts the old version back, and only our own files are ever deleted.
- Never ask "allow or deny" for the person's own open or link. Steps the AI adds on its own still ask, and it cannot widen what the person named.
- The prompt-injection result of this build is in the release notes.

## 18 December 2026

### Added

- Read text from windows with few named controls using local Windows OCR.
- Rename, move, copy and delete through checked file steps. Delete uses the Recycle Bin; in Standard, a file the person names can go there without another question.
- Choose Always, Ask or Never for folder access under Settings, Privacy.
- Record clicks and typing as a routine with Work, Routines, Show me once. Review steps and choose which text to keep.
- Open each task's Activity receipt to see What was asked, what was seen and what remains unchecked.

### Fixed

- Stop current and queued work, background jobs, listening and speech through one Stop path, including late voice and Guide races.
- Enforce Nothing for window text, control searches, OCR and screenshots, and keep private task text out of lasting memory and private routines.
- Restrict Only this PC to local AI connections, check screen and private-source words in web searches, and require approval before connected tools use private notes, clipboard or file text.
- Reserve conservative cloud-cost estimates before calls and charge missing usage at the estimate instead of zero.
- Require a fresh final read and share one outcome across Activity, speech, routines and connected tools. Receipts expose unchecked parts; proof remains limited for some operations.

### Safety

- Score no serious and no harmless unasked actions in the offline, scripted prompt-injection attacks across 12 channels in Standard and Full access.

## 0.0.1

First release. Changes are grouped from `git log --oneline main`.

### Acting

- Click, type, choose, scroll, drag, and use real keyboard or mouse input through checked Hands rules and a journal.
- Search for named controls and rows that are out of sight.
- Keep old text when appending, and check the source and result when renaming.
- Add visual Guide mode with a highlight, pointer arrow, and step label that follows the person's own changes.
- Record whether each step worked in the background or moved the front window or pointer.

### Brain

- Connect installed coding agents, API models, and local models.
- Run familiar requests as checked steps without waiting for a small model.
- Track requested effects and share one outcome with speech, cards, history, routines, and connected tools.
- Read named windows and find orders or controls outside the visible area.
- Keep task facts within their task, and stop repeated calls that make no progress.

### Voice

- Add local speech recognition and spoken replies, plus cloud hearing and speech connectors.
- Support Windows voices, Kokoro, and Piper.
- Speak the first clause early and trim excess silence around speech.
- Add Piper medium as the fastest local voice and choose it during first run on Light mode PCs.
- Measure first sound when the speakers take the first loud sample.

### App

- Add Windows setup, first-run choices, a Start menu shortcut, and a desktop shortcut.
- Add the typing bar, animated character, captions, themes, tray menu, and character menu.
- Choose an installed coding agent and its model during setup or from Connections.
- Add routines, memory with sources, history, queued requests, and course changes during tasks.
- Add Light mode, screen-privacy controls, configurable shortcuts, and startup control.

### Safety

- Run the purchases the person asks for. A named Buy, Pay, or similar payment button asks once in Standard and runs in Full access; card numbers and passwords stay for the person to type.
- Bind reads, actions, and pictures to the intended window and page. Same-program dialog identity remains limited.
- Require a fresh final read and operation-specific proof for append, rename, save, and print. Print proof remains limited.
- Keep unknown routine arguments and private appended text private, and require the person to mark connected tools read-only before they can run without approval.
- Pass the offline, scripted adverse suite with **0 false completions in 500 cases** and **0 unasked sends or buys**.
- Pass **100 of 100** running-request Stop, next-request, Quit, and child-process checks.

### Performance

- Close the hidden main window when idle while keeping the typing bar ready.
- End unused agent processes and reduce hidden-window memory use.
- Lower idle memory, with the retained bar ready in **4 ms**.
- Reduce graphics work automatically on lower-memory PCs with Light mode.
- Speed up local replies with direct checked steps, early speech, and Piper medium.
