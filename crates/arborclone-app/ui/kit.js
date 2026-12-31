// The components of DESIGN.md section 11, built once for every window
// (UI batch 2; first written for the tray panel, D-087): the theme, line
// icons, Tooltip, Menu, FileRow, StatusBadge, the logo tile, Button,
// IconButton, Dialog and the fades of a list that scrolls.

// ------------------------------------------------------------------ theme
// Light, dark, or as Windows' app mode ("match", the default). Settings'
// Appearance keeps the choice in the service (the app's own settings, UI
// batch 2); every window keeps a copy under this key so it paints in the
// right theme at once, and reads the service's when it opens.
const THEME_KEY = 'appearance';
const darkQuery = matchMedia('(prefers-color-scheme: dark)');
function applyTheme() {
  const pref = localStorage.getItem(THEME_KEY) || 'match';
  const dark = pref === 'dark' || (pref === 'match' && darkQuery.matches);
  document.documentElement.dataset.theme = dark ? 'dark' : 'light';
}
darkQuery.addEventListener('change', applyTheme);
window.addEventListener('storage', applyTheme);
applyTheme();
function setAppearance(pref) {
  if (pref) localStorage.setItem(THEME_KEY, pref);
  else localStorage.removeItem(THEME_KEY);
  applyTheme();
}

// ------------------------------------------------------------------ icons
// Line icons in a 24 px box, drawn at 18 px, 1.8 px stroke (DESIGN.md 9).
const ICONS = {
  plus: '<path d="M12 5v14M5 12h14"/>',
  folder: '<path d="M3.5 7.5a2 2 0 0 1 2-2h4l2 2h7a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z"/>',
  trash: '<path d="M4.5 7h15M9.5 7V4.5h5V7M6.5 7l1 12.5h9l1-12.5M10 10.5v6M14 10.5v6"/>',
  bell: '<path d="M6 16.5V11a6 6 0 0 1 12 0v5.5l1.5 1.5h-15zM10 20.5a2 2 0 0 0 4 0"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z"/>',
  more: '<circle cx="5.5" cy="12" r="1.2" fill="currentColor"/><circle cx="12" cy="12" r="1.2" fill="currentColor"/><circle cx="18.5" cy="12" r="1.2" fill="currentColor"/>',
  back: '<path d="M14.5 6l-6 6 6 6"/>',
  right: '<path d="M9.5 6l6 6-6 6"/>',
  down: '<path d="M6 9.5l6 6 6-6"/>',
  check: '<circle cx="12" cy="12" r="8.5"/><path d="M8.5 12.2l2.4 2.4 4.6-4.8"/>',
  undo: '<path d="M8.5 4.5L4 9l4.5 4.5"/><path d="M4 9h10.5a5.2 5.2 0 0 1 0 10.4h-2.5"/>',
  up_arrow: '<path d="M12 19V5M6 11l6-6 6 6"/>',
  down_arrow: '<path d="M12 5v14M6 13l6 6 6-6"/>',
  warning: '<path d="M12 4.5l8.5 15h-17zM12 10v4.5"/><circle cx="12" cy="17" r=".6" fill="currentColor"/>',
  retry: '<path d="M19 12a7 7 0 1 1-2.1-5M19 4.5V8h-3.5"/>',
  x: '<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>',
  help: '<circle cx="12" cy="12" r="8.5"/><path d="M9.7 9.6a2.4 2.4 0 0 1 4.6.9c0 1.6-2.3 2-2.3 3.5"/><circle cx="12" cy="16.8" r=".6" fill="currentColor"/>',
  power: '<path d="M12 3.5v8M7.2 6.6a7 7 0 1 0 9.6 0"/>',
  cloud: '<path d="M7 18.5h10.5a4 4 0 0 0 .6-7.95A6 6 0 0 0 6.4 9.6 4.5 4.5 0 0 0 7 18.5z"/>',
  search: '<circle cx="11" cy="11" r="6.5"/><path d="M16 16l4 4"/>',
  globe: '<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c2.5 2.6 3.5 5.5 3.5 8.5s-1 5.9-3.5 8.5c-2.5-2.6-3.5-5.5-3.5-8.5s1-5.9 3.5-8.5z"/>',
  code: '<path d="M8.5 7.5L4 12l4.5 4.5M15.5 7.5L20 12l-4.5 4.5M13.5 5l-3 14"/>',
  sliders: '<path d="M4 7h10M18 7h2M4 17h4M12 17h8"/><circle cx="16" cy="7" r="2"/><circle cx="10" cy="17" r="2"/>',
  wifi: '<path d="M4 9.5a12 12 0 0 1 16 0M7 13a7.5 7.5 0 0 1 10 0M10 16.4a3 3 0 0 1 4 0"/><circle cx="12" cy="19" r=".6" fill="currentColor"/>',
  wrench: '<path d="M14.5 5.5a4 4 0 0 0 4.9 4.9L20 11l-9 9a2.1 2.1 0 0 1-3-3l9-9 .6-.6a4 4 0 0 1-3.1-1.9z"/>',
  info: '<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5.5"/><circle cx="12" cy="7.8" r=".6" fill="currentColor"/>',
  key: '<circle cx="8" cy="15" r="4"/><path d="M11 12l8.5-8.5M16 7l2.5 2.5M14 9l2 2"/>',
  link: '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>',
  // The logo's plain leaf as a line icon (DESIGN.md section 9).
  leaf: '<path d="M5 19c0-8 5-13.5 14.5-14.5C19 14 13 19 5 19z"/><path d="M5 19l8-8"/>',
};
function icon(name, cls) {
  const s = `<svg class="icon ${cls || ''}" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name] || ''}</svg>`;
  const t = document.createElement('template');
  t.innerHTML = s;
  return t.content.firstChild;
}
for (const b of document.querySelectorAll('[data-icon]')) b.prepend(icon(b.dataset.icon));

