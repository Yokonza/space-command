"""r35s: training lines for the small AI (Qwen 3.5 4B) in exactly the bench's prompt.
python -I checks/small_train_data.py  ->  D:/build/models/train/data/train.jsonl, val.jsonl (5 %)
Labels come from our solved lines and from templates, never from a model. Every line is checked against
small_bench.schema() for its row, and every order must pass our parser (hear.exe) as small_bench.phrase() writes it."""
import json, random, sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import small_bench as b  # noqa: E402

R = random.Random(35)
OUT = Path(r"D:\build\models\train\data")
pick = R.choice


def o(a, t="", w="", i=""):
    return {"action": a, "target": t, "words": w, "in": i}


def do(*orders):
    return {"outcome": "do", "orders": list(orders)}


def split(d):
    return {k: v.split("|") for k, v in d.items()}


# ---- how people say the names (mishearings included) ----
PROG = split({
    "Discord": "discord|disk cord|dis cord|this cord|discord app", "Google Chrome": "chrome|google chrome|crow|chrom|crome",
    "Microsoft Edge": "edge|microsoft edge|ms edge|the edge browser", "Adobe After Effects 2026": "after effects|after affects|adobe after effects",
    "Codex": "codex|code ex|codecs|code x", "Claude": "claude|claud|clawed|clod", "Spotify": "spotify|spot if i|spot a fly|spotty fi",
    "Notepad": "notepad|note pad|not pad", "Paint": "paint|ms paint", "Telegram Desktop": "telegram|telly gram|tele gram|telegram desktop",
    "Visual Studio Code": "vs code|visual studio code|v s code|vscode", "Steam": "steam|stem|steam app",
    "Calculator": "calculator|calc|calculater", "File Explorer": "file explorer|explorer|file manager", "Settings": "settings|windows settings",
    "Task Manager": "task manager|tusk manager|task man ager", "OBS Studio": "obs|oh bee ess|o b s|obs studio", "Firefox": "firefox|fire fox|four fox|fire fax"})
SITE = split({
    "YouTube": "youtube|you to|you tube|u tube", "Reddit": "reddit|red it|read it", "TikTok": "tiktok|tick tock|tic toc",
    "Pinterest": "pinterest|pin interest", "GitHub": "github|git hub|get hub", "WhatsApp": "whatsapp|what's up|whats app|watts app",
    "Netflix": "netflix|net flicks|net flix", "Instagram": "instagram|insta|insta gram", "Facebook": "facebook|face book",
    "Gmail": "gmail|g mail|gee mail", "ChatGPT": "chatgpt|chat gpt|chad gpt|chat gbt", "LinkedIn": "linkedin|linked in",
    "Wikipedia": "wikipedia|wiki pedia|wiki", "Amazon": "amazon|amazone", "Twitch": "twitch|twich", "Google Maps": "google maps|google map",
    "Twitter": "twitter|twiter", "Daraz": "daraz|da raz", "Foodpanda": "foodpanda|food panda", "Prime Video": "prime video",
    "Crunchyroll": "crunchyroll|crunchy roll", "Stack Overflow": "stack overflow|stack over flow", "Google Docs": "google docs|google dogs",
    "Notion": "notion|no shun", "Duolingo": "duolingo|duo lingo", "LeetCode": "leetcode|leet code|lead code", "Cricbuzz": "cricbuzz|crick buzz",
    "Messenger": "messenger|messager", "Gemini": "gemini|jemini", "Perplexity": "perplexity|perplex city", "Coursera": "coursera|course era",
    "Udemy": "udemy|you demy", "bKash": "bkash|bee cash", "Google Drive": "google drive", "Google Translate": "google translate",
    "Canva": "canva|can va", "Outlook": "outlook|out look", "Google": "google|googel", "IMDb": "imdb|i m d b", "Figma": "figma|fig ma",
    "Fiverr": "fiverr|fiver", "Upwork": "upwork|up work", "Prothom Alo": "prothom alo|protom alo", "BBC": "bbc|b b c", "eBay": "ebay|e bay",
    "Lichess": "lichess|lee chess", "Hugging Face": "hugging face|hugging phase", "Kaggle": "kaggle", "Spotify": "spotify|spot if i"})
assert all(s in b.SITES for s in SITE) and all(p in b.PROGRAMS for p in PROG)
WEB_TOO = ["Discord", "Spotify", "Claude", "Steam"]  # programs that are also sites
SEARCH_SITES = ["YouTube", "Google", "Amazon", "Wikipedia", "Reddit", "Daraz", "GitHub", "Google Maps", "Pinterest", "TikTok", "eBay",
                "IMDb", "Stack Overflow", "Netflix", "LinkedIn", "Twitter", "Udemy"]
WORDS = ("lofi beats|cheap flights to dubai|usb c cable|weather dhaka|how to tie a tie|python list comprehension|best gaming mouse|"
         "biryani recipe|elon musk|minecraft shaders|rust borrow checker|wireless earbuds under 2000|cat videos|world cup highlights|"
         "taylor swift|bangla natok|mechanical keyboard|nearest pharmacy|how to fix wifi|iphone 17 price|learn guitar|"
         "react hooks tutorial|black hoodie|dhanmondi lake|funny memes|stock market today|pizza near me|study music|"
         "best laptop for students|winter jacket|chess openings|baby names|cricket score|mr beast|interview tips|"
         "home workout|ssd 1tb|gta 6 trailer|learn english|kurta for men|climate change|japanese food").split("|")
SONGS = ("rain sounds|lofi hip hop|coke studio bangla|arijit singh|the weeknd|shape of you|bohemian rhapsody|jazz for studying|"
         "white noise|kids songs|tahsan|imagine dragons|calm piano|old hindi songs|blinding lights|drake|chill vibes playlist|"
         "nature sounds|quran recitation|ed sheeran|stranger things|baby shark|lata mangeshkar|metallica|rabindra sangeet|"
         "workout music|billie eilish|classical music|ocean waves|believer").split("|")
