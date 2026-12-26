// Settings (UI batch 2): General, Cloud storage (and each drive's page),
// Network, Notifications, Advanced, About (and Licenses and credits), and
// the steps to add a cloud (addflow.js). Settings save as they change,
// with no line saying so (DESIGN.md section 12). What the service cannot
// do yet is left out, never shown doing nothing (PROGRESS.md lists it).

let settings = null; // settings.get
let drives = []; // drive.list
let model = null; // the panel's view: each drive's status
let helpUrl = '';
let place = 'cloud';
let flow = null;
let status = null;

const content = $('content');
function fail(e) {
  console.warn(errorText(e));
}

// ------------------------------------------------------------ the pieces
function section(title, lead, ...right) {
  const head = el('div', { class: 'section-head' }, el('div', {}, el('h2', { id: 'section-title', text: title }), ...(lead ? [el('p', { text: lead })] : [])), ...right);
  return head;
}
function crumbs(...parts) {
  const box = el('div', { class: 'crumbs', id: 'page-crumbs' });
  parts.forEach(([text, to], i) => {
    if (i) box.append(el('span', { text: '/' }));
    if (to) {
      const b = el('button', { class: 'crumb', text });
      b.onclick = () => navigate(to);
      box.append(b);
    } else box.append(el('span', { text }));
  });
  return box;
}
// SettingRow: a title, a sentence, and its controls.
function row(title, desc, ...controls) {
  return el('div', { class: 'row' }, el('div', { class: 'text' }, el('div', { class: 'title', text: title }), ...(desc ? [el('div', { class: 'desc', text: desc })] : [])), el('div', { class: 'controls' }, ...controls));
}
function rows(...r) {
  return el('div', { class: 'rows' }, ...r);
}
function toggle(id, on, change) {
  const t = el('input', { type: 'checkbox', class: 'toggle', id, role: 'switch' });
  t.checked = on;
  t.onchange = () => change(t.checked).catch((e) => { t.checked = !t.checked; fail(e); });
  return t;
}
function select(id, options, value, change, label) {
  const s = el('select', { id, 'aria-label': label || id });
  for (const [v, text] of options) s.append(el('option', { value: v, text }));
  s.value = value;
  s.onchange = () => change(s.value).catch(fail);
  return el('label', { class: 'select' }, s);
}
const setUi = async (changes) => {
  const s = await rpc('settings.set', { ui: changes });
  settings = s;
  return s;
};
const ui = () => (settings && settings.ui) || {};

// ------------------------------------------------- The folder is missing
// The app's folder is not where it should be (D-092): said on every
// page until it is back or a new one is chosen. The service looks by
// itself too.
let notFound = false;
function folderMissing() {
  const f = status && status.folder_missing;
  if (!f) { notFound = false; return []; }
  const again = button('secondary', 'Try again', async () => {
    try { notFound = !(await rpc('folder.retry')).found; } catch (e) { fail(e); }
    refresh();
  });
  again.id = 'folder-retry';
  const fresh = button('ghost', 'Start with a new folder\u2026', askNewFolder);
  fresh.id = 'folder-new';
  const badge = el('span', { class: 'tone-danger' });
  badge.append(icon('warning'));
  return [el('div', { class: 'folder-missing', id: 'folder-missing', role: 'alert' }, badge,
    el('div', {},
      el('div', { class: 'title', text: `Can't find the ${APP} folder` }),
      el('p', { class: 'desc', text: f.path
        ? `It should be at ${f.path}. Syncing is paused, and nothing has been deleted.`
        : `${APP} doesn't know where it is any more. Syncing is paused, and nothing has been deleted.` }),
      ...(notFound ? [el('p', { class: 'desc', id: 'folder-not-found', role: 'status', text: NOT_FOUND })] : []),
      el('div', { class: 'folder-missing-actions' }, again, fresh)))];
}
// Asks first, and names what has not been uploaded; the folder is picked
// after that. The rules for the place are the first run's.
function askNewFolder() {
  const f = status && status.folder_missing;
  if (!f) return;
  const n = f.unsynced.length;
  const body = n ? [
    el('p', { id: 'folder-unsynced', text: `${plural(n, 'file has', 'files have')} changes that were not uploaded yet, only in the old folder:` }),
    el('ul', { class: 'small', id: 'folder-unsynced-list' }, ...f.unsynced.slice(0, 8).map((u) => el('li', { text: `${u.drive} \u203a ${u.path}` })), ...(n > 8 ? [el('li', { text: `and ${n - 8} more` })] : [])),
  ] : [];
  openDialog({
    title: 'Start with a new folder?',
    lines: [
      { text: `${APP} stops looking for the old folder and disconnects every cloud drive. You can connect them again in the new folder.` },
      { text: 'Nothing is deleted from a cloud. The old folder is left as it is.' },
    ],
    body,
    buttons: [{ label: 'Choose a folder\u2026', kind: 'primary', run: async () => {
      const picked = await invoke('pick_folder', { start: f.path });
      if (!picked) return 'keep';
      // A folder that cannot be used itself (it has files in it): one
      // with the app's name inside it, as in the first run.
      let r = await rpc('folder.start_new', { path: picked });
      const why = r.reason;
      if (!r.ok) r = await rpc('folder.start_new', { path: `${picked.replace(/[\\/]+$/, '')}\\${APP}` });
      if (!r.ok) throw new Error(why);
      const done = await rpc('folder.start_new', { path: r.path, confirm: true });
      if (!done.ok) throw new Error(done.reason);
      await invoke('wait_service', { path: String(done.path) });
      await refresh();
      openDialog({
        title: 'Your new folder is ready',
        lines: [{ text: `The ${APP} folder is now ${done.path}.` }, { text: 'Connect your drives again under Cloud storage.' }],
        buttons: [{ label: 'Close', kind: 'primary', run: () => navigate('cloud') }],
      });
      return 'keep';
    } }, { label: 'Cancel' }],
  });
}

