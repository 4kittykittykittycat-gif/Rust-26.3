# 26.3 Rust: progress (U4)

Branch `chromium-rust-rebrand`. CI builds it and replaces the `site-test` branch. `site`, which the deploy script takes, still holds U3.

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

## Bugs found with the night tests (U4)
| # | Status | What happens | Cause and fix |
|---|---|---|---|
| R-001 | tested in the local build | Escape while playing only frees the mouse; the menu needs a second Escape | The browser keeps that key press to itself. The page now passes one on when the mouse is taken away (`web/play.js`) |
| R-002 | tested | "Done" covers Private, Public or "Players & Bans" on a big screen with a small GUI | Now never higher than under the last button (`realm_host.rs`) |
| R-003 | tested | A double click on "Close Realm" opens a new public realm | Private and Public ignore presses for 3/4 second after closing |
| R-004 | tested in the local build | Multiplayer says "Scanning for games on your local network" | A browser can't. The row is gone there |
| R-005 | tested | "the region lost its connection to the server" or "broken pipe" for a mistyped address | Plain sentences (`web/relay.js`), and a write to a closed connection says them too (`connection.rs`) |
| R-006 | tested in the local build | The page loaded its fonts from Google: an outside server | Taken out |
| R-008 | tested in the local build | See-through blocks: in rain and snow, water, ice, stained glass and slime have clear holes, one per drop | Rain was drawn before them and hid them. Now after them and hiding nothing, as in the original (`gfx.rs`, `gfx/weather.rs`) |
| R-009 | tested in the local build | Closing the tab without "Save and Quit" loses 5 minutes, on a slow computer much more | Saved every 6000 ticks only. Now every 45 seconds of real time, and the browser asks before closing (`game.rs`, `web/realms.js`) |
| R-010 | tested | Any refused request of the page (clipboard, a server that is down) in the middle of the game ends it with "Launch failed" | Only a crash of the engine does that now (`web/play.js`) |
| R-011 | tested in the local build | With any resource pack on, the logo, buttons, hotbar and crosshair are gone after a start | A pack folder's listing gave paths spelled differently ("x" for "./x"), so every GUI picture was dropped (`session_io.rs`, `resource_io.rs`) |
| R-012 | tested in the local build | A chosen resource pack is no longer in effect after opening the page again | The browser start loaded the world's textures without packs (`game/browser.rs`) |
| R-013 | tested | Nobody can join the realm of a host who is signed in with a Java account: "Authentication servers are down" | The world wanted to check guests with Mojang, which a page can't. Realms are always without that check, they have Secure Mode (`lan/mod.rs`) |
| R-007 | tested | The own skin is called "eo-account" in Edit Profile | "Account skin" |
| R-014 | tested in 5172151 (realm, WASM guest) | "Wrong password. 1 tries left." | "1 try left" (`lan/hub/realm.rs`) |
| R-015 | tested in 5172151 | "Discord Rich Presence", "AI Agent" and "No AI" in Chromium Settings do nothing | They need a program on the computer. Not shown in the browser (`options_ui.rs`) |
| R-016 | tested in the local build | The friends icon in the pause menu opens "Play with Friends", which only says "the integrated server stopped" | It needs sockets and a router. In the browser it opens Realms (`game/screens.rs`) |
| R-017 | tested in the local build | Copy and paste only work inside the game: an address or a realm code from outside can't be pasted | The clipboard was one in memory. Now it is the browser's, through its paste event (`clipboard.rs`, `web/play.js`) |
| R-018 | 5172151 asks the browser for these keys; whether it obeys needs a real window | In fullscreen, Ctrl+W (sprinting) still closes the tab | Only Escape was kept for the game; now also Ctrl+W, T, N, Q and 1 to 9, where the browser can (`web/play.js`) |
| R-019 | tested in the local build | A world whose level.dat is damaged is missing from the world list, as if it were deleted | Only level.dat was read. Now the copy from the save before takes over (the damaged file is kept beside it); without a copy the world stays in the list in red and says why it doesn't open (`title.rs`, `save.rs`) |
| R-020 | tested in the local build | When the browser takes the graphics card away, "Launch failed" with a wall of code, and up to 45 s are lost | The page listens to `GPUDevice.lost`: the world is saved, a plain sentence and a Reload button (`web/play.js`, `game/browser.rs`). Other crashes say "The game crashed" and have Reload too |
| R-021 | tested in the local build | `/execute if … run say` (also me, msg) ignores its condition; a command block's `say` is seen by nobody | The shortcut for chat commands skipped `execute`; now only the plain command takes it. `say` and `me` go to everybody (`game/lan_chat.rs`, `game/commands.rs`) |
| R-022 | tested in the local build | `/setblock … command_block{auto:1b}` and `/data merge … {auto:1b}` don't start the block; it is called "Server", not "@" | `CommandBlockEntity.loadAdditional` schedules it; now here too (`game/command_blocks.rs`) |
| R-023 | tested in the local build | A world can't leave the browser or come in: "operation not supported on this platform" | Open World Folder downloads the world as a zip, Open Backups Folder its newest backup. A zip dropped on the game becomes a new world (also one of our WASM version) or a resource pack (`title/world_management.rs`, `web/packs.js`) |
| R-024 | tested in the local build | A second click on a selected world or server seconds later opens it | Now a double click within half a second |
| R-025 | tested in the local build | `/summon` of paintings fails, summoned item frames vanish | They took their block from the save data, which a command doesn't have (`game/commands/data.rs`) |
| R-026 | tested in the local build | Items in commands without `minecraft:` are lost (`{id:"diamond_helmet"}`) | Ids and components without a namespace are Minecraft's (`item_nbt.rs`, `item_data.rs`) |
| R-027 | tested in the local build | A server's resource pack on `http://` is never downloaded | A page on https may not load it. It now comes through the region's relay (`server_packs/download.rs`). Packs on `https://` still need a host that allows other sites |
| R-028 | tested in the local build | After any resource pack change your own skin is gone, and from behind you are invisible, until a restart | The list of loaded skins outlived the picture atlas they were in (`game/packs.rs`) |
| R-029 | tested in the local build | The cloud of every lingering potion is white | Its color was looked up while the world's hub was out of place (`game/lan_entities.rs`) |
| R-030 | tested in the local build | Commands call every villager "Villager" | By profession, as in Minecraft: "Killed Farmer" (`game/commands.rs`) |
| R-031 | tested | When the browser's storage is full, saving stops without a word, and what could not be written is lost for good (later writes could then damage the world) | What the storage refuses is kept and tried again in order; a message says it at the top of the screen; leaving the page asks first; deleting a world makes room at once and saving catches up (`session-store.js`, `opfs-worker.js`, `play.js`) |
| R-032 | tested | Storage blocked (cookies off, some private windows): the game asks for a folder; a browser that is too old: "CompileError: unknown type form" | Both now say in one sentence what is wrong and what to do (`play.js`, `i18n.js`) |
| R-033 | tested | Sound goes on when the tab is in the background | Quiet while the tab is out of sight, back afterwards (`play.js`) |
| R-034 | tested in the local build: own items, kept after the world was opened again | A realm's guest has the host's inventory, and the two overwrite each other: when the world came from that guest (exported and given to a friend), or the guest is called "Player" | The world's own player keeps the file named in `singleplayer_uuid`, whoever hosts. A guest with that id now has files of their own (`playerdata::file_id`) |
| R-035 | tested in the local build | `/execute if items … diamond[count=6]` is never true | `count` works with `=` as with `~` (`game/commands.rs`) |
| R-036 | tested with 8bcab5f and the new `play.js` | The mouse feels like it gets stuck: slow movement does nothing | winit takes the movement of every event as a whole number. The page now hands the rest on to the next event (`play.js`). 200 moves of 0.4: 0 degrees before, 12.0 now |
| R-037 | tested with 75f03e1 | The Chromium tag is missing with chat formatting, in singleplayer and without a signed-in account | The sender is now the first player here in the line, by a clickable name or by its words, whatever ranks, arrows and colours are around it (`chromium_tag::sender`). Your own name always has the logo, in the colour the account server gave last. It shows over your head in F5 (Own Name Tag is on by default) and the tab list opens in singleplayer |
| R-038 | tested with 75f03e1 | `/tellraw` shows `u00bb` instead of » | Quoted text in commands now reads `\u`, `\x`, `\U`, `\s`, `\r`, `\b` and `\f` like the game (`component.rs`) |