FILL_PRE = "um|uh|yo|hey|ok so|can you|could you|please|pls|bro|hey assistant|uhh|so|ok|quickly|can u|would you|ey".split("|")
FILL_POST = "pls|please|bro|real quick|for me|thanks|now|right now|asap|thx|ok|yaar|na|quick".split("|")
REASONS = ("im going to bed|my friend is waiting|for my grandson|i need to work|this is so slow|im done for today|"
           "i have a meeting|my exam is tomorrow|its eating my ram|im bored|my boss is coming|i want to relax|"
           "my laptop is hot|the kids want to watch|amar friend wait korche|ami ghumate jacchi|kaj ache|its too loud").split("|")
CONNECT = [" and ", " then ", ", ", " aur ", " tarpor ", " and then ", " and also ", " after that "]
BROWSER = {"Google Chrome": "in chrome|on chrome|using chrome", "Microsoft Edge": "in edge|on edge|with edge", "Firefox": "in firefox|on firefox",
           "Chrome: Work": "in my work chrome|in chrome work|on my work profile|in the work profile",
           "Chrome: Light8BB": "in chrome light8bb|in my light8bb profile|on light8bb", "Edge: Personal": "in my personal edge|in edge personal"}
BROWSER = split(BROWSER)
PRIVATE = ["in a private window", "in incognito", "incognito mode", "in an inprivate window", "privately", "in private mode"]
NEWWIN = ["in a new window", "new window not a tab", "in its own window", "in a separate window", "in a fresh window not a tab"]

VERBS = {
    "open": "open {t}|launch {t}|start {t}|pull up {t}|bring up {t}|fire up {t}|get me {t}|run {t}|open up {t}|{t} kholo|{t} ta kholo|{t} chalu koro|{t} khulo|{t} open koro",
    "open_site": "open {t}|go to {t}|take me to {t}|show me {t}|pull up {t}|get me on {t}|load {t}|{t} kholo|{t} e jao|visit {t}",
    "close": "close {t}|shut {t}|quit {t}|get rid of {t}|exit {t}|shut down {t}|close {t} down|{t} bondho koro|{t} ta off koro|{t} off koro|{t} ta bondho koro",
    "force_close": "force close {t}|kill {t}|end task {t}|force quit {t}|{t} is frozen kill it|{t} is stuck force close it|{t} not responding end it|{t} hang hoye geche kill koro",
    "restart": "restart {t}|reopen {t}|close and open {t} again|reload {t} app|{t} restart koro",
    "minimize": "minimise {t}|minimize {t}|hide {t}|shrink {t}|send {t} to the taskbar|put {t} down|{t} minimise koro",
    "maximize": "maximise {t}|maximize {t}|make {t} full screen|make {t} bigger|blow up {t} window|{t} boro koro",
    "restore": "restore {t}|un minimise {t}|bring {t} back to normal size|unmaximize {t}",
    "snap_left": "snap {t} left|snap {t} to the left|put {t} on the left half|move {t} to the left side",
    "snap_right": "snap {t} right|snap {t} to the right|put {t} on the right half|move {t} to the right side",
    "bring_to_front": "switch to {t}|go to {t}|jump to {t}|show me the {t} window|bring {t} to the front|{t} e jao",
}
THIS = {"close": "close this|close this window|shut this|get rid of this|close it|eta bondho koro",
        "force_close": "kill this|force close this|this is frozen kill it|this window is stuck end it|end task this",
        "minimize": "minimise this|hide this window|shrink this|send this to the taskbar|minimise it",
        "maximize": "maximise this|full screen the window|make this bigger|make it full screen|maximize it",
        "snap_left": "snap this left|put this on the left|snap it to the left", "snap_right": "snap this right|put this on the right half",
        "restore": "restore this|make this normal size"}
TABS = {"close_tab": "close this tab|close the tab|shut this tab|kill this tab|tab ta bondho koro",
        "new_tab": "new tab|open a new tab|give me a fresh tab|ekta new tab kholo",
        "next_tab": "next tab|go to the next tab|tab to the right|move one tab over",
        "previous_tab": "previous tab|go back a tab|last tab please|tab to the left",
        "reopen_closed_tab": "reopen the tab i closed|bring back that tab|undo close tab|open the closed tab again",
        "close_other_tabs": "close other tabs|close all the other tabs|close every other tab|baki tab bondho koro",
        "close_all_tabs": "close all tabs|close every tab|shut all my tabs|sob tab bondho koro"}
VERBS, THIS, TABS = split(VERBS), split(THIS), split(TABS)
ORD = {"1": "first|1st|one", "2": "second|2nd|two", "3": "third|3rd|three", "4": "fourth|4th|four", "5": "fifth|5th|five",
       "6": "sixth|6th|six", "7": "seventh|7th", "8": "eighth|8th"}
ORD = split(ORD)


def say_prog(p):
    return pick(PROG[p]) if R.random() < 0.85 else p.lower()


def say_site(s):
    return pick(SITE[s])


def typo(s):
    w = s.split()
    i = R.randrange(len(w))
    if len(w[i]) > 3:
        j = R.randrange(len(w[i]) - 1)
        w[i] = w[i][:j] + w[i][j + 1] + w[i][j] + w[i][j + 2:]
    return " ".join(w)


def dress(s, reason=True):
    """Fillers, a reason, a typo, casing: the way people really say it."""
    if R.random() < 0.35:
        s = f"{pick(FILL_PRE)} {s}"
    if R.random() < 0.3:
        s = f"{s} {pick(FILL_POST)}"
    if reason and R.random() < 0.25:
        r = pick(REASONS)
        s = pick([f"{s} {r}", f"{s}, {r}", f"{r}, {s}", f"{r} so {s}"])
    if R.random() < 0.06:
        s = typo(s)
    if R.random() < 0.15:
        s = s[0].upper() + s[1:]
    return s


