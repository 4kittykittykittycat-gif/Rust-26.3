//! Resource pack selection bound to the game: the pack screen lists, and a
//! full resource reload after a change, while playing.
use super::{
    Game, PackResources, Resources, UiResources, build_renderer, prepare_renderer_textures,
};
use chromium_client::{
    assets::Assets,
    gfx::PreparedTextures,
    hud::HudAtlas,
    lang,
    pack_screen::{self, Compat, PackInfo, Source as PackSource},
    packs::{self, Pack, Position},
    streaming::WorkerContext,
    text::{Style, Text},
};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Where overlay roots are built (beside options.txt).
pub fn cache_dir() -> PathBuf {
    chromium_core::resource_io::current_dir()
        .unwrap_or_default()
        .join(".chromium-cache/resourcepacks")
}
pub fn packs_dir() -> PathBuf {
    chromium_core::resource_io::current_dir()
        .unwrap_or_default()
        .join("resourcepacks")
}
/// `Util.getPlatform().openPath`: the system file manager on the folder.
pub fn open_folder(dir: &Path) {
    // A browser has no file manager to open: a pack, shader or mod folder opens the file picker instead, and
    // what the player picks is added to that folder (`add_file`, from the page's packs.js).
    #[cfg(target_family = "wasm")]
    {
        if pick_target(dir) {
            #[wasm_bindgen::prelude::wasm_bindgen]
            extern "C" {
                #[wasm_bindgen(js_namespace = globalThis, js_name = chromiumPickFiles)]
                fn pick(folder: &str, accept: &str);
            }
            let _ = chromium_core::session_io::create_dir_all(dir);
            let accept = if dir.file_name().is_some_and(|n| n == "chromium-mods") { ".jar,.zip" } else { ".zip" };
            pick(&dir.to_string_lossy(), accept);
        } else {
            log::info!("Chromium: no file manager in the browser; not opening {}", dir.display());
        }
        return;
    }
    #[cfg(not(target_family = "wasm"))]
    open_folder_native(dir);
}
/// The folders the browser's file picker adds to: resource packs, shader packs, mods and a world's data packs.
fn pick_target(dir: &Path) -> bool {
    dir.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
        matches!(n, "resourcepacks" | "shaderpacks" | "chromium-mods" | "datapacks")
    })
}