// ----------------------------------------------------------------- General
const POLL = [[1, 'Every minute'], [2, 'Every 2 minutes'], [5, 'Every 5 minutes'], [10, 'Every 10 minutes'], [15, 'Every 15 minutes'], [30, 'Every 30 minutes'], [60, 'Every hour']];
async function general() {
  const auto = await invoke('autostart_get').catch(() => false);
  const appearance = ui().appearance || 'match';
  let poll = settings.poll_minutes;
  const polls = POLL.slice();
  if (!polls.some(([m]) => m === poll)) polls.push([poll, `Every ${poll} minutes`]);
  const mine = (settings.ignore || []).length;
  const builtin = settings.builtin_ignore || [];
  const open = button('secondary', 'Open', () => invoke('open_path', { path: settings.sync_root }).catch(fail));
  open.id = 'open-root';
  const move = button('secondary', 'Move\u2026', chooseNewPlace);
  move.id = 'move-root';
  // Nothing to open or to move until it is found again.
  open.disabled = move.disabled = !!(status && status.folder_missing);
  const edit = button('secondary', 'Edit list\u2026', editIgnore);
  edit.id = 'edit-ignore';
  return [
    section('General'),
    rows(
      row(`Start ${APP} when I sign in`, 'Your cloud drives are ready as soon as the computer is.',
        toggle('autostart', auto, async (on) => { await invoke('autostart_set', { on }); })),
      row('Appearance', 'Light, dark, or system. System follows Windows.',
        select('appearance', [['light', 'Light'], ['dark', 'Dark'], ['match', 'System']], appearance, async (v) => {
          setAppearance(v);
          await setUi({ appearance: v });
        }, 'Appearance')),
    ),
    movingCard() || rows(row(`${APP} folder`, `${settings.sync_root} \u00b7 every cloud drive is a folder inside it.`, open, move)),
    rows(
      row('Check each cloud for changes', 'Changes you make on this computer upload within seconds. Opening a folder also checks it.',
        select('poll', polls.map(([m, t]) => [String(m), t]), String(poll), async (v) => { settings = await rpc('settings.set', { poll_minutes: Number(v) }); }, 'Check each cloud for changes')),
      row('Files that never upload', ignoreSummary(builtin, mine), edit),
      row('Ask before emptying the Trash', 'Shows how many items will be removed from their clouds, so you can check first.',
        toggle('ask-before-empty', ui().ask_before_empty !== false, (on) => setUi({ ask_before_empty: on }))),
      // SERVICE-BATCH 3.2: kept by the service, which empties the Trash
      // once an hour by the same rules as Empty Trash; Never first.
      row('Empty the Trash by itself', `Off unless you choose a time. Files in ${APP}'s Trash are then deleted from the cloud after waiting that long.`,
        select('auto-empty', [['never', 'Never'], ['7', 'After 7 days'], ['30', 'After 30 days'], ['90', 'After 90 days']],
          settings.trash_auto_empty_days ? String(settings.trash_auto_empty_days) : 'never',
          async (v) => { settings = await rpc('settings.set', { trash_auto_empty_days: v === 'never' ? null : Number(v) }); },
          'Empty the Trash by itself')),
    ),
  ];
}
// "temporary files" stands for the patterns of programs' temporary files.
const TEMP_PATTERNS = ['~$*', '.~lock.*', '*.tmp', '*.partial', '*.crdownload'];
function ignoreSummary(builtin, mine) {
  const named = [];
  if (TEMP_PATTERNS.some((p) => builtin.includes(p))) named.push('temporary files');
  for (const p of ['.DS_Store', 'Thumbs.db']) if (builtin.includes(p)) named.push(p);
  const covered = builtin.filter((p) => TEMP_PATTERNS.includes(p) || p === '.DS_Store' || p === 'Thumbs.db').length;
  const rest = builtin.length - covered;
  let t = `Always skipped: ${named.join(', ')}${rest > 0 ? ` and ${rest} more` : ''}.`;
  t += mine ? ` You have added ${mine} of your own.` : ' You have not added any of your own.';
  return t;
}
function editIgnore() {
  const mine = (settings.ignore || []).slice();
  const list = el('div', { class: 'mine', id: 'ignore-mine' });
  const input = el('input', { type: 'text', id: 'ignore-add', placeholder: 'A name or pattern, like *.bak', 'aria-label': 'A name or pattern', spellcheck: 'false' });
  const err = el('div', { class: 'error hidden', role: 'alert' });
  async function save(next) {
    settings = await rpc('settings.set', { ignore: next });
    mine.splice(0, mine.length, ...(settings.ignore || []));
    draw();
  }
  function draw() {
    list.replaceChildren(...mine.map((p) => {
      const x = iconButton('x', `Remove ${p}`, () => save(mine.filter((q) => q !== p)).catch((e) => { err.textContent = errorText(e); err.classList.remove('hidden'); }));
      return el('div', { class: 'mine-row' }, el('span', { text: p }), x);
    }));
    if (!mine.length) list.append(el('p', { class: 'small', text: 'None yet.' }));
  }
  draw();
  const add = button('secondary', 'Add', async () => {
    const p = input.value.trim();
    if (!p || mine.includes(p)) return;
    try { await save([...mine, p]); input.value = ''; input.focus(); } catch (e) { err.textContent = errorText(e); err.classList.remove('hidden'); }
  });
  add.id = 'ignore-add-button';
  input.addEventListener('keydown', (e) => { if (e.key === 'Enter') add.click(); });
  openDialog({
    title: 'Files that never upload',
    wide: true,
    lines: [{ text: 'These stay on this computer and are never sent to a cloud.' }],
    body: [
      el('p', { class: 'label-caps', text: 'Always skipped' }),
      el('div', { class: 'chips', id: 'ignore-builtin' }, ...(settings.builtin_ignore || []).map((p) => el('span', { class: 'code-chip', text: p.replace('\r', '') }))),
      el('p', { class: 'label-caps', text: 'Yours' }),
      list,
      el('div', { class: 'add-line' }, el('label', { class: 'field' }, input), add),
      el('p', { class: 'small', text: 'Use * for any run of characters. Files that are already in a cloud stay there.' }),
      err,
    ],
    buttons: [{ label: 'Done', kind: 'primary', run: () => render() }],
  });
  input.focus();
}