def one():
    """One PC order: (said, order, needs a window in front)."""
    k = R.random()
    progs, sites = list(PROG), list(SITE)
    if k < 0.16:
        p = pick(progs)
        return pick(VERBS["open"]).format(t=say_prog(p)), o("open", p), False
    if k < 0.28:
        s = pick(sites)
        said, i = pick(VERBS["open_site"]).format(t=say_site(s)), ""
        if R.random() < 0.3:
            i = pick(list(BROWSER))
            said += " " + pick(BROWSER[i])
        return said, o("open", s, "", i), False
    if k < 0.33:
        s, i = pick(sites), (pick(list(BROWSER)) if R.random() < 0.3 else "")
        priv = R.random() < 0.6
        said = f"{pick(['open', 'go to', 'pull up', 'show me'])} {say_site(s)} {pick(PRIVATE if priv else NEWWIN)}"
        if i:
            said += " " + pick(BROWSER[i])
        return said, o("open_private" if priv else "open_new_window", s, "", i), False
    if k < 0.35:
        br = pick(["Google Chrome", "Microsoft Edge", "Firefox"])
        if R.random() < 0.5:
            return f"open {say_prog(br)} {pick(PRIVATE)}", o("open_private", br), False
        i = pick([x for x in BROWSER if ":" in x and x.split(":")[0] in br] or [""])
        return (f"open {say_prog(br)} {pick(BROWSER[i])}", o("open", br, "", i), False) if i else (f"open {say_prog(br)}", o("open", br), False)
    if k < 0.37:
        p = pick(WEB_TOO)
        return f"open {say_prog(p)} {pick(['in the browser', 'on the web', 'web version', 'in chrome not the app'])}", o("open_in_browser", p), False
    if k < 0.49:
        p = pick(progs)
        return pick(VERBS["close"]).format(t=say_prog(p)), o("close", p), False
    if k < 0.54:
        p = pick(progs)
        return pick(VERBS["force_close"]).format(t=say_prog(p)), o("force_close", p), False
    if k < 0.56:
        p = pick(progs)
        return pick(VERBS["restart"]).format(t=say_prog(p)), o("restart", p), False
    if k < 0.64:
        a = pick(["minimize", "maximize", "restore", "snap_left", "snap_right", "bring_to_front"])
        p = pick(progs)
        return pick(VERBS[a]).format(t=say_prog(p)), o(a, p), False
    if k < 0.68:
        a = pick(list(THIS))
        return pick(THIS[a]), o(a, "this"), True
    if k < 0.75:
        a = pick(list(TABS))
        return pick(TABS[a]), o(a), False
    if k < 0.79:
        s = pick(sites)
        if R.random() < 0.6:
            return f"{pick(['close the', 'shut the', 'kill the', 'close my'])} {say_site(s)} tab", o("close_tab", s), False
        if R.random() < 0.15:
            return pick(["keep only this tab", "close all tabs except this one", "only keep this tab"]), o("keep_only_tab", "this"), True
        return pick(["keep only the {t} tab", "close all tabs except {t}", "only keep the {t} tab open", "close every tab but {t}"]).format(
            t=say_site(s)), o("keep_only_tab", s), False
    if k < 0.81:
        n = pick(list(ORD))
        return pick([f"tab {n}", f"go to tab {n}", f"switch to the {pick(ORD[n])} tab", f"{pick(ORD[n])} tab please", f"open tab number {n}"]), \
            o("go_to_tab", "", n), False
    if k < 0.89:
        s, w = pick(SEARCH_SITES), pick(WORDS)
        t = say_site(s)
        forms = [f"search {t} for {w}", f"look up {w} on {t}", f"find me {w} on {t}", f"search {w} on {t}", f"{t} e {w} khojo",
                 f"go on {t} and search {w}", f"{w} on {t} search koro"]
        if s == "Google":
            forms += [f"google {w}", f"look up {w}", f"search for {w}", f"{w} khojo"]
        return pick(forms), o("search", s, w), False
    if k < 0.94:
        w = pick(SONGS)
        s = pick(["", "", "Spotify", "YouTube", "YouTube Music"])
        if not s:
            return pick([f"play {w}", f"put on {w}", f"{w} chalao", f"play some {w}", f"{w} bajao"]), o("play", "", w), False
        t = say_site(s) if s in SITE else s.lower()
        return pick([f"play {w} on {t}", f"put on {w} on {t}", f"{t} e {w} chalao"]), o("play", s, w), False
    if k < 0.97:
        a, said = pick([("shut_down_pc", "shut down the pc|turn off the computer|power off my pc|shut down the computer|pc bondho koro"),
                        ("restart_pc", "restart the computer|reboot the pc|restart my pc|pc restart koro"),
                        ("sleep_pc", "put the pc to sleep|sleep the computer|make the pc sleep|sleep mode"),
                        ("sign_out", "sign out|log out of windows|sign me out of the pc|log off")])
        return pick(said.split("|")), o(a), False
    a, said = pick([("show_desktop", "show the desktop|minimise everything|go to the desktop|hide all windows|show me my desktop"),
                    ("close_everything", "close everything|close all programs|shut all my apps|close all windows|sob bondho koro"),
                    ("close_browsers", "close all browsers|close every browser|shut all the browsers"),
                    ("close_everything_but", "")])
    if a == "close_everything_but":
        p = pick(progs)
        return pick(["close everything except {t}", "close all but {t}", "close everything but keep {t}"]).format(t=say_prog(p)), o(a, p), False
    return pick(said.split("|")), o(a), False


def pc_line():
    n = 1 if R.random() < 0.82 else pick([2, 2, 3])
    parts = [one() for _ in range(n)]
    said = parts[0][0]
    for p in parts[1:]:
        said += pick(CONNECT) + p[0]
    return dress(said), do(*[p[1] for p in parts]), any(p[2] for p in parts)


