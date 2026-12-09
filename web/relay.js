// Java servers from the browser: the engine has no TCP here, so each server connection
// goes through a WebSocket relay (o_xer's 26.x relay: /minecraft?target=host:port, raw
// Minecraft bytes in binary frames). The engine queues the sockets it wants
// (chromium_client::relay); this opens them and moves their bytes both ways.
//
// The relay is `?relay=wss://...` on the page's address (kept for next time), else the
// last one used, else DEFAULT_RELAY.
const DEFAULT_RELAY = 'wss://relay.rohita.workers.dev';
const KEY = 'chromium-relay';
// What a socket may hold unsent before the page stops taking more from the game.
const HIGH_WATER = 4 << 20;
const CHUNK = 64 << 10;

let engine = null, log = () => {};

export function relayUrl() {
  let chosen = null;
  try {
    chosen = new URL(location.href).searchParams.get('relay');
    if (chosen) localStorage.setItem(KEY, chosen);
    else chosen = localStorage.getItem(KEY);
  } catch {}
  return (chosen || DEFAULT_RELAY).replace(/\/+$/, '');
}

function open(id, target) {
  const url = `${relayUrl()}/minecraft?target=${encodeURIComponent(target)}`;
  let socket;
  try {
    socket = new WebSocket(url);
  } catch (error) {
    engine.chromium_relay_failed(id, `Relay unavailable: ${error.message}`);
    return;
  }
  socket.binaryType = 'arraybuffer';
  let isOpen = false, pump = 0;
  socket.onopen = () => {
    isOpen = true;
    log('HOST', `relay ${id}: connected to ${target} through ${relayUrl()}`);
    engine.chromium_relay_opened(id);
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
    const why = event.reason || (event.code === 1006 ? 'the relay could not be reached' : `code ${event.code}`);
    if (isOpen) {
      engine.chromium_relay_close(id);
      log('HOST', `relay ${id}: closed (${why})`);
    } else {
      engine.chromium_relay_failed(id, `Could not connect through the relay: ${why}`);
      log('WARN', `relay ${id}: ${target} failed (${why})`);
    }
  };
}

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
