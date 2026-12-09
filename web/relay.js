// Java servers from the browser: the engine has no TCP here, so each server connection
// goes through a WebSocket relay (o_xer's 26.x relay: /minecraft?target=host:port, raw
// Minecraft bytes in binary frames). The engine queues the sockets it wants
// (chromium_client::relay); this opens them and moves their bytes both ways.
//
// The player keeps a list of relays (the Relays button on the Multiplayer screen opens
// it). A connection tries the chosen relay first, then the others, and remembers the one
// that answered. `?relay=wss://...` on the page's address adds one and chooses it.
const DEFAULT_RELAYS = [
  'wss://relay.rohita.workers.dev',
  'wss://eagler-minecraft-relay.u2471966200.workers.dev',
];
// Earlier builds listed a relay on this computer; it is not offered any more.
const RETIRED = ['ws://localhost:8787'];
const LIST_KEY = 'chromium-relays';
const CHOSEN_KEY = 'chromium-relay';
// What a socket may hold unsent before the page stops taking more from the game.
const HIGH_WATER = 4 << 20;
const CHUNK = 64 << 10;
// How long a relay has to open a socket before the next one is tried.
const OPEN_TIMEOUT = 6000;

let engine = null, log = () => {};

const clean = url => url.trim().replace(/\/+$/, '');
const valid = url => /^wss?:\/\/[^\s/]+/i.test(url);

function load(key, fallback) {
  try { const v = localStorage.getItem(key); return v === null ? fallback : JSON.parse(v); } catch { return fallback; }
}
function store(key, value) {
  try { localStorage.setItem(key, JSON.stringify(value)); } catch {}
}
export function relays() {
  const list = load(LIST_KEY, null);
  const kept = Array.isArray(list) ? list.filter(url => valid(url) && !RETIRED.includes(url)) : [];
  return kept.length ? kept : [...DEFAULT_RELAYS];
}
function chosen() {
  const list = relays();
  const pick = load(CHOSEN_KEY, null);
  return list.includes(pick) ? pick : list[0];
}
function choose(url) { store(CHOSEN_KEY, url); }
function setList(list) { store(LIST_KEY, list); }

// `?relay=` adds a relay and chooses it.
try {
  const given = new URL(location.href).searchParams.get('relay');
  if (given && valid(clean(given))) {
    const url = clean(given);
    const list = relays();
    if (!list.includes(url)) setList([url, ...list]);
    choose(url);
  }
} catch {}

// The chosen relay first, then the rest in list order.
function order() {
  const first = chosen();
  return [first, ...relays().filter(url => url !== first)];
}

// ---- ServerNameResolver: an address's _minecraft._tcp SRV record ----
// The relay connects where it is told, so the page resolves what the game would: a
// hostname on the default port may name another host and port in DNS (DNS over HTTPS).
const DOH = [
  name => fetch(`https://dns.google/resolve?name=${encodeURIComponent(name)}&type=SRV`),
  name => fetch(`https://cloudflare-dns.com/dns-query?name=${encodeURIComponent(name)}&type=SRV`, {headers: {accept: 'application/dns-json'}}),
];
function splitTarget(target) {
  const v6 = target.match(/^\[(.+)\]:(\d+)$/);
  if (v6) return [v6[1], Number(v6[2])];
  const at = target.lastIndexOf(':');
  return [target.slice(0, at), Number(target.slice(at + 1))];
}
const joinTarget = (host, port) => (host.includes(':') ? `[${host}]:${port}` : `${host}:${port}`);
async function resolveSrv(target) {
  const [host, port] = splitTarget(target);
  // Vanilla looks the record up only for a name on the default port.
  if (port !== 25565 || /^[\d.]+$/.test(host) || host.includes(':') || !host.includes('.')) return target;
  for (const query of DOH) {
    try {
      const response = await Promise.race([
        query(`_minecraft._tcp.${host}`),
        new Promise((_, reject) => setTimeout(() => reject(new Error('timeout')), 3000)),
      ]);
      if (!response.ok) continue;
      const answers = ((await response.json()).Answer ?? [])
        .map(a => String(a.data).trim().split(/\s+/))
        .filter(parts => parts.length === 4)
        .map(([priority, weight, srvPort, srvHost]) => ({priority: +priority, weight: +weight, port: +srvPort, host: srvHost.replace(/\.$/, '')}))
        .filter(a => a.host && a.port > 0 && a.port < 65536);
      if (!answers.length) return target;
      answers.sort((a, b) => a.priority - b.priority || b.weight - a.weight);
      return joinTarget(answers[0].host, answers[0].port);
    } catch {}
  }
  return target;
}

