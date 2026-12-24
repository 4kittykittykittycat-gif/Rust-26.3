// Java servers from the browser: the engine has no TCP here, so each server connection goes
// through our own Wisp servers (Multiplayer > Regions: New York or Los Angeles, or a Custom
// Wisp), as in the 1.14.4 game. The engine queues the sockets it wants
// (chromium_client::relay); this opens a Wisp stream for each and moves its bytes both ways.
// The choice is shared with every version: localStorage eaglercraftonline.wisp.url.
//
// Wisp v1 packets: [type u8][stream u32 LE][payload]. 1 CONNECT {1 (TCP), port u16 LE, host},
// 2 DATA, 3 CONTINUE {packets the server still takes, u32 LE}, 4 CLOSE {reason u8}.
const REGIONS = [
  {id: 'nae', name: 'New York (NAE)', url: 'wss://140-82-13-220.sslip.io/'},
  {id: 'naw', name: 'Los Angeles (NAW)', url: 'wss://149-28-90-55.sslip.io/'},
];
const WISP_KEY = 'eaglercraftonline.wisp.url';
const CHUNK = 64 << 10;
// What the WebSocket may hold unsent before the page stops taking more from the game.
const HIGH_WATER = 4 << 20;
// How long the region has to answer.
const OPEN_TIMEOUT = 10000;

let engine = null, log = () => {};

const norm = url => String(url || '').trim().toLowerCase().replace(/\/+$/, '');
const valid = url => /^wss?:\/\/[^\s/]+/i.test(url);
function wispUrl() {
  try { const url = localStorage.getItem(WISP_KEY); if (url && valid(url)) return url; } catch (_) {}
  return REGIONS[0].url;
}
const regionName = url => REGIONS.find(r => norm(r.url) === norm(url))?.name || 'Custom Wisp';

