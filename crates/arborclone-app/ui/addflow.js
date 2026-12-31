// Adding a cloud (UI batch 2; PLAN.md §6.2): Folder (first run only),
// Cloud, Sign in, What to sync, Name, then All set. The same steps run in
// the first-run window (wizard.html) and inside Settings (settings.js).
// Every call is the service's, as the old wizard made them (D-034, D-039,
// D-052, D-061).

// The nine Popular tiles (DESIGN.md section 12; iCloud Drive waits for the
// service batch, so Koofr is the ninth). `provider`: a tile for one S3
// provider, asked with only what that provider needs.
const POPULAR = [
  { type: 'drive', name: 'Google Drive' },
  { type: 'onedrive', name: 'OneDrive' },
  { type: 'dropbox', name: 'Dropbox' },
  { type: 'box', name: 'Box' },
  { type: 'mega', name: 'MEGA' },
  { type: 'pcloud', name: 'pCloud' },
  { type: 'protondrive', name: 'Proton Drive' },
  { type: 's3', name: 'Amazon S3', provider: 'AWS' },
  { type: 'koofr', name: 'Koofr' },
];
// Names for the search list where the service's own description is not a
// name (rclone's wording). Anything else shows its description.
const NAMES = {
  // Offered in advanced mode only (tests use it as a local cloud).
  alias: 'A folder on this computer',
  azureblob: 'Azure Blob Storage', azurefiles: 'Azure Files', b2: 'Backblaze B2', dosya: 'dosya.dev',
  fichier: '1Fichier', filelu: 'FileLu', 'google cloud storage': 'Google Cloud Storage', hdfs: 'Hadoop (HDFS)',
  koofr: 'Koofr', mega: 'MEGA', onedrive: 'OneDrive', oracleobjectstorage: 'Oracle Object Storage', pcloud: 'pCloud',
  pixeldrain: 'Pixeldrain', qingstor: 'QingStor', quatrix: 'Quatrix', seafile: 'Seafile', sftp: 'SFTP',
  sharefile: 'Citrix ShareFile', sia: 'Sia', smb: 'SMB (Windows file sharing)', storj: 'Storj', sugarsync: 'SugarSync',
  swift: 'OpenStack Swift', zoho: 'Zoho WorkDrive', s3: 'S3-compatible storage',
};
// Left out until the service batch: iCloud Drive needs a code step.
const NOT_YET = ['iclouddrive'];
const LOGOS = {
  drime: 'drime.png', onedrive: 'onedrive.svg', drive: 'google-drive.svg', dropbox: 'dropbox.svg', box: 'box.svg',
  pcloud: 'pcloud.svg', mega: 'mega.svg', protondrive: 'proton-drive.svg', koofr: 'koofr.png', b2: 'backblaze.svg',
};
// Plain forms (the owner's sheet review, 19 Dec): the fields asked first,
// with their labels; the rest go under "More settings".
const PLAIN_FORMS = {
  's3:AWS': [['access_key_id', 'Access key ID'], ['secret_access_key', 'Secret access key'], ['region', 'Region']],
};
// Services that sign in with a token: where to make one, in the owner's
// words (19 Dec).
const TOKEN_GUIDES = {
  drime: {
    url: 'https://app.drime.cloud/drive',
    open: ['Open Drime in your browser', 'Sign in, click your profile picture, then choose Settings and Developers. Turn on Developer mode if it is off.'],
    create: ['Create a token and copy it', `Choose Create token and name it \u201c${APP}\u201d.`],
    note: 'The token stays on this computer and is only sent to Drime. You can revoke it there at any time.',
  },
};
// Whose sign-in page the browser shows.
const SIGN_IN_OWNER = { onedrive: 'Microsoft', drive: 'Google' };

function serviceTile(type, name, provider) {
  const logo = provider === 'AWS' ? 'amazon-s3.svg' : LOGOS[type];
  if (logo) return el('img', { class: 'logo-tile', src: `logos/${logo}`, alt: '' });
  return el('span', { class: 'logo-tile letter', text: (name || '?').charAt(0).toUpperCase(), 'aria-hidden': 'true' });
}

// The logo's plain leaf, drawn as a line or filled (LeafSteps, tiles).
function leafSvg(cls) {
  const t = document.createElement('template');
  t.innerHTML = `<svg class="${cls}" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 19c0-8 5-13.5 14.5-14.5C19 14 13 19 5 19z" fill="none" stroke-width="1.6" stroke-linejoin="round"/><path d="M5 19l8-8" fill="none" stroke-width="1.6" stroke-linecap="round"/></svg>`;
  return t.content.firstChild;
}

// A failure in plain words. When the service sent technical text as well
// (after "Details:"), it goes under a closed "Details" (O2, D-052).
function failText(node, e) {
  const [plain, ...rest] = errorText(e).split('\n\nDetails: ');
  node.textContent = plain;
  if (rest.length) {
    node.append(el('details', {}, el('summary', { text: 'Details' }), el('div', { class: 'detail-text', text: rest.join('\n\nDetails: ') })));
  }
  node.classList.remove('hidden');
}

