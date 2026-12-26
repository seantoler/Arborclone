// The tray panel (UI batch 1, D-087; batch 2). The app works out what to
// show (arborclone_app::panel, from the service's answers); this page draws
// it with the components of DESIGN.md section 11 (kit.js).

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
  const box = el('div', { class: `drive${open ? ' open' : ''}${d.connected ? '' : ' disconnected'}` }, head);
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

// Details, Disconnect and Remove open the drive's page in Settings (with
// the question, for the last two).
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
// "Try again" looked and the folder was still not there.
let folderNotFound = false;
function noticeRow(n) {
  const [ic, tone] = NOTICE_ICON[n.tone] || NOTICE_ICON.info;
  const badge = el('span', { class: `notice-icon tone-${tone}` });
  badge.append(icon(ic));
  const body = el('div', { class: 'notice-body' }, el('div', { class: 'notice-title', text: n.title }));
  if (n.text) body.append(el('p', { class: 'notice-text', text: n.text }));
  if (n.meta) body.append(el('div', { class: 'meta small', text: n.meta }));
  const id = n.key || `conflict:${n.conflict_id}`;
  if (n.details && openDetails.has(id)) body.append(el('pre', { class: 'details', text: n.details }));
  if (folderNotFound && n.actions.some((a) => a.id === 'folder_retry')) body.append(el('p', { class: 'notice-text', role: 'status', id: 'folder-not-found', text: NOT_FOUND }));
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
      case 'folder_retry': folderNotFound = !(await rpc('folder.retry')).found; break;
      case 'folder_new': await invoke('panel_hide'); await invoke('open_window', { page: 'settings', section: 'general&ask=new_folder' }); return;
      case 'move_again': await invoke('panel_hide'); await invoke('open_window', { page: 'settings', section: 'general&ask=move_again' }); return;
      case 'move_retry': await rpc('location.move_retry'); break;
      case 'move_cancel': await rpc('location.move_cancel'); break;
      case 'emptied': await rpc('drive.emptied_ok', { drive_id: n.drive_id }); break;
      case 'remove': await invoke('panel_drive', { driveId: n.drive_id, action: 'remove' }); return;
      default: return;
    }
  } catch (e) { fail(e); }
  refresh();
}

// ------------------------------------------------------------------ state
let model = null;
let helpUrl = '';
// The app's own settings, from the service (ask_before_empty).
let ui = {};
let tab = 'drives';
let page = 'home';
const filter = { drive_id: null, kind: null };
let shown = false;
let timer = null;

function fail(e) {
  console.warn(errorText(e));
}

// Finished reads of the service, for tests that wait on the page.
let refreshes = 0;
let answered = 0;
let lastError = '';
// Several questions can be open at once, and their answers can come in
// another order. Each has a number: an answer is left alone once a newer
// question has been answered, whether with a state, "starting" or a failure.
let asked = 0;
let handled = 0;
async function refresh() {
  const mine = ++asked;
  const overtaken = () => mine < handled;
  try {
    const r = await invoke('panel_state', {
      utcOffsetMin: -new Date().getTimezoneOffset(),
      driveId: filter.drive_id,
      kind: filter.kind,
      scale: window.devicePixelRatio || 1,
    });
    if (overtaken()) { refreshes++; return; }
    handled = mine;
    // The service is still being started: asked again in a moment.
    if (r.starting) { showStarting(r.starting); refreshes++; soon(); return; }
    model = r.model;
    answered = Date.now();
    helpUrl = r.help_url;
    if (tab === 'trash') {
      await readSettings(overtaken);
      if (overtaken()) { refreshes++; return; }
    }
    setMark(r.mark, r.mark_px);
    render();
    lastError = '';
  } catch (e) {
    if (overtaken()) { refreshes++; return; }
    handled = mine;
    lastError = errorText(e);
    // In the middle of a move the service starts again on the new folder:
    // what is shown stays until it answers.
    if (!(model && model.moving.now && Date.now() - answered < 60000)) showDown(lastError);
    soon();
  }
  refreshes++;
}

// While nothing answers, the shown panel asks again each second.
let again = null;
function soon() {
  clearTimeout(again);
  if (shown) again = setTimeout(refresh, 1000);
}

