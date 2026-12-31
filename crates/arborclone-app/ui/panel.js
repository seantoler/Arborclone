// The tray panel (UI batch 1, D-087; batch 2). The app works out what to
// show (arborclone_app::panel, from the service's answers); this page draws
// it with the components of DESIGN.md section 11 (kit.js).

// DriveLine: one drive; opens to show its latest files (the feel batch,
// D-136). At rest its words and its dot; pointed at, by the mouse or the
// keyboard, the icons take the place of the words. ••• is always the menu
// of a right click. What needs the person keeps its words, a link, and a
// disconnected drive offers the one thing to do; there ••• takes the place
// of the dot.
const openDrives = new Set(JSON.parse(sessionStorage.getItem('openDrives') || '[]'));
function driveLine(d) {
  const open = openDrives.has(d.id);
  const needs = d.connected && d.status.tone === 'warn';
  const keep = needs || !d.connected;
  const head = el('div', { class: 'drive-head', 'data-key': `drive:${d.id}` });
  head.menu = async () => driveMenu(d, await drivePage(d));
  // The whole row folds the drive out; what is on it lies above it.
  const toggle = el('button', { class: 'open-it', 'aria-expanded': String(open), 'aria-label': `${d.name}, ${d.status.text}`, 'data-part': 'open', 'data-tip': d.name, 'data-tip-more': d.why || d.place, 'data-tip-at': '.drive-name' });
  toggle.onclick = () => {
    if (openDrives.has(d.id)) openDrives.delete(d.id); else openDrives.add(d.id);
    sessionStorage.setItem('openDrives', JSON.stringify([...openDrives]));
    render();
  };
  // The words twice: beside the name, and under it when the drive is open.
  // The ones that don't show can't be reached.
  const says = (part) => (needs ? seeLink(d.status.text, d.notices, part) : d.status.text);
  const words = el('span', { class: `words tone-${d.status.tone}`, inert: open, 'aria-hidden': needs ? undefined : 'true' }, says('needs'));
  const sub = el('div', { class: `sub tone-${d.status.tone}`, inert: !open, 'aria-hidden': needs ? undefined : 'true' }, el('span', {}, says('needs-open')));
  const acts = el('div', { class: 'acts', inert: needs && !open });
  if (d.connected) {
    acts.append(actButton('folder', 'Open folder', 'folder', () => invoke('panel_open_folder', { path: d.folder }).catch(fail)));
    // Left out where the service has no page. Until that is known its place
    // stays empty, so the folder never moves from under the pointer.
    const web = d.web_url || drivePages.get(d.id);
    if (web !== '') {
      const globe = actButton('globe', 'Open on the web', 'web', () => openPage(web).catch(fail));
      globe.classList.toggle('unknown', !web);
      acts.append(globe);
    }
    if (open) lookUpPage(d);
  } else {
    const again = el('button', { class: 'again', 'data-part': 'again', text: 'Connect again' });
    again.onclick = driveAct(d, 'connect');
    acts.append(again);
  }
  if (open || !keep) acts.append(moreButton(d.name));
  head.append(toggle, icon('right', 'chevron'), logoTile(d),
    el('div', { class: 'who' }, el('span', { class: 'drive-name', text: d.name }), sub),
    el('div', { class: 'slot' }, words, acts), el('span', { class: `pt tone-${d.status.tone}` }));
  if (keep && !open) {
    const edge = moreButton(d.name);
    edge.classList.add('edge');
    edge.dataset.part = 'edge';
    head.append(edge);
  }
  const inside = el('div', {});
  d.recent.forEach((f, i) => {
    const row = itemRow(f);
    row.style.setProperty('--i', i);
    inside.append(row);
  });
  if (!d.recent.length) inside.append(el('p', { class: 'empty', text: 'No recent activity' }));
  const all = el('button', { class: 'link', 'data-part': 'all', 'aria-label': `Show all activity of ${d.name}`, text: 'Show all activity' });
  all.style.setProperty('--i', d.recent.length);
  all.onclick = () => { filter.drive_id = d.id; $('filter-drive').value = String(d.id); setTab('activity'); };
  inside.append(all);
  return el('div', { class: `drive${open ? ' open' : ''}${needs ? ' needs' : ''}${keep ? ' keep' : ''}${d.connected ? '' : ' disconnected'}`, 'data-box': `drive:${d.id}` },
    head, el('div', { class: 'fold' }, inside));
}
// Icons on a row, and its •••: the menu of a right click on that row.
function actButton(ic, tipText, part, run) {
  const b = iconButton(ic, tipText, run);
  b.dataset.part = part;
  return b;
}
function moreButton(name) {
  const b = actButton('more', 'More', 'more', (e) => moreMenu(e.currentTarget, e.detail === 0));
  b.setAttribute('aria-label', `More for ${name}`);
  b.setAttribute('aria-haspopup', 'menu');
  return b;
}
// Words that lead to what they are about on Needs attention.
function seeLink(text, ids, part) {
  const b = el('button', { class: 'see', 'data-part': part, 'data-tip': 'See what it is', text });
  b.onclick = () => seeAttention(ids);
  return b;
}
// The drive pointed at: its page is looked up, for the globe.
function lookAtDrive(e) {
  const head = e.target.closest && e.target.closest('.drive-head');
  const d = head && model && model.drives.find((x) => `drive:${x.id}` === head.dataset.key);
  if (d) lookUpPage(d);
}
function lookUpPage(d) {
  if (!d.connected || d.web_url || drivePages.has(d.id) || !mayAskPage(d)) return;
  drivePage(d).then(() => { if (drivePages.has(d.id)) render(); });
}
for (const what of ['pointerover', 'focusin', 'click']) $('list').addEventListener(what, lookAtDrive);

