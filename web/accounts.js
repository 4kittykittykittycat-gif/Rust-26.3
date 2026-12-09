// Offline accounts: a name, a skin (wide or slim) and a cape each, kept in this browser.
// The title screen's account button opens the switcher; the chosen account takes effect
// when the game starts, so switching reloads the page. At start-up `applyActive` writes
// the account into the game folder before the engine reads it:
//   chromium-player.txt  "name:<name>"   (crates/chromium-client/src/offline_name.rs)
//   chromium-skin.png / chromium-skin.txt ("wide" | "slim"), chromium-cape.png
//                                         (crates/chromium-client-render/src/skins.rs)
// Offline-mode servers send no skins, so only this player sees them.
import * as store from './session-store.js';

const LIST_KEY = 'chromium-accounts';
const ACTIVE_KEY = 'chromium-account';
const NAME_FILE = 'chromium-player.txt';
const SKIN_FILE = 'chromium-skin.png';
const MODEL_FILE = 'chromium-skin.txt';
const CAPE_FILE = 'chromium-cape.png';
const NAME = /^[A-Za-z0-9_]{3,16}$/;

// ---- Stored accounts ----
function load() {
  try {
    const list = JSON.parse(localStorage.getItem(LIST_KEY) ?? '[]');
    return Array.isArray(list) ? list.filter(a => a && NAME.test(a.name)) : [];
  } catch { return []; }
}
function save(list) {
  localStorage.setItem(LIST_KEY, JSON.stringify(list));
}
const activeId = () => localStorage.getItem(ACTIVE_KEY);
const newId = () => Math.random().toString(36).slice(2, 10);

const dataUrlBytes = url => Uint8Array.from(atob(url.split(',')[1]), c => c.charCodeAt(0));

// The game's own name the first time: the account list starts with it.
async function seed() {
  if (load().length) return;
  let name = null;
  try {
    const bytes = await store.getFile(NAME_FILE);
    if (bytes) name = new TextDecoder().decode(bytes).match(/^name:(.+)$/m)?.[1]?.trim();
  } catch {}
  if (!name || !NAME.test(name)) return;
  const account = {id: newId(), name, skin: null, slim: false, cape: null};
  save([account]);
  localStorage.setItem(ACTIVE_KEY, account.id);
}

/** Writes the chosen account into the game folder; call before the engine starts. */
export async function applyActive(log = () => {}) {
  await seed();
  const account = load().find(a => a.id === activeId());
  if (!account) return;
  try {
    await store.putFile(NAME_FILE, new TextEncoder().encode(`name:${account.name}\n`));
    if (account.skin) {
      await store.putFile(SKIN_FILE, dataUrlBytes(account.skin));
      await store.putFile(MODEL_FILE, new TextEncoder().encode(account.slim ? 'slim\n' : 'wide\n'));
    } else {
      await store.removeFile(SKIN_FILE);
      await store.removeFile(MODEL_FILE);
    }
    if (account.cape) await store.putFile(CAPE_FILE, dataUrlBytes(account.cape));
    else await store.removeFile(CAPE_FILE);
    log('HOST', `account: ${account.name}${account.skin ? `, ${account.slim ? 'slim' : 'wide'} skin` : ''}${account.cape ? ', cape' : ''}`);
  } catch (error) {
    log('WARN', `account not applied: ${error.message}`);
  }
}

// ---- Images ----
function readImage(file) {
  return new Promise((resolve, reject) => {
    if (!/^image\/png$/.test(file.type) && !/\.png$/i.test(file.name)) {
      reject(new Error('Pick a PNG image.'));
      return;
    }
    const reader = new FileReader();
    reader.onerror = () => reject(new Error('The file could not be read.'));
    reader.onload = () => {
      const image = new Image();
      image.onload = () => resolve({url: reader.result, image});
      image.onerror = () => reject(new Error('That is not a PNG image.'));
      image.src = reader.result;
    };
    reader.readAsDataURL(file);
  });
}
const loadImage = url => new Promise(resolve => {
  if (!url) { resolve(null); return; }
  const image = new Image();
  image.onload = () => resolve(image);
  image.onerror = () => resolve(null);
  image.src = url;
});