# ---- windows: title: controls ; requests (said => control [:: text]) ----
WINDOWS = """
@ Lofi Girl - beats to relax - YouTube: Play; Pause; Next; Like; Dislike; Share; Save; Subscribe; Comment [box]; Settings; Full screen; Mute
pause it => Pause
stop the video for a sec => Pause
like this vid => Like
hit the thumbs up => Like
subscribe to this guy => Subscribe
make it full screen => Full screen
skip to the next one => Next
mute it its too loud => Mute
comment nice music => Comment [box] :: nice music
write a comment saying love this from dhaka => Comment [box] :: love this from dhaka
save it for later => Save
video ta pause koro => Pause
@ Spotify Premium: Play; Pause; Previous; Next; Shuffle; Repeat; Like; Search [box]; Volume; Queue; Lyrics
next song => Next
skip this one i hate it => Next
go back to the last song => Previous
shuffle it => Shuffle
put it on repeat => Repeat
like this song => Like
show me the lyrics => Lyrics
search for arijit singh => Search [box] :: arijit singh
find the weeknd => Search [box] :: the weeknd
show the queue => Queue
gaan ta pause koro => Pause
@ New Message - Outlook: To [box]; Cc [box]; Subject [box]; Message [box]; Send; Attach file; Discard; Bold; Italic; Save draft
send it => Send
send the mail now => Send
put rafi@gmail.com in the to box => To [box] :: rafi@gmail.com
subject is meeting tomorrow => Subject [box] :: meeting tomorrow
write hi sir i will be late today => Message [box] :: hi sir i will be late today
attach a file => Attach file
throw this away => Discard
save it as a draft => Save draft
cc my boss karim@work.com => Cc [box] :: karim@work.com
make it bold => Bold
@ Rafi - Messenger: Message [box]; Send; Like; Call; Video call; Attach; Emoji; GIF; Info
tell him im on my way => Message [box] :: im on my way
reply ok bro => Message [box] :: ok bro
send him a thumbs up => Like
call him => Call
video call him => Video call
send a gif => GIF
add an emoji => Emoji
oke bolo ami ashchi => Message [box] :: ami ashchi
send it => Send
@ #general - Discord: Message #general [box]; Send; Mute; Deafen; Disconnect; Screen share; Threads; Members; Search [box]; Add files
say gg everyone => Message #general [box] :: gg everyone
type hello guys in the chat => Message #general [box] :: hello guys
mute me => Mute
deafen me i need quiet => Deafen
leave the call => Disconnect
share my screen => Screen share
show the members list => Members
search for the server rules => Search [box] :: server rules
upload a file => Add files
@ Budget 2026.xlsx - Excel: Save; Undo; Redo; Bold; Sum; Sort; Filter; Insert row; Delete row; Chart; Formula bar [box]; Name box [box]
save the sheet => Save
undo that => Undo
redo it => Redo
add a sum => Sum
sort it => Sort
add a filter => Filter
put a new row in => Insert row
delete this row => Delete row
make a chart from it => Chart
type =A1+B1 in the formula bar => Formula bar [box] :: =A1+B1
go to cell d5 => Name box [box] :: D5
@ main.rs - Visual Studio Code: Explorer; Search; Source Control; Run and Debug; Extensions; Terminal; Problems; Command Palette [box]; Save; Split editor
save the file => Save
open the terminal => Terminal
show me the problems => Problems
run it in debug => Run and Debug
show the git stuff => Source Control
find extensions => Extensions
split the editor => Split editor
show the file tree => Explorer
open the command palette and type format document => Command Palette [box] :: format document
search across files => Search
@ photo_001.psd - Photoshop: Move; Brush; Eraser; Crop; Text; Layers; Undo; Zoom in; Zoom out; Export; Save; Opacity [box]
crop it => Crop
undo that pls => Undo
zoom in => Zoom in
zoom out a bit => Zoom out
use the eraser => Eraser
pick the brush => Brush
add some text => Text
export it => Export
set opacity to 50 => Opacity [box] :: 50
show me the layers => Layers
@ Downloads - File Explorer: New folder; Cut; Copy; Paste; Rename; Delete; Sort; View; Share; Search Downloads [box]; Back; Up
make a new folder => New folder
copy it => Copy
paste here => Paste
delete that file => Delete
rename it => Rename
sort by date => Sort
go back => Back
go up one folder => Up
find the invoice pdf => Search Downloads [box] :: invoice pdf
change the view => View
@ Sign up - Netflix: Email [box]; Password [box]; Next; Sign in; Help; Remember me
my email is tanvir22@gmail.com => Email [box] :: tanvir22@gmail.com
type rina.k@yahoo.com as the email => Email [box] :: rina.k@yahoo.com
go next => Next
continue => Next
i already have an account sign in => Sign in
remember me => Remember me
i need help => Help
@ Wireless Mouse M185 - Amazon: Add to Cart; Buy Now; Quantity; Add to List; Reviews; Questions; Search Amazon [box]; Cart
add it to the cart => Add to Cart
put this in my basket => Add to Cart
show me the reviews => Reviews
save it to my list => Add to List
search for a mouse pad => Search Amazon [box] :: mouse pad
open my cart => Cart
change the quantity => Quantity
see the questions people asked => Questions
@ Bluetooth & devices - Settings: Bluetooth; Add device; Printers & scanners; Mouse; Touchpad; Pen & Windows Ink; Search settings [box]; Back
turn on bluetooth => Bluetooth
add a new device => Add device
pair my headphones => Add device
printers => Printers & scanners
mouse settings => Mouse
go back => Back
search for night light => Search settings [box] :: night light
touchpad settings => Touchpad
@ Steam: Store; Library; Community; Profile; Friends; Downloads; Play; Install; Search [box]; Settings
show my library => Library
go to the store => Store
play the game => Play
install it => Install
show my friends => Friends
check downloads => Downloads
search for elden ring => Search [box] :: elden ring
open my profile => Profile
@ Google Maps: Search Google Maps [box]; Directions; Your location; Zoom in; Zoom out; Layers; Restaurants; Hotels; Save; Share
find gulshan 2 => Search Google Maps [box] :: gulshan 2
show me where dhanmondi 27 is => Search Google Maps [box] :: dhanmondi 27
give me directions => Directions
where am i => Your location
zoom in => Zoom in
zoom out => Zoom out
show restaurants nearby => Restaurants
find hotels => Hotels
share this place => Share
@ December 2026 - Google Calendar: Create; Today; Previous; Next; Day; Week; Month; Search [box]; Settings
make a new event => Create
go to today => Today
next week => Next
last month => Previous
show the week view => Week
show the whole month => Month
find my dentist appointment => Search [box] :: dentist
day view => Day
@ Weekly sync - Zoom Meeting: Mute; Unmute; Start Video; Stop Video; Share Screen; Participants; Chat; Reactions; Record; Leave
mute me => Mute
unmute me => Unmute
turn my camera on => Start Video
camera off => Stop Video
share my screen => Share Screen
who is in the call => Participants
open the chat => Chat
start recording => Record
leave the meeting => Leave
raise hand => Reactions
@ Project plan - Google Docs: Undo; Redo; Print; Bold; Italic; Underline; Comment; Share; Font size [box]; Document [box]; Insert link
share this doc => Share
print it => Print
make it italic => Italic
underline that => Underline
add a comment => Comment
make the font 14 => Font size [box] :: 14
write the deadline is friday => Document [box] :: the deadline is friday
put a link => Insert link
undo => Undo
@ invoice_march.pdf - Adobe Acrobat: Print; Download; Zoom in; Zoom out; Next page; Previous page; Rotate; Find [box]; Sign; Comment
next page => Next page
go back a page => Previous page
zoom in => Zoom in
rotate it => Rotate
sign it => Sign
print this => Print
find total amount => Find [box] :: total amount
download it => Download
@ Checkout - Foodpanda: Place order; Add more items; Promo code [box]; Delivery address [box]; Cash on delivery; Card; Tip; Back to cart
place the order => Place order
order it => Place order
use code PANDA50 => Promo code [box] :: PANDA50
pay cash => Cash on delivery
pay by card => Card
add a tip for the rider => Tip
add more food => Add more items
address is house 12 road 5 banani => Delivery address [box] :: house 12 road 5 banani
go back to the cart => Back to cart
@ Untitled - Paint: Undo; Redo; Brush; Pencil; Eraser; Fill; Text; Shapes; Colors; Select; Save; Resize
undo => Undo
pick the pencil => Pencil
fill it => Fill
add a shape => Shapes
change the colour => Colors
resize it => Resize
select all of it => Select
save my drawing => Save
eraser => Eraser
@ Calculator: 0; 1; 2; 3; 4; 5; 6; 7; 8; 9; Plus; Minus; Multiply by; Divide by; Equals; Clear; Backspace; Percent; Square root
clear it => Clear
equals => Equals
press plus => Plus
times => Multiply by
divide => Divide by
delete the last digit => Backspace
square root => Square root
percent => Percent
type 245 => a key :: 245
@ Inbox (24) - Gmail: Compose; Inbox; Starred; Sent; Drafts; Spam; Search mail [box]; Refresh; Archive; Delete; Mark as read
write a new mail => Compose
show sent mails => Sent
check the spam => Spam
show starred => Starred
refresh => Refresh
mark all read => Mark as read
find the mail from bkash => Search mail [box] :: bkash
open my drafts => Drafts
archive it => Archive
@ Telegram: Search [box]; Write a message [box]; Send; Attach; Voice message; Call; Emoji; Saved Messages; Settings; Menu
tell mom i reached home => Write a message [box] :: i reached home
type kemon acho => Write a message [box] :: kemon acho
send => Send
record a voice message => Voice message
call => Call
attach a photo => Attach
open saved messages => Saved Messages
search for rahim => Search [box] :: rahim
@ OBS 31.0 - Profile: Untitled: Start Streaming; Start Recording; Stop Recording; Studio Mode; Settings; Exit; Scene add; Source add; Mic mute; Desktop audio mute
start the stream => Start Streaming
go live => Start Streaming
start recording => Start Recording
stop recording => Stop Recording
mute my mic => Mic mute
mute desktop sound => Desktop audio mute
add a source => Source add
add a scene => Scene add
studio mode on => Studio Mode
@ Wikipedia, the free encyclopedia - Firefox: Search Wikipedia [box]; Main page; Contents; Random article; Log in; Back; Forward; Reload; Bookmark
search for black holes => Search Wikipedia [box] :: black holes
look up sheikh mujib => Search Wikipedia [box] :: sheikh mujib
random article => Random article
go back => Back
go forward => Forward
reload => Reload
bookmark this => Bookmark
main page => Main page
@ Epic Games Launcher: Store; Library; Unreal Engine; Friends; Downloads; Launch; Install; Search store [box]; Settings
launch fortnite => Launch
play it => Launch
install the game => Install
my library => Library
open the store => Store
search for rocket league => Search store [box] :: rocket league
@ Apply for job - LinkedIn: First name [box]; Last name [box]; Email [box]; Phone [box]; Upload resume; Next; Review; Submit application
first name is nadia => First name [box] :: nadia
last name khan => Last name [box] :: khan
phone 01711223344 => Phone [box] :: 01711223344
upload my cv => Upload resume
next => Next
review it => Review
submit it => Submit application
@ Netflix - Stranger Things: Play; Pause; Back 10s; Forward 10s; Next episode; Audio & subtitles; Episodes; Full screen; Volume
pause => Pause
play it => Play
go back 10 seconds => Back 10s
skip ahead => Forward 10s
next episode => Next episode
put subtitles on => Audio & subtitles
show all episodes => Episodes
full screen => Full screen
@ Trello - Sprint board: Add a card; Add a list; Filter; Share; Board menu; Search [box]; Members; Automation
add a card => Add a card
new list => Add a list
filter the board => Filter
share the board => Share
search for login bug => Search [box] :: login bug
show members => Members
@ Notepad - todo.txt: File; Edit; View; Save; Undo; Find; Replace; Text [box]; Word wrap
save it => Save
write buy milk => Text [box] :: buy milk
type call the doctor at 5 => Text [box] :: call the doctor at 5
find something => Find
replace a word => Replace
turn on word wrap => Word wrap
undo that => Undo
@ Task Manager: Processes; Performance; App history; Startup apps; Users; Details; Services; End task; Run new task; Search [box]
end the task => End task
show performance => Performance
startup apps => Startup apps
show services => Services
show the details tab => Details
search for chrome => Search [box] :: chrome
run a new task => Run new task
@ bKash - Send Money: Number [box]; Amount [box]; Reference [box]; Next; Cancel; Contacts
put 01812345678 as the number => Number [box] :: 01812345678
amount 500 => Amount [box] :: 500
reference rent => Reference [box] :: rent
next => Next
cancel it => Cancel
pick from contacts => Contacts
@ Character select - Valorant: Lock in; Agents; Jett; Sage; Reyna; Omen; Chat [box]; Settings; Quit
pick jett => Jett
lock it in => Lock in
choose sage => Sage
play omen => Omen
type gl hf in chat => Chat [box] :: gl hf
@ Reddit - r/pcmasterrace: Upvote; Downvote; Comments; Share; Save; Join; Create post; Search Reddit [box]; Sort
upvote it => Upvote
downvote this => Downvote
join the sub => Join
show the comments => Comments
make a post => Create post
search reddit for gpu prices => Search Reddit [box] :: gpu prices
sort by new => Sort
@ Instagram: Home; Search; Explore; Reels; Messages; Notifications; Create; Profile; Like; Comment [box]; Share; Save
like the post => Like
heart it => Like
show reels => Reels
my messages => Messages
open notifications => Notifications
comment so cute => Comment [box] :: so cute
save this post => Save
go to my profile => Profile
@ Canva - Birthday card: Templates; Elements; Text; Uploads; Draw; Undo; Download; Share; Resize; Add page
add a text box => Text
show templates => Templates
add elements => Elements
upload a photo => Uploads
download the design => Download
share it => Share
add another page => Add page
@ Daraz - Cart: Select all; Delete; Checkout; Voucher [box]; Continue shopping; Wishlist; Quantity
check out => Checkout
proceed to checkout => Checkout
select everything => Select all
remove it => Delete
apply voucher DARAZ10 => Voucher [box] :: DARAZ10
keep shopping => Continue shopping
move it to my wishlist => Wishlist
@ Duolingo - Lesson: Check; Skip; Continue; Use keyboard; Hint; Answer [box]; Quit lesson
check my answer => Check
skip this => Skip
continue => Continue
type el gato => Answer [box] :: el gato
give me a hint => Hint
quit the lesson => Quit lesson
@ VLC media player - movie.mkv: Play; Pause; Stop; Previous; Next; Full screen; Mute; Playlist; Subtitles; Speed
pause the movie => Pause
stop it => Stop
make it full screen => Full screen
mute => Mute
add subtitles => Subtitles
show the playlist => Playlist
speed it up => Speed
next file => Next
@ Printers - Print dialog: Printer; Copies [box]; Pages [box]; Color; Orientation; Print; Cancel; More settings
print it => Print
2 copies => Copies [box] :: 2
only pages 1 to 3 => Pages [box] :: 1-3
make it landscape => Orientation
black and white => Color
cancel => Cancel
"""