// --------------------------------------------------------------- tooltip
// One tooltip for the whole app (DESIGN.md section 12): the menus' box in
// the leaf shape, a square corner by the thing it belongs to. `data-tip` is
// its first line, `data-tip-more` a quieter second one. Never Windows' own
// (`title`).
// The page may have its own #tooltip and #menu; a window without them gets
// them here.
for (const [id, cls, role] of [['tooltip', 'tooltip hidden', 'tooltip'], ['menu', 'menu hidden', 'menu']]) {
  if (!$(id)) document.body.append(el('div', { id, class: cls, role }));
}
const tip = $('tooltip');
let tipTimer = null;
let tipFades = null;
// It opens out of its square corner; from one thing to the next it is just
// there (the feel batch, D-136).
const TIP_AFTER = 300;
const TIP_OPENS = { duration: 280, easing: 'cubic-bezier(.2, .75, .25, 1)' };
const tipShown = () => !tip.classList.contains('hidden') && !tipFades;
function showTip(target) {
  const text = target.dataset.tip;
  if (!text || !target.isConnected) return;
  const next = tipShown();
  for (const a of tip.getAnimations()) if (!next) a.cancel();
  tipFades = null;
  tip.replaceChildren(el('div', { text }));
  if (target.dataset.tipMore) tip.append(el('div', { class: 'more', text: target.dataset.tipMore }));
  tip.classList.remove('hidden');
  // A row's own button covers it: the tooltip belongs to the name on it.
  const at = target.dataset.tipAt && target.parentElement.querySelector(target.dataset.tipAt);
  const r = (at || target).getBoundingClientRect();
  const [w, h] = [tip.offsetWidth, tip.offsetHeight];
  // By its left edge, or by its right one for a button on the right.
  const right = !at && target.matches('button') && r.left + r.width / 2 > window.innerWidth / 2;
  const x = Math.max(8, Math.min(window.innerWidth - w - 8, right ? r.right - w : r.left));
  const above = r.bottom + 8 + h > window.innerHeight - 4 && r.top - 8 - h >= 4;
  const y = above ? r.top - 8 - h : Math.min(r.bottom + 8, window.innerHeight - h - 4);
  tip.style.left = `${Math.round(x)}px`;
  tip.style.top = `${Math.round(y)}px`;
  tip.classList.toggle('other-corner', right !== above);
  tip.style.transformOrigin = `${above ? 'bottom' : 'top'} ${right ? 'right' : 'left'}`;
  if (next || calm()) return;
  tip.animate([{ opacity: 0, transform: 'scale(.55, .4)' }, { opacity: 1, offset: .5 }, { opacity: 1, transform: 'none' }], TIP_OPENS);
}
function hideTip() {
  clearTimeout(tipTimer);
  if (!tipShown()) return;
  if (calm()) { tip.classList.add('hidden'); return; }
  const a = tipFades = tip.animate([{ opacity: 0 }], { duration: 80, easing: 'ease-out', fill: 'forwards' });
  const done = () => { if (tipFades === a) { tip.classList.add('hidden'); tipFades = null; a.cancel(); } };
  a.finished.then(done, () => {});
  setTimeout(done, 200);
}
document.addEventListener('pointerover', (e) => {
  const t = e.target.closest('[data-tip]');
  clearTimeout(tipTimer);
  if (t && !menuOpen()) tipTimer = setTimeout(() => showTip(t), tipShown() ? 0 : TIP_AFTER);
  else if (!t) hideTip();
});
document.addEventListener('focusin', (e) => {
  const t = e.target.closest('[data-tip]');
  if (t && t.matches(':focus-visible')) showTip(t);
  else hideTip();
});
document.addEventListener('pointerdown', hideTip);