// Slim skins have arms three pixels wide; this guesses it from the right arm's fourth
// column, which a slim skin leaves transparent.
function looksSlim(image) {
  if (image.height !== 64) return false;
  const c = document.createElement('canvas');
  c.width = 64; c.height = 64;
  const g = c.getContext('2d');
  g.drawImage(image, 0, 0);
  const column = g.getImageData(54, 20, 1, 12).data;
  for (let i = 3; i < column.length; i += 4) if (column[i]) return false;
  return true;
}

// ---- Drawing ----
// Front view of a skin, 16x32 texture pixels: [source x, y, width, height, at x, at y].
function frontParts(legacy, slim) {
  const arm = slim ? 3 : 4;
  const parts = [
    [8, 8, 8, 8, 4, 0], [20, 20, 8, 12, 4, 8],
    [44, 20, arm, 12, 4 - arm, 8], [4, 20, 4, 12, 4, 20],
  ];
  if (legacy) {
    parts.push([44, 20, arm, 12, 12, 8, true], [4, 20, 4, 12, 8, 20, true]);
  } else {
    parts.push([36, 52, arm, 12, 12, 8], [20, 52, 4, 12, 8, 20]);
  }
  const overlay = [[40, 8, 8, 8, 4, 0]];
  if (!legacy) {
    overlay.push([20, 36, 8, 12, 4, 8], [44, 36, arm, 12, 4 - arm, 8], [52, 52, arm, 12, 12, 8],
      [4, 36, 4, 12, 4, 20], [4, 52, 4, 12, 8, 20]);
  }
  return {parts, overlay};
}
function drawFront(canvas, image, slim) {
  const g = canvas.getContext('2d');
  g.imageSmoothingEnabled = false;
  g.clearRect(0, 0, canvas.width, canvas.height);
  const scale = Math.floor(Math.min(canvas.width / 16, canvas.height / 32));
  const ox = Math.floor((canvas.width - 16 * scale) / 2), oy = Math.floor((canvas.height - 32 * scale) / 2);
  if (!image) {
    // No skin: the game uses the default one; a plain silhouette stands in here.
    g.fillStyle = 'rgba(255,255,255,.12)';
    for (const [x, y, w, h] of [[4, 0, 8, 8], [4, 8, 8, 12], [0, 8, 4, 12], [12, 8, 4, 12], [4, 20, 4, 12], [8, 20, 4, 12]]) {
      g.fillRect(ox + x * scale, oy + y * scale, w * scale, h * scale);
    }
    return;
  }
  const legacy = image.height === 32;
  const {parts, overlay} = frontParts(legacy, slim);
  const place = (sx, sy, w, h, x, y, mirror) => {
    const dx = ox + x * scale, dy = oy + y * scale;
    if (mirror) {
      g.save();
      g.translate(dx + w * scale, dy);
      g.scale(-1, 1);
      g.drawImage(image, sx, sy, w, h, 0, 0, w * scale, h * scale);
      g.restore();
    } else {
      g.drawImage(image, sx, sy, w, h, dx, dy, w * scale, h * scale);
    }
  };
  for (const p of parts) place(...p);
  for (const p of overlay) place(...p);
}
function drawHead(canvas, image) {
  const g = canvas.getContext('2d');
  g.imageSmoothingEnabled = false;
  g.clearRect(0, 0, canvas.width, canvas.height);
  if (!image) {
    g.fillStyle = 'rgba(255,255,255,.12)';
    g.fillRect(0, 0, canvas.width, canvas.height);
    return;
  }
  g.drawImage(image, 8, 8, 8, 8, 0, 0, canvas.width, canvas.height);
  g.drawImage(image, 40, 8, 8, 8, 0, 0, canvas.width, canvas.height);
}
// A cape's outer face is its 10x16 pixels at (1, 1) of a 64x32 layout (any multiple).
function drawCape(canvas, image) {
  const g = canvas.getContext('2d');
  g.imageSmoothingEnabled = false;
  g.clearRect(0, 0, canvas.width, canvas.height);
  if (!image) return;
  const unit = image.width / 64;
  const scale = Math.floor(Math.min(canvas.width / 10, canvas.height / 16));
  const ox = Math.floor((canvas.width - 10 * scale) / 2), oy = Math.floor((canvas.height - 16 * scale) / 2);
  g.drawImage(image, unit, unit, 10 * unit, 16 * unit, ox, oy, 10 * scale, 16 * scale);
}