// ------------------------------------------------------------ Cloud storage
function scopeText(d) {
  if (d.state !== 'connected') return 'downloaded files stay in its folder';
  return d.cloud_folder ? `only \u201c${d.cloud_folder.split('/').pop()}\u201d` : 'the whole cloud';
}
function statusOf(d) {
  const m = model && model.drives.find((x) => x.id === d.id);
  return m ? m.status : { text: d.state === 'connected' ? '' : 'Disconnected', tone: d.state === 'connected' ? 'muted' : 'hollow' };
}
function tileOf(d) {
  const m = model && model.drives.find((x) => x.id === d.id);
  if (m && m.logo) return el('img', { class: 'logo-tile', src: `logos/${m.logo}`, alt: '' });
  return el('span', { class: 'logo-tile letter', text: (m && m.letter) || d.service.charAt(0).toUpperCase(), 'aria-hidden': 'true' });
}
function cloudStorage() {
  const add = button('primary', 'Add cloud storage', () => navigate('add'));
  add.id = 'add-cloud';
  const out = [section('Cloud storage', `Each cloud drive appears as a folder inside your ${APP} folder.`, add)];
  if (!drives.length) {
    out.push(el('div', { class: 'rows' }, el('div', { class: 'empty-state' }, icon('leaf'), el('h2', { text: 'No cloud drives yet' }), el('p', { text: `Add one and it appears as a folder inside your ${APP} folder.` }))));
    return out;
  }
  const list = el('div', { class: 'rows', id: 'drive-rows' });
  for (const d of drives) {
    const s = statusOf(d);
    const name = el('button', { class: 'open-drive', 'data-drive': String(d.id) },
      el('span', { class: 'title', text: d.name }),
      el('span', { class: 'status-line' }, el('span', { class: `dot tone-${s.tone}` }), el('span', { text: `${s.text} \u00b7 ${scopeText(d)}` })));
    name.onclick = () => navigate(`drive=${d.id}`);
    const folder = iconButton('folder', `Open ${d.name} folder`, () => invoke('open_path', { path: d.folder }).catch(fail));
    const more = iconButton('more', `More for ${d.name}`, () => openMenu(more, driveMenu(d)));
    more.setAttribute('aria-haspopup', 'menu');
    list.append(el('div', { class: `drive-row${d.state === 'connected' ? '' : ' disconnected'}` }, tileOf(d), name, ...(d.state === 'connected' ? [folder] : []), more));
  }
  out.push(list, el('p', { class: 'note', text: 'Open a drive to pause, disconnect or remove it. Removing a drive never deletes anything from the cloud.' }));
  return out;
}
function driveMenu(d) {
  const items = [{ label: 'Open its page', run: () => navigate(`drive=${d.id}`) }];
  if (d.state === 'connected') {
    items.push(d.paused ? { label: 'Resume syncing', run: () => rpc('drive.resume', { drive_id: d.id }).then(refresh, fail) } : { label: 'Pause syncing', run: () => rpc('drive.pause', { drive_id: d.id }).then(refresh, fail) });
    items.push('-', { label: 'Disconnect\u2026', run: () => askDisconnect(d) });
  }
  items.push({ label: 'Remove\u2026', run: () => askRemove(d) });
  return items;
}

// ------------------------------------------------------------ a drive's page
function drivePage(id, ask) {
  const d = drives.find((x) => x.id === id);
  if (!d) {
    return [crumbs(['Cloud storage', 'cloud'], ['Not found']), el('p', { class: 'note', id: 'drive-gone', text: `This cloud drive is not in ${APP} any more.` })];
  }
  const s = statusOf(d);
  const connected = d.state === 'connected';
  const actions = el('div', { class: 'actions-line' });
  if (connected) {
    actions.append(button('secondary', 'Open folder', () => invoke('open_path', { path: d.folder }).catch(fail)));
    actions.append(webButton(d));
    const pause = button('secondary', d.paused ? 'Resume syncing' : 'Pause syncing', () => rpc(d.paused ? 'drive.resume' : 'drive.pause', { drive_id: d.id }).then(refresh, fail));
    pause.id = 'drive-pause';
    actions.append(pause);
  } else {
    const again = button('secondary', 'Connect again', () => invoke('panel_drive', { driveId: d.id, action: 'connect' }).then(refresh, fail));
    again.id = 'drive-connect';
    actions.append(again);
  }
  const rename = button('secondary', 'Rename\u2026', () => askRename(d));
  rename.id = 'drive-rename';
  const signIn = button('ghost', 'Sign in again', () => invoke('sign_in_again', { params: { drive_id: d.id } }).then(refresh, fail));
  signIn.id = 'drive-sign-in';
  const disc = button('secondary', 'Disconnect\u2026', () => askDisconnect(d));
  disc.id = 'drive-disconnect';
  const rem = button('danger', 'Remove\u2026', () => askRemove(d));
  rem.id = 'drive-remove';
  const owner = { onedrive: 'Microsoft', drive: 'Google' }[d.type];
  const out = [
    crumbs(['Cloud storage', 'cloud'], [d.name]),
    el('div', { class: 'drive-head' }, el('span', { class: 'big-tile' }, tileOf(d)),
      el('div', {}, el('h2', { id: 'drive-title', text: d.name }),
        el('div', { class: 'status-line' }, el('span', { class: `dot tone-${s.tone}` }), el('span', { class: `tone-${s.tone === 'warn' ? 'warn' : 'muted'}`, id: 'drive-status', text: s.text }),
          ...(d.last_checked_at ? [el('span', { class: 'tone-muted', id: 'drive-checked', text: ` \u00b7 checked ${agoText(d.last_checked_at)}` })] : [])))),
    actions,
    el('h3', { class: 'group-title', text: 'What it syncs' }),
    rows(
      row('Cloud folder', d.cloud_folder ? `Only \u201c${d.cloud_folder}\u201d in ${cloudOf(d)}. Nothing outside it is shown, downloaded, uploaded or deleted.` : `All of ${cloudOf(d)}: every file and folder in it.`),
      row('On this computer', d.folder, rename),
      // A sign-in by token or form has no account to name.
      ...(d.account || BROWSER_SIGN_IN.includes(d.type) ? [row('Account', accountText(d, owner), ...(connected && BROWSER_SIGN_IN.includes(d.type) ? [signIn] : []))] : []),
      ...(connected ? [storageRow(d)] : []),
    ),
    el('h3', { class: 'group-title', text: 'Changes' }),
    rows(
      row('Check for changes', 'Changes you make here upload within seconds.', intervalMenu(d)),
      row('How changes are found', d.compared_by_text || ''),
    ),
    el('h3', { class: 'group-title', text: 'Stop syncing' }),
    rows(
      ...(connected ? [row('Disconnect', `Stops syncing. Downloaded files stay in the folder, and you can connect it again later. Nothing is deleted from ${cloudOf(d)}.`, disc)] : []),
      row('Remove', `Stops syncing and removes its folder from this computer; downloaded files go to the Recycle Bin. Nothing is deleted from ${cloudOf(d)}.`, rem),
    ),
  ];
  if (ask === 'disconnect' && connected) setTimeout(() => askDisconnect(d));
  if (ask === 'remove') setTimeout(() => askRemove(d));
  if (ask === 'rename') setTimeout(() => askRename(d));
  return out;
}