// ------------------------------------------------------------------ menu
// Menu, MenuItem: the More button's menu, a drive's ••• menu, and the
// right-click menus.
const menu = $('menu');
const MENU_LINES = '.menu-item, .menu-note';
let menuFor = null;
let menuByKey = false;
function menuOpen() {
  return !menu.classList.contains('hidden');
}
function closeMenu() {
  menu.classList.add('hidden');
  if (menuFor) menuFor.classList.remove('pressed');
  menuFor = null;
  unmark();
}
// At a button, or with `at` ({ x, y }) at the pointer.
function openMenu(button, items, at) {
  hideTip();
  if (menuFor === button && !at) return closeMenu();
  const key = marked;
  closeMenu();
  if (at) mark(key);
  const nodes = [];
  for (const it of items) {
    if (it === '-') { nodes.push(el('div', { class: 'menu-sep', role: 'separator' })); continue; }
    // Words only: nothing can be done.
    if (it.note) { nodes.push(el('div', { class: 'menu-note', role: 'menuitem', 'aria-disabled': 'true', tabindex: '-1', text: it.note })); continue; }
    const b = el('button', { class: `menu-item${it.danger ? ' danger' : ''}`, role: 'menuitem' });
    if (it.icon) b.append(icon(it.icon));
    b.append(el('span', { text: it.label }));
    b.onclick = () => {
      const back = menuByKey && menuFor;
      closeMenu();
      if (back) focusRow(back);
      it.run();
    };
    nodes.push(b);
  }
  menu.replaceChildren(...nodes);
  menu.classList.remove('hidden');
  const r = at ? { left: at.x, right: at.x, top: at.y, bottom: at.y } : button.getBoundingClientRect();
  const w = menu.offsetWidth;
  if (at) {
    // At the pointer, moved only as far as it takes to be all inside.
    const h = menu.offsetHeight;
    menu.style.left = `${Math.round(Math.max(8, Math.min(window.innerWidth - w - 8, at.x)))}px`;
    menu.style.top = `${Math.round(Math.max(8, Math.min(window.innerHeight - h - 8, at.y)))}px`;
    menu.style.setProperty('--from', `${parseInt(menu.style.top, 10) < Math.round(at.y) ? 'bottom' : 'top'} ${parseInt(menu.style.left, 10) < Math.round(at.x) ? 'right' : 'left'}`);
    menuFor = button;
    menu.querySelector(MENU_LINES).focus();
    return;
  }
  menu.style.left = `${Math.round(Math.max(8, Math.min(window.innerWidth - w - 8, r.right - w)))}px`;
  const below = r.bottom + 4;
  const h = menu.offsetHeight;
  const up = below + h > window.innerHeight - 8;
  menu.style.top = `${Math.round(up ? Math.max(8, r.top - h - 4) : below)}px`;
  menu.style.setProperty('--from', up ? 'bottom right' : 'top right');
  menuFor = button;
  button.classList.add('pressed');
  menu.querySelector(MENU_LINES).focus();
}
// A row's •••: the menu of a right click on the row, at the button.
async function moreMenu(button, byKeyboard) {
  if (menuFor === button && menuOpen()) return closeMenu();
  const mine = ++menuAsked;
  hideTip();
  closeMenu();
  const key = button.closest('[data-key]').dataset.key;
  mark(key);
  let items = [];
  try { items = await byKey(key).menu(); } catch (e) { console.warn(errorText(e)); }
  if (mine !== menuAsked) return;
  // The row may have been drawn anew, with its button.
  const row = byKey(key);
  const now = button.isConnected ? button : row && row.querySelector('[data-part="more"], [data-part="edge"]');
  if (!items.length || !now) return unmark();
  openMenu(now, items);
  mark(key);
  menuByKey = byKeyboard;
}
// The keyboard back on a row, or on the button that opened its menu.
function focusRow(b) {
  if (!b || !b.isConnected) return;
  b.focus();
  if (document.activeElement !== b) { const o = b.querySelector('[data-part="open"]'); if (o) o.focus(); }
}
document.addEventListener('pointerdown', (e) => {
  if (menuOpen() && !menu.contains(e.target) && e.target.closest('button') !== menuFor) closeMenu();
});
menu.addEventListener('keydown', (e) => {
  const items = [...menu.querySelectorAll(MENU_LINES)];
  const i = items.indexOf(document.activeElement);
  if (e.key === 'ArrowDown') { items[(i + 1) % items.length].focus(); e.preventDefault(); }
  if (e.key === 'ArrowUp') { items[(i - 1 + items.length) % items.length].focus(); e.preventDefault(); }
});

