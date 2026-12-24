"""Local development server for the Eaglercraft Online web build: the static files with the headers
WebAssembly threads need (COOP/COEP), and launch logs posted to /log.

The game's resources do not come from here: the player imports their Chromium-prepared
folder in the launcher (chromium-import.js), and the game reads it from OPFS."""
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import parse_qs, unquote, urlsplit
import json
import urllib.request
import os
import socket
import threading

LOG_KEEP = 50
LOG_MAX_POST = 4 << 20

WEB_ROOT = Path(__file__).resolve().parent
LOG_ROOT = WEB_ROOT / 'logs'
LOG_LOCK = threading.Lock()
# Never served: the logs (paths and names of the player's folders), local caches, and
# the server's own files. Decided on the resolved file, so no spelling of the URL
# (%6Cogs, LOGS on Windows, //logs) gets around it.
PRIVATE_DIRS = (LOG_ROOT, WEB_ROOT / '.cache')
PRIVATE_SUFFIXES = ('.log', '.py', '.ps1')
# The prepared 26.3 game folder (the one with horizon-resources.json), handed to the page at
# /__resources/ so it imports by itself: no folder picking. CHROMIUM_GAME_DIR picks it;
# otherwise ./game beside this file, else the newest build the desktop launcher prepared.
def find_game_dir():
    given = os.environ.get('CHROMIUM_GAME_DIR')
    candidates = [Path(given).expanduser()] if given else []
    candidates.append(WEB_ROOT / 'game')
    for base in ('~/.local/share/horizon-launcher', '~/Library/Application Support/horizon-launcher',
                 os.path.join(os.environ.get('APPDATA', ''), 'horizon-launcher')):
        root = Path(base).expanduser() / 'versions'
        if root.is_dir():
            builds = sorted(root.glob('*/.local/horizon-client/26.3'), key=lambda p: p.stat().st_mtime, reverse=True)
            candidates.extend(builds)
    for c in candidates:
        if (c / 'horizon-resources.json').is_file():
            return c.resolve()
    return None


GAME_DIR = find_game_dir()
RESOURCES = '/__resources/'
FETCH_LIMIT = 256 * 1024 * 1024


def game_file_list():
    files = []
    for f in GAME_DIR.rglob('*'):
        if f.is_file():
            files.append([f.relative_to(GAME_DIR).as_posix(), f.stat().st_size])
    return json.dumps(files).encode()


# The address to listen on: this computer only, unless CHROMIUM_HOST says otherwise
# (0.0.0.0 shares it on the local network, for trying it from other devices).
BIND = os.environ.get('CHROMIUM_HOST', '127.0.0.1')


def own_names():
    names = {'127.0.0.1', 'localhost', '[::1]'}
    # Names a proxy in front of it answers to, e.g. tailscale serve's https name.
    names.update(n.lower() for n in os.environ.get('CHROMIUM_NAMES', '').split())
    if BIND != '127.0.0.1':
        host = socket.gethostname()
        names.add(host.lower())
        for info in socket.getaddrinfo(host, None):
            address = info[4][0]
            names.add(f'[{address}]' if ':' in address else address)
    return tuple(names)


# Only these names reach the server, this computer's own: a page on another domain that
# points its name at this computer (DNS rebinding) is turned away.
LOCAL_HOSTS = own_names()