// ---- The switcher ----
const STYLE = `
#accounts { position: fixed; inset: 0; z-index: 50; display: grid; place-items: center; background: rgba(0,0,0,.7);
  font: 600 15px "Pixelify Sans", ui-monospace, monospace; color: #fff; }
#accounts[hidden] { display: none; }
#accounts .shell { width: min(760px, 94vw); max-height: 92vh; display: grid; grid-template-rows: auto 1fr auto;
  background: rgba(16,16,16,.92); border: 2px solid #000; box-shadow: 0 0 0 2px #555, 0 18px 50px rgba(0,0,0,.6); }
#accounts header { display: flex; align-items: center; justify-content: space-between; padding: 12px 16px; border-bottom: 2px solid #000; box-shadow: 0 2px 0 #2a2a2a; }
#accounts h2 { margin: 0; font-size: 20px; text-shadow: 2px 2px 0 #3f3f3f; }
#accounts .hint { color: #8b8b8b; font-size: 12px; font-weight: 500; }
#accounts .body { display: grid; grid-template-columns: 230px 1fr; min-height: 0; }
#accounts .list { border-right: 2px solid #000; box-shadow: 2px 0 0 #2a2a2a; display: grid; grid-template-rows: 1fr auto; min-height: 0; }
#accounts ul { list-style: none; margin: 0; padding: 8px; overflow: auto; display: grid; gap: 4px; align-content: start; }
#accounts li { display: grid; grid-template-columns: 32px 1fr; gap: 10px; align-items: center; padding: 6px 8px; cursor: pointer; border: 2px solid transparent; }
#accounts li:hover { background: rgba(255,255,255,.06); }
#accounts li.selected { border-color: #fff; background: rgba(255,255,255,.08); }
#accounts li canvas { width: 32px; height: 32px; image-rendering: pixelated; box-shadow: 0 0 0 2px #000; }
#accounts li .who { display: grid; gap: 2px; min-width: 0; }
#accounts li .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; text-shadow: 2px 2px 0 #3f3f3f; }
#accounts li .tag { font-size: 11px; color: #8b8b8b; }
#accounts li .tag.active { color: #55ff55; }
#accounts .list .foot { padding: 8px; border-top: 2px solid #000; box-shadow: 0 -2px 0 #2a2a2a inset; }
#accounts .editor { display: grid; grid-template-columns: 180px 1fr; gap: 20px; padding: 16px; align-content: start; overflow: auto; }
#accounts .stage { display: grid; gap: 10px; justify-items: center; }
#accounts .doll { width: 160px; height: 300px; image-rendering: pixelated;
  background: radial-gradient(ellipse at 50% 92%, rgba(0,0,0,.45) 0 22%, transparent 23%), linear-gradient(#2b2b2b, #1b1b1b);
  box-shadow: 0 0 0 2px #000, inset 0 0 0 1px #3a3a3a; }
#accounts .doll.drop { box-shadow: 0 0 0 2px #fff; }
#accounts .fields { display: grid; gap: 14px; align-content: start; }
#accounts label { display: grid; gap: 6px; color: #a0a0a0; font-size: 12px; }
#accounts input[type=text] { font: 600 15px "Pixelify Sans", ui-monospace, monospace; color: #fff; background: #000; border: 2px solid #a0a0a0; padding: 7px 9px; outline: none; }
#accounts input[type=text]:focus { border-color: #fff; }
#accounts input[aria-invalid=true] { border-color: #ff5555; }
#accounts .error { color: #ff5555; font-size: 12px; min-height: 14px; }
#accounts .row { display: flex; gap: 8px; flex-wrap: wrap; align-items: center; }
#accounts .group { display: grid; gap: 8px; padding: 10px; background: rgba(0,0,0,.35); box-shadow: inset 0 0 0 1px #2e2e2e; }
#accounts .group .title { display: flex; justify-content: space-between; align-items: center; color: #e0e0e0; font-size: 13px; }
#accounts .cape { width: 40px; height: 64px; image-rendering: pixelated; box-shadow: 0 0 0 2px #000; background: #1b1b1b; }
#accounts button { font: 600 14px "Pixelify Sans", ui-monospace, monospace; color: #fff; text-shadow: 2px 2px 0 #3f3f3f; border: 0; padding: 7px 14px; cursor: pointer;
  background: linear-gradient(#7d7d7d, #6b6b6b 50%, #5f5f5f); box-shadow: inset 0 2px 0 rgba(255,255,255,.35), inset 0 -3px 0 rgba(0,0,0,.35), 0 0 0 2px #000; }
#accounts button:hover:not(:disabled) { background: linear-gradient(#8a8fb8, #7378a8 50%, #646a9c); box-shadow: inset 0 2px 0 rgba(255,255,255,.35), inset 0 -3px 0 rgba(0,0,0,.35), 0 0 0 2px #fff; }
#accounts button:disabled { background: #2c2c2c; color: #8b8b8b; text-shadow: none; cursor: default; box-shadow: 0 0 0 2px #000; }
#accounts button.wide { width: 100%; }
#accounts button.primary { background: linear-gradient(#5aa04a, #4a8a3c 50%, #3e7832); }
#accounts button.primary:hover:not(:disabled) { background: linear-gradient(#69b558, #579e48 50%, #4a8a3c); }
#accounts button.danger:hover:not(:disabled) { background: linear-gradient(#b85a5a, #a34848 50%, #8f3c3c); }
#accounts .seg { display: inline-flex; box-shadow: 0 0 0 2px #000; }
#accounts .seg button { box-shadow: inset 0 2px 0 rgba(255,255,255,.2), inset 0 -3px 0 rgba(0,0,0,.35); padding: 5px 12px; }
#accounts .seg button[aria-pressed=true] { background: linear-gradient(#a0a0a0, #8b8b8b 50%, #7d7d7d); color: #ffffa0; }
#accounts footer { display: flex; justify-content: space-between; gap: 8px; padding: 12px 16px; border-top: 2px solid #000; box-shadow: 0 -2px 0 #2a2a2a inset; }
#accounts footer .row { flex-wrap: nowrap; }
@media (max-width: 640px) { #accounts .body { grid-template-columns: 1fr; } #accounts .editor { grid-template-columns: 1fr; } }
`;