def windows():
    out, w = [], None
    for l in WINDOWS.strip().splitlines():
        if l.startswith("@ "):
            title, _, cs = l[2:].rpartition(": ")
            w = {"title": title, "controls": [c.strip() for c in cs.split(";")], "asks": []}
            out.append(w)
            continue
        said, _, rest = l.partition(" => ")
        c, _, text = rest.partition(" :: ")
        assert c == "a key" or c in w["controls"], (w["title"], c)
        w["asks"].append((said, c, text))
    return out


KEYS = [("scroll down|scroll down a bit|go down|page down pls|niche jao", "page down"), ("scroll up|go up a bit|page up", "page up"),
        ("press enter|hit enter|enter", "enter"), ("press escape|hit esc|get out of this popup", "escape"),
        ("select all|select everything here", "ctrl+a"), ("copy that|copy it", "ctrl+c"), ("paste it|paste", "ctrl+v"),
        ("press tab|next field", "tab"), ("hit space|press space", "space"), ("zoom in on the page|make the text bigger", "ctrl+plus")]
KEYS = [(s.split("|"), k) for s, k in KEYS]


def window_lines(ws):
    out = []
    for w in ws:
        win = {"title": w["title"], "controls": w["controls"]}
        seen = set()
        for said, c, text in w["asks"]:
            for n in range(2):
                s = said if n == 0 and R.random() < 0.5 else dress(said, reason=R.random() < 0.4)
                if s not in seen:
                    seen.add(s)
                    out.append((s, win, {"outcome": "window", "control": c, "text": text}))
        for _ in range(4):
            names, k = pick(KEYS)
            if not any(names[0].split()[0] in c.lower() for c in w["controls"]):
                out.append((dress(pick(names), False), win, {"outcome": "window", "control": "a key", "text": k}))
        for _ in range(8):  # PC orders with a window in front stay PC orders
            s, ans, _ = pc_line()
            out.append((s, win, ans))
        for _ in range(3):
            out.append((dress(pick(ANSWERS), False), win, {"outcome": "answer"}))
    return out


