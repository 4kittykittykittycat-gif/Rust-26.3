// Eaglercraft Online Realms for 26.3, as in the 1.14.4 game.
//  - Joining: the title screen's Realms lists the public realms (eoRealmsList) and joins <code>.eaglerhost.xyz
//    through the relay, like any server.
//  - Hosting: the pause menu's Realms opens this panel. Private or Public opens the world to guests from the page
//    (the peer pipes the engine has for a world hosted in a browser), then a WebSocket to the Realms hub carries
//    every player who joins the realm's code into one of those pipes.
// Realms never carry a world name, only a code. Hub frames: [type u8][stream u32][len u32][data]
//   to the hub: 1 hello {proto, version, public, mode, max, secure}  3 data  4 close  6 info {players}
//   from the hub: 5 code {code}  2 open {from}  3 data  4 close
const API = 'https://eaglercraft.online';
const HUB = 'wss://hub.eaglerhost.xyz/realm';
const DOMAIN = 'eaglerhost.xyz';
const PROTOCOL = 777, VERSION = '26.3';

let engine = null;
let log = () => {};

// ---- The public list ----
const list = {at: 0, text: '', loading: false};
globalThis.eoRealmsList = () => {
  if (!list.loading && Date.now() - list.at > 15000) {
    list.loading = true;
    fetch(`${API}/api/realms`, {credentials: 'omit', cache: 'no-store'})
      .then(r => r.json())
      .then(d => {
        list.text = (d?.realms || []).map(r => [r.code, r.version, r.mode, r.players | 0, r.max | 0, r.secure ? 1 : 0].join('\t')).join('\n');
      })
      .catch(() => {})
      .finally(() => { list.at = Date.now(); list.loading = false; });
  }
  return list.text;
};

// ---- Hosting ----
let host = null; // {ws, code, isPublic, streams: Map(hubStream -> pipeId), timer, error}
let lastError = '';

function frame(type, stream, data = new Uint8Array(0)) {
  const f = new Uint8Array(9 + data.length), dv = new DataView(f.buffer);
  f[0] = type; dv.setUint32(1, stream >>> 0); dv.setUint32(5, data.length); f.set(data, 9);
  return f;
}
const json = value => new TextEncoder().encode(JSON.stringify(value));

function send(f) { if (host?.ws?.readyState === 1) host.ws.send(f); }

function closeStream(stream, tellHub) {
  const id = host?.streams.get(stream);
  if (id === undefined) return;
  host.streams.delete(stream);
  try { engine.chromium_peer_close(id); } catch (_) {}
  if (tellHub) send(frame(4, stream));
}

function stop(reason) {
  const h = host;
  if (!h) return;
  host = null;
  clearInterval(h.timer);
  for (const id of h.streams.values()) { try { engine.chromium_peer_close(id); } catch (_) {} }
  try { h.ws.close(); } catch (_) {}
  try { engine.chromium_realm_unpublish(); } catch (_) {}
  lastError = reason || '';
  log('INFO', `realm closed${reason ? `: ${reason}` : ''}`);
  render();
}

// Bytes the world wrote for each player, to the hub; players' bytes come in onmessage.
function pump() {
  if (!host) return;
  if (!engine.chromium_realm_world()) { stop('You left the world.'); return; }
  for (const [stream, id] of host.streams) {
    for (let n = 0; n < 64; n++) {
      const bytes = engine.chromium_peer_take(id, 256 << 10);
      if (bytes === undefined) { closeStream(stream, true); break; }
      if (!bytes.length) break;
      send(frame(3, stream, bytes));
    }
  }
  if (host.code && Date.now() - (host.info || 0) > 5000) {
    host.info = Date.now();
    send(frame(6, 0, json({players: host.streams.size + 1})));
  }
}

