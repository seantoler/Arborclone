// Moving the app's folder (DESIGN.md section 12, D-101): one dialog over
// Settings whose content changes as the move goes on, and the card in
// General while the dialog is hidden. The words that depend on the move
// come from the app (move_view.rs). Hiding, Esc and closing Settings never
// stop a move; only Cancel move does.

let moving = { now: null, ended: null };
// Whether the dialog is hidden: also in a window opened during a move.
let moveHidden = true;
// What the move's dialog shows now, or null: another dialog, or none.
let moveShows = null;
// The result shown last: an older answer may still call it new.
let moveToldOf = '';
// That a file is open was said.
let moveOpenTold = false;
// Requests for the state are answered in their order.
let moveAsked = 0;
let moveTaken = 0;

// As move_view.rs has them.
const MOVING = `Moving the ${APP} folder`;
const SWITCHING = 'Switching to the new folder. This can take a minute.';

const moveDialogOpen = () => moveShows !== null && dialogOpen() && $('dialog').classList.contains('move');

function moveDialog(shows, spec) {
  openDialog(spec);
  $('dialog').classList.add('move');
  moveShows = shows;
}
function closeMoveDialog() {
  if (moveDialogOpen()) closeDialog();
  moveShows = null;
}

// ------------------------------------------------------------ the question
async function chooseNewPlace() {
  const picked = await invoke('pick_folder', { start: settings.sync_root });
  if (!picked) return;
  const b = $('move-root');
  if (b) b.disabled = true;
  try { showAnswer(await rpc('location.move_check', { path: picked })); } catch (e) { refusedPlace(errorText(e)); }
  if (b) b.disabled = false;
}
// The answer to where it could go: the question, or why not.
function showAnswer(r) {
  if (r.ok) return askMove(r);
  if (r.kind === 'space') return tooLittleSpace(r);
  return refusedPlace(r.reason, r.title);
}
// "Choose another folder...": the dialog stays until one is picked.
const another = { label: 'Choose another folder\u2026', kind: 'primary', run: async () => {
  const picked = await invoke('pick_folder', { start: settings.sync_root });
  if (picked) showAnswer(await rpc('location.move_check', { path: picked }));
  return 'keep';
} };
function askMove(r) {
  const copied = r.recycles
    // Files the cloud does not have yet go to the Recycle Bin, so this
    // does not say that all old copies are deleted.
    ? `${storageSize(r.bytes)} will be copied and checked.`
    : `${storageSize(r.bytes)} will be copied and checked, then the old copies are deleted.`;
  const lines = [{ parts: ['From ', { strong: r.from }, ' to ', { strong: r.path }, '.'] }];
  if (r.same_disk) {
    lines.push({ text: 'Nothing is copied, so it is usually quick.' });
    lines.push({ text: "Syncing pauses until it's done. Nothing in your clouds changes.", small: true });
  } else {
    lines.push({ text: `${copied} Syncing pauses until it's done.` });
    lines.push({ text: 'Files that are only in the cloud stay there. Nothing in your clouds changes.', small: true });
  }
  if (r.long_paths) lines.push({ text: 'Some files will have a path longer than 260 characters there. Some programs can\u2019t open those.', small: true });
  moveDialog('question', {
    title: `Move the ${APP} folder?`,
    lines,
    buttons: [{ label: 'Move folder', kind: 'primary', run: () => startMove(r.path) }, { label: 'Cancel' }],
  });
}
async function startMove(path) {
  const r = await rpc('location.move', { path });
  if (!r.ok) { showAnswer(r); return 'keep'; }
  moveHidden = false;
  // It has begun: shown before the service says how far it is, which on
  // the same disk may be after its new start.
  tookMove({ now: { stage: 'waiting', title: MOVING, line: 'Getting ready', from: r.from, to: r.path, same_disk: r.same_disk, can_cancel: true, percent: null, figure: null, rows: [], more: 0, waiting_for: 0 }, ended: null }, ++moveAsked);
  await askMoving();
  return 'keep';
}
function tooLittleSpace(r) {
  moveDialog('space', {
    title: `There isn't enough space on ${r.disk}`,
    lines: [
      { parts: ['The move needs ', { strong: storageSize(r.needed) }, `, and ${r.disk} has `, { strong: storageSize(r.free) }, ' free.'] },
      { text: `Free up at least ${storageSize(r.needed - r.free)} there, or choose another folder. Nothing has been moved.` },
    ],
    buttons: [another, { label: 'Cancel' }],
  });
}
function refusedPlace(reason, title) {
  moveDialog('place', {
    title: title || "This folder can't be used",
    lines: [{ text: reason }],
    buttons: [another, { label: 'Cancel' }],
  });
}