static ADDED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A file the player picked for `folder` (one of [`pick_target`]'s), kept there. Empty, or why not.
pub fn add_file(folder: &str, name: &str, bytes: &[u8]) -> String {
    let dir = Path::new(folder);
    if !pick_target(dir) || folder.split(['/', '\\']).any(|part| part == "..") {
        return format!("Not a pack folder: {folder}");
    }
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default().trim();
    if name.is_empty() || name.starts_with('.') || name.len() > 120 {
        return "That file has no usable name.".into();
    }
    if let Err(e) = chromium_core::session_io::create_dir_all(dir)
        .and_then(|()| chromium_core::session_io::write(dir.join(name), bytes))
    {
        return format!("Could not add {name}: {e}");
    }
    log::info!("Added {name} to {folder} ({} KiB)", bytes.len() >> 10);
    ADDED.store(true, std::sync::atomic::Ordering::Release);
    String::new()
}

/// The world a dropped file became, for the open world list.
static IMPORTED: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// A file dropped on the page: a zip with a level.dat is a world, one with a pack.mcmeta a resource pack.
/// What to tell the player.
#[cfg(target_family = "wasm")]
pub fn drop_file(name: &str, bytes: &[u8]) -> String {
    let Ok(zip) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else {
        return format!("{name} isn't a zip file. Drop a world or a resource pack as a .zip.");
    };
    let has = |file: &str| zip.file_names().any(|n| n == file);
    if has("pack.mcmeta") {
        return match add_file(&packs_dir().to_string_lossy(), name, bytes).as_str() {
            "" => format!("Added {name}. Turn it on in Options > Resource Packs."),
            why => why.to_owned(),
        };
    }
    if !zip.file_names().any(|n| n == "level.dat" || n.ends_with("/level.dat")) {
        return format!("{name} is neither a world nor a resource pack.");
    }
    let saves = chromium_core::resource_io::current_dir()
        .unwrap_or_default()
        .join("saves");
    match chromium_client::title::import_world(&saves, name, bytes) {
        Ok(folder) => {
            let told = format!("World added: {folder}");
            if let Ok(mut imported) = IMPORTED.lock() {
                *imported = Some(folder);
            }
            told
        }
        Err(e) => format!("Could not add {name}: {e}"),
    }
}
/// The world [`drop_file`] added since the last call.
pub fn take_imported() -> Option<String> {
    IMPORTED.try_lock().ok()?.take()
}

/// True once after a file was added: the pack lists are read again.
pub fn take_added() -> bool {
    ADDED.swap(false, std::sync::atomic::Ordering::AcqRel)
}

#[cfg(not(target_family = "wasm"))]
fn open_folder_native(dir: &Path) {
    let program = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    if let Err(e) = std::process::Command::new(program).arg(dir).spawn() {
        log::warn!("Chromium: could not open {}: {e}", dir.display());
    }
}
/// `Util.getPlatform().openUri`: the system browser on the link.
pub fn open_uri(uri: &str) {
    // URLs need Windows' registered protocol handler, not Explorer's path
    // handling. ShellExecute also preserves the URL as one Unicode value,
    // without interpolating its query string into a command interpreter.
    // The browser opens links in a new tab.
    #[cfg(target_family = "wasm")]
    if let Some(window) = web_sys::window() {
        if let Err(error) = window.open_with_url_and_target(uri, "_blank") {
            log::warn!("Chromium: could not open URI {uri}: {error:?}");
        }
    }
    #[cfg(windows)]
    if let Err(error) = open::that_detached(uri) {
        log::warn!("Chromium: could not open URI {uri}: {error}");
    }
    #[cfg(all(not(windows), not(target_family = "wasm")))]
    open_folder(Path::new(uri));
}
/// The resource root to load from, given the vanilla root, the selection and
/// a server's packs, which go on top (`Pack.Position.TOP`, fixed).
pub fn startup_root(
    vanilla: &Path,
    selected: &[String],
    server: &[Pack],
) -> std::io::Result<PathBuf> {
    let all = packs::discover(vanilla, &packs_dir());
    let mut enabled = packs::enabled(&all, selected);
    enabled.extend_from_slice(server);
    packs::resource_root(vanilla, &enabled, &cache_dir())
}
fn info(p: &Pack) -> PackInfo {
    let built_in = !p.id.starts_with("file/");
    PackInfo {
        id: p.id.clone(),
        title: p.title.clone(),
        description: p.raw_description.clone(),
        description_style: p.description_style.clone(),
        source: if built_in {
            PackSource::BuiltIn
        } else {
            PackSource::Default
        },
        compat: p.compatibility,
        icon: p.icon_png().as_deref().and_then(pack_screen::load_icon),
        required: false,
        position: Position::Top,
        fixed: false,
    }
}
/// The vanilla pack: required, at the bottom (`BuiltInPackSource`), with the
/// client JAR's `pack.png` that the prepared resources hold.
fn vanilla_info(vanilla: &Path) -> PackInfo {
    PackInfo {
        id: "vanilla".into(),
        title: Text::translate("resourcePack.vanilla.name", &[]),
        description: Text::translate("resourcePack.vanilla.description", &[]),
        description_style: Style::default(),
        source: PackSource::BuiltIn,
        compat: Compat::Compatible,
        icon: chromium_core::session_io::read(vanilla.join("pack.png"))
            .ok()
            .as_deref()
            .and_then(pack_screen::load_icon),
        required: true,
        position: Position::Bottom,
        fixed: false,
    }
}
/// Shared by the startup menu, which has no world resources yet.
pub(super) fn pack_infos(vanilla: &Path) -> Vec<PackInfo> {
    let mut infos: Vec<PackInfo> = packs::discover(vanilla, &packs_dir())
        .iter()
        .map(info)
        .collect();
    infos.push(vanilla_info(vanilla));
    infos
}
impl Game<'_> {
    pub(super) fn vanilla_root(&self) -> PathBuf {
        if self.ui.vanilla_root.as_os_str().is_empty() {
            self.options.resources.clone()
        } else {
            self.ui.vanilla_root.clone()
        }
    }
    /// The packs the pack screen offers and the current selection
    /// (`PackSelectionScreen` makes its `PackSelectionModel` from them).
    pub(super) fn refresh_pack_lists(&mut self) {
        let infos = pack_infos(&self.vanilla_root());
        let o = &mut self.ui.options;
        o.pack_infos = infos;
        o.pack_selection = self.settings.resource_packs.clone();
        o.pack_screen = None;
    }
    /// `Minecraft.reloadResourcePacks`: rebuild the overlay and reload every
    /// client resource from it, as vanilla's reload listeners do: block
    /// models and sprites (every section is meshed again,
    /// `LevelRenderer.allChanged`), the shared atlas (GUI, item, entity,
    /// particle and font textures), item models, sounds, languages, GUI
    /// metadata and the cloud and world border textures.
    pub(super) fn reload_packs(&mut self) {
        // Pack reload updates tail-owned mob metadata. Keep menus responsive
        // until those resources exist, then apply the latest selection once.
        if self.rest_loader.is_some() || self.world_loader.is_some() {
            self.pending_pack_reload = true;
            return;
        }
        #[cfg(target_family = "wasm")]
        {
            // One reload at a time: the next selection waits for this one's apply.
            if self.server_packs.reload.is_some() {
                self.pending_pack_reload = true;
            } else {
                self.start_user_pack_reload();
            }
        }
        #[cfg(not(target_family = "wasm"))]
        if let Err(e) = self.reload_selected_packs() {
            self.pack_reload_failed(e.to_string());
        }
    }
    /// A reload of the player's packs failed: the pack screen shows why.
    pub(super) fn pack_reload_failed(&mut self, error: String) {
        log::warn!("Chromium: resource reload failed: {error}");
        if self.screen != super::Screen::Options {
            self.open_options_at(
                self.title.is_some(),
                chromium_client::options_ui::Page::Packs,
            );
        }
        self.ui.options.resource_error = Some(error);
    }
    /// The CPU half of the reload, safe on a worker (`PackReload` runs it):
    /// `apply_staged_pack` finishes the GPU half and the swap.
    pub(super) fn stage_selected_packs(&mut self) -> chromium_client::Result<StagedPack> {
        let vanilla = self.vanilla_root();
        if self.ui.vanilla_root.as_os_str().is_empty() {
            self.ui.vanilla_root = vanilla.clone();
        }
        stage_pack(
            &vanilla,
            &self.settings.resource_packs,
            &self.server_packs.active,
            &self.settings.mods.enabled,
            &self.options.dev_mods,
            &self.pack.assets,
            &self.res,
            &self.pack.context,
            self.settings.force_unicode,
            self.settings.japanese_glyphs,
            &super::Progress::new(),
        )
    }
    /// The render-thread half: the renderer on the new pack's textures, then
    /// the swap (`ReloadInstance`'s application listeners).
    pub(super) fn apply_staged_pack(&mut self, staged: StagedPack) -> chromium_client::Result<()> {
        let StagedPack {
            root,
            gui,
            pack,
            textures,
        } = staged;
        // Keep the working GPU resources, and hand its window surface over.
        if let Some(renderer) = &mut self.renderer {
            renderer.release_surface();
        }
        let renderer = match self
            .window
            .clone()
            .map(|window| {
                build_renderer(
                    window,
                    self.options.offscreen,
                    &pack,
                    &gui,
                    self.renderer.as_ref(),
                    Some(textures),
                    self.settings.chromium.api,
                )
            })
            .transpose()
        {
            Ok(renderer) => renderer,
            Err(error) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.recreate_surface().map_err(|restore| {
                        format!(
                            "{error}; could not restore the previous rendering surface: {restore}"
                        )
                    })?;
                }
                return Err(error);
            }
        };
        self.switch_to_pack(root, gui, pack, renderer);
        Ok(())
    }
    /// The browser's `apply_staged_pack`, in two steps: the renderer is built without holding the page's main
    /// thread up, and `drive_pack_reload` switches over (`apply_built_pack`) once it is there. The picture on the
    /// canvas stays meanwhile.
    #[cfg(target_family = "wasm")]
    pub(super) fn build_staged_pack(&mut self, staged: StagedPack) -> Building {
        let StagedPack { root, gui, pack, textures } = staged;
        let out = Building::default();
        let Some(window) = self.window.clone() else {
            *out.borrow_mut() = Some(BuiltPack { root, gui, pack, previous: self.renderer.take(), renderer: Ok(None) });
            return out;
        };
        let mut previous = self.renderer.take();
        if let Some(renderer) = &mut previous {
            renderer.release_surface();
        }
        let (offscreen, api, slot) = (self.options.offscreen, self.settings.chromium.api, out.clone());
        wasm_bindgen_futures::spawn_local(async move {
            let wake = window.clone();
            let renderer =
                super::build_renderer_async(window, offscreen, &pack, &gui, previous.as_ref(), Some(textures), api)
                    .await
                    .map(Some);
            *slot.borrow_mut() = Some(BuiltPack { root, gui, pack, previous, renderer });
            wake.request_redraw();
        });
        out
    }
    #[cfg(target_family = "wasm")]
    pub(super) fn apply_built_pack(&mut self, built: BuiltPack) -> chromium_client::Result<()> {
        let BuiltPack { root, gui, pack, previous, renderer } = built;
        self.renderer = previous;
        let renderer = match renderer {
            Ok(renderer) => renderer,
            Err(error) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.recreate_surface()?;
                }
                return Err(error);
            }
        };
        self.switch_to_pack(root, gui, pack, renderer);
        Ok(())
    }
    /// Everything loaded: switch over.
    fn switch_to_pack(
        &mut self,
        root: PathBuf,
        gui: UiResources,
        pack: PackResources,
        renderer: Option<chromium_client::gfx::Renderer>,
    ) {
        self.waypoint_styles = chromium_client::locator_bar::WaypointStyles::load(&root);
        self.armor_stand_assets.reload_trims(&root);
        self.random_tick_sections.clear();
        self.portals.sections.clear();
        self.options.resources = root.clone();
        let context = pack.context.clone();
        self.pack = pack;
        self.gui = gui;
        // The new atlas holds no skins or capes: each is put into it again when next drawn.
        self.skin_slots =
            chromium_client::skins::SkinSlots::new(chromium_client::hud::SKIN_SLOTS);
        // The atlas's sprites moved: the particle engine re-reads every rect
        // and the packs' sprite sets, or every particle draws a stale region.
        self.particles
            .reload(&root, &self.gui.atlas.sprites, &self.gui.atlas.translucent);
        chromium_client::ui_theme::reset_atlas();
        // Villager hats come from the pack's texture metadata (shared data, swapped in place).
        *self
            .res
            .mob_data()
            .villager_hats
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) =
            chromium_client::mobs::villager_hats::VillagerHats::load(&root);
        chromium_client::ui::load_metadata(&root);
        lang::set(lang::Language::load(&[&root], &lang::code()));
        self.refresh_remote_language();
        self.audio.reload(&root);
        self.clear_lod();
        self.streaming.reload_resources(&mut self.world, context);
        self.pending_uploads.clear();
        // New GPU textures: a renderer built from the reloaded resources; the
        // sections are uploaded again as they are meshed.
        if let Some(renderer) = renderer {
            self.renderer = Some(renderer);
            self.apply_ui_settings();
        }
        self.ui.chat.rescale(&self.gui.atlas);
        // The creative screen survives the reload; item names may not.
        self.creative_screen.forget_items();
    }
    /// `Minecraft.reloadResourcePacks`: the reload staged on the spot, then
    /// applied (`PackReload` runs the same two phases across frames).
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    pub(super) fn reload_selected_packs(&mut self) -> chromium_client::Result<()> {
        let staged = self.stage_selected_packs()?;
        self.apply_staged_pack(staged)
    }
}

