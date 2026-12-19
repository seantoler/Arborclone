// Shared helpers for every window. User-visible text lives in the pages;
// tests check it for rclone vocabulary (PLAN.md §6.2).

// Script errors, kept in the page for the WebDriver tests to show when a
// step fails. They stay in the page; nothing is sent anywhere.
window.__errors = [];
window.addEventListener('error', (e) => window.__errors.push(String(e.message)));
window.addEventListener('unhandledrejection', (e) => window.__errors.push(String(e.reason && (e.reason.message || e.reason))));
const invoke = window.__TAURI__.core.invoke;

// The product's name, set by the app before the page loads (D-078); it is
// defined once, in Rust. The pages write {app} where it goes, and scripts
// use APP. Filled in here, before anything is shown.
const APP = window.__APP_NAME__;

function fillAppName(root) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if (n.nodeValue.includes('{app}')) n.nodeValue = n.nodeValue.replaceAll('{app}', APP);
  }
  for (const e of root.querySelectorAll('[title], [placeholder], [aria-label], [alt], [data-tip]')) {
    for (const a of ['title', 'placeholder', 'aria-label', 'alt', 'data-tip']) {
      const v = e.getAttribute(a);
      if (v && v.includes('{app}')) e.setAttribute(a, v.replaceAll('{app}', APP));
    }
  }
  if (document.title.includes('{app}')) document.title = document.title.replaceAll('{app}', APP);
}
fillAppName(document.body);

function rpc(method, params) {
  return invoke('rpc', { method, params: params || {} });
}

function $(id) {
  return document.getElementById(id);
}

function el(tag, attrs, ...children) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (k === 'onclick' || k === 'oninput' || k === 'onchange') e[k] = v;
    else if (k === 'text') e.textContent = v;
    else if (v !== undefined && v !== null && v !== false) e.setAttribute(k, v === true ? '' : v);
  }
  for (const c of children) e.append(c);
  return e;
}

// Replace a list's rows on a refresh without closing what the person
// opened: every <details> carries a data-key, and those that were open
// stay open (F4 of the 5 Dec retest).
function replaceKeepingOpen(container, nodes) {
  const open = new Set([...container.querySelectorAll('details[open]')].map((d) => d.dataset.key));
  for (const n of nodes) {
    const all = n.matches('details') ? [n] : [...n.querySelectorAll('details')];
    for (const d of all) if (open.has(d.dataset.key)) d.open = true;
  }
  container.replaceChildren(...nodes);
}

function show(id, on) {
  $(id).classList.toggle('hidden', !on);
}

function size(n) {
  if (n === null || n === undefined || n < 0) return '';
  const u = ['bytes', 'KB', 'MB', 'GB', 'TB'];
  let i = 0;
  let x = n;
  while (x >= 1024 && i < u.length - 1) { x /= 1024; i++; }
  return i === 0 ? `${x} ${u[0]}` : `${x.toFixed(x < 10 ? 1 : 0)} ${u[i]}`;
}

function when(ms) {
  return ms ? new Date(ms).toLocaleString() : '';
}

function errorText(e) {
  return String(e && e.message ? e.message : e);
}

function query(name) {
  return new URLSearchParams(location.search).get(name);
}