// ---------------------------------------------------------- while it moves
const hideMove = { label: 'Hide', run: () => { moveHidden = true; render(); } };
const cancelMove = async () => { await rpc('location.move_cancel'); await askMoving(); return 'keep'; };
const retryMove = async () => {
  await rpc('location.move_retry');
  // Still open: that is said again.
  moveOpenTold = false;
  await new Promise((done) => setTimeout(done, 300));
  await askMoving();
  return 'keep';
};

// What changes while the rest of the dialog, or of the card, stays.
function moveProgress(m) {
  if (m.rows.length) {
    return [...m.rows.map(fileRow), ...(m.more ? [el('p', { class: 'move-more', text: `and ${m.more} more` })] : [])];
  }
  if (m.stage === 'open') return [];
  if (m.percent === null) return [el('div', { class: 'bar-line', role: 'status' }, el('span', { class: 'move-line', text: m.line }))];
  return [
    progressBar(m.percent, m.title),
    el('div', { class: 'bar-line' }, el('span', { class: 'move-line', text: m.line }), el('span', { class: 'move-percent', text: `${m.percent}%` })),
  ];
}
function showMoving(m) {
  const waits = m.waiting_for > 0;
  const counted = m.stage === 'copying' || m.stage === 'checking';
  const shows = JSON.stringify([m.title, m.to, m.can_cancel, waits, m.stage === 'open', counted]);
  if (moveDialogOpen() && moveShows === shows) {
    $('dialog').querySelector('.move-live').replaceChildren(...moveProgress(m));
    return;
  }
  const lines = [];
  if (waits) lines.push({ parts: ['The move to ', { strong: m.to }, ` starts by itself when ${m.waiting_for === 1 ? 'it is' : 'they are'} done.`] });
  else if (m.stage === 'open') lines.push({ text: 'Save and close it, then try again.' });
  else lines.push({ parts: ['To ', { strong: m.to }, ". Syncing is paused until it's done."] });
  const body = [el('div', { class: 'move-live' }, ...moveProgress(m))];
  if (m.stage === 'open') body.push(el('p', { class: 'small', text: `Your folder is still at ${m.from}. Syncing stays paused until you try again or cancel.` }));
  if (counted) body.push(el('p', { class: 'small', text: 'You can hide this and keep working. The move carries on.' }));
  moveDialog(shows, {
    title: m.title,
    lines,
    body,
    escape: hideMove.run,
    buttons: [
      m.stage === 'open' ? { label: 'Try again', kind: 'primary', run: retryMove } : hideMove,
      ...(m.can_cancel ? [{ label: 'Cancel move', run: cancelMove }] : []),
    ],
  });
}
// The folder's card in General, while a move is under way; else null.
function movingCard() {
  const m = moving.now;
  if (!m) return null;
  const cancel = button('secondary', 'Cancel move', () => { cancel.disabled = true; cancelMove().catch(fail); });
  cancel.id = 'move-cancel';
  const again = button('secondary', 'Try again', () => { again.disabled = true; retryMove().catch(fail); });
  again.id = 'move-retry';
  const words = m.stage === 'open' ? `${m.title}. Save and close it, then try again.` : `Moving to ${m.to}. Syncing is paused until it's done.`;
  const box = rows(row(`${APP} folder`, words, ...(m.stage === 'open' ? [again] : []), ...(m.can_cancel ? [cancel] : [])));
  box.id = 'move-card';
  box.append(el('div', { class: 'move-card' }, ...(m.waiting_for
    ? [el('div', { class: 'bar-line' }, el('span', { class: 'move-line', text: m.title }))]
    : moveProgress(m))));
  return box;
}
// Drawn again by itself: it changes more often than the page.
function drawMovingCard() {
  const old = $('move-card');
  const now = movingCard();
  if (!old || !now) return !!old === !!now;
  const had = document.activeElement && old.contains(document.activeElement) ? document.activeElement.id : '';
  old.replaceWith(now);
  if (had && $(had)) $(had).focus();
  return true;
}

