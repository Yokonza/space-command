// A stand-in for chat apps made with web parts. `chat-d.html`: like Discord (Electron): the box is a rich editor that
// knows only what is typed, there is no Send button, Enter sends, Ctrl+K finds people. `chat-i.html`: like Instagram's
// web chat: every chat has a box of the same name, and "Send" shows only while there is text. Our own code and look.
// `?ctrl`: only Ctrl+Enter sends: Enter makes a new line, and there is no Send button.
const CTRL = /ctrl/.test(location.search), D = document.body.dataset.like === 'd', H = document.body.dataset.like === 'h', $ = (t, a = {}, ...c) => { const e = document.createElement(t);
  for (const k in a) k in e && k !== 'role' ? e[k] = a[k] : e.setAttribute(k, a[k]); e.append(...c); return e; };
// `?people=Max,Mitu`: these too, at the end of the list.
const MORE = new URLSearchParams(location.search).get('people')?.split(',') ?? [];
// `chat-h.html`: as chat-i, but its title changes 0.4 s after a chat opens and never names it; Omar's chat has no name there.
// Jump's chat is left for Ben's by the page itself after half a second.
// Later's too, after a second and a half, and the text in the box stays there.
// Omar's chat takes no message (the text stays in the box), Lena's shows it and then says it did not go.
// Slow's name stands over the chat only 0.6 s after it was opened; over Late's only "Chat", and once typing began.
// Swap's chat is Ben's by then, whose name shows. F13 changes the title of `chat-h.html`, F15 the text in the box.
// F18 leaves the chat for Ben's under a title that goes on naming the first.
// Crew is a group: over each of its messages stands who wrote it, as a heading, and so in Mia's own chat. Hers, and that
// of Mia Lopez, comes two seconds after its row was pressed, Zoe's never: the chat before stays open.
// Over Nia's chat stands no name at all, and nothing else names her.
// Only the title names Tim. F16 makes the title blink every half second, F17 counts one more unread message in it.
const PEOPLE = ['Ben', 'N1E6', 'N1E6 fans', 'Rina', 'Omar', 'Lena', 'Jump', 'Later', 'Slow', 'Late', 'Swap', 'Tim', 'Crew', 'Mia', 'Zoe', 'Nia', 'Mia Lopez', ...MORE], log = Object.fromEntries(PEOPLE.map(p => [p, ['hey']])), sent = [];
log.Crew = ['Mia> anyone here?', 'Zoe> yes', 'Ben> me too', 'Mia> good']; log.Mia = ['Mia> how are you', 'Mia> call me']; log.Nia = ['see you', 'at six']; log['Mia Lopez'] = ['Mia Lopez> good evening'];
let who = 'Ben', text = '', opened = 0, named = true, turn = 0, unread = 3, blink = 0, stays = '';
const nav = $('nav', {'aria-label': D ? 'Direct Messages' : 'Chats'}), head = $('h2'), list = $('ol', {'aria-label': 'Messages'}),
  box = $('div', {role: 'textbox', 'aria-multiline': 'true'}), send = $('div', {role: 'button', tabIndex: 0}, 'Send'), main = $('main', {}, head, list, box);
box.contentEditable = 'true';
const title = () => document.title = (blink ? (blink % 2 ? who + ' sent you a message' : 'Messenger') : H ? (unread > 3 ? '(' + unread + ') ' : '') + 'Chat H | ' + (stays || (who === 'Tim' ? who : 'page ' + opened)) + (turn ? ' | turn ' + turn : '') : D ? (/named/.test(location.search) ? 'Discord' : 'Chat D') + ' | @' + who : 'Chat I | Chats') + (sent.length ? ' | ' + sent.length + ' sent, ' + sent.at(-1) : '');
// What these editors draw: an empty line holds one character of no width.
const draw = () => { box.replaceChildren(...text.split('\n').map(l => $('div', {}, $('span', {}, l || (D ? '\uFEFF' : ''), ...(l ? [] : [$('br')])))));
  if (!D) text && !CTRL ? main.append(send) : send.remove();
  if (document.activeElement === box) { const s = getSelection(); s.selectAllChildren(box); s.collapseToEnd(); } };
const show = () => { head.textContent = !named || who === 'Nia' ? '' : who === 'Late' || who === 'Tim' || H && who === 'Omar' ? 'Chat' : who; box.setAttribute('aria-label', D ? 'Message @' + who : 'Message');
  list.replaceChildren(...log[who].map(m => m.split('> ')).map(m => $('li', {}, ...(m[1] ? [$('h3', {}, m[0])] : []), $('span', {}, m.at(-1))))); H ? setTimeout(title, 400) : title(); };
const open = (p, now) => { if (p === 'Zoe' || p.startsWith('Mia') && !now) { if (p !== 'Zoe' && who !== p) setTimeout(() => open(p, true), 2000); return; } opened++; if (p === 'Jump') setTimeout(() => open('Ben'), 500);
  if (p === 'Later') setTimeout(() => { who = 'Ben'; show(); }, 1500); 
  who = p; text = ''; named = !['Slow', 'Late', 'Swap'].includes(p); if (p === 'Slow') setTimeout(() => { named = true; show(); }, 600);
  show(); draw(); box.focus(); };
