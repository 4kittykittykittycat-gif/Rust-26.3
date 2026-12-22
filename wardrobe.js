// The Wardrobe's Add Skin / Add Cape buttons (crates/chromium-client/src/title/wardrobe.rs):
// the browser's file picker, whose PNG goes back to the game to check and keep.
let engine = null;

function pick(cape) {
  const input = document.createElement('input');
  input.type = 'file';
  input.accept = 'image/png';
  input.onchange = async () => {
    const file = input.files?.[0];
    if (!file) return;
    try {
      engine.chromium_wardrobe_upload(cape, file.name, new Uint8Array(await file.arrayBuffer()));
    } catch (error) {
      engine.chromium_wardrobe_failed(`Could not read ${file.name}: ${error.message}`);
    }
  };
  if (document.pointerLockElement) document.exitPointerLock();
  input.click();
}

export function attach(module) {
  engine = module;
  globalThis.chromiumPickImage = pick;
}