// A drive's page on the web: asked of the service once, which reads it from
// the cloud at most once. '' is none. A cloud that can't be reached is asked
// again after a minute at the earliest, not with every look at the drives.
const drivePages = new Map();
const pageAskedAt = new Map();
const mayAskPage = (d) => performance.now() - (pageAskedAt.get(d.id) ?? -60_000) >= 60_000;
async function drivePage(d) {
  if (!d.connected) return '';
  if (d.web_url) return d.web_url;
  if (!drivePages.has(d.id) && mayAskPage(d)) {
    pageAskedAt.set(d.id, performance.now());
    try { drivePages.set(d.id, (await rpc('drive.web_url', { drive_id: d.id })).url || ''); } catch (e) { console.warn(errorText(e)); }
  }
  return drivePages.get(d.id) || '';
}
async function openPage(url) {
  await invoke('panel_hide');
  await invoke('open_url', { url });
}

// Something from a menu that can't be done after all, in the service's
// words.
function refused(title) {
  return (e) => openDialog({ title, lines: [{ text: errorText(e) }], buttons: [{ label: 'Close', kind: 'primary' }] });
}

// The menu of a file or folder (DESIGN.md section 12): what can't work now
// is left out. `it` is { drive_id, path, name }.
async function itemMenu(it) {
  if (!it.path || it.drive_id === null || it.drive_id === undefined) return [];
  const at = { drive_id: it.drive_id, path: it.path };
  const place = { driveId: it.drive_id, path: it.path };
  const can = await rpc('item.actions', at);
  if (!can || !can.there) return [];
  const items = [
    { label: 'Open', run: () => invoke('panel_open_result', { ...place, isDir: can.is_dir }).catch(refused("Can't open it")) },
    { label: 'Show in folder', run: () => invoke('panel_show_result', place).catch(refused("Can't show it")) },
  ];
  if (can.web_url) items.push({ label: 'Open on the web', run: () => openPage(can.web_url).catch(fail) });
  if (can.download || can.free) items.push('-');
  if (can.download) items.push({ label: 'Download now', run: () => downloadNow(at, it.name).catch(refused("Can't download it now")) });
  if (can.free) items.push({ label: 'Free up space', run: () => freeUp(at, it.name).catch(refused("Can't free up space now")) });
  return items;
}
async function downloadNow(at, name) {
  const r = await rpc('item.download', at);
  if (r && r.started === false) {
    openDialog({
      title: `There isn't enough space on ${r.disk}`,
      lines: [
        { parts: [`Downloading ${name} needs `, { strong: size(r.needed) }, `, and ${r.disk} has `, { strong: size(r.free) }, ' free.'] },
        { text: ROOM_TO_SPARE },
        { text: `Free up at least ${size(r.needed - r.free)} there first. Nothing has been downloaded.` },
      ],
      buttons: [{ label: 'Close', kind: 'primary' }],
    });
  }
  refresh();
}
async function freeUp(at, name) {
  const { left } = await rpc('item.free', at);
  if (left && left.length) {
    const one = left.length === 1;
    openDialog({
      title: one ? '1 file stays on this computer' : `${left.length} files stay on this computer`,
      lines: [
        { text: one ? `${left[0].split('/').pop()} has just been changed, or a program has it open.` : 'They have just been changed, or a program has them open.' },
        { text: `Everything else in ${name} now takes no space here.`, small: true },
      ].slice(0, at.path === left[0] ? 1 : 2),
      buttons: [{ label: 'Close', kind: 'primary' }],
    });
  }
  refresh();
}
// A FileRow with its menu, and on it the icons that take the place of its
// mark when it is pointed at. In the Trash: Restore. Gone: neither.
const GONE = 'This file is no longer available';
function itemRow(f) {
  const acts = [];
  if (f.path && f.now === 'here') {
    acts.push(actButton('folder', 'Show in folder', 'folder', () => invoke('panel_show_result', { driveId: f.drive_id, path: f.path }).catch(refused("Can't show it"))), moreButton(f.name));
  } else if (f.now === 'trash') {
    acts.push(actButton('undo', 'Restore to File Explorer', 'restore', () => restoreItem(f.trash_id)), moreButton(f.name));
  }
  const row = fileRow(f, acts, f.link && [seeLink(f.link.text, [f.link.notice], 'see'), f.meta.slice(f.link.text.length)]);
  if (f.now === 'gone') row.classList.add('gone');
  if (f.path) {
    row.menu = () => rowMenu(f);
    row.tabIndex = 0;
    row.setAttribute('role', 'group');
    row.setAttribute('aria-label', `${f.name}, ${f.meta}`);
    row.setAttribute('aria-haspopup', 'menu');
  }
  return row;
}
async function rowMenu(f) {
  if (f.now === 'gone') return [{ note: GONE }];
  if (f.now === 'trash') {
    return [
      { label: 'Restore to File Explorer', run: () => restoreItem(f.trash_id) },
      { label: 'Show in Trash', run: () => showInTrash(f.trash_id) },
    ];
  }
  return itemMenu(f);
}
const restoreItem = (id) => rpc('trash.restore', { id }).then(refresh, refused("Can't restore it now"));
// The Trash tab with that item in view, lit for a moment.
let toShow = null;
function showInTrash(id) {
  toShow = `trash:${id}`;
  setTab('trash');
}