// Right-click menus (DESIGN.md section 12): on right-click, the Menu key
// and Shift+F10, at the pointer. A row that has one carries `data-key`,
// which stays the same when the list is drawn again, and a function `menu`
// that gives its entries, asked when it opens. What the entries act on was
// settled then: a list drawn again meanwhile changes nothing.
let marked = null;
let menuAsked = 0;
function byKey(key) {
  return key === null ? null : document.querySelector(`[data-key="${CSS.escape(key)}"]`);
}
function unmark() {
  marked = null;
  for (const e of document.querySelectorAll('.marked')) e.classList.remove('marked');
}
function mark(key) {
  unmark();
  marked = key;
  const e = byKey(key);
  if (e) e.classList.add('marked');
}
async function contextMenu(row, at, byKeyboard) {
  const mine = ++menuAsked;
  hideTip();
  closeMenu();
  const key = row.dataset.key;
  mark(key);
  let items = [];
  try { items = await row.menu(); } catch (e) { console.warn(errorText(e)); }
  // Something else was clicked, or another menu asked for, meanwhile.
  if (mine !== menuAsked) return;
  const now = byKey(key);
  if (!items.length || !now) return unmark();
  openMenu(now, items, at);
  menuByKey = byKeyboard;
}
function rowOf(target) {
  const row = target.closest && target.closest('[data-key]');
  return row && row.menu ? row : null;
}
let keyMenuAt = 0;
document.addEventListener('contextmenu', (e) => {
  if (e.target.closest('input, textarea')) return;
  // Never the browser's own menu; and none twice for one key.
  e.preventDefault();
  if (performance.now() - keyMenuAt < 600) return;
  const row = rowOf(e.target);
  if (row && !dialogOpen()) contextMenu(row, { x: e.clientX, y: e.clientY }, false);
});
document.addEventListener('keydown', (e) => {
  if (e.key !== 'ContextMenu' && !(e.shiftKey && e.key === 'F10')) return;
  const row = rowOf(e.target);
  if (!row || dialogOpen() || menuOpen()) return;
  e.preventDefault();
  keyMenuAt = performance.now();
  const r = row.getBoundingClientRect();
  contextMenu(row, { x: r.left + 48, y: Math.min(r.bottom - 8, r.top + 44) }, true);
});
document.addEventListener('pointerdown', () => { if (!menuOpen()) { menuAsked++; unmark(); } }, true);

// Draw a list again. What is still there stays the same node and only takes
// over what is new, so a redraw never cuts a fold or a hover short, never
// starts one, and keeps the open menu, the tooltip and the keyboard's focus
// where they are. A node is found again by its `data-key` (a row) or
// `data-box` (what holds rows), others by their place. So a handler must
// find its row from the event, not from the node it was made for. When the
// focused row is gone, the focus goes to the list itself, never to the row
// that moved up.
const HANDLERS = ['onclick', 'onkeydown', 'menu'];
// Classes the page sets by itself while it shows a row.
const LIVE = ['marked', 'pressed', 'lit', 'folding'];
const nameOf = (n) => (n.nodeType === 1 ? n.dataset.key || n.dataset.box || '' : '');
const alike = (a, b) => a.nodeType === b.nodeType && a.nodeName === b.nodeName && nameOf(a) === nameOf(b)
  && (a.nodeType !== 1 || a.dataset.part === b.dataset.part);