// `overtaken`: whether the question these are read for has been overtaken
// by a newer one meanwhile; then they are left alone too.
async function readSettings(overtaken = () => false) {
  try {
    const s = await rpc('settings.get');
    if (overtaken()) return;
    ui = s.ui || {};
    if (ui.appearance && ui.appearance !== localStorage.getItem(THEME_KEY)) setAppearance(ui.appearance);
  } catch (e) { fail(e); }
}
// Asks before emptying unless the person said not to (on by default).
const asksBeforeEmptying = () => ui.ask_before_empty !== false;

function showDown(text) {
  $('status-text').textContent = text;
  $('status').className = 'status tone-danger';
  $('status-percent').textContent = '';
  show('pause', false);
  show('status-figure', false);
  show('status-bar', false);
}
function showStarting(text) {
  showDown(text);
  $('status').className = 'status tone-muted';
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

const TABS = ['drives', 'activity', 'trash'];
function setTab(t) {
  tab = t;
  for (const x of TABS) $(`tab-${x}`).setAttribute('aria-selected', String(t === x));
  $('list').scrollTop = 0;
  refresh();
}

function setPage(p) {
  page = p;
  closeMenu();
  if (dialogOpen()) closeDialog();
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
  $('tab-trash').textContent = m.trash_tab;

  // Pages.
  const onAttention = page === 'attention' && m.set_up;
  show('home', !onAttention);
  show('topbar', !onAttention);
  show('attention', onAttention);
  // While searching, the results take the place of the tabs and lists.
  const s = m.set_up && searching();
  show('search-box', m.set_up);
  show('results', s);
  show('tabs', m.set_up && !s);
  show('filters', m.set_up && !s && tab === 'activity');
  show('trash-head', m.set_up && !s && tab === 'trash' && m.trash.length > 0);
  show('list', m.set_up && !s);
  show('first-run', !m.set_up);
  $('first-run-root').textContent = m.sync_root || '';

  if (onAttention) renderNotices(m);
  else if (m.set_up && tab === 'drives') $('list').replaceChildren(...m.drives.map(driveLine));
  else if (m.set_up && tab === 'trash') renderTrash(m);
  else if (m.set_up) renderActivity(m);
  updateFades($('list'));
  updateFades($('notices'));
  updateFades($('results'));

  // Footer: activity here; the bell and the tray icon show attention.
  const f = m.footer;
  $('status').className = `status tone-${f.tone}`;
  $('status-dot').replaceChildren();
  if (f.tone === 'notsetup') $('status-dot').append(icon('leaf'));
  $('status-text').textContent = f.text;
  $('status-percent').textContent = f.percent === null || f.percent === undefined ? '' : `${f.percent}%`;
  show('pause', !!f.button);
  show('status-figure', !!f.figure);
  $('status-figure').textContent = f.figure || '';
  const bar = f.bar !== null && f.bar !== undefined;
  show('status-bar', bar);
  $('status-bar').replaceChildren(...(bar ? [progressBar(f.bar, f.text)] : []));
  $('pause').textContent = f.button === 'resume' ? 'Resume all' : 'Pause all';
  snapMark();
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

// The Trash tab: each item with Restore; Restore all, Empty Trash.
function renderTrash(m) {
  $('trash-summary').textContent = m.trash_summary;
  // No question to come: no "…" (DESIGN.md section 3).
  $('empty-trash').textContent = asksBeforeEmptying() ? 'Empty Trash\u2026' : 'Empty Trash';
  if (!m.trash.length) {
    const leaf = icon('leaf');
    $('list').replaceChildren(el('div', { class: 'empty-state' }, leaf,
      el('h2', { text: 'The Trash is empty' }),
      el('p', { text: `Files you delete in the ${APP} folder wait here, and stay in the cloud until you empty the Trash.` })));
    return;
  }
  $('list').replaceChildren(...m.trash.map((t) => {
    const row = fileRow({ name: t.name, chip: t.chip, kind: t.kind, meta: t.meta });
    const cloud = el('span', { class: 'mark cloud-mark', role: 'img', 'aria-label': 'Still in the cloud', 'data-tip': 'Still in the cloud' });
    cloud.append(icon('cloud'));
    row.append(cloud, button('ghost', 'Restore', () => rpc('trash.restore', { id: t.id }).then(refresh, fail)));
    return row;
  }));
}

// Empty the Trash: the items shown, never one that came in since.
function emptyTrash() {
  const m = model;
  if (!m || !m.trash.length) return;
  const ids = m.trash.map((t) => t.id);
  const run = async ({ checked }) => {
    if (checked) await rpc('settings.set', { ui: { ask_before_empty: false } }).then((s) => { ui = s.ui || {}; });
    await rpc('trash.empty', { confirm: true, ids });
    refresh();
  };
  if (!asksBeforeEmptying()) return run({ checked: false }).catch(fail);
  const n = m.trash.length;
  const size = m.trash_summary.split(' \u00b7 ').pop();
  openDialog({
    title: 'Empty the Trash?',
    lines: [
      { text: `${n} item${n === 1 ? '' : 's'} (${size}) will be removed from ${n === 1 ? 'its cloud' : 'their clouds'}.` },
      { text: `Where a cloud has a trash of its own, ${n === 1 ? 'it goes' : 'they go'} there, and you can restore ${n === 1 ? 'it' : 'them'} on its website for a while.`, small: true },
    ],
    checkbox: "Don't ask again",
    buttons: [{ label: 'Empty Trash', kind: 'primary', run }, { label: 'Cancel' }],
  });
}

// Quit asks first, in the panel. Signing out of Windows or shutting down
// never comes through here, so it does not ask.
function askQuit() {
  const n = model ? model.uploads : 0;
  const lines = [{ text: `Syncing stops until you open ${APP} again, and cloud-only files won't open while it is closed.` }];
  if (n === 1) lines.push({ text: '1 upload is in progress. It starts again from the beginning next time.', small: true });
  if (n > 1) lines.push({ text: `${n} uploads are in progress. They start again from the beginning next time.`, small: true });
  openDialog({
    title: `Quit ${APP}?`,
    lines,
    buttons: [{ label: `Quit ${APP}`, kind: 'primary', run: async () => { await invoke('quit_app'); return 'keep'; } }, { label: 'Cancel' }],
  });
}

function renderNotices(m) {
  show('dismiss-all', m.notices.some((n) => n.key));
  if (!m.notices.length) {
    $('notices').replaceChildren(el('p', { class: 'empty', text: 'Nothing needs your attention.' }));
  } else {
    $('notices').replaceChildren(...m.notices.map(noticeRow));
  }
}


// ------------------------------------------------------------------ wiring
const openWindow = (pg, section) => async () => { await invoke('panel_hide'); invoke('open_window', { page: pg, section }); };
// Adding a cloud: the first-run window before the folder is chosen,
// Settings' own steps after (the app decides).
$('add').onclick = openWindow('add');
$('first-run-add').onclick = openWindow('add');
// The gear opens Settings at Cloud storage.
$('settings').onclick = openWindow('settings', 'cloud');
$('restore-all').onclick = () => rpc('trash.restore', { all: true }).then(refresh, fail);
$('empty-trash').onclick = emptyTrash;
$('folder').onclick = () => model && model.sync_root && invoke('panel_open_folder', { path: model.sync_root }).catch(fail);
$('bell').onclick = () => setPage(page === 'attention' ? 'home' : 'attention');
$('back').onclick = () => setPage('home');
$('more').onclick = () => openMenu($('more'), [
  { icon: 'help', label: 'Help and feedback', run: async () => { await invoke('panel_hide'); invoke('open_url', { url: helpUrl }); } },
  '-',
  { icon: 'power', label: `Quit ${APP}\u2026`, run: askQuit },
]);
$('tab-drives').onclick = () => setTab('drives');
$('tab-activity').onclick = () => setTab('activity');
$('tab-trash').onclick = () => setTab('trash');
$('tabs').addEventListener('keydown', (e) => {
  if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
    const i = TABS.indexOf(tab) + (e.key === 'ArrowRight' ? 1 : -1);
    const next = TABS[(i + TABS.length) % TABS.length];
    setTab(next);
    $(`tab-${next}`).focus();
  }
});
watchFades($('list'));
watchFades($('notices'));
$('filter-drive').onchange = (e) => { filter.drive_id = e.target.value ? Number(e.target.value) : null; refresh(); };
$('filter-kind').onchange = (e) => { filter.kind = e.target.value || null; refresh(); };
$('dismiss-all').onclick = () => rpc('attention.dismiss_all').then(refresh, fail);
$('pause').onclick = () => (model && model.footer.button === 'resume' ? rpc('resume_all') : rpc('pause_all')).then(refresh, fail);

// ---- Search of file and folder names (SERVICE-BATCH 3.1). A click on a
// result shows it in its folder in Explorer; its menu (right click, or
// the menu key) also opens it.
let searchQ = '';
let searchSeq = 0;
let searchTimer = null;
const searching = () => searchQ !== '';
async function runSearch() {
  const q = $('search').value.trim();
  searchQ = q;
  show('search-clear', !!$('search').value);
  const seq = ++searchSeq;
  if (!q) {
    $('results').replaceChildren();
    $('search-summary').textContent = '';
    render();
    return;
  }
  try {
    const v = await invoke('panel_search', { q });
    if (seq !== searchSeq) return;
    renderResults(v);
  } catch (e) {
    if (seq === searchSeq) $('results').replaceChildren(el('p', { class: 'empty', text: errorText(e) }));
  }
  render();
}
function resultRow(r) {
  const row = fileRow({ name: r.name, chip: r.chip, kind: r.kind, meta: r.meta, mark: r.mark });
  row.tabIndex = 0;
  row.setAttribute('role', 'button');
  const where = { driveId: r.drive_id, path: r.path };
  const showIt = () => invoke('panel_show_result', where).catch(fail);
  const openIt = () => invoke('panel_open_result', { ...where, isDir: r.is_dir }).catch(fail);
  row.onclick = showIt;
  row.oncontextmenu = (e) => {
    e.preventDefault();
    openMenu(row, [{ label: 'Open', run: openIt }, { label: 'Show in folder', run: showIt }]);
  };
  row.onkeydown = (e) => {
    if (e.key === 'Enter') { e.preventDefault(); showIt(); }
    if (e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) { e.preventDefault(); row.oncontextmenu(e); }
  };
  return row;
}
function renderResults(v) {
  const nodes = [];
  if (v.folders.length) nodes.push(el('h3', { class: 'group', text: 'Folders' }), ...v.folders.map(resultRow));
  if (v.files.length) nodes.push(el('h3', { class: 'group', text: 'Files' }), ...v.files.map(resultRow));
  if (!nodes.length) nodes.push(el('p', { class: 'empty', text: v.summary }));
  $('results').replaceChildren(...nodes);
  $('results').scrollTop = 0;
  $('search-summary').textContent = v.summary;
}
function clearSearch() {
  $('search').value = '';
  runSearch();
}
{
  const box = document.querySelector('.search-field');
  box.prepend(icon('search'));
  $('search').oninput = () => { clearTimeout(searchTimer); searchTimer = setTimeout(runSearch, 120); };
  $('search-clear').onclick = () => { clearSearch(); $('search').focus(); };
  watchFades($('results'));
}

document.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape') return;
  e.preventDefault();
  if (menuOpen()) { const b = menuFor; closeMenu(); if (b) b.focus(); return; }
  hideTip();
  // Esc in a search clears it first; the next one hides the panel.
  if (searching() || $('search').value) { clearSearch(); $('search').focus(); return; }
  invoke('panel_hide');
});