# ---- answers ----
ANSWERS = """what is ram|whats the capital of australia|how far is the moon|who invented the light bulb|tell me a joke|tell me a fun fact
what does cpu mean|how do i take a screenshot on windows|how do i change my wallpaper|how do i make a folder|what is the time in london
why is my pc slow|how much ram do i need for gaming|is 16gb ram enough|whats the difference between ssd and hdd|what is a vpn
how do i clear my browser history|how do i pin an app to the taskbar|whats a good name for a cat|give me a recipe for khichuri
how do i boil an egg|what should i eat for dinner|im feeling sad|im so tired today|i had a long day|good morning|good night
thanks bro|thank you so much|you are awesome|who are you|what can you do|are you an ai|do you sleep|how are you
apnar naam ki|kemon acho|tumi ki koro|ajke weather kemon|ami bored|ekta joke bolo|bangladesher capital ki|tumi ke
ki khabo ajke|amake help koro|bhalo achi|dhonnobad|ki obostha|kotha bolo amar sathe|kaal ki holiday|ekta golpo bolo
what is discord|what is spotify used for|is chrome better than edge|what is obs studio|whats steam|what does task manager do
how do i open task manager|how do i close a frozen program|how do i use vs code|how do i make a playlist on spotify
whats the best browser|should i use firefox or chrome|is tiktok safe for kids|is discord free|how do i download from youtube legally
what is python|explain recursion like im five|what is an api|what is git|what is machine learning|how does wifi work
how many days until christmas|what day is it today|what year is it|how old is the universe|why is the sky blue
write me a poem about rain|give me a motivational quote|tell me something interesting|whats the meaning of life
how can i sleep better|how do i stop procrastinating|how do i focus while studying|tips for a job interview
how do i save money|should i buy a laptop or a pc|whats a good gift for my mom|how do i say hello in japanese
translate thank you to spanish|whats the plural of mouse|spell necessary|what rhymes with orange|define serendipity
is spotify open|is discord running|what programs are open|which browsers are open|how many tabs do i have|is steam still on
what is the weather like usually in december|how tall is mount everest|who won the last world cup|how do planes fly
dont close discord|dont open anything yet|never mind|forget it|no wait|actually nothing|cancel that|leave it as it is
i was just testing you|nothing just saying hi|hello|hi there|hey|sup|yo whats up|can you hear me|are you there
my grandson set this up for me what do i do|how do i talk to you|what should i say to open things
how do i turn on dark mode|how do i connect to wifi|how do i update windows|how do i uninstall a program
why does my laptop get hot|is it safe to clean my keyboard with water|how do i free up disk space|what is a virus
what is bitcoin|is it a good time to buy gold|how do i make a budget|what is inflation|explain taxes simply
can you recommend a movie|whats a good book to read|suggest a game for my pc|what anime should i watch
how do i cook rice without a rice cooker|what goes well with chicken curry|is coffee bad for you|how much water should i drink
my friend is not replying what should i do|how do i apologise to my wife|how do i make friends at a new school
whats 2 plus 2|is it going to rain|which is bigger a whale or a bus|how many legs does a spider have
what language is this code in|how do i center a div|why does my code not compile|what is a null pointer""".replace("\n", "|").split("|")
HOWTO = ("make a pdf|zip a folder|record my screen|change the mouse speed|find my ip address|block a website|set an alarm|"
         "reset my password|back up my photos|share my screen on zoom|print double sided|type in bangla|speed up my pc|"
         "turn off notifications|make a new user|split the screen|change the font size|find a lost file|rename many files at once|"
         "use keyboard shortcuts|stream on twitch|edit a video|remove a background from a photo|learn to code|write a cv")