// Open on the web (service batch 1.1): shown only where the drive has a
// page on its service's website. Known from the drive list, or asked once
// (the service lists the folder around it for its ID, then keeps it).
function webButton(d) {
  const b = button('secondary', 'Open on the web', () => invoke('open_url', { url: b.dataset.url }).catch(fail));
  b.id = 'drive-web';
  const show = (url) => {
    if (!url) return;
    b.dataset.url = url;
    b.classList.remove('hidden');
  };
  b.classList.add('hidden');
  if (d.web_url) show(d.web_url);
  else rpc('drive.web_url', { drive_id: d.id }).then((r) => show(r && r.url), () => {});
  return b;
}

// A drive's own check interval, "Same as General" first (service batch 1.5).
function intervalMenu(d) {
  const own = d.interval_minutes;
  const opts = [['general', 'Same as General'], ...POLL.map(([m, t]) => [String(m), t])];
  if (own && !POLL.some(([m]) => m === own)) opts.push([String(own), `Every ${own} minutes`]);
  return select('drive-interval', opts, own ? String(own) : 'general', async (v) => {
    await rpc('drive.set_interval', { drive_id: d.id, minutes: v === 'general' ? null : Number(v) });
    await refresh();
  }, 'Check for changes');
}

// "Cloud storage used" with its bar (service batch 1.4). The figures come
// from the service, which asks the cloud at most once every 10 minutes; a
// service that reports no total leaves the row out.
function storageRow(d) {
  const figure = el('span', { class: 'tone-muted', id: 'storage-figure' });
  const bar = progressBar(0);
  const r = el('div', { class: 'row storage-row hidden', id: 'storage-row' },
    el('div', { class: 'storage-top' }, el('span', { class: 'title', text: 'Cloud storage used' }), figure),
    bar);
  rpc('drive.about', { drive_id: d.id }).then((a) => {
    if (!a || !a.total || a.used === null || a.used === undefined) return;
    figure.textContent = `${storageSize(a.used)} of ${storageSize(a.total)}`;
    bar.firstChild.style.width = `${Math.max(1, Math.min(100, (a.used / a.total) * 100)).toFixed(1)}%`;
    r.classList.remove('hidden');
  }, () => {});
  return r;
}
// "38.2 GB", "1 TB": one decimal below 100, none for a whole number.
function storageSize(n) {
  const u = ['bytes', 'KB', 'MB', 'GB', 'TB', 'PB'];
  let i = 0;
  let x = n;
  while (x >= 1024 && i < u.length - 1) { x /= 1024; i++; }
  const t = i === 0 || x >= 100 || Math.abs(x - Math.round(x)) < 0.05 ? String(Math.round(x)) : x.toFixed(1);
  return `${t} ${u[i]}`;
}
// "2 minutes ago", "1 hour ago", "3 days ago".
function agoText(at) {
  const s = Math.max(0, (Date.now() - at) / 1000);
  const n = (v, one, many) => `${v} ${v === 1 ? one : many} ago`;
  if (s < 60) return 'just now';
  if (s < 3600) return n(Math.floor(s / 60), 'minute', 'minutes');
  if (s < 86400) return n(Math.floor(s / 3600), 'hour', 'hours');
  return n(Math.floor(s / 86400), 'day', 'days');
}

// The service's name as people know it. The service sends rclone's type
// name where it has no name of its own (and for a drive whose real cloud
// is not known yet, such as one made from another sign-in): then "the
// cloud". No rclone type name shows outside Advanced.
function cloudOf(d) {
  if (!d || !d.service) return 'the cloud';
  // The service underneath any alias or other wrapper (service batch 2.5);
  // a folder on this computer is still "the cloud" in these sentences.
  const t = d.service_type || d.type;
  if (t === 'local' || WRAPPED.includes(t)) return 'the cloud';
  if (d.service !== t) return d.service;
  return NAMES[t] || 'the cloud';
}
const WRAPPED = ['alias', 'crypt', 'chunker', 'compress', 'hasher', 'union', 'combine'];
// Services whose sign-in happens in the browser, so it can be done again.
const BROWSER_SIGN_IN = ['onedrive', 'drive', 'dropbox', 'box', 'pcloud', 'yandex', 'zoho', 'hidrive', 'jottacloud', 'sharefile', 'putio', 'premiumizeme'];
function accountText(d, owner) {
  const whose = owner ? `The ${owner} account` : 'The account';
  if (!d.account) return `${whose} this drive signed in with.`;
  return d.account_kind === 'email' ? `${whose} ${d.account}.` : `${whose} of ${d.account}.`;
}
const plural = (n, one, many) => `${n} ${n === 1 ? one : many}`;
function askDisconnect(d) {
  openDialog({
    title: `Disconnect ${d.name}?`,
    lines: [
      { text: `${APP} stops syncing this drive. Files already downloaded stay in its folder, and you can connect it again later.` },
      { text: `Nothing is deleted from ${cloudOf(d)}.` },
    ],
    // It can take 15 to 20 seconds: nothing can be pressed meanwhile, and
    // the dialog says so (retest item 7).
    buttons: [{ label: 'Disconnect', kind: 'primary', run: async () => {
      const busy = el('p', { class: 'small', id: 'dialog-busy', role: 'status', text: 'Disconnecting\u2026 This can take a few seconds.' });
      $('dialog').querySelector('.dialog-buttons').before(busy);
      await rpc('drive.remove', { drive_id: d.id });
      await refresh();
      openDialog({ title: `${d.name} is disconnected`, lines: [{ text: 'Its files on this computer are still in its folder.' }], buttons: [{ label: 'Close', kind: 'primary' }] });
      return 'keep';
    } }, { label: 'Cancel' }],
  });
}