## Common bugs, checked in the local build of this commit (26.3 Rust)
Keyboard: no key reaches the page, copy and paste with the outside, accents and other alphabets: passed. Worlds: killed browser, two tabs
(refused), damaged and unreadable level.dat, export, backup, import, delete, Nether and End kept: passed. Lost graphics card: passed.
Broken packs: refused with a message. Look: signs, chests, heads, banner, bed, painting, item frame, armor stand, charged creeper, glowing
outline, torch light, rain, portals, tinted glass, map: passed. Rules: tab completion, trading, book, lingering potion, fireball, boat, TNT,
water, crops, command blocks, advancements: passed; 640 ticks in 32.0 s, so exactly 20 a second. Online: accept, decline and missing
resource pack, kick reason, server that dies, mouse free on the next screen: passed. Sound with test tones: clean, sliders right and kept.
Also passed: storage full, private window (works; a page can't tell that it is one), blocked storage, a browser that is too old, 9 minutes frozen
in the background, window sizes 320x240 to 1366x700.

## Final checks (night of 22/23 December 2026)
| What | Build | Result |
|---|---|---|
| Starts: normal, a 1.12 settings file, a damaged one | 5172151 | 0 page errors |
| Online-mode server (Mojang's own 26.3, run locally) | 5172151 | 10 of 10, chat both ways, leaving, kick reason |
| Placed, saved, page reloaded, opened again, 3 times | 5172151 | blocks, chest contents and inventory kept |
| Long test, 53.0 minutes | 5172151 | 0 errors; page process 1.47 GB at the start, 2.03 GB at most, back to 1.49 GB after a reload; 3 to 7 FPS without a graphics card |
| Final build: starts again (0 page errors), slow mouse (0 to 12.0 degrees), `count=` | 2cc5f21 | passed |
| Mouse M1 to M13 (M9 in 5172151) | 8bcab5f and the new `play.js` | passed |
| A guest with the world's own id has own items, also after the world is opened again | local build of 8bcab5f | passed |

After the long test only these changed: R-034, R-035, R-036.
Not tested: sound by ear, a real graphics card, guests from older versions.

## Not done
- "Import/Export" in Edit Profile, "players today" in Regions, and LAN relays (this engine has none; button is greyed).

## Only compiled
- wasm64 build, native Windows/macOS.

## Not tested here
- The real Microsoft sign-in, the live hub and its version translator, a real GPU, real shader packs.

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
