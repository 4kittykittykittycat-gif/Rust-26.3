// Eaglercraft Online accounts for the 26.3 game, the same as the 1.14.4 game:
// - Opened from the Eaglercraft Online launcher: the launcher hands over the account in use, its skin and the
//   Wardrobe's outfit (postMessage "eo:account", only from the launcher's own origin). Java accounts come with a
//   short-lived Minecraft session made by the account server; the Microsoft sign-in itself never reaches the game.
//   The launcher decides the account; the Accounts screen opens the launcher's Accounts page.
// - On its own: Java (microsoft.com/link, through the account server, which this page can reach and Microsoft can't)
//   and Offline accounts, kept in this browser like the 1.14.4 game keeps them.
// The game (crates/chromium-client/src/eo_account.rs and title/accounts.rs) reads all of this through the
// functions on globalThis below, on the page's main thread.

const LAUNCHERS = ['https://eaglercraft.online', 'https://www.eaglercraft.online', 'https://eaglercraftonline.com',
  'https://www.eaglercraftonline.com', 'https://chromiumclient.com', 'https://www.chromiumclient.com'];
const API = 'https://eaglercraft.online/api';
const KEY = 'eaglercraftonline.accounts', ACTIVE = 'eaglercraftonline.account.active';

let log = () => {};
let rev = 1;
// The account the game plays as: {kind: 'default'|'offline'|'java', name, uuid, token, slim, skin, cape}
let current = null;
// In the launcher: the launcher's account, used whenever no account of this game is chosen.
let launcherAccount = null;
const bump = () => { rev++; };

// ---- The launcher ----
const launcherOrigin = (() => {
  if (window.parent === window) return null;
  try {
    const o = location.ancestorOrigins && location.ancestorOrigins.length ? location.ancestorOrigins[0] : '';
    return LAUNCHERS.includes(o) ? o : null;
  } catch (_) { return null; }
})();