class Handler(SimpleHTTPRequestHandler):
    extensions_map = {**SimpleHTTPRequestHandler.extensions_map, '.js': 'text/javascript', '.wasm': 'application/wasm'}

    def end_headers(self):
        self.send_header('Cross-Origin-Opener-Policy', 'same-origin')
        self.send_header('Cross-Origin-Embedder-Policy', 'require-corp')
        self.send_header('Cross-Origin-Resource-Policy', 'same-origin')
        # Not to be framed by another site, nor read as another content type.
        self.send_header('Content-Security-Policy', "frame-ancestors 'none'")
        self.send_header('X-Content-Type-Options', 'nosniff')
        self.send_header('Referrer-Policy', 'no-referrer')
        # Revalidate instead of re-downloading: the 30 MB wasm answers 304 when unchanged.
        self.send_header('Cache-Control', 'no-cache')
        super().end_headers()

    def _refused(self):
        host = (self.headers.get('Host') or '').rsplit(':', 1)[0].lower()
        if host not in LOCAL_HOSTS:
            self.send_error(421, 'Unknown host')
            return True
        # The game folder is the player's own data: everything in it may be served.
        if unquote(urlsplit(self.path).path).startswith(RESOURCES):
            return False
        target = Path(self.translate_path(self.path))
        if any(target == d or target.is_relative_to(d) for d in PRIVATE_DIRS) or target.suffix.lower() in PRIVATE_SUFFIXES:
            self.send_error(404)
            return True
        return False

    def _same_site(self):
        # The launcher's own requests only: a page on another site could otherwise wipe
        # this site's storage (Clear-Site-Data) or fill the logs with a plain form post.
        fetch_site = self.headers.get('Sec-Fetch-Site')
        origin = self.headers.get('Origin')
        if fetch_site not in (None, 'same-origin') or (origin and urlsplit(origin).netloc.rsplit(':', 1)[0].lower() not in LOCAL_HOSTS):
            self.send_error(403, 'Cross-site request refused')
            return False
        return True

    def do_GET(self):
        # Always send the file itself: rebuilt files can carry an older date than the
        # copy the browser cached, and a date check would then keep serving the old one.
        for name in ('If-Modified-Since', 'If-None-Match'):
            del self.headers[name]
        if urlsplit(self.path).path == '/__fetch':
            return self._fetch()
        if urlsplit(self.path).path == RESOURCES + '__chromium.json':
            host = (self.headers.get('Host') or '').rsplit(':', 1)[0].lower()
            if host not in LOCAL_HOSTS:
                return self.send_error(421, 'Unknown host')
            if GAME_DIR is None:
                return self.send_error(404, 'No game folder')
            body = game_file_list()
            self.send_response(200)
            self.send_header('Content-Type', 'application/json')
            self.send_header('Content-Length', str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if not self._refused():
            super().do_GET()

    def _fetch(self):
        # Player skins and server resource packs for the game (web/http.js): fetched
        # here, since most of those sites don't allow a browser page to read them.
        host = (self.headers.get('Host') or '').rsplit(':', 1)[0].lower()
        if host not in LOCAL_HOSTS:
            return self.send_error(421, 'Unknown host')
        if not self._same_site():
            return
        query = parse_qs(urlsplit(self.path).query)
        url = (query.get('url') or [''])[0]
        if urlsplit(url).scheme not in ('http', 'https'):
            return self.send_error(400, 'Not a web address')
        try:
            pairs = json.loads((query.get('h') or ['[]'])[0])
            headers = {str(k): str(v) for k, v in pairs if str(k).lower() not in ('host', 'cookie')}
        except (ValueError, TypeError):
            headers = {}
        headers.setdefault('User-Agent', 'Eaglercraft Online 26.3')
        try:
            with urllib.request.urlopen(urllib.request.Request(url, headers=headers), timeout=20) as answer:
                body = answer.read(FETCH_LIMIT + 1)
                kind = answer.headers.get('Content-Type', 'application/octet-stream')
        except urllib.error.HTTPError as error:
            return self.send_error(502 if error.code == 404 else error.code, 'Remote answered %d' % error.code)
        except Exception as error:  # noqa: BLE001 - any failure is a bad gateway
            return self.send_error(502, 'Could not reach the site: %s' % error)
        if len(body) > FETCH_LIMIT:
            return self.send_error(502, 'Too large')
        self.send_response(200)
        self.send_header('Content-Type', kind)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_HEAD(self):
        if not self._refused():
            super().do_HEAD()

    def translate_path(self, path):
        url_path = unquote(urlsplit(path).path)
        if url_path.startswith(RESOURCES):
            if GAME_DIR is None:
                return str(WEB_ROOT / '.missing')
            target = (GAME_DIR / url_path[len(RESOURCES):]).resolve()
            return str(target) if target.is_relative_to(GAME_DIR) else str(WEB_ROOT / '.missing')
        target = (WEB_ROOT / unquote(urlsplit(path).path).lstrip('/')).resolve()
        if not target.is_relative_to(WEB_ROOT):
            return str(WEB_ROOT / '.missing')
        return str(target)

    def list_directory(self, path):
        self.send_error(403, 'Directory listing disabled')

    def do_POST(self):
        host = (self.headers.get('Host') or '').rsplit(':', 1)[0].lower()
        if host not in LOCAL_HOSTS:
            return self.send_error(421, 'Unknown host')
        if not self._same_site():
            return
        if urlsplit(self.path).path == '/clear-site-data':
            # The launcher's "delete all local data": the browser drops all of the site's
            # storage, the space it still counts for unfinished writes included.
            self.send_response(204)
            self.send_header('Clear-Site-Data', '"storage"')
            self.end_headers()
            return
        if urlsplit(self.path).path != '/log':
            return self.send_error(404)
        length = min(int(self.headers.get('Content-Length', '0')), LOG_MAX_POST)
        body = self.rfile.read(length) if length > 0 else b''
        # Launch logs: one file per launch in logs/, the newest LOG_KEEP kept.
        session = parse_qs(urlsplit(self.path).query).get('session', ['unknown'])[0]
        session = ''.join(c for c in session if c.isalnum() or c == '-')[:64] or 'unknown'
        with LOG_LOCK:
            LOG_ROOT.mkdir(exist_ok=True)
            target = LOG_ROOT / f'{session}.log'
            fresh = not target.exists()
            with target.open('ab') as f:
                f.write(body)
                if not body.endswith(b'\n'):
                    f.write(b'\n')
            if fresh:
                logs = sorted(LOG_ROOT.glob('*.log'), key=lambda p: p.stat().st_mtime)
                for stale in logs[:-LOG_KEEP]:
                    stale.unlink(missing_ok=True)
        self.send_response(204)
        self.end_headers()


if __name__ == '__main__':
    port = int(os.environ.get('PORT', '8766'))
    server = ThreadingHTTPServer((BIND, port), partial(Handler, directory=str(WEB_ROOT)))
    print(f'Game files: {GAME_DIR}' if GAME_DIR else 'Game files: none found (put the prepared 26.3 folder at ./game or set CHROMIUM_GAME_DIR)', flush=True)
    for name in sorted(LOCAL_HOSTS):
        print(f'Eaglercraft Online: http://{name}:{port}/', flush=True)
    server.serve_forever()