function patchNode(old, now) {
  if (old.nodeType !== 1) {
    if (old.nodeValue !== now.nodeValue) old.nodeValue = now.nodeValue;
    return;
  }
  const live = LIVE.filter((c) => old.classList.contains(c));
  if (live.length) now.classList.add(...live);
  for (const a of [...old.attributes]) if (!now.hasAttribute(a.name)) old.removeAttribute(a.name);
  for (const a of now.attributes) if (old.getAttribute(a.name) !== a.value) old.setAttribute(a.name, a.value);
  for (const h of HANDLERS) if (old[h] || now[h]) old[h] = now[h];
  patchChildren(old, [...now.childNodes]);
}
function patchChildren(box, nodes) {
  const names = new Set(nodes.map(nameOf).filter(Boolean));
  const named = new Map();
  for (const c of [...box.childNodes]) {
    const n = nameOf(c);
    if (!n) continue;
    if (names.has(n)) named.set(n, c);
    else c.remove();
  }
  let at = box.firstChild;
  for (const n of nodes) {
    const name = nameOf(n);
    const old = name ? named.get(name) : at;
    // Two of one name: the second is a node of its own.
    named.delete(name);
    if (!old || !alike(old, n)) { box.insertBefore(n, at); continue; }
    if (old === at) at = at.nextSibling;
    else box.insertBefore(old, at);
    patchNode(old, n);
  }
  while (at) { const next = at.nextSibling; at.remove(); at = next; }
}
function redraw(list, nodes) {
  const at = document.activeElement;
  const had = at && at !== list && list.contains(at);
  const row = had ? at.closest('[data-key]') : null;
  const key = row && row.dataset.key;
  const part = had ? at.dataset.part : null;
  const top = list.scrollTop;
  patchChildren(list, nodes);
  if (list.scrollTop !== top) list.scrollTop = top;
  if (marked !== null) {
    const e = byKey(marked);
    if (e) { e.classList.add('marked'); if (menuOpen() && !(menuFor && menuFor.isConnected)) menuFor = e; }
  }
  if (!had || document.activeElement === at) return;
  const now = key ? byKey(key) : null;
  const to = now && (part ? now.querySelector(`[data-part="${part}"]`) : now);
  (to || list).focus({ preventScroll: true });
}

// ----------------------------------------------------------------- slide
// Changing tabs: the old page goes out and the new one comes in, the way
// the tab lies (DESIGN.md section 13). One straight move, however many tabs
// are in between. `leaving` are the old nodes, `coming` the new ones.
const SLIDE = { duration: 280, easing: 'cubic-bezier(.35, 0, .25, 1)' };
const calm = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
function slide(leaving, coming, dir, axis = 'X') {
  const off = (d) => `translate${axis}(${d > 0 ? '' : '-'}100%)`;
  for (const n of coming) n.animate([{ transform: off(dir) }, { transform: 'none' }], SLIDE);
  for (const n of leaving) {
    goodbye(n, [{ transform: 'none' }, { transform: off(-dir) }], SLIDE);
  }
}
// A piece that only leaves: it can't be clicked, focused or read out, and
// it is gone at the end, also when the window was hidden meanwhile.
function goodbye(n, frames, timing) {
  n.setAttribute('aria-hidden', 'true');
  n.inert = true;
  const done = () => n.remove();
  n.animate(frames, { ...timing, fill: 'forwards' }).finished.then(done, done);
  setTimeout(done, timing.duration + 250);
}
// A page drawn anew in the middle of its slide goes on where it was:
// `motionOf` the old node, then `carryOn` with the new one in its place.
function motionOf(n) {
  return n.getAnimations().filter((a) => a.constructor === Animation && a.playState === 'running')
    .map((a) => [a.effect.getKeyframes(), a.effect.getTiming(), a.currentTime]);
}
function carryOn(n, motion) {
  for (const [frames, timing, at] of motion) n.animate(frames, timing).currentTime = at;
}
// The window goes away: every move is over at once, and nothing of the old
// pages and questions is left for the next time.
const LEAVING = '.going, .page-leaving, .tab-leaving, .step-leaving, .leaving';
function stopMotion() {
  for (const a of document.getAnimations()) { try { a.finish(); } catch (e) { a.cancel(); } }
  for (const g of document.querySelectorAll(LEAVING)) g.remove();
}
// The mark of the chosen tab: one piece that glides to it. The first time
// it is just there, and so it is when a redraw moved the tab (`still`).
function glide(box, chosen, cls, still = false) {
  let m = box.querySelector(`:scope > .${cls}`);
  const fresh = !m;
  if (fresh) { m = el('span', { class: cls, 'aria-hidden': 'true' }); box.prepend(m); }
  m.classList.toggle('hidden', !chosen);
  if (!chosen) return;
  const [width, transform] = [`${chosen.offsetWidth}px`, `translate(${chosen.offsetLeft}px, ${chosen.offsetTop}px)`];
  if (m.style.width === width && m.style.transform === transform) return;
  const atOnce = fresh || still;
  if (atOnce) m.style.transition = 'none';
  m.style.width = width;
  m.style.transform = transform;
  if (atOnce) { m.getBoundingClientRect(); m.style.transition = ''; }
}

