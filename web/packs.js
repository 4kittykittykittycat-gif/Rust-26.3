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

export function attach(module, log) {
  engine = module;
  if (log) notify = line => log('INFO', line);
  globalThis.chromiumPickFiles = pick;
}