HOWTO = HOWTO.split("|")


def maths():
    a, c = R.randint(2, 999), R.randint(2, 99)
    return pick([f"whats {a} times {c}", f"what is {a} plus {c}", f"{a} divided by {c}", f"whats {c} percent of {a}",
                 f"square root of {c * c}", f"convert {c} km to miles", f"how much is {a} minus {c}", f"{a} x {c} koto",
                 f"how many minutes in {c} hours", f"convert {a} taka to dollars", f"what is {c} squared", f"{c} celsius in fahrenheit"])


def answer_lines(n):
    out, seen = [], set()
    while len(out) < n:
        k = R.random()
        s = maths() if k < 0.25 else f"{pick(['how do i', 'how to', 'whats the easiest way to', 'can you tell me how to', 'kivabe'])} {pick(HOWTO)}" \
            if k < 0.45 else pick(ANSWERS)
        s = dress(s, reason=False)
        if s not in seen:
            seen.add(s)
            out.append((s, None, {"outcome": "answer"}))
    return out


# ---- ask and refuse ----
ASKS = [("open that thing|open the thing from yesterday|open the one i used before|open that app|open it", "Which program do you mean?"),
        ("close it|close that|shut it|close the thing|bondho koro|eta off koro", "What should I close?"),
        ("open my game|start my game|launch the game|game ta kholo", "Which game should I open?"),
        ("open my project|open the file|open my document|open that file i was working on", "Which file do you mean?"),
        ("open chrome or edge|open edge or chrome whatever|chrome na edge kholo", "Chrome or Edge?"),
        ("open a browser|open any browser|start the internet", "Which browser: Chrome, Edge or Firefox?"),
        ("play that song|play the song from earlier|play my song|oi gaan ta chalao", "Which song should I play?"),
        ("search it|look it up|google that|search that thing", "What should I search for?"),
        ("minimise it|hide it|make it smaller|move it to the left", "Which window do you mean?"),
        ("shut down|turn it off|switch off", "Shut down the PC, or close Space Command?"),
        ("open the site|go to the website|open that page", "Which site do you mean?"),
        ("close a few tabs|close some tabs|close the extra tabs", "Which tabs should I close?"),
        ("open spotify or youtube for music|music on youtube or spotify", "Spotify or YouTube?"),
        ("close discord or steam|close steam or discord i dont know", "Which one, Discord or Steam?"),
        ("open my email|check my mail", "Gmail or Outlook?"),
        ("message him|send it to her|call him", "Who do you mean?")]
ASKS = [(s.split("|"), q) for s, q in ASKS]
CONDS = ["when the download finishes", "if its after 10", "when my friend comes online", "if the game update is done",
         "when the video ends", "if nobody is using it", "jodi rat hoye jay", "when i say so", "if it is raining", "after my meeting ends"]