// ------------------------------------------------------------ components
const MARKS = { up: ['up_arrow', 'info'], down: ['down_arrow', 'info'], ok: ['check', 'ok'], problem: ['warning', 'danger'], attention: ['warning', 'warn'], retry: ['retry', 'info'], local: ['check', 'ok'], cloud: ['cloud', 'muted'] };
const MARK_NAMES = { up: 'Uploading', down: 'Downloading', ok: 'Done', problem: 'Problem', attention: 'Needs attention', retry: 'Will try again', local: 'On this computer', cloud: 'Cloud only' };

// FileRow: type chip, name, what happened, state mark. `acts`: icons that
// take the mark's place when the row is pointed at. `meta`: what happened,
// as nodes instead of words.
function fileRow(f, acts, meta) {
  const chip = el('span', { class: `chip kind-${f.kind}`, text: f.chip || '' });
  if (f.kind === 'folder') chip.append(icon('folder'));
  const text = el('div', { class: 'file-text', 'data-tip': f.name, 'data-tip-more': f.place || undefined },
    el('div', { class: 'file-name', text: f.name }),
    el('div', { class: `meta${meta ? ' bad' : ''}` }, ...(meta || [f.meta])));
  const row = el('div', { class: 'file-row', 'data-key': f.key || undefined }, chip, text);
  const m = MARKS[f.mark];
  const slot = acts ? el('div', { class: 'slot' }) : row;
  if (m) {
    const mk = el('span', { class: `mark tone-${m[1]}`, role: 'img', 'aria-label': MARK_NAMES[f.mark] });
    mk.append(icon(m[0]));
    slot.append(mk);
  }
  if (acts) {
    if (acts.length) slot.append(el('div', { class: 'acts' }, ...acts));
    row.append(slot);
  }
  return row;
}

// Progress: a bar, the storage-used bar's look (DESIGN.md section 12).
// With `percent` null it is empty.
function progressBar(percent, label) {
  const p = Math.max(0, Math.min(100, percent || 0));
  const fill = el('span', { class: 'bar-fill' });
  fill.style.width = `${p}%`;
  return el('div', label ? { class: 'bar', role: 'progressbar', 'aria-label': label, 'aria-valuemin': '0', 'aria-valuemax': '100', 'aria-valuenow': String(Math.round(p)) } : { class: 'bar', role: 'presentation' }, fill);
}

// A new version's two lines, on the panel's card and in Settings > About.
// `u` is the service's `update`.
const updateBusy = (u) => !!u && ['waiting', 'downloading', 'installing'].includes(u.state);
function updateWords(u) {
  const n = (count, what) => (count ? [`${count} ${what}${count === 1 ? '' : 's'}`] : []);
  const under = [...n(u.uploads, 'upload'), ...n(u.downloads, 'download')].join(' and ');
  return {
    ready: ['Update ready', `Version ${u.version}`],
    waiting: [`Updating to ${u.version}`, under ? `Finishing ${under} first` : 'Finishing the last changes first'],
    downloading: [`Updating to ${u.version}`, `Downloading ${u.percent || 0}%`],
    installing: [`Updating to ${u.version}`, `${APP} closes and opens again.`],
    done: [`Updated to ${u.version}`, ''],
    failed: ["The update didn't work", u.unchanged ? 'Nothing was changed.' : `Version ${u.current} is still in use.`],
  }[u.state] || ['', ''];
}