// Details, Disconnect and Remove open the drive's page in Settings (with
// the question, for the last two).
const driveAct = (d, action) => () => invoke('panel_drive', { driveId: d.id, action }).then(refresh, fail);
function driveMenu(d, page) {
  const act = (action) => driveAct(d, action);
  if (!d.connected) {
    return [{ label: 'Connect again', run: act('connect') }, '-', { label: 'Remove\u2026', run: act('remove') }];
  }
  const web = page ? [{ label: 'Open on the web', run: () => openPage(page).catch(fail) }] : [];
  const see = d.status.tone === 'warn' ? [{ label: 'See what needs attention', run: () => seeAttention(d.notices) }, '-'] : [];
  return [
    ...see,
    { label: 'Open folder', run: () => invoke('panel_open_folder', { path: d.folder }).catch(fail) },
    ...web,
    '-',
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
  const id = n.id;
  if (n.details && openDetails.has(id)) body.append(el('pre', { class: 'details', text: n.details }));
  if (folderNotFound && n.actions.some((a) => a.id === 'folder_retry')) body.append(el('p', { class: 'notice-text', role: 'status', id: 'folder-not-found', text: NOT_FOUND }));
  const actions = el('div', { class: 'notice-actions' });
  n.actions.forEach((a, i) => actions.append(button(i === 0 ? 'secondary' : 'ghost', a.label, () => noticeAction(n, a.id, id))));
  if (n.actions.length) body.append(actions);
  const row = el('div', { class: 'notice card', 'data-key': `notice:${id}` }, badge, body);
  if (n.key) {
    const x = iconButton('x', 'Dismiss', async (e) => {
      const at = e.currentTarget.closest('.notice');
      if (at.classList.contains('folding')) return;
      let away = null;
      if (!calm()) {
        // It folds away, so the ones below move up instead of jumping.
        at.classList.add('folding');
        away = at.animate([{ height: `${at.offsetHeight}px`, opacity: 1 }, { height: '0px', opacity: 0, paddingBlock: '0px', marginBottom: '-8px' }], { duration: 180, easing: 'ease-in-out', fill: 'forwards' });
        await away.finished.catch(() => {});
      }
      await rpc('attention.dismiss', { key: n.key }).catch(fail);
      await refresh();
      // Still there after all: it is shown again.
      if (away) away.cancel();
      at.classList.remove('folding');
    });
    x.dataset.part = 'dismiss';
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
      case 'put_back': await rpc('trash.put_back', { id: n.mass_id }).catch(refused("Can't put them back now")); break;
      case 'leave': await rpc('trash.leave', { id: n.mass_id }); break;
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
// The tab the list shows now; at the next drawing it slides to the chosen
// one, however many were clicked in between. `slides`: as for setPage.
let drawnTab = null;
let slideTab = false;
function setTab(t, slides = true) {
  slideTab = slides && !calm();
  tab = t;
  menuAsked++;
  closeMenu();
  for (const x of TABS) $(`tab-${x}`).setAttribute('aria-selected', String(t === x));
  glide($('tabs'), $(`tab-${t}`), 'tab-line');
  if (t === drawnTab) $('list').scrollTop = 0;
  refresh();
}

// `slides`: the person went there with a click; opening the panel on a page
// shows it at once.
function setPage(p, slides) {
  const byKeys = slides && !!document.querySelector('#topbar :focus-visible, #home :focus-visible, #attention :focus-visible, #footer :focus-visible');
  const old = slides && p !== page && model && model.set_up && !calm() ? leavingPage() : null;
  const moved = p !== page;
  if (p !== 'attention') firstNotices = [];
  page = p;
  closeMenu();
  if (dialogOpen()) closeDialog();
  render();
  // By the keyboard: it goes on at the page that came.
  if (byKeys && moved) $(p === 'attention' ? 'back' : 'bell').focus();
  if (!old) return;
  $('panel').append(old);
  for (const n of old.querySelectorAll('[data-at]')) n.scrollTop = Number(n.dataset.at);
  slide([old], (p === 'attention' ? ['attention'] : ['topbar', 'home']).map($), p === 'attention' ? 1 : -1);
}
// The page shown now, as a picture that slides out over the footer's top.
function leavingPage() {
  for (const g of document.querySelectorAll('.page-leaving, .tab-leaving')) g.remove();
  const g = el('div', { class: 'page-leaving' });
  g.style.bottom = `${$('footer').offsetHeight}px`;
  for (const p of ['topbar', 'home', 'attention'].map($).filter((n) => n.offsetParent)) {
    const c = p.cloneNode(true);
    const [was, now] = [p, c].map((n) => [...n.querySelectorAll('.scroll, input, select')]);
    g.append(c);
    now.forEach((n, i) => { if ('value' in n) n.value = was[i].value; else n.dataset.at = was[i].scrollTop; });
    for (const n of [c, ...c.querySelectorAll('[id], [data-key]')]) { if (n.id === 'notices') n.classList.add('notices'); n.removeAttribute('id'); n.removeAttribute('data-key'); }
  }
  return g;
}

// What the tabs show now, as a picture that slides out.
const TAB_PARTS = ['filters', 'trash-head', 'list'];
function leavingTab() {
  for (const g of document.querySelectorAll('.tab-leaving')) g.remove();
  const parts = TAB_PARTS.map($).filter((n) => n.offsetParent);
  if (!parts.length) return null;
  const g = el('div', { class: 'tab-leaving' });
  g.style.top = `${$('tabs').offsetTop + $('tabs').offsetHeight + 8}px`;
  for (const p of parts) {
    const c = p.cloneNode(true);
    c.removeAttribute('id');
    for (const n of c.querySelectorAll('[id], [data-key]')) { n.removeAttribute('id'); n.removeAttribute('data-key'); }
    c.dataset.at = p.scrollTop;
    g.append(c);
  }
  return g;
}

function render() {
  if (!model) return;
  const m = model;
  const showsTab = page === 'home' && m.set_up && !searching();
  const newTab = showsTab && tab !== drawnTab;
  const sliding = newTab && slideTab && drawnTab !== null ? Math.sign(TABS.indexOf(tab) - TABS.indexOf(drawnTab)) : 0;
  if (showsTab) { drawnTab = tab; slideTab = false; }
  const leaving = sliding ? leavingTab() : null;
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
  renderUpdate(m.update);

  if (onAttention) renderNotices(m);
  else if (m.set_up && tab === 'drives') redraw($('list'), m.drives.map(driveLine));
  else if (m.set_up && tab === 'trash') renderTrash(m);
  else if (m.set_up) renderActivity(m);
  if (m.set_up && !onAttention && !s) glide($('tabs'), $(`tab-${tab}`), 'tab-line', true);
  if (newTab && !document.querySelector('#list > .lit')) $('list').scrollTop = 0;
  if (leaving) {
    $('home').append(leaving);
    for (const n of leaving.children) n.scrollTop = Number(n.dataset.at);
    slide([leaving], TAB_PARTS.map($).filter((n) => n.offsetParent), sliding);
  }
  updateFades($('list'));
  updateFades($('notices'));
  updateFades($('results'));

  // Footer: activity here; the bell and the tray icon show attention.
  const f = m.footer;
  $('status').className = `status tone-${f.tone}`;
  $('status-dot').replaceChildren();
  if (f.tone === 'notsetup') $('status-dot').append(icon('leaf'));
  patchChildren($('status-text'), [f.text === 'Needs attention' && m.set_up ? seeLink(f.text, [], 'needs') : document.createTextNode(f.text)]);
  if (f.why) $('status-text').dataset.tip = f.why; else delete $('status-text').dataset.tip;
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

// The update card (DESIGN.md section 12): ready, waiting for what is under
// way, downloading, installing, done or failed.
let updateAsked = -Infinity;
let updatedTo = null;
function renderUpdate(u) {
  const box = $('update');
  const on = !!u && !!u.state;
  show('update', on);
  if (!on) return;
  const start = () => {
    updateAsked = performance.now();
    rpc('update.install', { version: u.version }).then(refresh, fail);
  };
  const [title, more] = updateWords(u);
  const mark = el('span', { class: 'update-mark' });
  mark.append(icon(u.state === 'failed' ? 'warning' : 'leaf'));
  const text = el('div', { class: 'update-text' }, el('div', { class: 'update-title', text: title }));
  if (more) text.append(el('div', { class: 'meta', text: more }));
  // Each button is a node of its own, so none turns into another one under
  // the pointer.
  const acts = el('div', { class: 'update-actions' });
  const add = (part, b) => { b.dataset.part = part; acts.append(b); };
  if (u.state === 'ready') add('start', button('primary', 'Update now', start));
  // The second click of a double click on Update now is not a Cancel.
  if (u.state === 'waiting') add('cancel', button('ghost', 'Cancel', () => { if (performance.now() - updateAsked > 600) rpc('update.cancel').then(refresh, fail); }));
  if (u.state === 'failed') add('again', button('secondary', 'Try again', start));
  if (u.state === 'done' && u.url) add('news', button('ghost', "What's new", () => openPage(u.url).catch(fail)));
  if (!updateBusy(u)) add('later', iconButton('x', u.state === 'ready' ? 'Later' : 'Dismiss', () => { updatedTo = null; rpc('update.later', { version: u.version }).then(refresh, fail); }));
  const nodes = [mark, text, acts];
  if (u.state === 'downloading') nodes.push(progressBar(u.percent, more));
  box.className = `update ${u.state}`;
  redraw(box, nodes);
  // Its steps are followed each second; the others every three.
  if (updateBusy(u)) soon();
  // Said once: it is gone the next time the panel opens.
  updatedTo = u.state === 'done' && page === 'home' && shown ? u.version : null;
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
    nodes.push(el('h3', { class: 'group', text: 'In progress' }), ...m.in_progress.map(itemRow));
  }
  for (const g of m.groups) nodes.push(el('h3', { class: 'group', text: g.title }), ...g.rows.map(itemRow));
  if (!nodes.length) nodes.push(el('p', { class: 'empty', text: 'No recent activity' }));
  redraw($('list'), nodes);
}

// The Trash tab: each item with Restore and Delete from the cloud; Restore
// all, Empty Trash.
function renderTrash(m) {
  $('trash-summary').textContent = m.trash_summary;
  // No question to come: no "…" (DESIGN.md section 3).
  $('empty-trash').textContent = asksBeforeEmptying() || m.trash.some((t) => t.always_ask) ? 'Empty Trash\u2026' : 'Empty Trash';
  if (!m.trash.length) {
    const leaf = icon('leaf');
    redraw($('list'), [el('div', { class: 'empty-state' }, leaf,
      el('h2', { text: 'The Trash is empty' }),
      el('p', { text: 'Files you delete wait here. They stay in the cloud until you empty the Trash.' }))]);
    return;
  }
  redraw($('list'), m.trash.map(trashRow));
  const row = toShow && byKey(toShow);
  if (row) {
    row.scrollIntoView({ block: 'nearest' });
    row.focus({ preventScroll: true });
    light([toShow]);
  }
  toShow = null;
}
function trashRow(t) {
  const row = fileRow({ name: t.name, chip: t.chip, kind: t.kind, meta: t.meta, place: t.place, key: `trash:${t.id}` });
  row.tabIndex = 0;
  row.setAttribute('role', 'group');
  row.setAttribute('aria-label', `${t.name}, ${t.meta}`);
  row.setAttribute('aria-haspopup', 'menu');
  const restore = () => rpc('trash.restore', { id: t.id }).then(refresh, fail);
  const back = iconButton('undo', 'Restore to File Explorer', () => { if (!trashRests()) restore(); });
  const bin = iconButton('trash', 'Delete from the cloud', () => deleteOne(t));
  bin.classList.add('danger-hover');
  back.dataset.part = 'restore';
  bin.dataset.part = 'delete';
  row.append(el('div', { class: 'row-buttons' }, back, bin));
  row.menu = async () => {
    const web = await rpc('trash.web_url', { id: t.id }).catch(() => null);
    return [
      { label: 'Restore', run: restore },
      ...(web && web.url ? [{ label: 'Open on the web', run: () => openPage(web.url).catch(fail) }] : []),
      '-',
      // No question to come: no "…" (DESIGN.md section 3).
      { label: asksBeforeEmptying() || t.always_ask ? 'Delete from the cloud\u2026' : 'Delete from the cloud', danger: true, run: () => deleteOne(t) },
    ];
  };
  return row;
}

// The rows' buttons do nothing while an item is being deleted, nor for a
// moment after the rows moved up: the second click of a double click would
// land on the next item.
let trashBusy = false;
let trashRestUntil = 0;
const trashRests = () => trashBusy || performance.now() < trashRestUntil;

// What the service says right before `ids` are emptied: files of a mass
// delete that nobody has answered yet are asked about each time, also with
// "Ask before emptying the Trash" off. The rows may be a second old, so the
// service is asked. No answer: nothing is deleted.
async function trashQuestion(ids) {
  trashBusy = true;
  try { return (await rpc('trash.question', { ids })) || {}; } finally { trashBusy = false; }
}

// "Delete from the cloud", for this one item: the one clicked, by its
// number, whatever the list shows by the time it is answered.
async function deleteOne(t) {
  if (trashRests()) return;
  let q;
  try { q = await trashQuestion([t.id]); } catch (e) { return refused("Can't delete it now")(e); }
  const run = async () => {
    if (trashBusy) return;
    trashBusy = true;
    let r;
    try {
      r = await rpc('trash.empty', { confirm: true, ids: [t.id] });
      await refresh();
    } finally {
      trashBusy = false;
      trashRestUntil = performance.now() + 700;
    }
    $('list').focus({ preventScroll: true });
    // Not deleted, and not in the Trash any more: it had changed.
    if (r && r.deleted === 0 && !r.still_working && model && !model.trash.some((x) => x.id === t.id)) {
      setTimeout(() => openDialog({
        title: `${t.name} was put back`,
        lines: [{ text: 'It has changed in the cloud since you deleted it, so it was not deleted there.' }],
        buttons: [{ label: 'Close', kind: 'primary' }],
      }), 0);
    }
  };
  if (!asksBeforeEmptying() && !q.always_ask) return run().catch(refused("Can't delete it now"));
  openDialog({
    title: 'Delete from the cloud?',
    lines: [
      { text: `${t.name}${t.is_dir && t.size ? ' and everything in it' : ''}${t.size ? ` (${t.size})` : ''} will be removed from ${t.drive}.` },
      { text: 'If the cloud has its own trash, you can restore it there for a while.', small: true },
    ],
    buttons: [{ label: 'Delete from the cloud', kind: 'primary', run }, { label: 'Cancel' }],
  });
}

// Empty the Trash: the items shown, never one that came in since.
async function emptyTrash() {
  const m = model;
  if (!m || !m.trash.length || trashBusy) return;
  const ids = m.trash.map((t) => t.id);
  let q;
  try { q = await trashQuestion(ids); } catch (e) { return fail(e); }
  const run = async ({ checked }) => {
    if (checked) await rpc('settings.set', { ui: { ask_before_empty: false } }).then((s) => { ui = s.ui || {}; });
    await rpc('trash.empty', { confirm: true, ids });
    refresh();
  };
  if (!asksBeforeEmptying() && !q.always_ask) return run({ checked: false }).catch(fail);
  const n = m.trash.length;
  const size = m.trash_summary.split(' \u00b7 ').pop();
  openDialog({
    title: 'Empty the Trash?',
    lines: [
      { text: `${n} item${n === 1 ? '' : 's'} (${size}) will be removed from ${n === 1 ? 'its cloud' : 'their clouds'}.` },
      ...(q.includes || []).map((text) => ({ text })),
      { text: `If a cloud has its own trash, you can restore ${n === 1 ? 'it' : 'them'} there for a while.`, small: true },
    ],
    // These files are asked about whatever the setting is, so there is
    // nothing to switch off here.
    checkbox: q.always_ask ? undefined : "Don't ask again",
    buttons: [{ label: 'Empty Trash', kind: 'primary', run }, { label: 'Cancel' }],
  });
}

// Quit asks first, in the panel. Signing out of Windows or shutting down
// never comes through here, so it does not ask.
function askQuit() {
  const n = model ? model.uploads : 0;
  const lines = [{ text: "Syncing stops, and cloud-only files won't open until you start it again." }];
  if (n === 1) lines.push({ text: '1 upload will start over next time.', small: true });
  if (n > 1) lines.push({ text: `${n} uploads will start over next time.`, small: true });
  openDialog({
    title: `Quit ${APP}?`,
    lines,
    buttons: [{ label: `Quit ${APP}`, kind: 'primary', run: async () => { await invoke('quit_app'); return 'keep'; } }, { label: 'Cancel' }],
  });
}

// A link's own items first and lit for a moment; the order stays until the
// page is left.
let firstNotices = [];
function seeAttention(ids) {
  firstNotices = ids;
  setPage('attention', true);
  $('notices').scrollTop = 0;
  light(ids.map((id) => `notice:${id}`));
}
function light(keys) {
  for (const e of keys.map(byKey).filter(Boolean)) {
    e.classList.add('lit');
    setTimeout(() => e.classList.remove('lit'), 1400);
  }
}
function renderNotices(m) {
  show('dismiss-all', m.notices.some((n) => n.key));
  const first = (n) => (firstNotices.includes(n.id) ? 0 : 1);
  const list = [...m.notices].sort((a, b) => first(a) - first(b));
  redraw($('notices'), list.length ? list.map(noticeRow) : [el('p', { class: 'empty', text: 'Nothing needs your attention.' })]);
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
$('bell').onclick = () => setPage(page === 'attention' ? 'home' : 'attention', true);
$('back').onclick = () => setPage('home', true);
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
  const row = fileRow({ name: r.name, chip: r.chip, kind: r.kind, meta: r.meta, mark: r.mark, place: r.place, key: `hit:${r.drive_id}:${r.path}` },
    [actButton('folder', 'Show in folder', 'folder', () => showIt()), moreButton(r.name)]);
  row.tabIndex = 0;
  row.setAttribute('role', 'button');
  const where = { driveId: r.drive_id, path: r.path };
  const showIt = () => invoke('panel_show_result', where).catch(fail);
  row.onclick = (e) => { if (!e.target.closest('button')) showIt(); };
  row.menu = () => itemMenu(r);
  row.setAttribute('aria-haspopup', 'menu');
  row.onkeydown = (e) => {
    if (e.key === 'Enter' && e.target === e.currentTarget) { e.preventDefault(); showIt(); }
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
  menuAsked++;
  if (menuOpen()) { const b = menuFor; closeMenu(); focusRow(b); return; }
  unmark();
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
  menuAsked++;
  closeMenu();
  hideTip();
  if (dialogOpen()) closeDialog();
  stopMotion();
  if (updatedTo) {
    rpc('update.later', { version: updatedTo }).then(refresh, () => {});
    updatedTo = null;
  }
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
  setTab(TABS.includes(t) ? t : 'drives', false);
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