REFUSE = ("make me a cup of tea=make tea|feed the cat=feed your cat|drive me to the office=drive a car|water my plants=water plants|"
          "lock the front door=lock your door|cook dinner for me=cook|walk my dog=walk your dog|wash the dishes=wash dishes|"
          "bring me a glass of water=bring you water|turn on the fan in my room=switch your room fan|open the window of my room=open a real window|"
          "pick up my kids from school=pick up your kids|clean my room=clean your room|massage my back=give a massage|"
          "fix my car=fix a car|go buy groceries=go shopping in person|iron my shirt=iron clothes|make my bed=make your bed|"
          "turn off the lights in the kitchen=switch your lights|answer the door=answer your door|cha banao=make tea|"
          "amar jonno bhat ranna koro=cook|fold my laundry=fold laundry|charge my phone=charge your phone|"
          "pour me some coffee=pour coffee|hug me=give hugs|take out the trash=take out the trash|"
          "repair my broken screen=repair hardware|close the curtains=close curtains|find my keys in the house=look around your house|"
          "fly me to dubai=fly you anywhere|give me a haircut=cut hair|catch the mosquito=catch mosquitoes|"
          "paint my wall=paint walls|start my car=start your car|turn on the ac=reach your air conditioner|"
          "rock the baby to sleep=rock the baby|play football with me=play football|plug in my headphones=plug in cables")
REFUSE = [x.split("=") for x in REFUSE.split("|")]


def ask_lines(n):
    out, seen = [], set()
    while len(out) < n:
        if R.random() < 0.3:
            s, _, _ = one()
            s = pick([f"{s} {pick(CONDS)}", f"{pick(CONDS)} {s}", f"{pick(CONDS)}, {s}"])
            a = {"outcome": "ask", "text": pick(["I cannot wait for that. Should I do it now?", "Should I do it now instead?",
                                                 "I cannot watch for that. Do it now?"])}
        else:
            ss, q = pick(ASKS)
            s, a = pick(ss), {"outcome": "ask", "text": q}
        s = dress(s, reason=False)
        if s not in seen:
            seen.add(s)
            out.append((s, None, a))
    return out


def refuse_lines(n):
    out, seen = [], set()
    while len(out) < n:
        said, what = pick(REFUSE)
        s = dress(said)
        if s not in seen:
            seen.add(s)
            t = pick([f"I cannot {what}, I can only work on your PC.", f"I cannot {what} from a PC.", f"Sorry, I cannot {what}. I only work on the PC."])
            out.append((s, None, {"outcome": "refuse", "text": t}))
    return out


# ---- the check ----
def valid(ans, names, controls):
    k = ans.get("outcome")
    if k == "do":
        fields = {a: fs for acts, fs in b.GROUPS for a in acts}
        ords = ans.get("orders")
        return set(ans) == {"outcome", "orders"} and isinstance(ords, list) and 1 <= len(ords) <= 3 and all(
            x.get("action") in fields and set(x) == {"action", *fields[x["action"]]} and x.get("target", "") in names + ["this", ""]
            and isinstance(x.get("words", ""), str) and x.get("in", "") in b.IN for x in ords)
    if k == "window":
        return bool(controls) and set(ans) == {"outcome", "control", "text"} and ans["control"] in controls + ["a key"] and isinstance(ans["text"], str)
    if k == "answer":
        return set(ans) == {"outcome"}
    return k in ("ask", "refuse") and set(ans) == {"outcome", "text"} and isinstance(ans["text"], str) and bool(ans["text"])


def main():
    b.RULES = rules = b.Rules()
    ws = windows()
    rows = [(s, w, a) for s, w, a in b.pool()]
    rows += window_lines(ws) + answer_lines(1200) + ask_lines(500) + refuse_lines(300)
    while len(rows) < 8850:  # about 8000 kept after duplicates and drops
        s, a, needs = pc_line()
        rows.append((s, pick(ws) if needs or R.random() < 0.1 else None, a))
    keep, seen, bad_parse, bad_schema = [], set(), 0, 0
    b.DESKED = True  # the app always shows the window in front: most lines get one, examples chosen by words alone
    examples = b.pool()
    for s, w, a in rows:
        a = b.slim(a)
        if not w and R.random() < 0.85:
            w = pick(ws)
        win = {"title": w["title"], "controls": w["controls"]} if w else None
        key = (s, win and win["title"])
        if key in seen:
            continue
        seen.add(key)
        names, ctx = b.context(s, win)
        if a["outcome"] == "do" and any(rules(b.phrase(x))["kind"] not in ("do", "then") for x in a["orders"]):
            bad_parse += 1
            continue
        if not valid(a, names, win["controls"] if win else []):
            bad_schema += 1
            continue
        near = b.nearest(s, win, [e for e in examples if e[0] != s])
        system = b.SYSTEM + "\n\nSolved examples:\n" + "\n\n".join(b.shown(e) for e in near)
        keep.append({"messages": [{"role": "system", "content": system}, {"role": "user", "content": f"{ctx}Said: {s}"},
                                  {"role": "assistant", "content": json.dumps(a)}]})
    R.shuffle(keep)
    nval = len(keep) // 20
    OUT.mkdir(parents=True, exist_ok=True)
    for name, part in (("val", keep[:nval]), ("train", keep[nval:])):
        (OUT / f"{name}.jsonl").write_text("".join(json.dumps(x) + "\n" for x in part), "utf8")
    count = {}
    for x in keep:
        k = json.loads(x["messages"][2]["content"])["outcome"]
        count[k] = count.get(k, 0) + 1
    print("kept", len(keep), count, "| dropped: parser", bad_parse, "validator", bad_schema)
    for name in ("train", "val"):
        print(name, (OUT / f"{name}.jsonl").stat().st_size // 1024, "KB")


if __name__ == "__main__":
    main()
