// A GET for the game's Rust side (crates/chromium-client-render/src/web_http.rs): player
// skins and server resource packs. The local server's /__fetch passes it on without CORS
// limits; hosted, it goes straight to the site. Synchronous, so a Rust thread can wait.
const HTTP_LIMIT = 256 * 1024 * 1024;
export function chromiumHttpGet(url, headers) {
  if (!/^https?:\/\//i.test(url)) throw new Error(`not a web address: ${url}`);
  const pairs = String(headers || '').split('\n').filter(Boolean).map(line => {
    const at = line.indexOf(':');
    return [line.slice(0, at).trim(), line.slice(at + 1).trim()];
  });
  const attempt = (target, send) => {
    const request = new XMLHttpRequest();
    request.open('GET', target, false);
    // Raw bytes from a synchronous request: each byte comes back as one character.
    request.overrideMimeType('text/plain; charset=x-user-defined');
    for (const [name, value] of send) {
      try { request.setRequestHeader(name, value); } catch (_) { /* a header the browser sets itself */ }
    }
    try { request.send(); } catch (_) { return {status: 0}; }
    return request;
  };
  const via = `/__fetch?url=${encodeURIComponent(url)}&h=${encodeURIComponent(JSON.stringify(pairs))}`;
  let answer = attempt(via, []);
  if (answer.status === 404 || answer.status === 0) answer = attempt(url, pairs);
  if (answer.status < 200 || answer.status >= 300) {
    throw new Error(answer.status ? `${url} answered ${answer.status}` : `could not reach ${url}`);
  }
  const text = answer.responseText;
  if (text.length > HTTP_LIMIT) throw new Error(`${url} is too large`);
  const bytes = new Uint8Array(text.length);
  for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i) & 0xff;
  return bytes;
}

// An online-mode server's join (crates/chromium-client-render/src/auth.rs): the Minecraft session service can't be
// reached from a page (no CORS), so the Eaglercraft Online account server passes it on; the token isn't kept.
// Synchronous: the game's network thread (a Worker) waits for it. Answers "<status>\t<body>" (status 0: no answer).
export function eoMcJoin(body) {
  const request = new XMLHttpRequest();
  try {
    request.open('POST', 'https://eaglercraft.online/api/mc/join', false);
    request.setRequestHeader('Content-Type', 'application/json');
    request.send(body);
    const r = JSON.parse(request.responseText || '{}');
    return `${r.status || 0}\t${r.body || ''}`;
  } catch (_) { return '0\t'; }
}