// ------------------------------------------------------------- how it ended
function showEnded(e) {
  const again = e.syncing ? ', and syncing has started again' : '';
  if (!e.ok) {
    moveDialog('ended', {
      title: 'The folder could not be moved',
      lines: [
        { text: e.why || 'Something went wrong.' },
        { parts: ['Your folder is still at ', { strong: e.from }, ` with everything in it${again}.`] },
      ],
      buttons: [{ label: 'Try again', kind: 'primary', run: () => startMove(e.to) }, { label: 'Close' }],
    });
    return;
  }
  const lines = [{ parts: ['It is now at ', { strong: e.to }, `${again}.${e.old_deleted ? ' The old copies were deleted.' : ''}`] }];
  const body = [];
  if (e.count) {
    lines.push({ text: e.left_line });
    body.push(el('div', { class: 'move-live' }, ...e.left.map(fileRow), ...(e.more ? [el('p', { class: 'move-more', text: `and ${e.more} more` })] : [])));
    body.push(el('p', { class: 'small', text: `Look through ${e.count === 1 ? 'it' : 'them'} before you delete the old folder.` }));
  } else {
    if (e.not_cleared) lines.push({ parts: ['The old folder at ', { strong: e.from }, ' could not be reached, so nothing in it was deleted.'] });
    lines.push({ text: 'Shortcuts and recent files in other programs may still point to the old place.', small: true });
  }
  const open = (label, path) => ({ label, kind: 'primary', run: async () => { await invoke('open_path', { path }); } });
  moveDialog('ended', {
    title: `The ${APP} folder has moved`,
    lines,
    body,
    buttons: [e.count ? open('Open old folder', e.from) : open('Open folder', e.to), { label: 'Close' }],
  });
}
// "Try again" on Needs attention: the same as in the dialog.
async function moveAgain() {
  const e = moving.ended;
  if (moving.now || !e || e.ok) return;
  showEnded(e);
  $('dialog').querySelector('.dialog-buttons .button.primary').click();
}

// --------------------------------------------------------------- its state
async function askMoving() {
  const n = ++moveAsked;
  try { tookMove(await invoke('move_state'), n); } catch (e) {
    // It does not answer: during a move that is when it starts again on
    // the new folder.
    if (moving.now) tookMove({ now: { ...moving.now, stage: 'switching', title: MOVING, line: SWITCHING, percent: null, rows: [], more: 0, waiting_for: 0, can_cancel: false }, ended: null }, n);
    else fail(e);
  }
}
function tookMove(v, n = moveAsked) {
  if (!v || n < moveTaken) return;
  moveTaken = n;
  const was = moving.now;
  moving = v;
  const free = !dialogOpen() || moveDialogOpen();
  if (v.now) {
    // It waits for the person: said also when hidden, once each time.
    const open = v.now.stage === 'open';
    if (open && !moveOpenTold) moveHidden = false;
    moveOpenTold = open;
    if (!moveHidden && free) showMoving(v.now);
  } else if (v.ended && !v.ended.seen && v.ended.id !== moveToldOf && free) {
    moveHidden = true;
    moveToldOf = v.ended.id;
    showEnded(v.ended);
    rpc('location.move_seen').catch(fail);
  } else if (was && moveDialogOpen() && moveShows !== 'ended') {
    // Cancelled: there is nothing to tell.
    closeMoveDialog();
  }
  if (was && !v.now) refresh();
  else if (place === 'general' && !drawMovingCard()) render();
}
// Often while something moves; the rest of the page every few seconds.
setInterval(() => { if (moving.now) askMoving(); }, 700);