// Remove says what really happens (the owner, 19 Dec): the downloaded files
// go to the Recycle Bin, the folder is removed, a file not yet uploaded
// stops it until it is uploaded or kept, and the sign-in goes only if
// the app made it and no other drive uses it.
let removeTimer = null;
async function askRemove(d, preview) {
  clearTimeout(removeTimer);
  let p = preview;
  if (!p) {
    try { p = await rpc('drive.remove_preview', { drive_id: d.id }); } catch (e) { fail(e); return; }
  }
  const n = p.unsynced.length;
  const lines = [
    { text: p.folder_files
      ? `${APP} stops syncing this drive and takes it off the list. Its folder is removed from this computer, and the ${plural(p.folder_files, 'file', 'files')} downloaded to it go to the Windows Recycle Bin.`
      : `${APP} stops syncing this drive and takes it off the list. Its folder, which holds no downloaded files, is removed from this computer.` },
    { text: `Nothing is deleted from ${cloudOf(d)}.` },
  ];
  if (p.trash) lines.push({ small: true, text: `${plural(p.trash, 'item', 'items')} waiting in ${APP}'s Trash for this drive ${p.trash === 1 ? 'is' : 'are'} taken out of the Trash and ${p.trash === 1 ? 'stays' : 'stay'} in ${cloudOf(d)}.` });
  lines.push({ small: true, text: p.sign_in_copy
    ? `${APP} also deletes its copy of the sign-in to ${cloudOf(d)}, which no other drive uses. The sign-in in your own rclone settings stays.`
    : p.deletes_sign_in
    ? `${APP} also deletes its sign-in to ${cloudOf(d)}, which it made and no other drive uses.`
    : `The sign-in to ${cloudOf(d)} stays: another drive uses it, or ${APP} did not make it.` });
  const body = [];
  if (n) {
    lines.push({ small: true, text: `${plural(n, 'file has', 'files have')} not finished uploading. Remove waits until ${n === 1 ? 'it is' : 'they are'} uploaded, or keep ${n === 1 ? 'it' : 'them'} in a Recovered folder on this computer and remove now.` });
    const ul = el('ul', { class: 'small', id: 'remove-unsynced' }, ...p.unsynced.slice(0, 6).map((f) => el('li', { text: f })));
    if (n > 6) ul.append(el('li', { text: `and ${n - 6} more` }));
    body.push(ul);
  }
  const go = (keep) => async () => {
    const r = await rpc('drive.remove_for_good', { drive_id: d.id, keep_unsynced: keep });
    clearTimeout(removeTimer);
    let t = `Nothing was deleted from ${cloudOf(d)}.`;
    if (r.recycled) t += ` ${plural(r.recycled, 'downloaded file is', 'downloaded files are')} in the Windows Recycle Bin.`;
    if (r.recovered) t += ` ${plural(r.kept_in_recovered, 'file', 'files')} not uploaded ${r.kept_in_recovered === 1 ? 'is' : 'are'} kept in ${r.recovered}.`;
    if (place.startsWith('drive=')) place = 'cloud';
    await refresh();
    openDialog({ title: `${r.name || d.name} is removed`, lines: [{ text: t }], buttons: [{ label: 'Close', kind: 'primary' }] });
    return 'keep';
  };
  openDialog({
    title: `Remove ${d.name}?`,
    lines,
    body,
    buttons: n
      ? [{ label: 'Keep them and remove', kind: 'danger', run: go(true) }, { label: 'Cancel' }]
      : [{ label: 'Remove', kind: 'danger', run: go(false) }, { label: 'Cancel' }],
  });
  // While files wait to upload, the question updates by itself.
  if (n) {
    removeTimer = setTimeout(async () => {
      const t = $('dialog-title');
      if (!dialogOpen() || !t || t.textContent !== `Remove ${d.name}?`) return;
      try { await askRemove(d, await rpc('drive.remove_preview', { drive_id: d.id })); } catch (e) { fail(e); }
    }, 5000);
  }
}

function askRename(d) {
  const r = openDialog({
    title: `Rename ${d.name}`,
    field: { label: 'New name', value: d.name },
    lines: [],
    body: [el('p', { text: `This also renames its folder inside ${APP}.` }), el('p', { text: `Nothing in ${cloudOf(d)} is renamed.` })],
    buttons: [{ label: 'Rename', kind: 'primary', run: async ({ value }) => {
      const name = value.trim();
      if (!name || name === d.name) return;
      await rpc('drive.rename', { drive_id: d.id, new_name: name });
      await refresh();
    } }, { label: 'Cancel' }],
  });
  // The field comes first, as in the frame.
  const title = $('dialog-title');
  title.after(r.input.parentElement);
}

// ---------------------------------------------------------------- Network
const SPEEDS = [['off', 'No limit'], ['256k', '256 KB/s'], ['512k', '512 KB/s'], ['1M', '1 MB/s'], ['2M', '2 MB/s'], ['4M', '4 MB/s'], ['8M', '8 MB/s'], ['16M', '16 MB/s'], ['32M', '32 MB/s']];
// The service keeps one rate for rclone: "UP:DOWN", or one for both.
function speeds() {
  const raw = (settings.bandwidth_limit || 'off').trim();
  const [up, down] = raw.includes(':') ? raw.split(':') : [raw, raw];
  return { up: up || 'off', down: down || 'off' };
}
function speedText(v) {
  const k = SPEEDS.find(([x]) => x.toLowerCase() === v.toLowerCase());
  return k ? k[1] : v.replace(/k$/i, ' KB/s').replace(/M$/i, ' MB/s');
}
let saving = Promise.resolve();
function network() {
  const now = speeds();
  const opts = (v) => (SPEEDS.some(([x]) => x.toLowerCase() === v.toLowerCase()) ? SPEEDS : [...SPEEDS, [v, speedText(v)]]);
  // Both fields make the rate, saved one change after another, so two
  // quick changes never undo each other.
  const set = () => {
    const up = $('upload-speed').value;
    const down = $('download-speed').value;
    const rate = up === 'off' && down === 'off' ? 'off' : `${up}:${down}`;
    saving = saving.catch(() => {}).then(async () => { settings = await rpc('settings.set', { bandwidth_limit: rate }); });
    return saving;
  };
  const val = (v) => (opts(v).find(([x]) => x.toLowerCase() === v.toLowerCase()) || [v])[0];
  return [
    section('Network'),
    rows(
      row('Upload speed', 'Limit how fast files go to the cloud.', select('upload-speed', opts(now.up), val(now.up), set, 'Upload speed')),
      row('Download speed', 'Limit how fast files come to this computer.', select('download-speed', opts(now.down), val(now.down), set, 'Download speed')),
    ),
    // Service batch 1.3: the service asks Windows not to sleep while
    // there is work, and lets go when it is done or paused.
    rows(row('Keep this computer awake while syncing', 'Stops the computer from sleeping until uploads and downloads finish.',
      toggle('keep-awake', !!settings.keep_awake, async (on) => { settings = await rpc('settings.set', { keep_awake: on }); }))),
    el('p', { class: 'note', text: 'Limits apply to all cloud drives together.' }),
  ];
}