// One socket for engine connection `id`, trying relays in turn until one opens.
async function open(id, typed) {
  const target = await resolveSrv(typed);
  if (target !== typed) log('HOST', `relay ${id}: ${typed} is at ${target} (SRV record)`);
  const candidates = order();
  const failures = [];
  const attempt = index => {
    if (index >= candidates.length) {
      engine.chromium_relay_failed(id, `Could not reach a relay (${failures.join('; ')}). Pick or add one with the Relays button.`);
      log('WARN', `relay ${id}: ${target}: every relay failed (${failures.join('; ')})`);
      return;
    }
    const relay = candidates[index];
    let socket;
    try {
      socket = new WebSocket(`${relay}/minecraft?target=${encodeURIComponent(target)}`);
    } catch (error) {
      failures.push(`${relay}: ${error.message}`);
      attempt(index + 1);
      return;
    }
    socket.binaryType = 'arraybuffer';
    let isOpen = false, pump = 0, gaveUp = false;
    const timer = setTimeout(() => {
      if (isOpen) return;
      gaveUp = true;
      failures.push(`${relay}: no answer`);
      try { socket.close(); } catch {}
      attempt(index + 1);
    }, OPEN_TIMEOUT);
    socket.onopen = () => {
      if (gaveUp) { socket.close(); return; }
      clearTimeout(timer);
      isOpen = true;
      if (relay !== chosen()) choose(relay);
      log('HOST', `relay ${id}: connected to ${target} through ${relay}`);
      engine.chromium_relay_opened(id, target);
      pump = setInterval(() => {
        while (socket.readyState === WebSocket.OPEN && socket.bufferedAmount < HIGH_WATER) {
          const bytes = engine.chromium_relay_take(id, CHUNK);
          if (bytes === undefined) { socket.close(1000); break; }
          if (!bytes.length) break;
          socket.send(bytes);
        }
      }, 4);
    };
    socket.onmessage = event => {
      if (!engine.chromium_relay_push(id, new Uint8Array(event.data))) socket.close(1000);
    };
    socket.onclose = event => {
      clearInterval(pump);
      clearTimeout(timer);
      const why = event.reason || (event.code === 1006 ? 'could not be reached' : `code ${event.code}`);
      if (isOpen) {
        // The relay says why it closed; the game shows it instead of a bare
        // "closed by the server".
        const host = relay.replace(/^wss?:\/\//, '');
        const told = event.reason === 'target closed' ? `the server ended the connection (relay ${host})`
          : event.reason === 'target socket failed' || event.reason === 'target read failed' || event.reason === 'target write failed'
            ? `the relay lost its connection to the server (${host})`
            : event.reason ? `${event.reason} (relay ${host})`
            : event.code === 1000 ? '' : `the relay connection dropped, code ${event.code} (${host})`;
        engine.chromium_relay_close(id, told);
        log('HOST', `relay ${id}: closed, code ${event.code} ${JSON.stringify(event.reason)} (${relay})`);
      } else if (!gaveUp) {
        gaveUp = true;
        // The relay answered but refused this server: another relay will not do better.
        if (event.code !== 1006 && event.reason) {
          engine.chromium_relay_failed(id, `The relay refused the connection: ${why}`);
          log('WARN', `relay ${id}: ${relay} refused ${target} (${why})`);
          return;
        }
        failures.push(`${relay}: ${why}`);
        attempt(index + 1);
      }
    };
  };
  attempt(0);
}

// ---- The Relays panel ----
// Whether a relay answers: its root WebSocket (the LAN signalling endpoint) opens.
function check(url) {
  return new Promise(resolve => {
    let socket;
    try { socket = new WebSocket(url); } catch { resolve(false); return; }
    const done = ok => { clearTimeout(timer); try { socket.close(); } catch {} resolve(ok); };
    const timer = setTimeout(() => done(false), OPEN_TIMEOUT);
    socket.onopen = () => done(true);
    socket.onerror = () => done(false);
  });
}

const STYLE = `
#relays { position: fixed; inset: 0; z-index: 50; display: grid; place-items: center; background: rgba(0,0,0,.65);
  font: 600 16px "Pixelify Sans", ui-monospace, monospace; color: #fff; text-shadow: 2px 2px 0 #3f3f3f; }
#relays[hidden] { display: none; }
#relays .panel { width: min(560px, 92vw); background: rgba(0,0,0,.55); border: 2px solid #000; box-shadow: 0 0 0 2px #555; padding: 16px; display: grid; gap: 12px; }
#relays h2 { margin: 0; text-align: center; font-size: 20px; }
#relays p { margin: 0; color: #a0a0a0; font-size: 13px; text-shadow: 1px 1px 0 #000; }
#relays ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; max-height: 45vh; overflow: auto; }
#relays li { display: grid; grid-template-columns: auto 1fr auto auto; gap: 10px; align-items: center; padding: 6px 8px; border: 2px solid transparent; cursor: pointer; }
#relays li.on { border-color: #fff; background: rgba(255,255,255,.08); }
#relays .dot { width: 10px; height: 10px; background: #777; box-shadow: 0 0 0 2px #000; }
#relays .dot.ok { background: #55ff55; } #relays .dot.bad { background: #ff5555; }
#relays .url { overflow-wrap: anywhere; font-size: 14px; }
#relays .state { font-size: 12px; color: #a0a0a0; }
#relays button { font: inherit; color: #fff; text-shadow: 2px 2px 0 #3f3f3f; border: 0; padding: 6px 12px; cursor: pointer;
  background: linear-gradient(#7d7d7d, #6b6b6b 50%, #5f5f5f); box-shadow: inset 0 2px 0 rgba(255,255,255,.35), inset 0 -3px 0 rgba(0,0,0,.35), 0 0 0 2px #000; }
#relays button:hover { background: linear-gradient(#8a8fb8, #7378a8 50%, #646a9c); box-shadow: inset 0 2px 0 rgba(255,255,255,.35), inset 0 -3px 0 rgba(0,0,0,.35), 0 0 0 2px #fff; }
#relays li button { padding: 2px 8px; font-size: 13px; }
#relays .add { display: grid; grid-template-columns: 1fr auto; gap: 8px; }
#relays input { font: 14px ui-monospace, monospace; color: #fff; background: #000; border: 2px solid #a0a0a0; padding: 6px 8px; outline: none; }
#relays input:focus { border-color: #fff; }
#relays .row { display: flex; gap: 8px; justify-content: center; }
`;

let panel = null;
function render() {
  const list = relays(), pick = chosen();
  const ul = panel.querySelector('ul');
  ul.replaceChildren(...list.map(url => {
    const li = document.createElement('li');
    li.className = url === pick ? 'on' : '';
    li.title = 'Use this relay';
    li.innerHTML = '<span class="dot"></span><span class="url"></span><span class="state">checking…</span><button type="button">Remove</button>';
    li.querySelector('.url').textContent = url;
    li.onclick = () => { choose(url); render(); };
    li.querySelector('button').onclick = event => {
      event.stopPropagation();
      const left = relays().filter(u => u !== url);
      setList(left.length ? left : [...DEFAULT_RELAYS]);
      render();
    };
    check(url).then(ok => {
      li.querySelector('.dot').className = `dot ${ok ? 'ok' : 'bad'}`;
      li.querySelector('.state').textContent = ok ? 'online' : 'offline';
    });
    return li;
  }));
}
function build() {
  const style = document.createElement('style');
  style.textContent = STYLE;
  document.head.append(style);
  panel = document.createElement('div');
  panel.id = 'relays';
  panel.hidden = true;
  panel.innerHTML = `<div class="panel" role="dialog" aria-label="Relays">
    <h2>Relays</h2>
    <p>Java servers are joined through a WebSocket relay. Click one to use it; if it is offline the others are tried.</p>
    <ul></ul>
    <form class="add"><input type="text" placeholder="wss://relay.example.com" spellcheck="false" autocomplete="off"><button type="submit">Add</button></form>
    <div class="row"><button type="button" data-reset>Reset list</button><button type="button" data-done>Done</button></div>
  </div>`;
  const input = panel.querySelector('input');
  panel.querySelector('form').onsubmit = event => {
    event.preventDefault();
    const url = clean(input.value);
    if (!valid(url)) { input.focus(); return; }
    const list = relays();
    if (!list.includes(url)) setList([...list, url]);
    choose(url);
    input.value = '';
    render();
  };
  panel.querySelector('[data-reset]').onclick = () => { setList([...DEFAULT_RELAYS]); choose(DEFAULT_RELAYS[0]); render(); };
  panel.querySelector('[data-done]').onclick = () => { panel.hidden = true; };
  // Keys typed here are the panel's, not the game's.
  for (const type of ['keydown', 'keyup', 'keypress']) panel.addEventListener(type, event => event.stopPropagation());
  panel.addEventListener('keydown', event => { if (event.key === 'Escape') panel.hidden = true; });
  document.body.append(panel);
}
export function showRelays() {
  if (!panel) build();
  render();
  panel.hidden = false;
  if (document.pointerLockElement) document.exitPointerLock();
}
globalThis.chromiumOpenRelays = showRelays;

// Starts taking the engine's socket requests.
export function attach(module, logger) {
  engine = module;
  log = logger;
  setInterval(() => {
    for (let request; (request = engine.chromium_relay_next()) !== undefined;) {
      const space = request.indexOf(' ');
      open(Number(request.slice(0, space)), request.slice(space + 1));
    }
  }, 10);
}
