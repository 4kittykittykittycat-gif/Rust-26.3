// Eaglercraft Online Realms for 26.3, as in the 1.14.4 game.
//  - Joining: the title screen's Realms lists the public realms (eoRealmsList) and joins <code>.eaglerhost.xyz
//    through the relay, like any server.
//  - Hosting: the pause menu's Realms (the game's own screen, realm_host.rs) opens the world to guests from the page
//    (the peer pipes the engine has for a world hosted in a browser), then a WebSocket to the Realms hub carries
//    every player who joins the realm's code into one of those pipes. Secure Mode and bans are the game's
//    (realm_guard.rs): this page never sees a password.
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
globalThis.eoRealmsList = now => {
  if (!list.loading && (now || Date.now() - list.at > 15000)) {
    list.loading = true;
    fetch(`${API}/api/realms`, {credentials: 'omit', cache: 'no-store'})
      .then(r => r.json())
      .then(d => {
        list.text = (d?.realms || []).map(r => [r.code, r.version, r.mode, r.players | 0, r.max | 0, r.secure ? 1 : 0,
          /^[A-Za-z0-9+/]{4096}$/.test(r.icon || '') ? r.icon : ''].join('\t')).join('\n');
      })
      .catch(() => {})
      .finally(() => { list.at = Date.now(); list.loading = false; });
  }
  return list.text;
};

// ---- Hosting ----
let host = null; // {ws, code, isPublic, secure, streams: Map(hubStream -> pipeId), timer, error}
let lastError = '', starting = false;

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

async function start(isPublic, secure) {
  if (host || starting) return;
  starting = true;
  try { await openRealm(isPublic, secure); } finally { starting = false; }
}
async function openRealm(isPublic, secure) {
  lastError = '';
  const mode = engine.chromium_realm_world();
  if (!mode) { lastError = 'Open a world first.'; return; }
  engine.chromium_realm_publish(secure);
  // the world opens to guests on the game's next frames
  for (let i = 0; i < 50 && !engine.chromium_peer_hosting(); i++) await new Promise(r => setTimeout(r, 100));
  if (!engine.chromium_peer_hosting()) { lastError = "The world couldn't be opened to players."; engine.chromium_realm_unpublish(); return; }
  let ws;
  try { ws = new WebSocket(HUB); } catch (_) { lastError = "Couldn't reach the Realms server."; engine.chromium_realm_unpublish(); return; }
  ws.binaryType = 'arraybuffer';
  host = {ws, code: '', isPublic, secure, streams: new Map(), timer: 0, info: 0};
  const opened = setTimeout(() => { if (host?.ws === ws && !host.code) stop("The Realms server didn't answer. Try again."); }, 10000);
  ws.onopen = () => {
    ws.send(frame(1, 0, json({public: isPublic, proto: PROTOCOL, version: VERSION, mode, max: 8, secure})));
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
      } else if (type === 2) {
        const id = engine.chromium_peer_accept();
        if (!id) { send(frame(4, stream)); continue; }
        host.streams.set(stream, id);
      } else if (type === 3) {
        const id = host.streams.get(stream);
        if (id !== undefined && !engine.chromium_peer_push(id, body)) closeStream(stream, true);
      } else if (type === 4) {
        closeStream(stream, false);
      }
    }
  };
  ws.onclose = () => { if (host?.ws === ws) stop('The Realms server closed the connection.'); };
  ws.onerror = () => {};
  host.timer = setInterval(pump, 16);
}

// ---- For the game's Realms screens (crates/chromium-client/src/realm_host.rs) ----
globalThis.eoRealmStart = (isPublic, secure) => { start(!!isPublic, !!secure); };
globalThis.eoRealmHostClose = () => stop('');
// state (off, opening, open), code, players, public, secure, the last error
globalThis.eoRealmState = () => [
  host ? (host.code ? 'open' : 'opening') : starting ? 'opening' : 'off', host?.code || '', host ? host.streams.size + 1 : 0,
  host?.isPublic ? 1 : 0, host?.secure ? 1 : 0, lastError.replace(/[\t\n]/g, ' '),
].join('\t');
globalThis.eoCopy = text => { navigator.clipboard?.writeText(text).catch(() => {}); };

// The world's picture for the public list: 32x32 RGB from the middle of the screen, once per realm, 1.5 seconds
// after the host is back in the world with no menu open. Read right after a frame is drawn, while the canvas has it.
let clearSince = 0;
function picture() {
  if (!host?.isPublic || !host.code || host.icon) return;
  if (!engine.chromium_realm_scene()) { clearSince = 0; return; }
  clearSince ||= performance.now();
  if (performance.now() - clearSince < 1500) return;
  const canvas = document.querySelector('body > canvas');
  if (!canvas?.width) return;
  host.icon = true;
  // Above the hotbar and beside the hand.
  const side = Math.floor(Math.min(canvas.width, canvas.height) * 0.6);
  const small = Object.assign(document.createElement('canvas'), {width: 32, height: 32});
  const g = small.getContext('2d', {willReadFrequently: true});
  g.imageSmoothingQuality = 'high';
  g.drawImage(canvas, (canvas.width - side) / 2, (canvas.height - side) / 2.6, side, side, 0, 0, 32, 32);
  const rgba = g.getImageData(0, 0, 32, 32).data, rgb = new Uint8Array(32 * 32 * 3);
  for (let i = 0; i < 1024; i++) rgb.set(rgba.subarray(i * 4, i * 4 + 3), i * 3);
  send(frame(6, 0, json({players: host.streams.size + 1, icon: btoa(String.fromCharCode(...rgb))})));
}

export function attach(module, logger) {
  engine = module;
  if (logger) log = logger;
  const drawn = window.chromiumFrame;
  window.chromiumFrame = () => { drawn?.(); try { picture(); } catch (error) { log('WARN', `realm picture: ${error}`); } };
}

// Closing the tab with a world open: the browser asks first, as in our other versions. The world itself is saved
// every 45 seconds and whenever the pause menu opens.
addEventListener('beforeunload', event => {
  try { if (!engine?.chromium_realm_world()) return; } catch (_) { return; }
  event.preventDefault();
  event.returnValue = '';
});
