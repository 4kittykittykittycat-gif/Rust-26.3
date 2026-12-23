// Chromium tag for the 26.3 game, as in the 1.14.4 game: the logo next to the names of people who play on Chromium
// Client, in the tab list, in chat and over heads. The account server's /api/inbox answers who else is on the server
// you are on ("here"); people who hide their status or server are left out by it. A private realm's code is never
// sent: only a short number made from it, enough to match players.
//
// It needs the launcher's signed-in account. On the launcher's own site that is in localStorage. This game is served
// from another address, so inside the launcher it asks the launcher instead: "eo:tag:get" {id, server, name}, answered
// with "eo:tag" {id, here: [{mc, icon}]}. The launcher posts to /api/inbox itself; its sign-in never comes here.
const API = 'https://eaglercraft.online';
const LAUNCHERS = ['https://eaglercraft.online', 'https://www.eaglercraft.online', 'https://eaglercraftonline.com',
  'https://www.eaglercraftonline.com', 'https://chromiumclient.com', 'https://www.chromiumclient.com'];
const EVERY = 30000, RETRY = 5000;
const S = {key: null, out: '', at: 0, wait: 0, busy: false, told: false};

const launcher = (() => {
  if (window.parent === window) return null;
  const o = location.ancestorOrigins?.[0] || '';
  return LAUNCHERS.includes(o) ? o : null;
})();
const waiting = new Map();
let next = 1;
if (launcher) {
  window.addEventListener('message', e => {
    if (e.source !== window.parent || e.origin !== launcher || e.data?.type !== 'eo:tag') return;
    waiting.get(e.data.id)?.({ok: true, here: Array.isArray(e.data.here) ? e.data.here : []});
    waiting.delete(e.data.id);
  });
}

function token() {
  try { const a = JSON.parse(localStorage.getItem('chromium.account.v1') || 'null'); return a?.token && a.user ? String(a.token) : ''; } catch (_) { return ''; }
}
const serverKey = addr => String(addr || '').trim().toLowerCase().replace(/^java:\/\//, '').replace(/\/+$/, '').replace(/:25565$/, '').slice(0, 64);
const realmCode = key => /^([a-z0-9]{1,8})\.eaglerhost\.xyz$/.exec(key)?.[1] || '';
// 5 bits of FNV-1a: there are only 900 word codes, so about 28 of them share each number
function hidden(code) {
  let h = 2166136261;
  for (let i = 0; i < code.length; i++) { h ^= code.charCodeAt(i); h = Math.imul(h, 16777619); }
  h ^= h >>> 12; h ^= h >>> 24;
  return `Realm #${(h & 31) + 1}`;
}
async function publicName(key) {
  const code = realmCode(key);
  if (!code) return key;
  try {
    const d = await (await fetch(`${API}/api/realms`, {credentials: 'omit', cache: 'no-store'})).json();
    return (d?.realms || []).some(r => String(r.code || '').toLowerCase() === code) ? key : hidden(code);
  } catch (_) { return hidden(code); }
}
async function post(server, name) {
  const mcName = /^[A-Za-z0-9_]{3,16}$/.test(name) ? name : undefined;
  const tok = token();
  if (tok) {
    const b = {presence: {state: 'playing', live: true, server: server || null, instance: null}, mcName};
    if (server) b.here = 1;
    const r = await fetch(`${API}/api/inbox`, {method: 'POST', credentials: 'omit', cache: 'no-store',
      headers: {'Content-Type': 'application/json', Authorization: `Bearer ${tok}`}, body: JSON.stringify(b)});
    return r.json();
  }
  const id = next++;
  return new Promise((resolve, reject) => {
    waiting.set(id, resolve);
    setTimeout(() => { if (waiting.delete(id)) reject(new Error('no answer')); }, 8000);
    window.parent.postMessage({type: 'eo:tag:get', id, server: server || null, name: mcName || null}, launcher);
  });
}

// The player's own logo: always there, since they play on this client. Its colour is the one the account server gave
// last, kept on this device.
const MINE = 'chromium.tag.v1';
function own(name) {
  let kind = '';
  try { kind = localStorage.getItem(MINE) || ''; } catch (_) { /* no storage: gray */ }
  return /^\w{2,16}$/.test(name) ? `${name.toLowerCase()}:${kind === 'owner' || kind === 'media' ? kind : 'player'}` : '';
}
function withOwn(out, name) {
  const mine = own(name), at = mine.slice(0, mine.indexOf(':') + 1);
  if (!mine) return out;
  const said = out.split('\n').find(line => line.startsWith(at));
  if (said) {
    if (said !== mine) try { localStorage.setItem(MINE, said.slice(at.length)); } catch (_) { /* no storage */ }
    return out;
  }
  return out ? `${out}\n${mine}` : mine;
}

// server address (or empty), name in game; "name:kind" lines (kind: owner, media, player)
globalThis.eoTag = (address, name) => withOwn(others(address, name), name);
const others = (address, name) => {
  const key = serverKey(address), now = Date.now();
  if (key !== S.key) { S.key = key; S.out = ''; S.at = 0; S.wait = 0; }
  if (!token() && !launcher) return S.out = '';
  if (!key) {
    // left the server: say so once, so the tag doesn't stay behind for others
    if (S.told && !S.busy) { S.told = false; post('', name).catch(() => {}); }
    return '';
  }
  if (S.busy || now - S.at < S.wait) return S.out;
  S.busy = true; S.at = now; S.wait = EVERY;
  publicName(key).then(server => post(server, name)).then(d => {
    S.busy = false; S.told = true;
    if (S.key !== key) return;
    S.out = !d?.ok ? '' : (d.here || []).filter(h => h && /^[a-z0-9_]{3,16}$/.test(h.mc))
      .map(h => `${h.mc}:${h.icon === 'owner' || h.icon === 'media' ? h.icon : 'player'}`).join('\n');
  }).catch(() => { S.busy = false; if (S.key === key) S.wait = RETRY; });
  return S.out;
};