// Named as real apps name their rows.
const ROWS = {Ben: 'Ben Active now hey 3m', N1E6: 'N1E6 (direct message)', 'N1E6 fans': 'N1E6 fans, 12 members', Rina: 'Rina Active now hello 3m', Omar: '2 unread messages, Omar', Lena: 'Lena Active now hey 2h', Jump: 'Jump, Online', Later: 'Later Active now hey 5m', Slow: 'Slow Active now hey 1h', Late: 'Late Active now hey 1d', Swap: 'Swap Active now hey 2d', Tim: 'Tim Active now hey 3d', Crew: 'Crew, 4 members', Mia: 'Mia Active now hey 6d', Zoe: 'Zoe Active now hey 7d', Nia: 'Nia Active now hey 8d', 'Mia Lopez': 'Mia Lopez Active now hey 9d'};
for (const p of MORE) ROWS[p] = p + ' Active now hey 1h';
// `?plain`: rows that say nothing of who is there ("Mia hey 6d"). `?named`: chat-d calls itself Discord in its title.
if (/plain/.test(location.search)) for (const p in ROWS) ROWS[p] = ROWS[p].replace(' Active now', '');
nav.append($('h2', {}, 'Messages'), $('h3', {}, 'Online'), ...PEOPLE.map(p => $('a', {href: '#', 'aria-label': ROWS[p], onclick: e => { e.preventDefault(); open(p); }}, p)));
const go = () => { if (!text.trim() || who === 'Omar') return; const [p, t] = [who, text]; text = ''; draw();
  setTimeout(() => { log[p].push(t); if (p === 'Lena') { show(); setTimeout(() => { log[p].push('Not delivered'); show(); }, 150); return; } sent.push(p + ': ' + t); show(); }, 150); };
send.onclick = go;
addEventListener('keydown', e => { if (e.key === 'F13') { turn++; title(); } if (e.key === 'F15') { text += '!'; draw(); }
  if (e.key === 'F16') setInterval(() => { blink++; title(); }, 500); if (e.key === 'F17') { unread++; title(); }
  if (e.key === 'F18') { stays = who; who = 'Ben'; show(); title(); } });
// Only typed text counts, as in the real editors: a text put in from outside is never sent.
box.addEventListener('beforeinput', e => { e.preventDefault(); if (['Late', 'Swap'].includes(who) && !named) { named = true; if (who === 'Swap') who = 'Ben'; show(); } if (!getSelection().isCollapsed) text = '';
  if (e.inputType.startsWith('delete')) text = text.slice(0, -1);
  else if (e.inputType === 'insertParagraph' || e.inputType === 'insertLineBreak') text += '\n';
  else text += e.data ?? e.dataTransfer?.getData('text/plain') ?? ''; draw(); });
box.addEventListener('keydown', e => { if (e.key === 'Enter' && !e.shiftKey && (e.ctrlKey || !CTRL)) { e.preventDefault(); go(); } });
if (D) addEventListener('keydown', e => { if (!e.ctrlKey || e.key !== 'k') return; e.preventDefault();
  const find = $('input', {role: 'combobox', 'aria-expanded': 'true', 'aria-autocomplete': 'list', 'aria-controls': 'hits', 'aria-label': 'Quick switcher', placeholder: 'Where would you like to go?'}), hits = $('ul', {id: 'hits', role: 'listbox', 'aria-label': 'Results'});
  const best = () => PEOPLE.filter(p => p.toLowerCase().includes(find.value.toLowerCase()));
  const d = $('div', {role: 'dialog', 'aria-label': 'Find people'}, find, hits); d.className = 'find';
  find.oninput = () => hits.replaceChildren(...best().map(p => $('li', {role: 'option'}, p)));
  find.onkeydown = e => { if (e.key === 'Enter' && best()[0]) { d.remove(); open(best()[0]); } if (e.key === 'Escape') d.remove(); };
  document.body.append(d); find.focus(); });
else nav.prepend($('input', {type: 'search', 'aria-label': 'Search', oninput: e =>
  nav.querySelectorAll('a').forEach(a => a.hidden = !a.textContent.toLowerCase().includes(e.target.value.toLowerCase()))}));
document.body.append(nav, main); show(); draw(); title();
// `chat-l.html`: as chat-i, with a member list as long as a big server's: about 3000 more elements, most out of sight.
if ('large' in document.body.dataset) document.body.append($('ul', {'aria-label': 'Members'}, ...Array.from({length: 1000}, (_, i) => $('li', {}, $('span', {}, 'Member ' + i), $('div', {}, 'Playing')))));
// Others write meanwhile.
setInterval(() => { log.Rina.push('and?'); if (who === 'Rina') show(); }, 400);