// The drive's logo tile: the bundled logo, or its first letter.
function logoTile(d) {
  if (d.logo) return el('img', { class: 'logo-tile', src: `logos/${d.logo}`, alt: '' });
  return el('span', { class: 'logo-tile letter', text: d.letter || '?', 'aria-hidden': 'true' });
}

// Button (primary, secondary, ghost, danger).
function button(kind, label, run) {
  const b = el('button', { class: `button ${kind}`, text: label });
  b.onclick = run;
  return b;
}

function iconButton(name, tipText, run) {
  const b = el('button', { class: 'icon-button', 'data-tip': tipText, 'aria-label': tipText });
  b.append(icon(name));
  b.onclick = run;
  return b;
}


// ------------------------------------------------------------------ Dialog
// A question over a scrim, inside the window. `spec`: { title, lines:
// [{ text, small, parts }], body: [nodes], wide, escape, checkbox, field: { label, value, placeholder },
// buttons: [{ label, kind, main, run(answer) }] } in Windows' order: the
// main button first, then Cancel. A main button's `run` gets { checked,
// value }; while it runs every button is off, so a double click answers
// once. `parts` is a line of texts and { strong } texts. `escape` runs
// before Esc closes the dialog. Opened while another one is, it takes its
// place. A thrown error shows in the dialog and the buttons come back.
for (const [id, cls, role] of [['scrim', 'scrim hidden', null], ['dialog', 'dialog hidden', 'alertdialog']]) {
  if (!$(id)) document.body.append(el('div', { id, class: cls, role: role || undefined, 'aria-modal': role ? 'true' : undefined }));
}
let dialogBack = null;
let dialogEscape = null;
function dialogOpen() {
  return !$('dialog').classList.contains('hidden');
}
// It grows into place and shrinks away a little (DESIGN.md section 13).
// What shrinks away is a picture of it: the dialog itself is closed at once.
function shrinkDialog() {
  const d = $('dialog');
  for (const g of document.querySelectorAll('.going')) g.remove();
  const g = el('div', { class: `${d.className} going` });
  const s = el('div', { class: 'scrim going' });
  g.append(...d.childNodes);
  for (const n of g.querySelectorAll('[id]')) n.removeAttribute('id');
  document.body.append(s, g);
  goodbye(s, [{ opacity: 1 }, { opacity: 0 }], { duration: 140, easing: 'ease-out' });
  goodbye(g, [{ opacity: 1, transform: 'translateY(-50%)' }, { opacity: 0, transform: 'translateY(-50%) scale(.95)' }], { duration: 120, easing: 'ease-in' });
}
// Another text in the open dialog: it glides to its new height.
let dialogGlide = null;
function glideDialog(from) {
  const d = $('dialog');
  if (dialogGlide) dialogGlide.cancel();
  const to = d.offsetHeight;
  if (!from || Math.abs(from - to) < 2 || calm()) return;
  d.style.overflow = 'hidden';
  const a = dialogGlide = d.animate([{ height: `${from}px` }, { height: `${to}px` }], { duration: 200, easing: 'cubic-bezier(.2, .75, .25, 1)' });
  const done = () => { if (dialogGlide === a) { dialogGlide = null; d.style.overflow = ''; } };
  a.finished.then(done, done);
}
function closeDialog() {
  if (dialogOpen() && !calm() && !document.hidden) shrinkDialog();
  show('dialog', false);
  show('scrim', false);
  $('dialog').replaceChildren();
  const b = dialogBack;
  dialogBack = null;
  if (b && b.isConnected) b.focus();
}
function openDialog(spec) {
  if (typeof closeMenu === 'function') closeMenu();
  hideTip();
  if (!dialogOpen()) dialogBack = document.activeElement;
  dialogEscape = spec.escape || null;
  const d = $('dialog');
  // One question right after another: the same box goes on, at its size.
  const gone = document.querySelector('.dialog.going');
  const before = dialogOpen() ? d.offsetHeight : gone ? gone.offsetHeight : 0;
  for (const g of document.querySelectorAll('.going')) g.remove();
  if (!dialogOpen()) for (const n of [d, $('scrim')]) n.style.animation = gone ? 'none' : '';
  const nodes = [el('h2', { id: 'dialog-title', class: 'display', text: spec.title })];
  for (const l of spec.lines || []) {
    const p = el('p', { class: l.small ? 'small' : undefined, text: l.text });
    for (const x of l.parts || []) p.append(x.strong ? el('strong', { text: x.strong }) : x);
    nodes.push(p);
  }
  for (const n of spec.body || []) nodes.push(n);
  let input = null;
  if (spec.field) {
    input = el('input', { type: 'text', value: spec.field.value || '', placeholder: spec.field.placeholder || '', 'aria-label': spec.field.label || '' });
    const f = el('label', { class: 'field' }, input);
    nodes.push(f);
  }
  const err = el('div', { class: 'error hidden', role: 'alert' });
  nodes.push(err);
  let box = null;
  if (spec.checkbox) {
    box = el('input', { type: 'checkbox' });
    nodes.push(el('label', { class: 'checkbox' }, box, el('span', { text: spec.checkbox })));
  }
  const bar = el('div', { class: 'dialog-buttons' });
  const buttons = spec.buttons.map((b) => {
    const node = button(b.kind || 'secondary', b.label, null);
    node.onclick = async () => {
      if (!b.run) return closeDialog();
      if (bar.dataset.busy) return;
      bar.dataset.busy = '1';
      for (const x of bar.children) x.disabled = true;
      try {
        const keep = await b.run({ checked: !!(box && box.checked), value: input ? input.value : '' });
        if (keep !== 'keep') closeDialog();
      } catch (e) {
        err.textContent = errorText(e);
        err.classList.remove('hidden');
      }
      delete bar.dataset.busy;
      for (const x of bar.children) x.disabled = false;
    };
    return node;
  });
  bar.append(...buttons);
  nodes.push(bar);
  d.replaceChildren(...nodes);
  d.className = `dialog${spec.wide ? ' wide' : ''}${spec.look ? ` ${spec.look}` : ''}`;
  d.setAttribute('aria-labelledby', 'dialog-title');
  show('scrim', true);
  show('dialog', true);
  glideDialog(before);
  (input || buttons[0]).focus();
  if (input) {
    input.select();
    input.addEventListener('keydown', (e) => { if (e.key === 'Enter') buttons[0].click(); });
  }
  return { input, error: err };
}
// Esc answers Cancel; nothing behind the dialog sees the key.
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && dialogOpen()) {
    e.preventDefault();
    e.stopImmediatePropagation();
    if (!$('dialog').querySelector('.dialog-buttons').dataset.busy) {
      if (dialogEscape) dialogEscape();
      closeDialog();
    }
  }
  // A key held down opened it: that is no answer to it.
  if ((e.key === 'Enter' || e.key === ' ') && e.repeat && dialogOpen()) e.preventDefault();
  // Tab stays inside the dialog.
  if (e.key === 'Tab' && dialogOpen()) {
    const f = [...$('dialog').querySelectorAll('button, input')].filter((x) => !x.disabled);
    const i = f.indexOf(document.activeElement);
    if (e.shiftKey && i <= 0) { f[f.length - 1].focus(); e.preventDefault(); }
    else if (!e.shiftKey && i === f.length - 1) { f[0].focus(); e.preventDefault(); }
  }
}, true);

// "Try again" on the missing folder (D-092), in the panel and in Settings.
const NOT_FOUND = 'Still not there. If it is on another disk, check that the disk is connected.';
// Under both "There isn't enough space": the size asked for is not the
// file's own (a small picture asks for about 1 GB).
const ROOM_TO_SPARE = "The size needed includes room to spare, so that the disk doesn't fill up.";

// ------------------------------------------------------------------- fades
// A list that scrolls fades at the bottom while more is below, and at the
// top once scrolled (DESIGN.md section 12).
function updateFades(list) {
  const more = list.scrollHeight - list.clientHeight;
  list.classList.toggle('fade-top', more > 1 && list.scrollTop > 1);
  list.classList.toggle('fade-bottom', more > 1 && list.scrollTop < more - 1);
}
function watchFades(list) {
  list.addEventListener('scroll', () => updateFades(list), { passive: true });
  new ResizeObserver(() => updateFades(list)).observe(list);
  updateFades(list);
}