/// A pack whose renderer the browser is building (`Game::build_staged_pack`).
#[cfg(target_family = "wasm")]
pub(super) type Building = std::rc::Rc<std::cell::RefCell<Option<BuiltPack>>>;
#[cfg(target_family = "wasm")]
pub(super) struct BuiltPack {
    root: PathBuf,
    gui: UiResources,
    pack: PackResources,
    previous: Option<chromium_client::gfx::Renderer>,
    renderer: chromium_client::Result<Option<chromium_client::gfx::Renderer>>,
}

/// The CPU half of `reload_selected_packs` (`PackReload` runs it on a
/// worker; `apply_staged_pack` does the GPU half and the swap): the overlay
/// root, the models and sprites, the menu bundle, the pack's tables and its
/// CPU mip chains.
pub(super) fn stage_pack(
    vanilla_root: &Path,
    selected: &[String],
    server: &[Pack],
    mods_enabled: &BTreeSet<String>,
    dev_mods: &[PathBuf],
    assets: &Arc<Assets>,
    res: &Resources,
    context: &WorkerContext,
    force_unicode: bool,
    japanese: bool,
    progress: &super::Progress,
) -> chromium_client::Result<StagedPack> {
    let root = startup_root(vanilla_root, selected, server)?;
    let root = super::mods::content_root(&root, mods_enabled, dev_mods);
    progress.set(1);
    let render = Arc::new(assets.reload(&root)?);
    let mut atlas = HudAtlas::build_over(&root, vanilla_root)?;
    atlas.font.uniform = force_unicode;
    atlas.font.japanese = japanese;
    let gui = UiResources {
        atlas,
        panorama: Arc::new(chromium_client::gfx::panorama::Faces::load(&root)),
    };
    progress.set(2);
    let pack = PackResources::load(
        &root,
        assets.clone(),
        render,
        res.facts(),
        context.biomes.clone(),
        context.light.clone(),
    )?;
    let textures = prepare_renderer_textures(&pack);
    progress.set(3);
    Ok(StagedPack {
        root,
        gui,
        pack,
        textures,
    })
}

/// Everything a pack reload builds on the CPU (`apply_staged_pack` finishes
/// it on the render thread).
pub(super) struct StagedPack {
    pub root: PathBuf,
    pub gui: UiResources,
    pub pack: PackResources,
    pub textures: PreparedTextures,
}