// ---- ServerNameResolver: an address's _minecraft._tcp SRV record ----
// The relay connects where it is told, so the page resolves what the game would: a
// hostname on the default port may name another host and port in DNS (DNS over HTTPS).
const DOH = [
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

// Why the region closed a stream, in words for the player. Regions give 3 for nearly everything, a mistyped address
// too, so what counts is whether the server had answered.
const REASONS = {
  0x02: '', // closed normally
  0x43: "The server didn't answer in time. It may be offline.",
  0x44: 'The server refused the connection. It may be offline, or the port is wrong.',
  0x47: 'The connection to the server timed out.',
  0x48: "The relay doesn't allow this server. Try another Region.",
  0x49: 'The relay has too many connections right now. Try again soon, or choose another Region.',
};
const reasonFor = (code, answered) => REASONS[code] ??
  (answered ? 'Lost the connection to the server.' : "Couldn't reach the server. Check the address, or try again later.");

function packet(type, stream, payload) {
  const out = new Uint8Array(5 + payload.length);
  out[0] = type;
  new DataView(out.buffer).setUint32(1, stream, true);
  out.set(payload, 5);
  return out;
}

// One Wisp stream for engine connection `id`, on a WebSocket of its own.
async function open(id, typed) {
  const target = await resolveSrv(typed);
  if (target !== typed) log('HOST', `region ${id}: ${typed} is at ${target} (SRV record)`);
  const [host, port] = splitTarget(target);
  const url = wispUrl(), region = regionName(url);
  let socket, pump = 0, credit = 0, isOpen = false, ended = false, answered = false;
  const end = reason => {
    if (ended) return;
    ended = true;
    clearInterval(pump);
    clearTimeout(timer);
    if (isOpen) engine.chromium_relay_close(id, reason);
    else engine.chromium_relay_failed(id, reason || 'The server closed the connection.');
    log(reason ? 'WARN' : 'HOST', `region ${id}: ${target} through ${region}: ${reason || 'closed'}`);
    try { socket?.close(1000); } catch (_) {}
  };
  const timer = setTimeout(() => end(`${region} didn't answer. Try the other one in Multiplayer > Regions.`), OPEN_TIMEOUT);
  try { socket = new WebSocket(url); } catch (error) { end(`${region}: ${error.message}`); return; }
  socket.binaryType = 'arraybuffer';
  const send = () => {
    while (!ended && credit > 0 && socket.readyState === WebSocket.OPEN && socket.bufferedAmount < HIGH_WATER) {
      const bytes = engine.chromium_relay_take(id, CHUNK);
      if (bytes === undefined) { socket.send(packet(4, 1, new Uint8Array([2]))); end(''); break; }
      if (!bytes.length) break;
      credit--;
      socket.send(packet(2, 1, bytes));
    }
  };
  socket.onmessage = event => {
    if (ended || typeof event.data === 'string') return;
    const data = new Uint8Array(event.data);
    if (data.length < 5) return;
    const view = new DataView(data.buffer), type = data[0], stream = view.getUint32(1, true);
    if (type === 3 && stream === 0 && !isOpen) {
      // The server's greeting: how many packets each stream may send ahead. The stream can
      // carry data at once; a server that can't be reached closes it with the reason.
      credit = view.getUint32(5, true);
      const name = new TextEncoder().encode(host), connect = new Uint8Array(3 + name.length);
      connect[0] = 1;
      new DataView(connect.buffer).setUint16(1, port, true);
      connect.set(name, 3);
      socket.send(packet(1, 1, connect));
      clearTimeout(timer);
      isOpen = true;
      log('HOST', `region ${id}: connecting to ${target} through ${region}`);
      engine.chromium_relay_opened(id, target);
      pump = setInterval(send, 4);
    } else if (type === 3 && stream === 1) {
      credit = view.getUint32(5, true);
      send();
    } else if (type === 2 && stream === 1) {
      answered = true;
      if (!engine.chromium_relay_push(id, data.subarray(5))) { socket.send(packet(4, 1, new Uint8Array([2]))); end(''); }
    } else if (type === 4 && (stream === 1 || stream === 0)) {
      end(reasonFor(data[5], answered));
    }
  };
  socket.onclose = () => end(isOpen ? `Lost the connection to ${region}.` : `Could not reach ${region}. Try the other one in Multiplayer > Regions.`);
}

// ---- For the game's Regions screen (crates/chromium-client/src/title/regions.rs) ----
// "id<TAB>name<TAB>url<TAB>players today" per line. The count was kept on an outside service in
// 1.14.4; until our own server counts it, it shows as unknown ("-").
globalThis.eoRegionList = () => REGIONS.map(r => [r.id, r.name, r.url, '-'].join('\t')).join('\n');
globalThis.eoWispGet = wispUrl;
globalThis.eoWispSet = text => {
  const url = String(text || '').trim();
  if (!valid(url) || url.length < 8) return 'A Wisp server starts with wss://';
  try { localStorage.setItem(WISP_KEY, url); } catch (_) {}
  return '';
};
// Top servers (chosen in the panel): the last copy is kept for when the site can't be reached.
const TOP_KEY = 'eaglercraftonline.topServers';
let top = [];
try { const kept = JSON.parse(localStorage.getItem(TOP_KEY) || 'null'); if (Array.isArray(kept)) top = kept; } catch (_) {}
fetch('https://eaglercraft.online/api/servers', {credentials: 'omit', cache: 'no-cache'}).then(r => r.json()).then(d => {
  if (!Array.isArray(d?.servers)) return;
  top = d.servers;
  try { localStorage.setItem(TOP_KEY, JSON.stringify(top)); } catch (_) {}
}).catch(() => {});
// "name<TAB>address" per line.
globalThis.eoTopServers = () => {
  const now = Date.now();
  return top.filter(s => s && s.addr && !s.banned && !(s.until && s.until < now) && !(s.start && s.start > now)).slice(0, 24)
    .map(s => `${String(s.name || s.addr).replace(/[\n\t]/g, ' ').slice(0, 40)}\t${String(s.addr).replace(/\s/g, '').slice(0, 200)}`).join('\n');
};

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