// ---------------------------------------------------------- Notifications
// The sizes "Large means bigger than" offers (service batch 1.2).
const MB = 1024 * 1024;
const GB = 1024 * MB;
const LARGE_SIZES = [[100 * MB, '100 MB'], [500 * MB, '500 MB'], [GB, '1 GB'], [5 * GB, '5 GB'], [10 * GB, '10 GB']];

function notifications() {
  const test = button('secondary', 'Send a test', () => invoke('notify_test').catch(fail));
  test.id = 'notify-test';
  return [
    section('Notifications'),
    rows(
      row('Something needs attention', 'A conflict, a file that could not upload, or a cloud that needs you to sign in again.',
        toggle('notify-attention', ui().notify_attention !== false, (on) => setUi({ notify_attention: on }))),
      row('A large upload or download finishes', 'Handy for audiobooks and videos. Small files stay quiet.',
        toggle('notify-large', ui().notify_large !== false, (on) => setUi({ notify_large: on }))),
      row('Large means bigger than', 'Counts for uploads and downloads alike.',
        select('large-bytes', LARGE_SIZES.map(([b, t]) => [String(b), t]), String(ui().large_bytes || GB), (v) => setUi({ large_bytes: Number(v) }), 'Large means bigger than')),
      // SERVICE-BATCH 3.4: the service's switch: off, nothing is asked.
      row('A new version is available', 'Once for each new version.',
        toggle('notify-updates', settings.update_check !== false, async (on) => { settings = await rpc('settings.set', { update_check: on }); })),
      row('Every upload or download finishes', 'Off for most people. It can be a lot.',
        toggle('notify-every', ui().notify_every === true, (on) => setUi({ notify_every: on }))),
    ),
    rows(row('Sound', 'The Windows sound, or none.',
      select('sound', [['windows', 'Windows sound'], ['none', 'None']], ui().sound === 'none' ? 'none' : 'windows', (v) => setUi({ sound: v }), 'Sound'))),
    rows(row('Try it', 'Sends one sample notification so you can see and hear it.', test)),
  ];
}

// ---------------------------------------------------------------- Advanced
function advanced() {
  const logs = button('secondary', 'Open logs folder', () => invoke('open_path', { path: `${settings.state_dir}\\logs` }).catch(fail));
  logs.id = 'open-logs';
  const choose = button('secondary', 'Choose\u2026', () => chooseOwnRclone().catch(fail));
  const report = button('secondary', 'Save report\u2026', () => saveReport(report).catch(fail));
  report.id = 'save-report';
  choose.id = 'bring-in';
  const version = status && status.rclone_version ? `, version ${status.rclone_version},` : '';
  const detailed = row('Detailed logging', detailedHint(),
    toggle('detailed-logging', !!settings.detailed_logging, async (on) => {
      settings = await rpc('settings.set', { detailed_logging: on });
      $('detailed-logging-hint').textContent = detailedHint();
    }));
  detailed.querySelector('.desc').id = 'detailed-logging-hint';
  return [
    section('Advanced'),
    rows(
      row('rclone', `${APP} uses its own copy of rclone${version} with its sign-ins in a settings file of its own, so an rclone you installed yourself is left alone.`),
      row('Cloud drives from your own rclone setup', 'Sign-ins you already made in rclone on this computer can be added as cloud drives without signing in again.', choose),
      row('Logs', `What ${APP} did, for tracking down a problem. Kept on this computer for 14 days.`, logs),
      row('Save a report for troubleshooting', 'A zip with logs and settings. No passwords, sign-ins or file contents, and names of files and folders are replaced with codes.', report),
      detailed,
    ),
  ];
}

// Save a report for troubleshooting (service batch 1.7): Windows' save
// dialog, the service writes the zip, then it is shown in its folder.
async function saveReport(b) {
  const now = new Date();
  const two = (n) => String(n).padStart(2, '0');
  const name = `${APP} report ${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())} ${two(now.getHours())}${two(now.getMinutes())}.zip`;
  const path = await invoke('pick_save_file', { name });
  if (!path) return;
  const label = b.textContent;
  b.disabled = true;
  b.textContent = 'Saving\u2026';
  try {
    const r = await rpc('report.save', { path });
    await invoke('reveal_path', { path: r.path });
  } finally {
    b.disabled = false;
    b.textContent = label;
  }
}

// Detailed logging's hint: when it turns itself off (service batch 1.6).
function detailedHint() {
  const first = 'Records more while you track down a problem.';
  const until = settings.detailed_logging && settings.detailed_logging_until;
  if (!until) return `${first} It turns itself off after 24 hours.`;
  const at = new Date(until);
  const time = at.toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' });
  const day = at.toDateString() === new Date().toDateString() ? '' : ' tomorrow';
  return `${first} It turns itself off at ${time}${day}.`;
}

// "Cloud drives from your own rclone setup": the service reads the
// person's own rclone settings file and copies the chosen sign-ins into
// the app's own (D-090). Services where one copy of a sign-in cancels
// the other are listed without a box, with why.
async function chooseOwnRclone() {
  const c = await rpc('drive.bring_in_candidates', {});
  const boxes = [];
  const list = el('div', { class: 'choose-list', id: 'bring-in-list' });
  for (const it of c.items || []) {
    if (it.one_copy) {
      list.append(el('div', { class: 'choose-row muted' },
        el('div', {}, el('div', { class: 'name', text: it.name }),
          el('div', { class: 'small', text: `${it.service} lets each sign-in be used by one program at a time. Add it with Add cloud storage instead, so your own rclone keeps working.` }))));
      continue;
    }
    const box = el('input', { type: 'checkbox', value: it.name, 'aria-label': it.name });
    boxes.push(box);
    list.append(el('label', { class: 'choose-row checkbox' }, box,
      el('div', {}, el('div', { class: 'name', text: it.name }), el('div', { class: 'small', text: it.service }))));
  }
  const lines = [];
  if (c.unreadable) lines.push({ text: c.unreadable });
  else if (!(c.items || []).length) lines.push({ text: 'Every sign-in in your rclone settings is already a cloud drive here.' });
  else lines.push({ text: `Each one you tick becomes a cloud drive showing its whole cloud. Your rclone settings are only read, never changed.` });
  const body = (c.items || []).length ? [list] : [];
  if (c.file) body.push(el('p', { class: 'small', id: 'bring-in-file', text: `Read from ${c.file}` }));
  const buttons = boxes.length
    ? [
      { label: 'Add', kind: 'primary', run: async () => {
        const names = boxes.filter((b) => b.checked).map((b) => b.value);
        if (!names.length) throw new Error('Tick at least one.');
        const r = await rpc('drive.bring_in', { names });
        await refresh();
        const added = r.filter((x) => x.drive).map((x) => x.drive.name);
        const failed = r.filter((x) => x.error);
        const out = [];
        if (added.length) out.push({ text: `Added: ${added.join(', ')}.` });
        for (const f of failed) out.push({ text: `${f.name}: ${f.error}` });
        setTimeout(() => openDialog({ title: added.length ? 'Cloud drives added' : 'Nothing was added', lines: out, buttons: [{ label: 'Close', kind: 'primary' }] }), 0);
      } },
      { label: 'Cancel' },
    ]
    : [{ label: 'Close', kind: 'primary' }];
  openDialog({ title: 'Cloud drives from your own rclone setup', wide: true, lines, body, buttons });
}