// `root`: where the steps go. `opts`: { inSettings, onLeave() (Cancel or
// Close), crumbs (node for the breadcrumb, inside Settings) }.
function addFlow(root, opts) {
  const st = {
    step: null,
    folderStep: false,
    syncRoot: '',
    finalRoot: null,
    services: null,
    pick: null, // { type, name, provider }
    service: null, // drive.service_options
    account: null, // the name rclone gives the sign-in (rclone-terms)
    signinUrl: null,
    signingIn: false,
    whole: true,
    path: '',
    selected: null,
    chosen: null, // drive.check_folder
    created: null,
    drives: 0,
  };
  const steps = () => (st.folderStep ? ['folder', 'cloud', 'signin', 'what', 'name'] : ['cloud', 'signin', 'what', 'name']);
  const LABELS = { folder: 'Folder', cloud: 'Cloud', signin: 'Sign in', what: 'What to sync', name: 'Name' };

  const head = el('div', { class: 'flow-head' });
  const body = el('div', { class: 'flow-body scroll', id: 'flow-body' });
  const buttons = el('div', { class: 'flow-buttons', id: 'flow-buttons' });
  // A faint canopy of leaves in the top-right corner of the steps, as on
  // the frames; not on All set, where the arbor is the only artwork.
  const canopy = el('div', { class: 'canopy', id: 'canopy', 'aria-hidden': 'true' },
    el('span', { class: 'c1' }), el('span', { class: 'c2' }), el('span', { class: 'c3' }));
  const flow = el('div', { class: 'flow', id: 'flow' }, canopy, head, body, buttons);
  root.replaceChildren(flow);
  watchFades(body);

  // ---- LeafSteps.
  function leafSteps() {
    const list = steps();
    const at = list.indexOf(st.step);
    const box = el('div', { class: 'leaf-steps', id: 'leaf-steps', role: 'list' });
    const vine = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
    vine.setAttribute('class', 'vine');
    vine.setAttribute('viewBox', '0 0 100 24');
    vine.setAttribute('preserveAspectRatio', 'none');
    const n = list.length - 1;
    for (let i = 0; i < n; i++) {
      const x0 = (i / n) * 100;
      const x1 = ((i + 1) / n) * 100;
      const p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
      const up = i % 2 ? -5 : 5;
      p.setAttribute('d', `M${x0} 12 C${x0 + (x1 - x0) / 3} ${12 + up}, ${x0 + (2 * (x1 - x0)) / 3} ${12 - up}, ${x1} 12`);
      p.setAttribute('class', i < at ? 'done' : 'todo');
      p.setAttribute('vector-effect', 'non-scaling-stroke');
      vine.append(p);
    }
    box.append(vine);
    list.forEach((s, i) => {
      const state = i < at ? 'done' : i === at ? 'current' : 'later';
      const item = el('div', { class: `leaf-step ${state}`, role: 'listitem', 'aria-current': state === 'current' ? 'step' : undefined });
      item.append(leafSvg('leaf'), el('span', { text: LABELS[s] }));
      box.append(item);
    });
    return box;
  }

  function setButtons(left, right) {
    buttons.replaceChildren(...left, el('span', { class: 'spacer' }), ...right);
  }
  function back(to) {
    return button('secondary', 'Back', () => go(to));
  }
  function cancelButton() {
    return button('secondary', 'Cancel', leave);
  }
  // The first step's left button: nothing on first run, Cancel in Settings.
  function firstLeft() {
    return opts.inSettings ? [cancelButton()] : [];
  }

  // A step's content: after Next it comes in from the right, after Back from
  // the left. The step bar and the buttons stay where they are.
  let turn = 0;
  let turnAt = 0;
  // Counts the steps gone to: what was asked for one step never draws over
  // the next one.
  let visit = 0;
  function put(...nodes) {
    const dir = turn;
    turn = 0;
    if (!dir || calm()) { body.replaceChildren(...nodes); return; }
    const old = el('div', { class: 'flow-body scroll step-leaving' });
    old.style.top = `${body.offsetTop}px`;
    old.style.height = `${body.offsetHeight}px`;
    old.append(...body.childNodes);
    for (const n of old.querySelectorAll('[id]')) n.removeAttribute('id');
    body.replaceChildren(...nodes);
    flow.append(old);
    old.scrollTop = turnAt;
    slide([old], [body], dir);
  }

  function go(step) {
    visit++;
    // Once more to the step that is still being asked for (a double click on
    // Next): its slide is still to come.
    if (step !== st.step) turn = step === 'done' ? 0 : Math.sign(steps().indexOf(step) - steps().indexOf(st.step));
    if (!st.step) turn = 0;
    turnAt = body.scrollTop;
    // Quick clicks: only the last step's own slide is left.
    for (const g of flow.querySelectorAll('.step-leaving')) g.remove();
    if (st.step === 'signin' && step !== 'what' && st.signingIn) rpc('drive.cancel_signin').catch(() => {});
    st.step = step;
    head.replaceChildren(...(opts.crumbs ? [opts.crumbs()] : []), ...(step === 'done' ? [] : [leafSteps()]));
    head.classList.toggle('hidden', step === 'done' && !opts.crumbs);
    canopy.classList.toggle('hidden', step === 'done');
    body.scrollTop = 0;
    ({ folder: showFolder, cloud: showCloud, signin: showSignIn, what: showWhat, name: showName, done: showDone })[step]();
    updateFades(body);
  }

  function titled(title, lead) {
    return [el('h2', { class: 'step-title', id: 'step-title', text: title }), el('p', { class: 'step-lead', text: lead })];
  }
  const errorLine = (id) => el('div', { class: 'error hidden', id, role: 'alert' });

  // ---- 1. Folder (first run only; retest item 8, D-039).
  async function finalPath(path) {
    const r = await rpc('location.check', { path });
    if (r.ok) return { path: r.path };
    const inside = `${path.replace(/[\\/]+$/, '')}\\${APP}`;
    const r2 = await rpc('location.check', { path: inside });
    return r2.ok ? { path: r2.path } : { reason: r.reason };
  }
  async function showFolder() {
    const pathText = el('div', { class: 'path', id: 'folder-path', text: st.finalRoot || st.syncRoot });
    const free = el('div', { class: 'small', id: 'folder-free' });
    const change = button('secondary', 'Change\u2026', async () => {
      const picked = await invoke('pick_folder', { start: st.finalRoot || st.syncRoot });
      if (picked) await choosePath(picked);
    });
    change.id = 'folder-change';
    const inside = el('p', { class: 'step-note hidden', id: 'folder-inside' });
    const err = errorLine('folder-error');
    const busy = el('p', { class: 'step-note hidden', id: 'folder-busy', text: `Setting up the ${APP} folder\u2026` });
    put(
      ...titled('Where should your cloud files live?', 'Every cloud drive you add becomes a folder in here.'),
      el('div', { class: 'path-card' }, icon('folder'), el('div', { class: 'text' }, pathText, free), change),
      el('p', { class: 'step-note', text: 'Files take up space only once they are downloaded.' }),
      inside, busy, err,
    );
    async function choosePath(p) {
      err.classList.add('hidden');
      let f;
      try { f = await finalPath(p); } catch (e) { f = { reason: errorText(e) }; }
      if (f.path) {
        st.finalRoot = f.path;
        pathText.textContent = f.path;
        showFree(f.path);
        // A folder with files in it: a new folder inside it, said before
        // Next (retest of PR #9, item 2).
        const trim = (x) => x.replace(/[\\/]+$/, '').toLowerCase();
        inside.textContent = trim(f.path) === trim(p) ? '' : `${p} has files in it, so ${APP} makes its own folder inside.`;
        inside.classList.toggle('hidden', !inside.textContent);
      } else failText(err, f.reason);
    }
    async function showFree(p) {
      const n = await invoke('free_space', { path: p }).catch(() => null);
      free.textContent = n === null || n === undefined ? '' : `${size(n)} free on this drive`;
    }
    if (!st.finalRoot) await choosePath(st.syncRoot);
    else showFree(st.finalRoot);
    if (st.locationError) failText(err, st.locationError);
    const next = button('primary', 'Next', async () => {
      err.classList.add('hidden');
      for (const b of [next, change]) b.disabled = true;
      try {
        const r = await rpc('location.set', { path: st.finalRoot || st.syncRoot });
        if (!r.ok) { failText(err, r.reason); return; }
        if (r.changed) {
          busy.classList.remove('hidden');
          // The service moves onto the folder by itself (D-039).
          await invoke('wait_service', { path: String(r.path) });
        }
        st.syncRoot = String(r.path || st.finalRoot || st.syncRoot);
        go('cloud');
      } catch (e) {
        failText(err, e);
      } finally {
        busy.classList.add('hidden');
        for (const b of [next, change]) b.disabled = false;
      }
    });
    next.id = 'flow-next';
    setButtons([], [next]);
    next.focus();
  }

  // ---- 2. Cloud: search and the Popular tiles.
  async function loadServices() {
    // Asked once, however fast the letters come; asked again after a
    // failure.
    if (!st.services) {
      st.services = (async () => {
        const all = await rpc('drive.services', { advanced: await invoke('advanced_mode') });
        const list = [];
        for (const s of all) {
          if (NOT_YET.includes(s.type)) continue;
          if (s.type === 's3') list.push({ type: 's3', name: 'Amazon S3', provider: 'AWS' });
          list.push({ type: s.type, name: NAMES[s.type] || (s.name !== s.type ? s.name : s.description) || s.type, description: s.description });
        }
        list.sort((a, b) => a.name.localeCompare(b.name, 'en', { sensitivity: 'base' }));
        return list;
      })();
      st.services.catch(() => { st.services = null; });
    }
    return st.services;
  }
  const samePick = (a, b) => a && b && a.type === b.type && (a.provider || '') === (b.provider || '');
  function showCloud() {
    const search = el('input', { type: 'search', id: 'service-search', placeholder: 'Search every cloud service', 'aria-label': 'Search every cloud service', autocomplete: 'off', spellcheck: 'false' });
    const searchBox = el('label', { class: 'field search-field' }, icon('search'), search);
    // The panel's own grey x, not the browser's.
    const clear = iconButton('x', 'Clear', () => { search.value = ''; render(); search.focus(); });
    clear.id = 'service-search-clear';
    clear.classList.add('search-clear', 'hidden');
    searchBox.append(clear);
    const results = el('div', { class: 'service-list scroll hidden', id: 'service-list', role: 'listbox' });
    watchFades(results);
    const tiles = el('div', { class: 'tiles', id: 'tiles' });
    // Hidden while the search list is open, so no heading sits just under
    // it (the owner's follow-up of 20 Dec).
    const popular = el('p', { class: 'popular-title', id: 'popular-title', text: 'Popular' });
    const err = errorLine('cloud-error');
    for (const p of POPULAR) {
      const t = el('button', { class: 'service-tile', 'data-type': p.type, 'data-provider': p.provider || '', 'aria-pressed': String(samePick(st.pick, p)) });
      const sprout = leafSvg('sprout');
      t.append(el('span', { class: 'tile-logo' }, serviceTile(p.type, p.name, p.provider)), el('span', { text: p.name }), sprout);
      t.onclick = () => choose(p);
      tiles.append(t);
    }
    const next = button('primary', 'Next', () => st.pick && startSignIn());
    next.id = 'flow-next';
    next.disabled = !st.pick;
    function choose(p) {
      st.pick = p;
      for (const t of tiles.children) t.setAttribute('aria-pressed', String(samePick(p, { type: t.dataset.type, provider: t.dataset.provider || undefined })));
      for (const o of results.children) o.setAttribute('aria-pressed', String(samePick(p, { type: o.dataset.type, provider: o.dataset.provider || undefined })));
      next.disabled = false;
    }
    const closeList = () => { results.classList.add('hidden'); popular.classList.remove('hidden'); tiles.classList.remove('hidden'); };
    async function render() {
      clear.classList.toggle('hidden', !search.value);
      if (!search.value.trim()) { closeList(); return; }
      let all;
      try { all = await loadServices(); } catch (e) { failText(err, e); return; }
      // What the field says now: the services may arrive after more has
      // been typed, and a late answer must not list for the earlier
      // letters (the owner's sheet review, 21 Dec).
      const q = search.value.trim().toLowerCase();
      if (!q) { closeList(); return; }
      // By the name shown only (the owner's sheet review, 19 Dec).
      const hits = all.filter((s) => s.name.toLowerCase().includes(q));
      results.replaceChildren(...(hits.length
        ? hits.map((s) => {
          const o = el('button', { class: 'service-option', role: 'option', 'data-type': s.type, 'data-provider': s.provider || '', 'aria-pressed': String(samePick(st.pick, s)) });
          o.append(serviceTile(s.type, s.name, s.provider), el('span', { text: s.name }));
          o.onclick = () => choose(s);
          o.ondblclick = () => { choose(s); startSignIn(); };
          return o;
        })
        : [el('p', { class: 'empty', text: 'No service matches.' })]));
      results.classList.remove('hidden');
      popular.classList.add('hidden');
      tiles.classList.add('hidden');
      results.scrollTop = 0;
      updateFades(results);
    }
    search.oninput = render;
    search.onkeydown = (e) => { if (e.key === 'Escape' && search.value) { search.value = ''; render(); e.stopPropagation(); } };
    put(
      ...titled('Which cloud do you want to add?', 'Pick one, or search for yours.'),
      searchBox, results, popular, tiles, err,
    );
    setButtons(st.folderStep ? [back('folder')] : firstLeft(), [next]);
    // Google Drive needs the app's own Google sign-in (D-036).
    rpc('drive.service_options', { type: 'drive' }).then((f) => {
      if (f.unavailable) {
        const t = tiles.querySelector("[data-type='drive']");
        t.disabled = true;
        t.dataset.tip = 'Not available in this copy';
      }
    }).catch(() => {});
  }

  // ---- 3. Sign in: the browser, a token (Drime), or a form.
  async function startSignIn() {
    const err = errorLine('signin-error');
    const mine = visit;
    try {
      const s = await rpc('drive.service_options', st.pick.provider ? { type: st.pick.type, provider: st.pick.provider } : { type: st.pick.type });
      if (mine !== visit) return;
      st.service = s;
    } catch (e) {
      if (mine !== visit) return;
      body.append(err);
      failText(err, e);
      return;
    }
    st.account = null;
    st.signinUrl = null;
    go('signin');
  }
  function signInName() {
    return st.pick.name || st.service.name;
  }
  async function showSignIn() {
    const s = st.service;
    const name = signInName();
    const err = errorLine('signin-error');
    let accounts = [];
    const mine = visit;
    try { accounts = await rpc('drive.accounts', { type: s.type }); } catch (e) { accounts = []; }
    if (mine !== visit) return;
    const next = button('primary', 'Next', () => {});
    next.id = 'flow-next';
    setButtons([back('cloud')], [next]);
    const accountBox = el('div', { class: 'accounts', id: 'accounts-box' });
    if (accounts.length) {
      // A second folder of the same account needs no new sign-in.
      const describe = (a) => (a.drives.length ? `The account used by ${a.drives.map((n) => `\u201c${n}\u201d`).join(', ')}` : `The ${name} account you signed in to earlier`);
      accountBox.append(el('p', { class: 'popular-title', text: 'Already signed in' }), ...accounts.map((a) => {
        const b = el('button', { class: 'account-choice', 'data-account': a.remote }, el('span', { text: describe(a) }), el('small', { text: 'No need to sign in again' }));
        b.onclick = () => { st.account = a.remote; go('what'); };
        return b;
      }));
    }
    if (s.unavailable) failText(err, s.unavailable);
    if (s.auth === 'browser') {
      const owner = SIGN_IN_OWNER[s.type] || name;
      const waiting = el('div', { class: 'waiting', id: 'signin-waiting' }, el('span', { class: 'dot' }), el('span', { text: `Waiting for ${owner}` }));
      const again = button('secondary', 'Open the page again', () => st.signinUrl && invoke('open_url', { url: st.signinUrl }));
      again.id = 'signin-again';
      const startButton = button('secondary', `Sign in to ${name}`, () => begin());
      startButton.id = 'signin-start';
      const card = el('div', { class: 'signin-card' },
        el('span', { class: 'big-tile' }, serviceTile(s.type, name, st.pick.provider)),
        el('div', { class: 'text' }, el('div', { class: 'title', text: 'Finish in your browser' }), el('div', { class: 'desc', text: 'This window then moves on by itself.' }), waiting),
        again);
      put(
        ...titled(`Sign in to ${name}`, `Your browser opens ${owner}'s own sign-in page. ${APP} never sees your password.`),
        accountBox, card,
        el('p', { class: 'step-note', text: `This lets ${APP} see and change your files. You can take it back at any time in your ${owner} account.` }),
        err,
      );
      next.disabled = true;
      async function begin() {
        err.classList.add('hidden');
        waiting.classList.remove('hidden');
        again.classList.remove('hidden');
        startButton.remove();
        await signIn({}, () => {});
        // Closed or refused in the browser: offer it again.
        if (st.step === 'signin' && !st.account) {
          waiting.classList.add('hidden');
          startButton.textContent = 'Try again';
          card.append(startButton);
        }
      }
      if (accounts.length) {
        // Asked first: an account already signed in, or a new sign-in.
        waiting.classList.add('hidden');
        again.classList.add('hidden');
        card.append(startButton);
      } else if (!s.unavailable) {
        begin();
      }
      return;
    }
    if (s.auth === 'token') {
      const token = el('input', { type: 'password', id: 'token', autocomplete: 'off', spellcheck: 'false', 'aria-label': `Paste your ${name} token` });
      const showB = button('ghost', 'Show', () => { token.type = token.type === 'password' ? 'text' : 'password'; showB.textContent = token.type === 'password' ? 'Show' : 'Hide'; });
      const ok = el('div', { class: 'ok-line hidden', id: 'token-ok' }, el('span', { class: 'dot' }), el('span', { text: 'Token checked. It works.' }));
      // Drime's own steps (the owner's words, 19 Dec); another token
      // service gets the general ones.
      const guide = TOKEN_GUIDES[s.type];
      const page = guide ? guide.url : s.token_help_url;
      const open = button('secondary', `Open ${name}`, () => page && invoke('open_url', { url: page }));
      open.id = 'token-help';
      const pasteRow = [`Paste your ${name} token`, null, el('div', { class: 'token-line' }, el('label', { class: 'field' }, token), showB)];
      const rows = guide
        ? [[guide.open[0], guide.open[1], open], [guide.create[0], guide.create[1], null], pasteRow]
        : [
          page
            ? [`Open ${name}'s token page`, 'Sign in there if it asks.', open]
            : [`Open ${name} in your browser`, `Sign in to ${name} and open its settings, where tokens are made.`, null],
          ['Create a token and copy it', `Name it \u201c${APP}\u201d.`, null],
          pasteRow,
        ];
      const numbered = el('div', { class: 'numbered' }, ...rows.map(([t, d, extra], i) => el('div', { class: 'num-row' },
        el('span', { class: 'num', text: String(i + 1) }),
        el('div', { class: 'text' }, el('div', { class: 'title', text: t }), ...(d ? [el('div', { class: 'desc', text: d })] : [el('div', { class: 'desc' })]), ...(extra ? [extra] : []), ...(i === 2 ? [ok] : [])))));
      put(
        ...titled(`Connect ${name}`, `${name} uses an access token instead of a sign-in page. It takes about a minute.`),
        accountBox, numbered,
        el('p', { class: 'step-note', id: 'token-note', text: guide ? guide.note : `The token stays on this computer and is only sent to ${name}. You can revoke it there at any time.` }),
        err,
      );
      token.oninput = () => ok.classList.add('hidden');
      token.onkeydown = (e) => { if (e.key === 'Enter') next.click(); };
      next.onclick = async () => {
        err.classList.add('hidden');
        const value = token.value.trim();
        if (!value) { failText(err, 'Paste your token first.'); return; }
        await signIn({ [s.token_option]: value }, () => ok.classList.remove('hidden'));
      };
      return;
    }
    // A form: the service's own questions. Some services have a plain
    // form of their own (PLAIN_FORMS): its fields first, in plain words,
    // everything else under "More settings", and no rclone help text.
    const plain = PLAIN_FORMS[`${s.type}:${st.pick.provider || ''}`];
    const main = plain ? plain.map(([n]) => s.options.find((o) => o.name === n)).filter(Boolean) : s.options.filter((o) => !o.advanced);
    const adv = s.options.filter((o) => !main.includes(o));
    const field = (o) => formField(o, plain);
    const more = el('details', { class: 'more-settings' }, el('summary', { text: 'More settings' }), el('div', { class: 'form-fields' }, ...adv.map(field)));
    const form = el('div', { id: 'sign-in-form' }, el('div', { class: 'form-fields', id: 'form-fields' }, ...main.map(field)), ...(adv.length ? [more] : []));
    // With a sign-in made already, it is offered first; the form waits
    // behind "Sign in with another account".
    if (accounts.length) {
      form.classList.add('hidden');
      const another = button('secondary', 'Sign in with another account', () => { another.remove(); form.classList.remove('hidden'); next.disabled = false; });
      another.id = 'sign-in-another';
      accountBox.append(another);
      next.disabled = true;
    }
    put(
      ...titled(`Sign in to ${name}`, `These stay on this computer and are only sent to ${name}.`),
      accountBox, form, err,
    );
    if (s.unavailable) more.open = true;
    next.onclick = async () => {
      err.classList.add('hidden');
      const params = {};
      for (const i of body.querySelectorAll('[data-option]')) {
        const v = i.value.trim();
        if (v !== '') params[i.dataset.option] = v;
      }
      const missing = main.filter((o) => o.required && !params[o.name]);
      if (missing.length) { failText(err, `Please fill in: ${missing.map((o) => optionLabel(o.name)).join(', ')}`); return; }
      await signIn(params, () => {});
    };
    async function signIn(params, onOk) {
      return signInWith(params, onOk, next, err);
    }
  }
  async function signInWith(params, onOk, next, err) {
    const all = Object.assign({}, st.service.preset || {}, params);
    next.disabled = true;
    st.signingIn = true;
    try {
      st.account = (await invoke('sign_in', { params: { type: st.service.type, params: all } })).remote;
      st.signingIn = false;
      onOk();
      if (st.step === 'signin') setTimeout(() => st.step === 'signin' && go('what'), st.service.auth === 'token' ? 700 : 0);
    } catch (e) {
      st.signingIn = false;
      if (st.step === 'signin') failText(err, e);
    } finally {
      next.disabled = st.service.auth === 'browser';
    }
  }
  function optionLabel(n) {
    const t = n.replace(/_/g, ' ');
    return t.charAt(0).toUpperCase() + t.slice(1);
  }
  function formField(o, plain) {
    const id = `opt-${o.name}`;
    const examples = (o.examples || []).filter((x) => x.value !== '');
    let input;
    if (examples.length > 1 && examples.length <= 40) {
      input = el('select', { id, 'data-option': o.name });
      if (!o.required) input.append(el('option', { value: '', text: '' }));
      for (const x of examples) {
        // The choice's own words where it has them, rather than its value.
        const opt = el('option', { value: x.value, text: x.help && !plain ? x.help.split('\n')[0] : x.value });
        if (String(o.default) === x.value) opt.selected = true;
        input.append(opt);
      }
      input = el('label', { class: 'select' }, input);
    } else {
      input = el('label', { class: 'field' }, el('input', {
        id, 'data-option': o.name, type: o.password ? 'password' : 'text', autocomplete: 'off', spellcheck: 'false',
        placeholder: o.default !== '' && o.default !== null && o.default !== undefined && o.default !== false ? String(o.default) : '',
      }));
    }
    const label = (plain && (plain.find(([n]) => n === o.name) || [])[1]) || optionLabel(o.name) + (o.required ? '' : ' (optional)');
    return el('div', {}, el('label', { class: 'field-label', for: id, text: label }), input, ...(plain ? [] : [el('div', { class: 'hint', text: o.help || '' })]));
  }

  // ---- 4. What to sync: the whole cloud, or one folder of it (D-034).
  function showWhat() {
    const name = signInName();
    const err = errorLine('what-error');
    const card = (whole, title, desc) => {
      const c = el('button', { class: 'choice-card', role: 'radio', id: whole ? 'what-whole' : 'what-folder', 'aria-checked': String(st.whole === whole) },
        el('span', { class: 'radio' }), el('div', {}, el('div', { class: 'title', text: title }), el('div', { class: 'desc', text: desc })));
      c.onclick = () => { st.whole = whole; showWhat(); };
      return c;
    };
    const crumbs = el('div', { class: 'crumbs', id: 'crumbs' });
    const list = el('div', { class: 'folder-list thin-bar', id: 'folders', role: 'listbox' });
    const browser = el('div', { class: `folders${st.whole ? ' hidden' : ''}`, id: 'folder-box' }, crumbs, list);
    const connecting = el('p', { class: `connecting${st.whole ? ' hidden' : ''}`, id: 'connecting' });
    put(
      ...titled(`What should ${APP} sync?`, `Connect all of ${name}, or just one folder of it.`),
      el('div', { class: 'choices', role: 'radiogroup' }, card(true, 'The whole cloud', 'Every file and folder.'), card(false, 'Just one folder', `${APP} leaves everything else alone. A good way to start.`)),
      browser, connecting, err,
    );
    const join = (a, b) => (a ? `${a}/${b}` : b);
    const target = () => (st.selected === null ? st.path : join(st.path, st.selected));
    function showConnecting() {
      const parts = [name, ...(target() ? target().split('/') : [])];
      connecting.replaceChildren('Connecting: ', el('b', { text: parts.join(' / ') }));
    }
    async function browse(path) {
      st.path = path;
      st.selected = null;
      err.classList.add('hidden');
      const parts = path ? path.split('/') : [];
      const cs = [];
      const crumb = (text, to, here) => {
        if (here) return el('span', { class: 'here', text });
        const b = el('button', { class: 'crumb', 'data-path': to, text });
        b.onclick = () => browse(to);
        return b;
      };
      cs.push(crumb(name, '', parts.length === 0));
      parts.forEach((p, i) => cs.push(el('span', { text: '/' }), crumb(p, parts.slice(0, i + 1).join('/'), i === parts.length - 1)));
      crumbs.replaceChildren(...cs);
      list.replaceChildren(el('p', { class: 'empty', text: 'Loading\u2026' }));
      showConnecting();
      let r;
      try {
        r = await rpc('drive.folders', { remote: st.account, path });
      } catch (e) {
        list.replaceChildren(el('p', { class: 'empty error', text: errorText(e) }));
        return;
      }
      if (st.path !== path) return; // moved on meanwhile
      list.replaceChildren(...(r.folders.length
        ? r.folders.map((f) => {
          const row = el('div', { class: 'folder-row', role: 'option', 'data-folder': f, 'aria-selected': 'false', tabindex: '0' });
          const goIn = iconButton('right', `Open ${f}`, (e) => { e.stopPropagation(); browse(join(path, f)); });
          goIn.classList.add('go');
          row.append(icon('folder'), el('span', { class: 'name', text: f }), goIn);
          row.onclick = () => {
            st.selected = st.selected === f ? null : f;
            for (const x of list.children) x.setAttribute('aria-selected', String(x.dataset.folder === st.selected));
            showConnecting();
          };
          row.ondblclick = () => browse(join(path, f));
          row.onkeydown = (e) => { if (e.key === 'Enter') browse(join(path, f)); if (e.key === ' ') { e.preventDefault(); row.click(); } };
          return row;
        })
        : [el('p', { class: 'empty', text: path ? 'No folders inside this one.' : 'No folders yet.' })]));
    }
    if (!st.whole) browse(st.path);
    const next = button('primary', 'Next', async () => {
      err.classList.add('hidden');
      const root = st.whole ? '' : target();
      if (!st.whole && !root) { failText(err, 'Choose the folder to connect.'); return; }
      next.disabled = true;
      try {
        st.chosen = await rpc('drive.check_folder', { remote: st.account, root_path: root });
        go('name');
      } catch (e) {
        failText(err, e);
      } finally {
        next.disabled = false;
      }
    });
    next.id = 'flow-next';
    setButtons([back('signin')], [next]);
  }

  // ---- 5. Name.
  function showName() {
    const name = signInName();
    const field = el('input', { type: 'text', id: 'name', value: st.nameValue || st.chosen.suggested_name, 'aria-label': 'Name', spellcheck: 'false' });
    const appear = el('div', { class: 'path', id: 'name-path' });
    const err = errorLine('name-error');
    const sep = st.syncRoot.includes('/') && !st.syncRoot.includes('\\') ? '/' : '\\';
    const update = () => { st.nameValue = field.value; appear.textContent = `${st.syncRoot.replace(/[\\/]+$/, '')}${sep}${field.value.trim() || st.chosen.suggested_name}`; };
    field.oninput = update;
    update();
    put(
      ...titled('Name this cloud drive', 'Its folder gets this name.'),
      el('label', { class: 'field' }, field),
      el('div', { class: 'path-card', style: 'margin-top: 12px' }, icon('folder'), el('div', { class: 'text' }, el('div', { class: 'small', text: 'It will appear as' }), appear)),
      el('p', { class: 'step-note', text: 'You can change it later.' }),
      err,
    );
    const finish = button('primary', 'Add cloud drive', async () => {
      err.classList.add('hidden');
      finish.disabled = true;
      try {
        st.created = await rpc('drive.connect', { remote: st.account, root_path: st.chosen.root_path, name: field.value.trim() || st.chosen.suggested_name });
        try { st.drives = (await rpc('drive.list')).length; } catch (e) { st.drives = 1; }
        go('done');
      } catch (e) {
        failText(err, e);
      } finally {
        finish.disabled = false;
      }
    });
    finish.id = 'finish';
    field.onkeydown = (e) => { if (e.key === 'Enter') finish.click(); };
    setButtons([back('what')], [finish]);
    field.focus();
    field.select();
  }

  // ---- All set: static (no animation), the drawing for exactly this many
  // drives, one leaf each; the one for 24 for any more. The badge's left
  // and top, in percent of the picture, are the design's
  // (docs/design/arbor/badge.json).
  const ARBOR_BADGE = {"1": [29, 50], "2": [23, 42], "3": [29, 29], "4": [38, 40], "5": [45, 40], "6": [52, 40], "7": [60, 40], "8": [56, 54], "9": [60, 40], "10": [60, 40], "11": [60, 40], "12": [60, 40], "13": [60, 40], "14": [60, 40], "15": [60, 40], "16": [60, 40], "17": [60, 40], "18": [60, 40], "19": [60, 40], "20": [60, 40], "21": [60, 40], "22": [60, 40], "23": [60, 40], "24": [60, 40]};
  function showDone() {
    const n = Math.max(1, st.drives);
    const art = Math.min(n, 24);
    const [left, top] = ARBOR_BADGE[art];
    const name = signInName();
    const folderName = st.chosen.root_path ? st.chosen.root_path.split('/').pop() : st.created.name;
    const badge = el('div', { class: 'badge-card', id: 'done-badge', style: `left: ${left}%; top: ${top}%; max-width: ${Math.min(46, 100 - left)}%` },
      el('span', { class: 'tile' }, serviceTile(st.service.type, name, st.pick.provider)),
      el('div', {}, el('div', { class: 'b-title', text: folderName }), el('div', { class: 'b-sub', text: `${name} \u00b7 new` })));
    const done = el('div', { class: 'all-set', id: 'all-set', 'data-art': String(art) },
      el('div', { class: 'art' },
        el('img', { class: 'arbor', src: `img/arbor/arbor-${art}.svg`, alt: '' }),
        badge,
        el('div', { class: 'caption' }, el('h2', { text: 'All set' }), el('div', { class: 'count', id: 'done-count', text: n === 1 ? 'Your first cloud drive is connected' : `${n} cloud drives connected` }))),
      el('p', { class: 'what', id: 'done-text', text: `${st.created.name} is now a folder in ${APP}.` }),
      el('p', { class: 'calm', text: 'Its files download when you open them.' }));
    body.replaceChildren(done);
    const another = button('secondary', 'Add another', () => restart());
    another.id = 'add-another';
    const close = button('secondary', 'Close', () => opts.onLeave(st.created));
    close.id = 'done-close';
    const open = button('primary', 'Open folder', () => invoke('open_path', { path: st.created.folder }));
    open.id = 'done-folder';
    setButtons([another], [close, open]);
    open.focus();
  }

  function restart() {
    Object.assign(st, { pick: null, service: null, account: null, chosen: null, created: null, whole: true, path: '', selected: null, nameValue: null, folderStep: false });
    go('cloud');
  }

  // Cancel inside Settings: asks when something would be lost.
  function leave() {
    if (!st.pick) return opts.onLeave(null);
    openDialog({
      title: 'Discard changes?',
      lines: st.account
        ? [{ text: 'This cloud drive won\u2019t be added. Your sign-in is kept for next time.' }]
        : [{ text: 'This cloud drive won\u2019t be added.' }],
      buttons: [{ label: 'Discard', kind: 'primary', run: () => { if (st.signingIn) rpc('drive.cancel_signin').catch(() => {}); opts.onLeave(null); } }, { label: 'Cancel' }],
    });
  }

  window.__TAURI__.event.listen('signin-url', (ev) => { st.signinUrl = ev.payload; });

  // Start: the Folder step on first run (before a folder is chosen).
  (async () => {
    let s = null;
    try { s = await rpc('settings.get'); } catch (e) { s = null; }
    st.syncRoot = s ? s.sync_root : '';
    st.folderStep = !opts.inSettings && !!(s && s.sync_root_can_change);
    st.locationError = s && s.location_error;
    go(st.folderStep ? 'folder' : 'cloud');
  })();

  return { leave, state: st, go };
}
