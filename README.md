<p align="center">
  <img src="web/chromium-logo.svg" width="112" height="112" alt="Chromium Rust">
</p>

<h1 align="center">Chromium Rust 26.3</h1>

**Chromium Rust 26.3 is Minecraft Java Edition 26.3 rewritten in Rust, running in a browser tab.** It uses your own copy of the 26.3 game files and worlds. Nothing to install and no Java needed: open the page, press Play, and the game starts on your own graphics card through WebGPU.

> This is a beta. If something breaks, press **Ctrl+Shift+L** in the game, then **Save**, and attach that log when you report it.

## Run it locally (localhost)

The engine is a WebAssembly build of this repo, and the page needs cross-origin isolation headers, so it has to be served (opening `index.html` from disk won't work). On Linux:

```sh
rustup toolchain install nightly --component rust-src
# wasm-bindgen CLI at the version deploy.yml pins (WASM_BINDGEN_REV)
web/build.sh --release        # builds the engine into web/pkg
python3 web/dev_server.py     # serves it with the right headers
```

Then open <http://localhost:8766/> in Chrome, Edge or Brave. On Windows, `web/build.ps1 -Release` does the same build.

## Host it

`python3 tools/build-site.py` turns the build into `dist/`, ready for Cloudflare Pages (`web/_headers` sets the headers). The GitHub workflow in `.github/workflows/deploy.yml` builds and uploads it automatically when `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID` are set as repository secrets.

## Requirements

- An up-to-date Chromium-based browser (Chrome, Edge, Brave).
- A graphics card the browser lets the game use (WebGPU).
- At least 4 GB of RAM. Keep the render distance at 12 chunks or lower on weaker machines.
- On **Linux**, turn on `Unsafe WebGPU Support` and `Vulkan` in `chrome://flags` and restart the browser.

## Game files

Textures, sounds and game data are not part of this repo. They come from your own prepared copy of Minecraft: Java Edition 26.3 (a folder with `horizon-resources.json`), which the launcher page imports once and keeps in the browser's storage.

## Everything stays on your device

There is no server side. Game files, worlds, settings and logs live in your browser's storage. There are no accounts and no analytics; telemetry is off in this build.

## License

MIT. See `LICENSE` and `LICENSE-ENGINE`. Not affiliated with Mojang Studios or Microsoft. Minecraft is a trademark of Mojang Synergies AB.
