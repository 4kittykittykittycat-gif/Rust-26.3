# 26.3 Rust: progress (U3)

Branch `chromium-rust-rebrand`. CI builds it and replaces the `site` branch.

## Done, tested in headless Chrome (software GPU, not a real card)
- Starts on GPUs that only allow 256 texture layers (U2 stopped with "Launch failed" there).
- Panorama on every menu, loading, connecting and disconnect screen. The prepared game data has a grey stand-in scene;
  Minecraft's own pictures come from a `panorama/` folder on the site (see "Deploy"). Without it a village shows.
- Menu, Multiplayer (Top servers, Regions NAE/NAW, Custom Wisp), Realms, Edit Profile, Capes, Accounts laid out as in
  1.14.4, also at 320x240, 427x240 and 640x360.
- Joining a 26.3 server through Wisp (offline-mode test server), chat, being kicked.
- Hosting a realm on a local copy of the hub: public, Secure Mode (/register, /login, 3 wrong tries kick, no moving,
  chat or commands before login), the host's name can't be taken, Players & Bans (kick, ban, unban, reset login),
  the realm's picture, the hub going away.
- Chromium tag in the tab list, chat and over heads (red owner, pink media, gray others), against a fake account server.
- Clouds show through stained glass, ice and water.
- Resource packs: crashed the browser when applied, and lost fonts and buttons. Shader packs would have crashed the same
  way. Both work, "Open Pack Folder" opens the file picker for both.
- Make, save, quit and reopen a world. Unit tests: 742 pass.

## Not done
- "Everything turns clear" behind see-through blocks: could not be reproduced with about 18 blocks and many settings.
  Only the clouds fault above was found. Needs the block, GPU and settings where it happens.
- "Import/Export" in Edit Profile, "players today" in Regions, and LAN relays (this engine has none; button is greyed).

## Only compiled
- wasm64 build, native Windows/macOS.

## Not tested here
- Microsoft sign-in, online-mode servers, joining a realm from other versions, a real GPU, real shader packs.

## Deploy
- Put Minecraft's six `panorama_0.png` .. `panorama_5.png` in `panorama/` next to `index.html`. They are Mojang's: never
  commit them here, this repository is public.
- The tag inside the launcher: the game posts `{type:'eo:tag:get', id, server, name}` to the launcher, which answers
  `{type:'eo:tag', id, here:[{mc, icon}]}` from its own `/api/inbox` call (`here: 1`). `server` null means "left".
  Private realms already arrive as `Realm #n`. The launcher's sign-in is never passed to the game.

## Gotchas
- The page's main thread may never block (`Atomics.wait` throws): no `pollster::block_on` there, see `gfx::pop_error`.
- `resource_io` only sees mounted files, `session_io` sees both; packs are a layer in `resource_io::mounted::layer`.
- The update number is `EO_UPDATE` in `title.rs`, and the artifact name in `deploy.yml`.

## Next
- maz_35 tests on a real GPU; then the rebrand (not started, names and logos are unchanged).