// ------------------------------------------------------------------- About
function versionLine() {
  if (!status) return '';
  const v = status.version;
  const kind = /alpha/.test(v) ? 'early alpha' : /beta/.test(v) ? 'beta' : '';
  return `Version ${v}${kind ? ` \u00b7 ${kind}` : ''} for Windows`;
}
// Check for updates (SERVICE-BATCH 3.4): asks GitHub at once; what it
// says shows under the version, as a version found earlier does.
function updateLine(line, r) {
  if (r && r.version) {
    const open = button('ghost', 'Open its page', () => invoke('open_url', { url: r.url }).catch(fail));
    open.id = 'update-open';
    line.className = 'update-line tone-info';
    line.replaceChildren(el('span', { class: 'what' }, el('span', { class: 'dot' }), el('span', { text: `${APP} ${r.version} is available` })), open);
  } else if (r && r.latest) {
    line.className = 'update-line tone-ok';
    line.replaceChildren(el('span', { class: 'what' }, el('span', { class: 'dot' }), el('span', { text: 'You have the latest version' })));
  } else {
    line.className = 'update-line';
    line.replaceChildren();
  }
}
function about() {
  const site = helpUrl.replace(/\/issues\/?$/, '');
  const line = el('div', { class: 'update-line', id: 'update-line', 'aria-live': 'polite' });
  updateLine(line, status && status.update_found);
  const check = button('secondary', 'Check for updates', async () => {
    check.disabled = true;
    line.className = 'update-line';
    line.replaceChildren(el('span', { text: 'Checking\u2026' }));
    try {
      updateLine(line, await rpc('update.check'));
    } catch (e) {
      line.className = 'update-line tone-danger';
      line.replaceChildren(el('span', { text: `Could not check: ${errorText(e)}` }));
    }
    check.disabled = false;
  });
  check.id = 'check-updates';
  const web = button('secondary', 'Open website', () => invoke('open_url', { url: site }).catch(fail));
  const gh = button('secondary', 'Open GitHub', () => invoke('open_url', { url: helpUrl }).catch(fail));
  const view = button('secondary', 'View', () => navigate('licenses'));
  view.id = 'view-licenses';
  return [
    section('About'),
    el('div', { class: 'rows' }, el('div', { class: 'about-card' }, el('img', { src: 'img/app-icon.png', alt: '' }),
      el('div', { class: 'about-text' }, el('h2', { text: APP }), el('div', { class: 'desc', id: 'about-version', text: versionLine() }), line), check)),
    rows(
      row('Help', `How ${APP} works, and answers to common questions.`, web),
      row('Report a problem or suggest something', `Opens ${APP}'s page on GitHub.`, gh),
      row('Licenses and credits', `rclone, Figtree, Besley and the other open-source work ${APP} is built on.`, view),
    ),
    el('p', { class: 'note', text: `${APP} is built on rclone and is not affiliated with or endorsed by the rclone project.` }),
  ];
}
const BUILT_WITH = [
  ['rclone', 'Talks to every cloud service.', 'MIT', ['rclone-COPYING.txt']],
  ['Tauri', "The app's windows and tray icon.", 'MIT or Apache 2.0', ['Tauri-LICENSE-MIT.txt', 'Tauri-LICENSE-APACHE-2.0.txt']],
  ['Figtree', 'The typeface for text and buttons.', 'SIL Open Font 1.1', ['Figtree-OFL.txt']],
  ['Besley', 'The typeface for titles.', 'SIL Open Font 1.1', ['Besley-OFL.txt']],
  ['OpenCfDrive', `How ${APP} runs rclone and tells whether a file changed.`, 'MIT', ['OpenCfDrive-LICENSE.txt']],
];
function licenses() {
  const libs = button('ghost', 'View full list', () => navigate('libraries'));
  libs.id = 'view-libraries';
  return [
    crumbs(['About', 'about'], ['Licenses and credits']),
    section('Licenses and credits', `${APP} is free and open source, and stands on other people's open-source work.`),
    el('h3', { class: 'group-title', text: 'Built with' }),
    el('div', { class: 'rows', id: 'built-with' }, ...BUILT_WITH.map(([name, what, lic, files]) => {
      const v = button('ghost', 'View license', () => showLicense(name, files));
      return row(name, what, el('span', { class: 'license-tag', text: lic }), v);
    }), row('All other open-source libraries', `Every library built into ${APP} and rclone, with its license.`, libs)),
    el('p', { class: 'note', text: `Cloud service names and logos belong to their owners and are shown only to identify each service. ${APP} is built on rclone and is not affiliated with or endorsed by the rclone project.` }),
  ];
}
// The list scripts/third-party-licenses.py makes from what is built in. Its
// rows are made once: the page is drawn again every few seconds.
let libraryRows = null;
async function libraries() {
  if (!libraryRows) {
    const list = await (await fetch('licenses/open-source.json')).json();
    const group = (program, id) => el('div', { class: 'rows', id }, ...list.libraries.filter((x) => x.program === program).map((x) => {
      const v = button('ghost', 'View license', () => licenseDialog(x.name, x.texts.map((i) => list.texts[i])));
      return row(x.name, `Version ${x.version.replace(/^v/, '')}`, el('span', { class: 'license-tag', text: x.license.replaceAll(' OR ', ' or ').replaceAll(' AND ', ' and ') }), v);
    }));
    libraryRows = [
      el('h3', { class: 'group-title', text: `In ${APP}` }), group('app', 'libraries-app'),
      el('h3', { class: 'group-title', text: 'In rclone' }), group('rclone', 'libraries-rclone'),
    ];
  }
  return [
    crumbs(['About', 'about'], ['Licenses and credits', 'licenses'], ['All other open-source libraries']),
    section('All other open-source libraries', `The libraries built into ${APP}, and into the copy of rclone that comes with it.`),
    ...libraryRows,
  ];
}
async function showLicense(name, files) {
  const texts = [];
  for (const f of files) {
    try { texts.push(await (await fetch(`licenses/${f}`)).text()); } catch (e) { texts.push(errorText(e)); }
  }
  licenseDialog(name, texts);
}
function licenseDialog(name, texts) {
  openDialog({ title: `${name} license`, wide: true, body: [el('pre', { class: 'license-text', text: texts.join('\n\n\u2014\u2014\u2014\n\n') })], buttons: [{ label: 'Close', kind: 'primary' }] });
}