async function start(isPublic) {
  if (host) return;
  lastError = '';
  const mode = engine.chromium_realm_world();
  if (!mode) { lastError = 'Open a world first.'; render(); return; }
  engine.chromium_realm_publish();
  // the world opens to guests on the game's next frames
  for (let i = 0; i < 50 && !engine.chromium_peer_hosting(); i++) await new Promise(r => setTimeout(r, 100));
  if (!engine.chromium_peer_hosting()) { lastError = "The world couldn't be opened to players."; render(); return; }
  let ws;
  try { ws = new WebSocket(HUB); } catch (_) { lastError = "Couldn't reach the Realms server."; render(); return; }
  ws.binaryType = 'arraybuffer';
  host = {ws, code: '', isPublic, streams: new Map(), timer: 0, info: 0};
  render();
  const opened = setTimeout(() => { if (host?.ws === ws && !host.code) stop("The Realms server didn't answer. Try again."); }, 10000);
  ws.onopen = () => {
    ws.send(frame(1, 0, json({public: isPublic, proto: PROTOCOL, version: VERSION, mode, max: 8, secure: false})));
  };
  let acc = new Uint8Array(0);
  ws.onmessage = event => {
    if (host?.ws !== ws) return;
    const data = new Uint8Array(event.data);
    const joined = new Uint8Array(acc.length + data.length);
    joined.set(acc); joined.set(data, acc.length); acc = joined;
    while (acc.length >= 9) {
      const dv = new DataView(acc.buffer, acc.byteOffset, acc.byteLength);
      const type = acc[0], stream = dv.getUint32(1), len = dv.getUint32(5);
      if (acc.length < 9 + len) break;
      const body = acc.slice(9, 9 + len);
      acc = acc.slice(9 + len);
      if (type === 5) {
        try { host.code = String(JSON.parse(new TextDecoder().decode(body)).code || '').toLowerCase(); } catch (_) {}
        clearTimeout(opened);
        log('INFO', `realm open: ${host.code}.${DOMAIN} (${isPublic ? 'public' : 'private'})`);
        render();
      } else if (type === 2) {
        const id = engine.chromium_peer_accept();
        if (!id) { send(frame(4, stream)); continue; }
        host.streams.set(stream, id);
        render();
      } else if (type === 3) {
        const id = host.streams.get(stream);
        if (id !== undefined && !engine.chromium_peer_push(id, body)) closeStream(stream, true);
      } else if (type === 4) {
        closeStream(stream, false);
        render();
      }
    }
  };
  ws.onclose = () => { if (host?.ws === ws) stop('The Realms server closed the connection.'); };
  ws.onerror = () => {};
  host.timer = setInterval(pump, 16);
}

// ---- The panel (pause menu > Realms) ----
let panel = null;
function el(tag, attrs = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === 'style') e.style.cssText = v; else if (k.startsWith('on')) e[k] = v; else e.setAttribute(k, v);
  }
  for (const kid of kids) e.append(kid);
  return e;
}
const BUTTON = 'display:block;width:100%;margin:6px 0;padding:9px 12px;font:600 15px system-ui,sans-serif;color:#fff;background:#3c3c3c;border:2px solid #1e1e1e;border-radius:6px;cursor:pointer';

function render() {
  if (!panel) return;
  const body = panel.querySelector('[data-body]');
  body.replaceChildren();
  if (!host) {
    body.append(
      el('p', {style: 'margin:0 0 10px;color:#bbb'}, 'Open this world as a realm. Players join with its code from Realms on the title screen, on any version.'),
      el('button', {style: BUTTON, onclick: () => start(false)}, 'Open as Private realm'),
      el('p', {style: 'margin:0 0 6px;color:#888;font-size:13px'}, 'Only people you give the code to can join.'),
      el('button', {style: BUTTON, onclick: () => start(true)}, 'Open as Public realm'),
      el('p', {style: 'margin:0 0 6px;color:#888;font-size:13px'}, 'Listed for everyone in Realms (never with your world\'s name).'),
    );
    if (lastError) body.append(el('p', {style: 'color:#ff6b6b'}, lastError));
  } else if (!host.code) {
    body.append(el('p', {}, 'Opening your realm…'));
  } else {
    const address = `${host.code}.${DOMAIN}`;
    body.append(
      el('p', {style: 'margin:0;color:#bbb'}, `${host.isPublic ? 'Public' : 'Private'} realm open. Players join with:`),
      el('div', {style: 'margin:10px 0;padding:10px;font:700 20px ui-monospace,monospace;color:#ffe066;background:#111;border-radius:6px;text-align:center;user-select:all'}, address),
      el('button', {style: BUTTON, onclick: () => { navigator.clipboard?.writeText(address).catch(() => {}); }}, 'Copy'),
      el('p', {style: 'color:#bbb'}, `Players in your realm: ${host.streams.size + 1}`),
      el('button', {style: BUTTON + ';background:#7a2626', onclick: () => stop('')}, 'Close realm'),
    );
  }
}

function openPanel() {
  if (panel) { panel.remove(); panel = null; }
  if (document.pointerLockElement) document.exitPointerLock();
  panel = el('div', {style: 'position:fixed;inset:0;z-index:2147483000;display:flex;align-items:center;justify-content:center;background:rgba(0,0,0,.55)'},
    el('div', {style: 'width:min(420px,92vw);padding:18px 20px;background:#202020;color:#fff;font:15px system-ui,sans-serif;border:2px solid #555;border-radius:10px;box-shadow:0 10px 40px #000a'},
      el('h2', {style: 'margin:0 0 10px;font-size:20px'}, 'Realms'),
      el('div', {'data-body': ''}),
      el('button', {style: BUTTON + ';background:#2b2b2b', onclick: () => { panel.remove(); panel = null; }}, 'Back to Game')));
  panel.onclick = e => { if (e.target === panel) { panel.remove(); panel = null; } };
  document.body.append(panel);
  render();
}

globalThis.eoRealmHostOpen = openPanel;
globalThis.eoRealmHostClose = () => stop('');

export function attach(module, logger) {
  engine = module;
  if (logger) log = logger;
}
