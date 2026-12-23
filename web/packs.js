// Open Pack Folder (and the shader pack, mod and data pack folders) in the browser: there is no file manager to
// open, so it opens the file picker, and what the player picks is added to that folder (packs.rs `add_file`).
let engine = null;
let notify = () => {};

function pick(folder, accept) {
  const input = document.createElement('input');
  input.type = 'file';
  input.multiple = true;
  input.accept = accept || '.zip';
  input.onchange = async () => {
    for (const file of input.files || []) {
      try {
        const why = engine.chromium_add_file(folder, file.name, new Uint8Array(await file.arrayBuffer()));
        notify(why ? `${file.name}: ${why}` : `Added ${file.name}`);
      } catch (error) {
        notify(`Could not read ${file.name}: ${error.message}`);
      }
    }
  };
  if (document.pointerLockElement) document.exitPointerLock();
  input.click();
}

// A world leaves the browser as a zip (title.rs `download`).
function download(name, bytes) {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(new Blob([bytes.slice()], {type: 'application/zip'}));
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60000);
}

// Files dropped on the game: worlds and resource packs (packs.rs `drop_file`). Without this the browser would leave the
// game and open the file.
function takeDrops() {
  addEventListener('dragover', event => { event.preventDefault(); if (event.dataTransfer) event.dataTransfer.dropEffect = 'copy'; });
  addEventListener('drop', async event => {
    event.preventDefault();
    for (const file of [...(event.dataTransfer?.files || [])]) {
      let told;
      try {
        told = engine.chromium_drop_file(file.name, new Uint8Array(await file.arrayBuffer()));
      } catch (error) {
        told = `Could not read ${file.name}: ${error.message}`;
      }
      globalThis.chromiumNotice?.(told);
    }
  });
}

export function attach(module, log) {
  engine = module;
  globalThis.chromiumDownload = download;
  takeDrops();
  if (log) notify = line => log('INFO', line);
  globalThis.chromiumPickFiles = pick;
}
