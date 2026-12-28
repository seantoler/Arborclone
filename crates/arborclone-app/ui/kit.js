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
function showTip(target) {
  const text = target.dataset.tip;
  if (!text || !target.isConnected) return;
  tip.replaceChildren(el('div', { text }));
  if (target.dataset.tipMore) tip.append(el('div', { class: 'more', text: target.dataset.tipMore }));
  tip.classList.remove('hidden');
  const r = target.getBoundingClientRect();
  const [w, h] = [tip.offsetWidth, tip.offsetHeight];
  // By its left edge, or by its right one for a button on the right.
  const right = target.matches('button') && r.left + r.width / 2 > window.innerWidth / 2;
  const x = Math.max(8, Math.min(window.innerWidth - w - 8, right ? r.right - w : r.left));
  const above = r.bottom + 8 + h > window.innerHeight - 4 && r.top - 8 - h >= 4;
  const y = above ? r.top - 8 - h : Math.min(r.bottom + 8, window.innerHeight - h - 4);
  tip.style.left = `${Math.round(x)}px`;
  tip.style.top = `${Math.round(y)}px`;
  tip.classList.toggle('other-corner', right !== above);
}
function hideTip() {
  clearTimeout(tipTimer);
  tip.classList.add('hidden');
}
document.addEventListener('pointerover', (e) => {
  const t = e.target.closest('[data-tip]');
  clearTimeout(tipTimer);
  if (t && !menuOpen()) tipTimer = setTimeout(() => showTip(t), 400);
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
    const b = el('button', { class: `menu-item${it.danger ? ' danger' : ''}`, role: 'menuitem' });
    if (it.icon) b.append(icon(it.icon));
    b.append(el('span', { text: it.label }));
    b.onclick = () => {
      const back = menuByKey && menuFor;
      closeMenu();
      if (back && back.isConnected) back.focus();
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
    menuFor = button;
    menu.querySelector('.menu-item').focus();
    return;
  }
  menu.style.left = `${Math.round(Math.max(8, Math.min(window.innerWidth - w - 8, r.right - w)))}px`;
  const below = r.bottom + 4;
  const h = menu.offsetHeight;
  menu.style.top = `${Math.round(below + h > window.innerHeight - 8 ? Math.max(8, r.top - h - 4) : below)}px`;
  menuFor = button;
  button.classList.add('pressed');
  menu.querySelector('.menu-item').focus();
}
document.addEventListener('pointerdown', (e) => {
  if (menuOpen() && !menu.contains(e.target) && e.target.closest('button') !== menuFor) closeMenu();
});
menu.addEventListener('keydown', (e) => {
  const items = [...menu.querySelectorAll('.menu-item')];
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

// Draw a list again without losing what the person is at: the marked row
// stays marked, and the keyboard's focus stays on its row or, when that
// row is gone, goes to the list itself, never to the row that moved up.
function redraw(list, nodes) {
  const at = document.activeElement;
  const had = at && at !== list && list.contains(at);
  const row = had ? at.closest('[data-key]') : null;
  const key = row && row.dataset.key;
  const part = had ? at.dataset.part : null;
  const top = list.scrollTop;
  list.replaceChildren(...nodes);
  list.scrollTop = top;
  if (marked !== null) {
    const e = byKey(marked);
    if (e) { e.classList.add('marked'); if (menuOpen()) menuFor = e; }
  }
  if (!had) return;
  const now = key ? byKey(key) : null;
  const to = now && (part ? now.querySelector(`[data-part="${part}"]`) : now);
  (to || list).focus({ preventScroll: true });
}

// ------------------------------------------------------------ components
const MARKS = { up: ['up_arrow', 'info'], down: ['down_arrow', 'info'], ok: ['check', 'ok'], problem: ['warning', 'danger'], attention: ['warning', 'warn'], retry: ['retry', 'info'], local: ['check', 'ok'], cloud: ['cloud', 'muted'] };
const MARK_NAMES = { up: 'Uploading', down: 'Downloading', ok: 'Done', problem: 'Problem', attention: 'Needs attention', retry: 'Will try again', local: 'On this computer', cloud: 'Cloud only' };

// FileRow: type chip, name, what happened, state mark.
function fileRow(f) {
  const chip = el('span', { class: `chip kind-${f.kind}`, text: f.chip || '' });
  if (f.kind === 'folder') chip.append(icon('folder'));
  const text = el('div', { class: 'file-text', 'data-tip': f.name, 'data-tip-more': f.place || undefined },
    el('div', { class: 'file-name', text: f.name }),
    el('div', { class: 'meta', text: f.meta }));
  const row = el('div', { class: 'file-row', 'data-key': f.key || undefined }, chip, text);
  const m = MARKS[f.mark];
  if (m) {
    const mk = el('span', { class: `mark tone-${m[1]}`, role: 'img', 'aria-label': MARK_NAMES[f.mark] });
    mk.append(icon(m[0]));
    row.append(mk);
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

// StatusBadge: a dot and a short phrase, in the status colour.
function statusBadge(s) {
  return el('span', { class: `status-badge tone-${s.tone}` }, el('span', { text: s.text }), el('span', { class: 'dot' }));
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
function closeDialog() {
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
  d.className = `dialog${spec.wide ? ' wide' : ''}`;
  d.setAttribute('aria-labelledby', 'dialog-title');
  show('scrim', true);
  show('dialog', true);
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