// ------------------------------------------------------------- navigation
const SECTIONS = { general, cloud: cloudStorage, network, notifications, advanced, about, licenses, libraries };
const NAV_OF = { libraries: 'about', licenses: 'about', add: 'cloud' };
// Refreshes overlap (the 5-second one and one after a change): only the
// newest one's answers are kept, so an older one that is answered last
// cannot put back what it read before the change.
let refreshes = 0;
async function refresh() {
  const mine = ++refreshes;
  const n = ++moveAsked;
  try {
    const [s, d, st, p] = await Promise.all([
      rpc('settings.get'),
      rpc('drive.list'),
      rpc('status'),
      invoke('panel_state', { utcOffsetMin: -new Date().getTimezoneOffset(), driveId: null, kind: null, scale: window.devicePixelRatio || 1 }),
    ]);
    if (mine !== refreshes) return;
    settings = s;
    drives = d;
    status = st;
    model = p.model;
    tookMove(model.moving, n);
    helpUrl = p.help_url;
    $('version').textContent = `${APP} ${st.version}`;
    if (ui().appearance && ui().appearance !== localStorage.getItem(THEME_KEY)) setAppearance(ui().appearance);
  } catch (e) {
    fail(e);
  }
  if (place !== 'add') await render();
}
// Draw the place again, keeping where the page was scrolled.
let scroller = null;
async function render() {
  const [name, ask] = place.split('&ask=');
  const nav = name.startsWith('drive=') ? 'cloud' : NAV_OF[name] || name;
  for (const b of document.querySelectorAll('.nav-item')) b.setAttribute('aria-current', b.dataset.section === nav ? 'page' : 'false');
  if (!settings) return;
  const nodes = name.startsWith('drive=') ? drivePage(Number(name.slice(6)), ask) : await (SECTIONS[name] || cloudStorage)();
  // Another page was opened while this one was loading: that one stays.
  if (place.split('&ask=')[0] !== name) return;
  // A question asked once: drawn again later, the page does not ask again.
  if (ask) place = name;
  if (ask === 'new_folder') setTimeout(askNewFolder);
  if (ask === 'move_again') setTimeout(moveAgain);
  const top = scroller && scroller.dataset.place === name ? scroller.scrollTop : 0;
  scroller = el('div', { class: 'scroll', id: 'page', 'data-place': name }, ...folderMissing(), ...nodes);
  content.replaceChildren(scroller);
  scroller.scrollTop = top;
  watchFades(scroller);
}
function startAdd() {
  flow = addFlow(content, {
    inSettings: true,
    crumbs: () => crumbs(['Cloud storage', 'cloud'], ['Add cloud storage']),
    onLeave: () => { flow = null; navigate('cloud', true); },
  });
}
// Leaving the add steps asks first when something would be lost.
function navigate(to, force) {
  closeMenu();
  if (!force && place === 'add' && flow && flow.state.pick && flow.state.step !== 'done') {
    const wanted = to;
    flow.leave = flow.leave || (() => {});
    return askLeave(wanted);
  }
  const fromAdd = place === 'add';
  place = to;
  history.replaceState(null, '', `#${to}`);
  if (to === 'add') {
    for (const b of document.querySelectorAll('.nav-item')) b.setAttribute('aria-current', b.dataset.section === 'cloud' ? 'page' : 'false');
    scroller = null;
    startAdd();
    return;
  }
  flow = null;
  scroller = null;
  // Back from the add steps: a drive may have been added meanwhile.
  if (fromAdd) refresh();
  else render();
}
function askLeave(to) {
  const name = flow.state.pick.name;
  openDialog({
    title: 'Discard changes?',
    lines: flow.state.account
      ? [{ text: 'This cloud drive has not been added yet. If you stop now, it is not added; the sign-in is kept for next time.' }, { text: `Nothing in ${name} changes.` }]
      : [{ text: 'This cloud drive has not been added yet. If you stop now, nothing is saved.' }, { text: `Nothing in ${name} changes.` }],
    buttons: [{ label: 'Discard', kind: 'primary', run: () => { if (flow.state.signingIn) rpc('drive.cancel_signin').catch(() => {}); navigate(to, true); } }, { label: 'Cancel' }],
  });
}
for (const b of document.querySelectorAll('.nav-item')) b.onclick = () => navigate(b.dataset.section);

// The app sends Settings to a place when it is open already.
window.goTo = (to) => {
  if (dialogOpen()) closeDialog();
  navigate(to || place);
};

// The size the person gives the window is kept (Settings never resizes
// itself); the app opens it at that size next time.
let sizeTimer = null;
const firstSize = [innerWidth, innerHeight];
window.addEventListener('resize', () => {
  clearTimeout(sizeTimer);
  sizeTimer = setTimeout(() => {
    if (innerWidth === firstSize[0] && innerHeight === firstSize[1]) return;
    firstSize[0] = innerWidth;
    firstSize[1] = innerHeight;
    setUi({ settings_size: [innerWidth, innerHeight] }).catch(fail);
  }, 600);
});

// Statuses change while the window is open.
setInterval(() => { if (!dialogOpen() && !menuOpen() && place !== 'add') refresh(); }, 5000);
place = decodeURIComponent(location.hash.slice(1)) || 'cloud';
refresh().then(() => { if (place === 'add') navigate('add', true); });