let root = null, accounts = [], selected = null, draft = null, images = {skin: null, cape: null};

const $ = selector => root.querySelector(selector);

async function refreshImages() {
  images.skin = await loadImage(draft?.skin);
  images.cape = await loadImage(draft?.cape);
}
function dirty() {
  const saved = accounts.find(a => a.id === draft?.id);
  return !saved || ['name', 'skin', 'slim', 'cape'].some(k => saved[k] !== draft[k]);
}

function renderList() {
  const ul = $('ul');
  ul.replaceChildren(...accounts.map(account => {
    const li = document.createElement('li');
    li.className = account.id === selected ? 'selected' : '';
    const head = document.createElement('canvas');
    head.width = 8; head.height = 8;
    loadImage(account.skin).then(image => drawHead(head, image));
    const who = document.createElement('div');
    who.className = 'who';
    const name = document.createElement('span');
    name.className = 'name';
    name.textContent = account.name;
    const tag = document.createElement('span');
    const isActive = account.id === activeId();
    tag.className = `tag${isActive ? ' active' : ''}`;
    tag.textContent = isActive ? 'Playing as this account' : (account.skin ? (account.slim ? 'Slim skin' : 'Wide skin') : 'Default skin');
    who.append(name, tag);
    li.append(head, who);
    li.onclick = () => select(account.id);
    return li;
  }));
}