function bytesOf(dataUrl) {
  const m = /^data:image\/png;base64,([A-Za-z0-9+/=]+)$/.exec(String(dataUrl || ''));
  if (!m) return null;
  const bin = atob(m[1]);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

if (launcherOrigin) {
  window.addEventListener('message', event => {
    if (event.source !== window.parent || event.origin !== launcherOrigin) return;
    const d = event.data;
    if (!d || d.type !== 'eo:account' || !d.account) return;
    const a = d.account;
    const kind = a.kind === 'java' || a.kind === 'offline' ? a.kind : 'default';
    const name = String(a.name || '').replace(/[^A-Za-z0-9_]/g, '').slice(0, 16);
    launcherAccount = {
      kind, name,
      uuid: String(a.uuid || '').replace(/-/g, ''),
      token: kind === 'java' && d.token ? String(d.token) : '',
      expires: +d.expires || 0,
      slim: d.model === 'slim',
      skin: bytesOf(d.skin),
      cape: bytesOf(d.cape),
    };
    log('INFO', `account from the launcher: ${kind} ${name}${launcherAccount.token ? ' (signed in)' : ''}`);
    if (!activeId()) { current = launcherAccount; bump(); }
  });
  const ask = () => window.parent.postMessage({type: 'eo:account:get'}, launcherOrigin);
  ask();
  // a Java session runs out after a day: ask again well before
  setInterval(() => { if (launcherAccount && launcherAccount.kind === 'java') ask(); }, 6 * 3600 * 1000);
}

// ---- This browser's own accounts (outside the launcher) ----
function list() {
  try { const l = JSON.parse(localStorage.getItem(KEY) || '[]'); return Array.isArray(l) ? l.filter(a => a && (a.kind === 'java' || a.kind === 'offline')) : []; } catch (_) { return []; }
}
function save(l) { try { localStorage.setItem(KEY, JSON.stringify(l)); } catch (_) {} }
// Inside the launcher its account is the one in use: an account of this browser's own never replaces it.
function activeId() { if (launcherOrigin) return ''; try { return localStorage.getItem(ACTIVE) || ''; } catch (_) { return ''; } }
function setActive(id) { try { if (id) localStorage.setItem(ACTIVE, id); else localStorage.removeItem(ACTIVE); } catch (_) {} }

const sessions = new Map(); // account id -> {token, expires}
const skins = new Map(); // Java name -> {skin, slim}

async function api(path, body) {
  const r = await fetch(API + path, body === undefined ? {} : {
    method: 'POST', headers: {'Content-Type': 'application/json'}, body: JSON.stringify(body),
  });
  return r.json().catch(() => ({ok: false, error: `The account server answered ${r.status}.`}));
}

async function javaSkin(name) {
  if (skins.has(name)) return skins.get(name);
  try {
    const r = await api(`/mcskin?name=${encodeURIComponent(name)}`);
    if (!r.ok || !r.skin) return null;
    let png = bytesOf(r.skin);
    if (!png) {
      const got = await fetch(new URL(r.skin, 'https://eaglercraft.online/').href);
      png = got.ok ? new Uint8Array(await got.arrayBuffer()) : null;
    }
    const s = png ? {skin: png, slim: r.model === 'slim'} : null;
    if (s) skins.set(name, s);
    return s;
  } catch (_) { return null; }
}

// The session for a saved Java account, renewed through the account server with the account's own sign-in.
async function renew(a) {
  const r = await api('/msauth/java/refresh', {refresh: a.refresh});
  if (!r.ok) throw new Error(r.error || 'Microsoft sign-in ended. Sign in with Java again.');
  sessions.set(a.id, {token: r.token, expires: r.expires});
  const l = list(), i = l.findIndex(x => x.id === a.id);
  if (i >= 0) { l[i].refresh = r.refresh || l[i].refresh; l[i].name = r.name || l[i].name; save(l); }
}

let localError = '';
async function useLocal() {
  // an account chosen in this game (Java or Offline) comes first; otherwise the launcher's
  const a = list().find(x => x.id === activeId());
  if (!a) { current = launcherAccount; bump(); return; }
  if (a.kind === 'offline') {
    current = {kind: 'offline', name: a.name, uuid: '', token: '', slim: false, skin: null, cape: null};
    bump();
    return;
  }
  try {
    const s = sessions.get(a.id);
    if (!s || s.expires < Date.now() + 10 * 60 * 1000) await renew(a);
    localError = '';
  } catch (error) {
    localError = error.message;
    log('WARN', `Java session for ${a.name}: ${error.message}`);
  }
  const s = sessions.get(a.id), skin = await javaSkin(a.name);
  current = {kind: 'java', name: a.name, uuid: a.uuid, token: s ? s.token : '', slim: !!skin?.slim, skin: skin?.skin || null, cape: null};
  bump();
}

// ---- Java sign-in with microsoft.com/link ----
let sign = {state: 'idle'};
async function javaStart() {
  const run = sign = {state: 'starting'};
  try {
    const d = await api('/msauth/start', {kind: 'java'});
    if (run !== sign) return;
    if (!d.ok) { sign = {state: 'error', error: d.error || 'Could not start the sign-in.'}; return; }
    sign = {state: 'code', code: d.code, url: d.url || 'https://www.microsoft.com/link', device: d.device};
    const until = d.expires || Date.now() + 900000;
    while (sign === run || sign.device === d.device) {
      await new Promise(r => setTimeout(r, Math.max(2, d.interval || 5) * 1000));
      if (sign.device !== d.device) return;
      if (Date.now() > until) { sign = {state: 'error', error: 'The code ran out. Try again.'}; return; }
      const p = await api('/msauth/poll', {kind: 'java', device: d.device});
      if (sign.device !== d.device) return;
      if (p.pending) continue;
      if (!p.ok || !p.account) { sign = {state: 'error', error: p.error || 'Microsoft sign-in failed.'}; return; }
      const a = {id: p.account.id, kind: 'java', name: p.account.name, uuid: p.account.uuid, refresh: p.account.refresh, added: Date.now()};
      save([...list().filter(x => x.id !== a.id), a]);
      if (p.session) sessions.set(a.id, {token: p.session.token, expires: p.session.expires});
      setActive(a.id);
      sign = {state: 'done', name: a.name};
      useLocal();
      return;
    }
  } catch (error) {
    if (run === sign) sign = {state: 'error', error: 'Could not reach the account server.'};
  }
}

// ---- What the game calls ----
globalThis.eoInLauncher = () => !!launcherOrigin;
globalThis.eoOpenLauncher = page => {
  if (!launcherOrigin) return;
  window.parent.postMessage({type: page === 'wardrobe' ? 'eo:wardrobe:open' : 'eo:accounts:open'}, launcherOrigin);
};
globalThis.eoAccountRev = () => String(rev);
// kind, name, uuid (no dashes), token, slim, error
globalThis.eoAccountCurrent = () => current
  ? [current.kind, current.name, current.uuid || '', current.token || '', current.slim ? '1' : '0', localError].join('\t')
  : ['default', '', '', '', '0', ''].join('\t');
globalThis.eoAccountSkin = () => current?.skin || undefined;
globalThis.eoAccountCape = () => current?.cape || undefined;
globalThis.eoAccountsList = () => list().map(a => [a.id, a.kind, a.name, a.id === activeId() ? '1' : '0'].join('\t')).join('\n');
globalThis.eoAccountUse = id => { if (list().some(a => a.id === id)) { setActive(id); useLocal(); } };
globalThis.eoAccountUseProfile = () => { setActive(''); useLocal(); };
globalThis.eoAccountRemove = id => {
  save(list().filter(a => a.id !== id));
  sessions.delete(id);
  if (activeId() === id) { setActive(''); useLocal(); }
};
globalThis.eoAccountOffline = name => {
  name = String(name || '').trim();
  if (!/^[A-Za-z0-9_]{3,16}$/.test(name)) return 'Names are 3 to 16 letters, numbers or _';
  const a = {id: `offline:${name.toLowerCase()}`, kind: 'offline', name, added: Date.now()};
  save([...list().filter(x => x.id !== a.id), a]);
  setActive(a.id);
  useLocal();
  return '';
};
globalThis.eoJavaStart = () => { javaStart(); };
globalThis.eoJavaCancel = () => { sign = {state: 'idle'}; };
const signInUrl = () => sign.state === 'code' ? `${sign.url}${sign.url.includes('?') ? '&' : '?'}otc=${encodeURIComponent(sign.code)}` : '';
globalThis.eoJavaOpen = () => { const url = signInUrl(); if (/^https:\/\//.test(url)) window.open(url, '_blank', 'noopener'); };
globalThis.eoJavaCopy = () => { if (sign.state === 'code') navigator.clipboard?.writeText(sign.code).catch(() => {}); };
globalThis.eoJavaState = () => {
  switch (sign.state) {
    case 'code': return ['code', sign.code, sign.url].join('\t');
    case 'done': return ['done', sign.name].join('\t');
    case 'error': return ['error', sign.error].join('\t');
    default: return sign.state;
  }
};
export function attach(logger) {
  log = logger || log;
  useLocal();
  // a saved Java account's session is renewed before it runs out
  setInterval(() => { if (activeId() && current && current.kind === 'java') useLocal(); }, 30 * 60 * 1000);
}