// The page reads the service every 3 s while the panel is shown.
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
  timer = null;
  clearTimeout(again);
  closeMenu();
  hideTip();
  if (dialogOpen()) closeDialog();
  // Opens at home next time.
  page = 'home';
};
// The tray menu's Quit: the panel opens with the question.
window.onAskQuit = () => { setPage('home'); askQuit(); };
// The app opens the Needs attention page itself (a click on that
// notification, `--open=attention`).
window.onOpenAttention = () => setPage('attention');
// A click on a notification (SERVICE-BATCH 3.3): the panel at the tab it
// names, `trash` or `activity`, or at home.
window.onOpenTab = (t) => {
  if (searching() || $('search').value) clearSearch();
  setPage('home');
  setTab(TABS.includes(t) ? t : 'drives');
};

// What the app wants of the panel (D-093): asked for once this page has
// loaded, and again when the app says that there is news. So a message
// that came before the page was there is never missed. One question at a
// time, in order.
const OPENS = {
  home: () => window.onOpenTab('drives'),
  attention: () => window.onOpenAttention(),
  trash: () => window.onOpenTab('trash'),
  activity: () => window.onOpenTab('activity'),
  quit: () => window.onAskQuit(),
};
let seen = { shows: 0, hides: 0 };
let asking = Promise.resolve();
window.onPanelNews = () => {
  asking = asking.then(async () => {
    const w = await invoke('panel_wanted');
    if (w.hides !== seen.hides) window.onPanelHidden();
    if (w.shown && w.shows !== seen.shows) window.onPanelShown();
    seen = w;
    if (w.open) OPENS[w.open]();
  }).catch(fail);
  return asking;
};
readSettings().then(refresh);
window.onPanelNews();