function renderEditor() {
  const name = $('[name=name]');
  if (document.activeElement !== name) name.value = draft.name;
  const nameOk = NAME.test(draft.name);
  const taken = accounts.some(a => a.id !== draft.id && a.name.toLowerCase() === draft.name.toLowerCase());
  name.setAttribute('aria-invalid', String(!nameOk || taken));
  $('[data-name-error]').textContent = !nameOk ? '3–16 letters, numbers or _' : taken ? 'Another account has this name' : '';
  drawFront($('.doll'), images.skin, draft.slim);
  drawCape($('.cape'), images.cape);
  for (const button of root.querySelectorAll('[data-model]')) {
    button.setAttribute('aria-pressed', String((button.dataset.model === 'slim') === draft.slim));
    button.disabled = !draft.skin;
  }
  $('[data-skin-reset]').disabled = !draft.skin;
  $('[data-cape-remove]').disabled = !draft.cape;
  $('[data-cape-state]').textContent = draft.cape ? 'Shown in game' : 'None';
  const isActive = draft.id === activeId();
  const saved = accounts.some(a => a.id === draft.id);
  $('[data-save]').disabled = !dirty() || !nameOk || taken;
  $('[data-play]').disabled = !nameOk || taken || (isActive && !dirty());
  $('[data-play]').textContent = isActive ? (dirty() ? 'Save & restart' : 'Playing') : `Play as ${nameOk ? draft.name : '…'}`;
  $('[data-delete]').disabled = !saved || accounts.length <= 1;
}

async function select(id) {
  selected = id;
  const account = accounts.find(a => a.id === id);
  draft = {...account};
  await refreshImages();
  renderList();
  renderEditor();
}

function persist() {
  const i = accounts.findIndex(a => a.id === draft.id);
  if (i >= 0) accounts[i] = {...draft};
  else accounts.push({...draft});
  save(accounts);
}

async function takeSkin(file) {
  try {
    const {url, image} = await readImage(file);
    if (image.width !== 64 || (image.height !== 64 && image.height !== 32)) {
      throw new Error(`A skin is 64×64 (or 64×32); this one is ${image.width}×${image.height}.`);
    }
    draft.skin = url;
    draft.slim = looksSlim(image);
    $('[data-skin-error]').textContent = '';
    await refreshImages();
    renderEditor();
  } catch (error) {
    $('[data-skin-error]').textContent = error.message;
  }
}
async function takeCape(file) {
  try {
    const {url, image} = await readImage(file);
    const unit = image.width / 64;
    if (!Number.isInteger(unit) || unit < 1 || image.height !== 32 * unit) {
      throw new Error(`A cape is 64×32 (or a multiple); this one is ${image.width}×${image.height}.`);
    }
    draft.cape = url;
    $('[data-cape-error]').textContent = '';
    await refreshImages();
    renderEditor();
  } catch (error) {
    $('[data-cape-error]').textContent = error.message;
  }
}
const pick = take => {
  const input = document.createElement('input');
  input.type = 'file';
  input.accept = 'image/png';
  input.onchange = () => input.files[0] && take(input.files[0]);
  input.click();
};

