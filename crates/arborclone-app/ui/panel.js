// The tray panel (UI batch 1, D-087). The app works out what to show
// (arborclone_app::panel, from the service's answers); this page draws it
// with the components of DESIGN.md section 11, each built once below.

// ------------------------------------------------------------------ theme
// Light, dark, or as Windows' app mode ("match", the default). Settings'
// Appearance (batch 2) stores the choice under this key.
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
  up_arrow: '<path d="M12 19V5M6 11l6-6 6 6"/>',
  down_arrow: '<path d="M12 5v14M6 13l6 6 6-6"/>',
  warning: '<path d="M12 4.5l8.5 15h-17zM12 10v4.5"/><circle cx="12" cy="17" r=".6" fill="currentColor"/>',
  retry: '<path d="M19 12a7 7 0 1 1-2.1-5M19 4.5V8h-3.5"/>',
  x: '<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>',
  help: '<circle cx="12" cy="12" r="8.5"/><path d="M9.7 9.6a2.4 2.4 0 0 1 4.6.9c0 1.6-2.3 2-2.3 3.5"/><circle cx="12" cy="16.8" r=".6" fill="currentColor"/>',
  power: '<path d="M12 3.5v8M7.2 6.6a7 7 0 1 0 9.6 0"/>',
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
const tip = $('tooltip');
let tipTimer = null;
function showTip(target) {
  const text = target.dataset.tip;
  if (!text) return;
  tip.textContent = text;
  tip.classList.remove('hidden');
  const r = target.getBoundingClientRect();
  const w = tip.offsetWidth;
  const x = Math.max(8, Math.min(window.innerWidth - w - 8, r.left + r.width / 2 - w / 2));
  tip.style.left = `${Math.round(x)}px`;
  tip.style.top = `${Math.round(r.bottom + 8)}px`;
  tip.style.setProperty('--pointer', `${Math.round(r.left + r.width / 2 - x)}px`);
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
// Menu, MenuItem: the More button's menu and a drive's ••• menu.
const menu = $('menu');
let menuFor = null;
function menuOpen() {
  return !menu.classList.contains('hidden');
}
function closeMenu() {
  menu.classList.add('hidden');
  if (menuFor) menuFor.classList.remove('pressed');
  menuFor = null;
}
function openMenu(button, items) {
  hideTip();
  if (menuFor === button) return closeMenu();
  closeMenu();
  const nodes = [];
  for (const it of items) {
    if (it === '-') { nodes.push(el('div', { class: 'menu-sep', role: 'separator' })); continue; }
    const b = el('button', { class: 'menu-item', role: 'menuitem' });
    if (it.icon) b.append(icon(it.icon));
    b.append(el('span', { text: it.label }));
    b.onclick = () => { closeMenu(); it.run(); };
    nodes.push(b);
  }
  menu.replaceChildren(...nodes);
  menu.classList.remove('hidden');
  const r = button.getBoundingClientRect();
  const w = menu.offsetWidth;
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

// ------------------------------------------------------------ components
const MARKS = { up: ['up_arrow', 'info'], down: ['down_arrow', 'info'], ok: ['check', 'ok'], problem: ['warning', 'danger'], retry: ['retry', 'info'] };
const MARK_NAMES = { up: 'Uploading', down: 'Downloading', ok: 'Done', problem: 'Problem', retry: 'Will try again' };

// FileRow: type chip, name, what happened, state mark.
function fileRow(f) {
  const chip = el('span', { class: `chip kind-${f.kind}`, text: f.chip || '' });
  const text = el('div', { class: 'file-text' },
    el('div', { class: 'file-name', text: f.name, title: f.name }),
    el('div', { class: 'meta', text: f.meta }));
  const row = el('div', { class: 'file-row' }, chip, text);
  const m = MARKS[f.mark];
  if (m) {
    const mk = el('span', { class: `mark tone-${m[1]}`, role: 'img', 'aria-label': MARK_NAMES[f.mark] });
    mk.append(icon(m[0]));
    row.append(mk);
  }
  return row;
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

// DriveLine: one drive; opens to show its folder, menu and recent files.
const openDrives = new Set(JSON.parse(sessionStorage.getItem('openDrives') || '[]'));
function driveLine(d) {
  const open = openDrives.has(d.id);
  const head = el('button', { class: 'drive-head', 'aria-expanded': String(open) });
  head.append(icon(open ? 'down' : 'right', 'chevron'), logoTile(d), el('span', { class: 'drive-name', text: d.name, title: d.name }), statusBadge(d.status));
  head.onclick = () => {
    if (openDrives.has(d.id)) openDrives.delete(d.id); else openDrives.add(d.id);
    sessionStorage.setItem('openDrives', JSON.stringify([...openDrives]));
    render();
  };
  const box = el('div', { class: `drive${open ? ' open' : ''}` }, head);
  if (!open) return box;
  const actions = el('div', { class: 'drive-actions' });
  if (d.connected) actions.append(button('ghost', 'Open folder', () => invoke('panel_open_folder', { path: d.folder })));
  actions.append(el('span', { class: 'spacer' }));
  const more = iconButton('more', `More for ${d.name}`, () => openMenu(more, driveMenu(d)));
  more.setAttribute('aria-haspopup', 'menu');
  actions.append(more);
  box.append(actions);
  if (d.recent.length) for (const f of d.recent) box.append(fileRow(f));
  else box.append(el('p', { class: 'empty', text: 'No recent activity' }));
  const all = el('button', { class: 'link', text: `Show all ${d.name} activity` });
  all.onclick = () => { filter.drive_id = d.id; $('filter-drive').value = String(d.id); setTab('activity'); };
  box.append(all);
  return box;
}

function driveMenu(d) {
  const act = (action) => () => invoke('panel_drive', { driveId: d.id, action }).then(refresh, fail);
  if (!d.connected) {
    return [{ label: 'Connect again', run: act('connect') }, '-', { label: 'Remove\u2026', run: act('remove') }];
  }
  return [
    { label: 'Refresh', run: act('refresh') },
    d.paused ? { label: 'Resume', run: act('resume') } : { label: 'Pause', run: act('pause') },
    '-',
    { label: 'Details\u2026', run: act('details') },
    { label: 'Disconnect\u2026', run: act('disconnect') },
    { label: 'Remove\u2026', run: act('remove') },
  ];
}

// NoticeRow: one item on Needs attention, with its actions.
const NOTICE_ICON = { problem: ['warning', 'danger'], conflict: ['warning', 'warn'], action: ['warning', 'warn'], info: ['help', 'muted'] };
const openDetails = new Set();
function noticeRow(n) {
  const [ic, tone] = NOTICE_ICON[n.tone] || NOTICE_ICON.info;
  const badge = el('span', { class: `notice-icon tone-${tone}` });
  badge.append(icon(ic));
  const body = el('div', { class: 'notice-body' }, el('div', { class: 'notice-title', text: n.title }));
  if (n.text) body.append(el('p', { class: 'notice-text', text: n.text }));
  if (n.meta) body.append(el('div', { class: 'meta small', text: n.meta }));
  const id = n.key || `conflict:${n.conflict_id}`;
  if (n.details && openDetails.has(id)) body.append(el('pre', { class: 'details', text: n.details }));
  const actions = el('div', { class: 'notice-actions' });
  n.actions.forEach((a, i) => actions.append(button(i === 0 ? 'secondary' : 'ghost', a.label, () => noticeAction(n, a.id, id))));
  if (n.actions.length) body.append(actions);
  const row = el('div', { class: 'notice card' }, badge, body);
  if (n.key) {
    const x = iconButton('x', 'Dismiss', () => rpc('attention.dismiss', { key: n.key }).then(refresh, fail));
    x.classList.add('dismiss');
    row.append(x);
  }
  return row;
}

async function noticeAction(n, action, id) {
  try {
    switch (action) {
      case 'retry': await rpc('attention.retry', { id: n.op_id }); break;
      case 'details': if (openDetails.has(id)) openDetails.delete(id); else openDetails.add(id); return render();
      case 'show': await invoke('panel_show_in_folder', { path: n.path }); return;
      case 'done': await rpc('conflicts.resolve', { id: n.conflict_id }); break;
      case 'sign_in': await invoke('sign_in_again', { params: { drive_id: n.drive_id } }); break;
      case 'emptied': await rpc('drive.emptied_ok', { drive_id: n.drive_id }); break;
      case 'remove': await invoke('panel_hide'); await invoke('open_window', { page: 'remove', driveId: n.drive_id }); return;
      default: return;
    }
  } catch (e) { fail(e); }
  refresh();
}

// ------------------------------------------------------------------ state
let model = null;
let helpUrl = '';
let tab = 'drives';
let page = 'home';
const filter = { drive_id: null, kind: null };
let shown = true;
let timer = null;

function fail(e) {
  console.warn(errorText(e));
}

// Finished reads of the service, for tests that wait on the page.
let refreshes = 0;
let lastError = '';
async function refresh() {
  try {
    const r = await invoke('panel_state', {
      utcOffsetMin: -new Date().getTimezoneOffset(),
      driveId: filter.drive_id,
      kind: filter.kind,
      scale: window.devicePixelRatio || 1,
    });
    model = r.model;
    helpUrl = r.help_url;
    setMark(r.mark, r.mark_px);
    render();
    lastError = '';
  } catch (e) {
    lastError = errorText(e);
    showDown(lastError);
  }
  refreshes++;
}

function showDown(text) {
  $('status-text').textContent = text;
  $('status').className = 'status tone-danger';
  $('status-percent').textContent = '';
  show('pause', false);
}

// The top bar's mark: the tray's own drawing for this scaling, shown at
// exactly its size in device pixels and on whole device pixels.
function setMark(src, px) {
  const m = $('mark');
  if (!src) { m.src = 'img/arborclone-leaf.svg'; m.style.width = m.style.height = '22px'; return; }
  if (m.getAttribute('src') !== src) m.src = src;
  const css = px / (window.devicePixelRatio || 1);
  m.style.width = m.style.height = `${css}px`;
  snapMark();
}
function snapMark() {
  const m = $('mark');
  const dpr = window.devicePixelRatio || 1;
  m.style.transform = '';
  const r = m.getBoundingClientRect();
  const dx = (Math.round(r.left * dpr) - r.left * dpr) / dpr;
  const dy = (Math.round(r.top * dpr) - r.top * dpr) / dpr;
  if (dx || dy) m.style.transform = `translate(${dx}px, ${dy}px)`;
}
// A move to a screen with another scaling: a new drawing.
matchMedia(`(resolution: ${window.devicePixelRatio}dppx)`).addEventListener('change', () => refresh());

function setTab(t) {
  tab = t;
  $('tab-drives').setAttribute('aria-selected', String(t === 'drives'));
  $('tab-activity').setAttribute('aria-selected', String(t === 'activity'));
  refresh();
}

function setPage(p) {
  page = p;
  closeMenu();
  render();
}

function render() {
  if (!model) return;
  const m = model;
  // Top bar.
  const n = m.attention_count;
  $('badge').textContent = n > 99 ? '99+' : String(n);
  $('badge').classList.toggle('hidden', n === 0);
  $('bell').dataset.tip = n ? `Needs attention \u00b7 ${n}` : 'Needs attention';
  $('bell').setAttribute('aria-label', $('bell').dataset.tip);
  $('trash').dataset.tip = `${APP}'s Trash \u00b7 ${m.trash_count} item${m.trash_count === 1 ? '' : 's'}`;
  $('trash').setAttribute('aria-label', $('trash').dataset.tip);

  // Pages.
  const onAttention = page === 'attention' && m.set_up;
  show('home', !onAttention);
  show('topbar', !onAttention);
  show('attention', onAttention);
  show('tabs', m.set_up);
  show('filters', m.set_up && tab === 'activity');
  show('list', m.set_up);
  show('first-run', !m.set_up);
  $('first-run-root').textContent = m.sync_root || '';

  if (onAttention) renderNotices(m);
  else if (m.set_up && tab === 'drives') $('list').replaceChildren(...m.drives.map(driveLine));
  else if (m.set_up) renderActivity(m);

  // Footer: activity here; the bell and the tray icon show attention.
  const f = m.footer;
  $('status').className = `status tone-${f.tone}`;
  $('status-dot').replaceChildren();
  if (f.tone === 'notsetup') $('status-dot').append(icon('leaf'));
  $('status-text').textContent = f.text;
  $('status-percent').textContent = f.percent === null || f.percent === undefined ? '' : `${f.percent}%`;
  show('pause', !!f.button);
  $('pause').textContent = f.button === 'resume' ? 'Resume all' : 'Pause all';
  fit();
}

function renderActivity(m) {
  // The drive filter lists the drives.
  const sel = $('filter-drive');
  const want = ['', ...m.drives.map((d) => String(d.id))].join(',');
  if (sel.dataset.ids !== want) {
    sel.replaceChildren(el('option', { value: '', text: 'All drives' }), ...m.drives.map((d) => el('option', { value: String(d.id), text: d.name })));
    sel.dataset.ids = want;
  }
  sel.value = filter.drive_id === null ? '' : String(filter.drive_id);
  const nodes = [];
  if (m.in_progress.length) {
    nodes.push(el('h3', { class: 'group', text: 'In progress' }), ...m.in_progress.map(fileRow));
  }
  for (const g of m.groups) nodes.push(el('h3', { class: 'group', text: g.title }), ...g.rows.map(fileRow));
  if (!nodes.length) nodes.push(el('p', { class: 'empty', text: 'No recent activity' }));
  $('list').replaceChildren(...nodes);
}

function renderNotices(m) {
  show('dismiss-all', m.notices.some((n) => n.key));
  if (!m.notices.length) {
    $('notices').replaceChildren(el('p', { class: 'empty', text: 'Nothing needs your attention.' }));
  } else {
    $('notices').replaceChildren(...m.notices.map(noticeRow));
  }
}

// The window is as tall as the page's content, up to its limit; then the
// list scrolls (DESIGN.md section 6).
function fit() {
  requestAnimationFrame(() => {
    const p = $('panel');
    const scroller = [...p.querySelectorAll('.scroll')].find((s) => !s.closest('.hidden') && !s.classList.contains('hidden'));
    let h = p.offsetHeight;
    if (scroller) {
      // The list's own content, which may be shorter than its box.
      const kids = scroller.children;
      const top = scroller.getBoundingClientRect().top;
      const pad = parseFloat(getComputedStyle(scroller).paddingBottom) || 0;
      const content = kids.length ? kids[kids.length - 1].getBoundingClientRect().bottom - top + scroller.scrollTop + pad : 0;
      h = h - scroller.clientHeight + Math.ceil(content);
    }
    invoke('panel_fit', { height: h }).catch(fail);
    snapMark();
  });
}

// ------------------------------------------------------------------ wiring
const openWindow = (pg) => async () => { await invoke('panel_hide'); invoke('open_window', { page: pg }); };
$('add').onclick = openWindow('wizard');
$('first-run-add').onclick = openWindow('wizard');
$('trash').onclick = openWindow('trash');
$('settings').onclick = openWindow('settings');
$('folder').onclick = () => model && model.sync_root && invoke('panel_open_folder', { path: model.sync_root }).catch(fail);
$('bell').onclick = () => setPage(page === 'attention' ? 'home' : 'attention');
$('back').onclick = () => setPage('home');
$('more').onclick = () => openMenu($('more'), [
  { icon: 'help', label: 'Help and feedback', run: async () => { await invoke('panel_hide'); invoke('open_url', { url: helpUrl }); } },
  '-',
  { icon: 'power', label: `Quit ${APP}\u2026`, run: openWindow('quit') },
]);
$('tab-drives').onclick = () => setTab('drives');
$('tab-activity').onclick = () => setTab('activity');
$('tabs').addEventListener('keydown', (e) => {
  if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
    const next = tab === 'drives' ? 'activity' : 'drives';
    setTab(next);
    $(`tab-${next}`).focus();
  }
});
$('filter-drive').onchange = (e) => { filter.drive_id = e.target.value ? Number(e.target.value) : null; refresh(); };
$('filter-kind').onchange = (e) => { filter.kind = e.target.value || null; refresh(); };
$('dismiss-all').onclick = () => rpc('attention.dismiss_all').then(refresh, fail);
$('pause').onclick = () => (model && model.footer.button === 'resume' ? rpc('resume_all') : rpc('pause_all')).then(refresh, fail);

document.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  e.preventDefault();
  if (menuOpen()) { const b = menuFor; closeMenu(); if (b) b.focus(); return; }
  hideTip();
  invoke('panel_hide');
});

// The app tells the page when the panel shows and hides; it reads the
// service every 3 s while shown.
window.onPanelShown = () => {
  shown = true;
  const p = $('panel');
  p.classList.remove('enter');
  void p.offsetWidth;
  p.classList.add('enter');
  refresh();
  clearInterval(timer);
  timer = setInterval(refresh, 3000);
};
window.onPanelHidden = () => {
  shown = false;
  clearInterval(timer);
  closeMenu();
  hideTip();
  // Opens at home next time.
  page = 'home';
};
refresh();
