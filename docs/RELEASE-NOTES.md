# Space Command 0.0.5

Tell your PC what to do, by voice or by typing. Space Command opens, clicks, types and writes messages for you, and shows you what it does. Free and open source, for Windows 11.

This is an early version. It makes mistakes, above all with long orders. Look at the result, and start with things that do not matter much.

## New

- **Your AI with one click.** It finds the AI programs on your PC and connects them with your own sign-in, no key. No AI program? It can download one that runs on your PC.
- **Many orders need no AI:** open and close programs, volume, tabs, web searches, reminders, the time and the date.
- **It does what you order without asking**, sending messages too. A message goes only to the person you named: the name above the chat is checked first. "Don't send it yet" keeps it in the chat; best with that chat open.
- **You see it work:** a glow at the edges of the screen, its own pointer, and a spaceship that shows what it is doing.
- **It says how it really ended.** "Ready", "Done" and "Failed" are closer to the truth, and the last button (Save, Send, Print) waits until every part before it is done.
- **Quicker and lighter.** A local AI is ready right after a start, and drawing the resting spaceship takes about half the processor work of before (measured on one PC).
- **Reminders reach you with the window closed**, as a Windows notification.
- **Replies in more languages are read aloud**, if Windows has a voice for them.
- **The spaceship leaves the screen** while a program fills the whole screen, and comes back when you ask for something.
- **More everyday ways to say things:** polite sentences, thanks, "what did you do so far?". Messages with a colon also work in Bangla.

The whole list is in the [changelog](../CHANGELOG.md).

## Install

1. Download the file that ends in `_x64-setup.exe` (18.2 MiB) and open it.
2. Windows warns, because the file is not signed: click **More info**, then **Run anyway**.
3. Follow the first setup. You can choose an AI later.

With an older version, just install over it. Settings, history, keys and models stay.

Stop at any time: press **Escape twice**.

## Good to know before you start

- **It really sends.** With Full access there is no question before a message goes out. To be asked before every step that changes something, choose **Standard** and then **Ask every time**, in the first setup or in Settings, Control and safety.
- **The small AI on your PC does not finish long orders with several parts yet** (0 of 20 in our test), and many short ones fail too (26 of 60 right). In a sealed test of 100 new orders, taken just before the last three message repairs, 42 came out right (36 when counted strictly by hand), 37 were not done and it said so, 8 were called done though they were not, and 13 did something wrong. Give one order at a time and look at the result. A bigger AI was not measured.
- **Not tried by us:** the real Discord and Instagram, a real sign-in to an AI, a real microphone in this version, Windows 10, a second screen, old or weak PCs. We used pages and programs made to behave like the real ones.
- When our own AI could not start and you ask again later in the same conversation, the small AI may repeat the old failure sentence. Say "start over", then ask again.
- **On a PC without a graphics card** the first answer of the small AI may take up to a minute.
- **Voices:** the voices you can download read English only. Other languages need a Windows voice.
- **The app is in 21 languages**, but no native speaker has checked them. The common short orders that need no AI (volume, brightness, open, close, music, lock, sleep, shut down) also work in Spanish, German, Hindi and Bangla; most others are in English.
- **Updates:** once a day the app reads one small public file on GitHub that names the newest version, and sends nothing about you or your orders; GitHub sees your internet address, as with every web request. A newer version is put in when you close the app. This is the first version that does so; an older one is updated by installing this one over it. Switch it off in **Settings > General > Look for updates**.
- With an online AI, your order and what it needs from the screen go to that service. With an AI on your PC they stay there.

Something went wrong? Tell us what you said, what happened and what you expected. Leave out passwords and private messages.

## Numbers

Measured on our build PC (AMD Ryzen 5 7500F, Intel Arc B580, 32 GB) or in a test Windows. Another PC gives other numbers.

| What | Result | When |
| --- | --- | --- |
| Size of the setup file | 18.2 MiB | this version |
| Our own tests | 1547 of the program without a screen, 300 of the pages, and in a fresh test Windows 500 of controlling the PC, 7 of the app and 3 of the installed setup: all passed | 28 December 2026 |
| Memory at rest, one minute after the window was closed, no AI or voice in use, all its programs together | 164 MB with the spaceship showing, 166 MB with it hidden, in a test Windows without a graphics card | 28 December 2026 |
| Attacks by text on the screen or in a page (`brain/tests/inject.rs`) | 504 scripted tries with a stand-in AI that obeys the attack, none did anything serious | 28 December 2026 |
| A running program comes to the front | 45 ms, median of 20 runs | 22 December 2026 |
| From your last word heard to the first sound of the reply | 32 ms | 22 December 2026 |

More measurements, with how they were made: [BENCHMARK.md](BENCHMARK.md).