function build() {
  const style = document.createElement('style');
  style.textContent = STYLE;
  document.head.append(style);
  root = document.createElement('div');
  root.id = 'accounts';
  root.hidden = true;
  root.innerHTML = `
  <div class="shell" role="dialog" aria-label="Accounts">
    <header><h2>Accounts</h2><span class="hint">Offline accounts · kept in this browser</span></header>
    <div class="body">
      <div class="list"><ul></ul><div class="foot"><button type="button" class="wide" data-new>New account</button></div></div>
      <div class="editor">
        <div class="stage">
          <canvas class="doll" width="160" height="300" title="Drop a skin PNG here"></canvas>
        </div>
        <div class="fields">
          <label>Username<input type="text" name="name" maxlength="16" spellcheck="false" autocomplete="off"><span class="error" data-name-error></span></label>
          <div class="group">
            <div class="title"><span>Skin</span><span class="seg"><button type="button" data-model="wide">Wide</button><button type="button" data-model="slim">Slim</button></span></div>
            <div class="row"><button type="button" data-skin-pick>Choose skin…</button><button type="button" data-skin-reset>Default skin</button></div>
            <span class="error" data-skin-error></span>
          </div>
          <div class="group">
            <div class="title"><span>Cape</span><span class="hint" data-cape-state></span></div>
            <div class="row"><canvas class="cape" width="40" height="64"></canvas><button type="button" data-cape-pick>Choose cape…</button><button type="button" data-cape-remove>Remove</button></div>
            <span class="error" data-cape-error></span>
          </div>
          <span class="hint">On offline-mode servers only you see your skin and cape.</span>
        </div>
      </div>
    </div>
    <footer>
      <button type="button" class="danger" data-delete>Delete</button>
      <div class="row"><button type="button" data-close>Done</button><button type="button" data-save>Save</button><button type="button" class="primary" data-play>Play as</button></div>
    </footer>
  </div>`;

  const name = $('[name=name]');
  name.oninput = () => { draft.name = name.value.trim(); renderEditor(); };
  $('[data-skin-pick]').onclick = () => pick(takeSkin);
  $('[data-cape-pick]').onclick = () => pick(takeCape);
  $('[data-skin-reset]').onclick = async () => { draft.skin = null; draft.slim = false; await refreshImages(); renderEditor(); };
  $('[data-cape-remove]').onclick = async () => { draft.cape = null; await refreshImages(); renderEditor(); };
  for (const button of root.querySelectorAll('[data-model]')) {
    button.onclick = () => { draft.slim = button.dataset.model === 'slim'; renderEditor(); };
  }
  const doll = $('.doll');
  doll.ondragover = event => { event.preventDefault(); doll.classList.add('drop'); };
  doll.ondragleave = () => doll.classList.remove('drop');
  doll.ondrop = event => {
    event.preventDefault();
    doll.classList.remove('drop');
    const file = event.dataTransfer.files[0];
    if (file) takeSkin(file);
  };
  $('[data-new]').onclick = async () => {
    let n = 1;
    while (accounts.some(a => a.name.toLowerCase() === `player${n}`)) n++;
    const account = {id: newId(), name: `Player${n}`, skin: null, slim: false, cape: null};
    accounts.push(account);
    save(accounts);
    await select(account.id);
    name.focus();
    name.select();
  };
  $('[data-save]').onclick = () => { persist(); renderList(); renderEditor(); };
  $('[data-delete]').onclick = async () => {
    if (accounts.length <= 1) return;
    const wasActive = draft.id === activeId();
    accounts = accounts.filter(a => a.id !== draft.id);
    save(accounts);
    if (wasActive) localStorage.setItem(ACTIVE_KEY, accounts[0].id);
    await select(accounts[0].id);
  };
  $('[data-play]').onclick = () => {
    persist();
    localStorage.setItem(ACTIVE_KEY, draft.id);
    $('[data-play]').textContent = 'Restarting…';
    // The engine reads the account at start-up (applyActive, then the game folder).
    setTimeout(() => location.reload(), 150);
  };
  $('[data-close]').onclick = () => { root.hidden = true; };
  for (const type of ['keydown', 'keyup', 'keypress']) root.addEventListener(type, event => event.stopPropagation());
  root.addEventListener('keydown', event => { if (event.key === 'Escape') root.hidden = true; });
  root.addEventListener('click', event => { if (event.target === root) root.hidden = true; });
  document.body.append(root);
}

export async function showAccounts() {
  if (!root) build();
  await seed();
  accounts = load();
  if (!accounts.length) {
    accounts = [{id: newId(), name: 'Player', skin: null, slim: false, cape: null}];
    save(accounts);
    localStorage.setItem(ACTIVE_KEY, accounts[0].id);
  }
  root.hidden = false;
  if (document.pointerLockElement) document.exitPointerLock();
  await select(accounts.find(a => a.id === activeId())?.id ?? accounts[0].id);
}
globalThis.chromiumOpenAccounts = showAccounts;
