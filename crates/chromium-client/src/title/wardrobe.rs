//! Edit Profile (the title screen's button beside Realms): the offline profile's
//! name, skin and cape, in the spirit of Eaglercraft's Edit Profile screen. Skins are the
//! nine vanilla defaults, wide or slim, and pictures the player adds (`chromium-skins/`);
//! capes are the player's own (`chromium-capes/`). Done saves the choice beside
//! `options.txt`, where `skins::offline_skin` and `offline_cape` read it, and the new name
//! is used from the next join. Adding a picture goes through the page's file picker
//! (`chromiumPickImage`), which hands the bytes back to [`upload`].
use crate::{
    hud::{HudAtlas, HudBatch, rgba},
    skins::{self, CAPE_LIBRARY, DEFAULT_CHARACTERS, SKIN_LIBRARY, SkinChoice},
};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const NAME_FIELD: crate::clipboard::FieldId = ("wardrobe.name", 0);
pub const NAME_MAX: usize = 16;

// Button ids (the title screen's ids are a u8 space shared by every mode).
pub const SKIN_PREV: u8 = 200;
pub const SKIN_NEXT: u8 = 201;
pub const MODEL: u8 = 202;
pub const ADD_SKIN: u8 = 203;
pub const CAPE_PREV: u8 = 204;
pub const CAPE_NEXT: u8 = 205;
pub const ADD_CAPE: u8 = 206;
pub const DELETE: u8 = 207;
pub const TURN: u8 = 208;
pub const DONE: u8 = 209;
pub const CANCEL: u8 = 210;
/// Sign in with Microsoft: the Accounts screen (Java, Offline, the Eaglercraft Online profile), as in 1.14.4.
pub const SIGN_IN: u8 = 211;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Skin {
    Default(&'static str),
    Custom(String),
}

#[derive(Clone, Debug)]
pub struct Wardrobe {
    dir: PathBuf,
    pub name: String,
    pub focused: bool,
    skins: Vec<Skin>,
    skin: usize,
    slim: bool,
    /// Custom capes; the choice is an index into it, or none.
    capes: Vec<String>,
    cape: Option<usize>,
    /// The preview shows the back (where the cape is).
    back: bool,
    error: Option<String>,
}

/// A name Mojang's accounts allow: 3 to 16 letters, digits and underscores.
pub fn valid_name(name: &str) -> bool {
    (3..=16).contains(&name.len()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn library(dir: &Path, folder: &str) -> Vec<String> {
    let mut files: Vec<String> = chromium_core::session_io::read_dir(dir.join(folder))
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|f| skins::safe_file(f) && f.to_ascii_lowercase().ends_with(".png"))
                .collect()
        })
        .unwrap_or_default();
    files.sort_by_key(|f| f.to_ascii_lowercase());
    files
}

/// `chromium-skins/` and `chromium-capes/` names: the picture's own name, made safe and
/// unique.
fn library_name(dir: &Path, folder: &str, original: &str) -> String {
    let stem = Path::new(original)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("picture");
    let mut clean: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .take(40)
        .collect();
    if clean.trim_matches('_').is_empty() {
        clean = "picture".into();
    }
    let taken = library(dir, folder);
    let mut name = format!("{clean}.png");
    let mut n = 2;
    while taken.iter().any(|t| t.eq_ignore_ascii_case(&name)) {
        name = format!("{clean}-{n}.png");
        n += 1;
    }
    name
}

/// A picture the page's file picker brought, added to the library: the file's name, or
/// why it was refused. The Wardrobe selects it the next time it polls.
pub fn upload(cape: bool, original: &str, bytes: &[u8]) -> Result<String, String> {
    let dir = chromium_core::resource_io::current_dir().map_err(|e| e.to_string())?;
    let (w, h, rgba) = crate::hud::decode_bytes(bytes).map_err(|_| "That is not a PNG picture.")?;
    if cape {
        let unit = w / 64;
        if unit == 0 || w % 64 != 0 || h != 32 * unit {
            return Err(format!("A cape is 64x32 (or a multiple of it); this is {w}x{h}."));
        }
        skins::process_cape(w, h, &rgba).ok_or("That is not a cape picture.")?;
    } else if skins::process_legacy_skin(w, h, &rgba).is_none() {
        return Err(format!("A skin is 64x64 (or 64x32); this is {w}x{h}."));
    }
    let folder = if cape { CAPE_LIBRARY } else { SKIN_LIBRARY };
    chromium_core::session_io::create_dir_all(dir.join(folder)).map_err(|e| e.to_string())?;
    let name = library_name(&dir, folder, original);
    chromium_core::session_io::write(dir.join(folder).join(&name), bytes)
        .map_err(|e| e.to_string())?;
    // A slim skin leaves the arms' fourth column empty.
    let slim = !cape && h == 64 && {
        let alpha = |x: u32, y: u32| rgba[((y * w + x) * 4 + 3) as usize];
        (20..32).all(|y| alpha(54, y) == 0)
    };
    *UPLOADED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Uploaded { cape, name: name.clone(), slim });
    Ok(name)
}

struct Uploaded {
    cape: bool,
    name: String,
    slim: bool,
}
static UPLOADED: Mutex<Option<Uploaded>> = Mutex::new(None);
static PICK_ERROR: Mutex<Option<String>> = Mutex::new(None);

/// The page could not take the picture (`upload` was not reached): shown on the screen.
pub fn upload_failed(reason: &str) {
    *PICK_ERROR.lock().unwrap_or_else(|e| e.into_inner()) = Some(reason.to_owned());
}

fn pick_image(cape: bool) {
    #[cfg(target_family = "wasm")]
    {
        #[wasm_bindgen::prelude::wasm_bindgen]
        extern "C" {
            #[wasm_bindgen(js_namespace = globalThis, js_name = chromiumPickImage)]
            fn pick(cape: bool);
        }
        pick(cape);
    }
    #[cfg(not(target_family = "wasm"))]
    let _ = cape;
}

fn title_case(name: &str) -> String {
    let mut chars = name.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().collect::<String>() + chars.as_str())
        .unwrap_or_default()
}

/// A library file's label: its name without `.png`, kept short.
fn file_label(file: &str) -> String {
    let stem = file.strip_suffix(".png").unwrap_or(file);
    if stem.chars().count() > 14 {
        format!("{}...", stem.chars().take(13).collect::<String>())
    } else {
        stem.to_owned()
    }
}

impl Wardrobe {
    pub fn open() -> Self {
        let dir = chromium_core::resource_io::current_dir().unwrap_or_default();
        let name = crate::offline_name::current(&dir);
        // An older build's single skin and cape join the library.
        for (old, folder) in [
            (skins::OFFLINE_SKIN_FILE, SKIN_LIBRARY),
            (skins::OFFLINE_CAPE_FILE, CAPE_LIBRARY),
        ] {
            let path = dir.join(old);
            if let Ok(bytes) = chromium_core::session_io::read(&path) {
                let _ = chromium_core::session_io::create_dir_all(dir.join(folder));
                let name = library_name(&dir, folder, "my-skin");
                let name = if folder == CAPE_LIBRARY { name.replace("my-skin", "my-cape") } else { name };
                if chromium_core::session_io::write(dir.join(folder).join(&name), bytes).is_ok() {
                    if folder == SKIN_LIBRARY
                        && let SkinChoice::Legacy { slim } = SkinChoice::read()
                    {
                        let _ = (SkinChoice::Custom { file: name.clone(), slim }).write();
                    }
                    if folder == CAPE_LIBRARY
                        && !chromium_core::session_io::exists(dir.join(skins::OFFLINE_CAPE_CHOICE_FILE))
                    {
                        let _ = chromium_core::session_io::write(
                            dir.join(skins::OFFLINE_CAPE_CHOICE_FILE),
                            format!("{name}\n"),
                        );
                    }
                    let _ = chromium_core::session_io::remove_file(&path);
                }
            }
        }
        let mut wardrobe = Self {
            dir: dir.clone(),
            name,
            focused: false,
            skins: Vec::new(),
            skin: 0,
            slim: false,
            capes: Vec::new(),
            cape: None,
            back: false,
            error: None,
        };
        wardrobe.reload_lists();
        match SkinChoice::read() {
            SkinChoice::Default { character, slim } => {
                wardrobe.select_skin(&Skin::Default(character_static(&character)));
                wardrobe.slim = slim;
            }
            SkinChoice::Custom { file, slim } => {
                wardrobe.select_skin(&Skin::Custom(file));
                wardrobe.slim = slim;
            }
            SkinChoice::Auto | SkinChoice::Legacy { .. } => {}
        }
        let cape = chromium_core::session_io::read_to_string(dir.join(skins::OFFLINE_CAPE_CHOICE_FILE))
            .ok()
            .map(|c| c.trim().to_owned());
        wardrobe.cape = cape.and_then(|c| wardrobe.capes.iter().position(|f| *f == c));
        wardrobe
    }

    fn reload_lists(&mut self) {
        let current = self.skins.get(self.skin).cloned();
        let cape = self.cape.and_then(|i| self.capes.get(i).cloned());
        self.skins = DEFAULT_CHARACTERS.iter().copied().map(Skin::Default).collect();
        self.skins.extend(library(&self.dir, SKIN_LIBRARY).into_iter().map(Skin::Custom));
        self.capes = library(&self.dir, CAPE_LIBRARY);
        self.skin = current
            .and_then(|s| self.skins.iter().position(|k| *k == s))
            .unwrap_or(0);
        self.cape = cape.and_then(|c| self.capes.iter().position(|f| *f == c));
    }

    fn select_skin(&mut self, skin: &Skin) {
        if let Some(i) = self.skins.iter().position(|s| s == skin) {
            self.skin = i;
        }
    }

    /// Pictures the page added since the last frame, and its refusals.
    pub fn poll(&mut self) {
        if let Some(error) = PICK_ERROR.lock().unwrap_or_else(|e| e.into_inner()).take() {
            self.error = Some(error);
        }
        let Some(up) = UPLOADED.lock().unwrap_or_else(|e| e.into_inner()).take() else {
            return;
        };
        self.reload_lists();
        self.error = None;
        if up.cape {
            self.cape = self.capes.iter().position(|f| *f == up.name);
            self.back = true;
        } else {
            self.select_skin(&Skin::Custom(up.name));
            self.slim = up.slim;
            self.back = false;
        }
    }

    /// The atlas location the preview draws the skin from, and for an added picture the
    /// file to upload there first.
    fn skin_texture(&self) -> (String, Option<PathBuf>) {
        match &self.skins[self.skin] {
            Skin::Default(c) => (
                format!("entity/player/{}/{c}", if self.slim { "slim" } else { "wide" }),
                None,
            ),
            Skin::Custom(file) => (
                format!("skins/wardrobe-{file}"),
                Some(self.dir.join(SKIN_LIBRARY).join(file)),
            ),
        }
    }
    fn cape_texture(&self) -> Option<(String, PathBuf)> {
        let file = self.capes.get(self.cape?)?;
        Some((format!("capes/wardrobe-{file}"), self.dir.join(CAPE_LIBRARY).join(file)))
    }

    /// The added pictures the preview needs in the atlas: `(location, pixels)` for the
    /// game to store (`Game::store_skin`) where they are not yet.
    pub fn textures(&self, present: impl Fn(&str) -> bool) -> Vec<(String, Vec<u8>)> {
        let mut out = Vec::new();
        if let (location, Some(path)) = self.skin_texture()
            && !present(&location)
            && let Ok(rgba) = skins::load_library_image(&path, false)
        {
            out.push((location, rgba));
        }
        if let Some((location, path)) = self.cape_texture()
            && !present(&location)
            && let Ok(rgba) = skins::load_library_image(&path, true)
        {
            out.push((location, rgba));
        }
        out
    }

    fn skin_label(&self) -> String {
        match &self.skins[self.skin] {
            Skin::Default(c) => title_case(c),
            Skin::Custom(file) => file_label(file),
        }
    }
    fn cape_label(&self) -> String {
        match self.cape.and_then(|i| self.capes.get(i)) {
            Some(file) => file_label(file),
            None => "None".into(),
        }
    }
    fn custom_skin(&self) -> Option<&str> {
        match &self.skins[self.skin] {
            Skin::Custom(file) => Some(file),
            Skin::Default(_) => None,
        }
    }

    // ---- Layout ----
    fn column(w: f32) -> f32 {
        (w / 2.0).floor() - 20.0
    }
    fn preview_box(w: f32) -> [f32; 4] {
        [(w / 2.0).floor() - 170.0, 40.0, 140.0, 140.0]
    }
    pub fn name_rect(w: f32) -> [f32; 4] {
        [Self::column(w), 52.0, 200.0, 20.0]
    }

    pub fn buttons(&self, w: f32, h: f32) -> Vec<(f32, f32, f32, String, bool, u8)> {
        let x = Self::column(w);
        let [px, py, pw, ph] = Self::preview_box(w);
        let delete = if self.custom_skin().is_some() {
            "Delete Skin"
        } else {
            "Delete Cape"
        };
        let can_delete = self.custom_skin().is_some() || self.cape.is_some();
        vec![
            (x, 90.0, 20.0, "<".into(), true, SKIN_PREV),
            (x + 22.0, 90.0, 156.0, format!("Skin: {}", self.skin_label()), true, SKIN_NEXT),
            (x + 180.0, 90.0, 20.0, ">".into(), true, SKIN_NEXT),
            (
                x,
                114.0,
                98.0,
                format!("Model: {}", if self.slim { "Slim" } else { "Wide" }),
                true,
                MODEL,
            ),
            (x + 102.0, 114.0, 98.0, "Add Skin...".into(), cfg!(target_family = "wasm"), ADD_SKIN),
            (x, 142.0, 20.0, "<".into(), true, CAPE_PREV),
            (x + 22.0, 142.0, 156.0, format!("Cape: {}", self.cape_label()), true, CAPE_NEXT),
            (x + 180.0, 142.0, 20.0, ">".into(), true, CAPE_NEXT),
            (x, 166.0, 98.0, "Add Cape...".into(), cfg!(target_family = "wasm"), ADD_CAPE),
            (x + 102.0, 166.0, 98.0, delete.into(), can_delete, DELETE),
            (x, 190.0, 200.0, "Sign in with Microsoft".into(), true, SIGN_IN),
            (
                px,
                py + ph + 4.0,
                pw,
                if self.back { "Show Front" } else { "Show Back" }.into(),
                true,
                TURN,
            ),
            ((w / 2.0).floor() - 154.0, h - 28.0, 150.0, crate::lang::get_or("gui.done", "Done"), valid_name(&self.name), DONE),
            ((w / 2.0).floor() + 4.0, h - 28.0, 150.0, crate::lang::get_or("gui.cancel", "Cancel"), true, CANCEL),
        ]
    }

    /// A button: true when the Wardrobe closes (saved or cancelled).
    pub fn click(&mut self, id: u8) -> bool {
        self.error = None;
        let skins = self.skins.len();
        let capes = self.capes.len() + 1;
        let cape_step = |cape: Option<usize>, forward: bool| {
            let i = cape.map_or(0, |c| c + 1);
            let i = if forward { (i + 1) % capes } else { (i + capes - 1) % capes };
            i.checked_sub(1)
        };
        match id {
            SKIN_NEXT => {
                self.skin = (self.skin + 1) % skins;
                self.back = false;
            }
            SKIN_PREV => {
                self.skin = (self.skin + skins - 1) % skins;
                self.back = false;
            }
            MODEL => self.slim = !self.slim,
            ADD_SKIN => pick_image(false),
            CAPE_NEXT => {
                self.cape = cape_step(self.cape, true);
                self.back = true;
            }
            CAPE_PREV => {
                self.cape = cape_step(self.cape, false);
                self.back = true;
            }
            ADD_CAPE => pick_image(true),
            DELETE => self.delete(),
            TURN => self.back = !self.back,
            DONE => return self.save(),
            CANCEL => return true,
            _ => {}
        }
        false
    }

    fn delete(&mut self) {
        let (folder, file) = match (self.custom_skin(), self.cape.and_then(|i| self.capes.get(i))) {
            (Some(file), _) => (SKIN_LIBRARY, file.to_owned()),
            (None, Some(file)) => (CAPE_LIBRARY, file.to_owned()),
            (None, None) => return,
        };
        if let Err(e) = chromium_core::session_io::remove_file(self.dir.join(folder).join(&file)) {
            self.error = Some(format!("Could not delete {file}: {e}"));
            return;
        }
        if folder == CAPE_LIBRARY {
            self.cape = None;
        } else {
            self.skin = 0;
        }
        self.reload_lists();
    }

    /// Done: the name, skin and cape are kept and used from now on.
    pub fn save(&mut self) -> bool {
        let name = self.name.trim().to_owned();
        if !valid_name(&name) {
            self.error = Some("Names are 3 to 16 letters, numbers or _".into());
            return false;
        }
        let choice = match &self.skins[self.skin] {
            Skin::Default(c) => SkinChoice::Default { character: (*c).to_owned(), slim: self.slim },
            Skin::Custom(file) => SkinChoice::Custom { file: file.clone(), slim: self.slim },
        };
        let cape = self.cape.and_then(|i| self.capes.get(i)).cloned().unwrap_or_else(|| "none".into());
        let result = crate::offline_name::set(&self.dir, &name)
            .and_then(|()| choice.write().map_err(|e| e.to_string()))
            .and_then(|()| {
                chromium_core::session_io::write(
                    self.dir.join(skins::OFFLINE_CAPE_CHOICE_FILE),
                    format!("{cape}\n"),
                )
                .map_err(|e| e.to_string())
            });
        match result {
            Ok(()) => {
                skins::reload_offline();
                true
            }
            Err(e) => {
                self.error = Some(format!("Could not save: {e}"));
                false
            }
        }
    }

    // ---- Drawing ----
    /// The screen under the buttons: the title, the player's preview, the name box's
    /// label and messages. The name box itself is the title screen's caret field.
    pub fn draw(&self, atlas: &HudAtlas, batch: &mut HudBatch) {
        let (w, h) = (batch.width.ceil(), batch.height.ceil());
        crate::ui::menu_background(batch, atlas, 0.0, 0.0, w, h, false);
        let title = "Edit Profile";
        let tw = HudBatch::text_width(atlas, title);
        batch.text(atlas, title, ((w - tw) / 2.0).floor(), 15.0, u32::MAX, true);
        let account = format!("Current Account: {}", crate::eo_account::label());
        let aw = HudBatch::text_width(atlas, &account);
        batch.text(atlas, &account, ((w - aw) / 2.0).floor(), 26.0, rgba(160, 160, 160, 255), true);

        let [px, py, pw, ph] = Self::preview_box(w);
        // The preview stands on the darker panel inventory screens use.
        batch.fill(atlas, px, py, pw, ph, rgba(0, 0, 0, 120));
        for (x, y, fw, fh) in [(px, py, pw, 1.0), (px, py + ph - 1.0, pw, 1.0), (px, py, 1.0, ph), (px + pw - 1.0, py, 1.0, ph)] {
            batch.fill(atlas, x, y, fw, fh, rgba(255, 255, 255, 40));
        }
        let scale = 4.0;
        let (dx, dy) = ((px + (pw - 16.0 * scale) / 2.0).floor(), (py + (ph - 32.0 * scale) / 2.0).floor());
        let (skin, _) = self.skin_texture();
        let cape = self.cape_texture().map(|(location, _)| location);
        draw_player(batch, atlas, &skin, cape.as_deref(), self.slim, self.back, dx, dy, scale);

        let x = Self::column(w);
        batch.text(atlas, "Username", x, 40.0, rgba(160, 160, 160, 255), true);
        let message = match &self.error {
            Some(e) => Some((e.clone(), rgba(255, 85, 85, 255))),
            None if !valid_name(self.name.trim()) => {
                Some(("3 to 16 letters, numbers or _".to_owned(), rgba(255, 85, 85, 255)))
            }
            None => None,
        };
        if let Some((text, color)) = message {
            batch.text(atlas, &text, x, 76.0, color, true);
        }
        let note = "Only you see your skin and cape on offline-mode servers";
        let nw = HudBatch::text_width(atlas, note);
        if h - 42.0 > 214.0 {
            batch.text(atlas, note, ((w - nw) / 2.0).floor(), h - 42.0, rgba(128, 128, 128, 255), true);
        }
    }
}

fn character_static(name: &str) -> &'static str {
    DEFAULT_CHARACTERS.iter().copied().find(|c| *c == name).unwrap_or("steve")
}

/// `blit` of texels `[u, v, sw, sh]` of a `tw x th` texture onto `[x, y, w, h]`.
#[allow(clippy::too_many_arguments)]
fn blit(batch: &mut HudBatch, atlas: &HudAtlas, texture: &str, [x, y, w, h]: [f32; 4], [u, v, sw, sh]: [f32; 4], [tw, th]: [f32; 2]) {
    let Some(mut r) = atlas.sprites.get(texture).copied() else {
        return;
    };
    let (du, dv) = (r.u1 - r.u0, r.v1 - r.v0);
    let (u0, v0) = (r.u0 + du * u / tw, r.v0 + dv * v / th);
    r.u1 = r.u0 + du * (u + sw) / tw;
    r.v1 = r.v0 + dv * (v + sh) / th;
    r.u0 = u0;
    r.v0 = v0;
    batch.rect_uv(x, y, w, h, r, u32::MAX);
}

/// The player seen from the front or the back, 16 x 32 texels at `scale`: skin, then its
/// outer layer, then (from the back) the cape.
#[allow(clippy::too_many_arguments)]
fn draw_player(batch: &mut HudBatch, atlas: &HudAtlas, skin: &str, cape: Option<&str>, slim: bool, back: bool, x: f32, y: f32, scale: f32) {
    let a = if slim { 3.0 } else { 4.0 };
    // [u, v, width, height, at x, at y] in texels; arms hug the body.
    let parts: Vec<[f32; 6]> = if back {
        vec![
            [24.0, 8.0, 8.0, 8.0, 4.0, 0.0],
            [32.0, 20.0, 8.0, 12.0, 4.0, 8.0],
            [48.0 + a, 20.0, a, 12.0, 12.0, 8.0],
            [40.0 + a, 52.0, a, 12.0, 4.0 - a, 8.0],
            [12.0, 20.0, 4.0, 12.0, 8.0, 20.0],
            [28.0, 52.0, 4.0, 12.0, 4.0, 20.0],
            // Outer layer.
            [56.0, 8.0, 8.0, 8.0, 4.0, 0.0],
            [32.0, 36.0, 8.0, 12.0, 4.0, 8.0],
            [48.0 + a, 36.0, a, 12.0, 12.0, 8.0],
            [56.0 + a, 52.0, a, 12.0, 4.0 - a, 8.0],
            [12.0, 36.0, 4.0, 12.0, 8.0, 20.0],
            [12.0, 52.0, 4.0, 12.0, 4.0, 20.0],
        ]
    } else {
        vec![
            [8.0, 8.0, 8.0, 8.0, 4.0, 0.0],
            [20.0, 20.0, 8.0, 12.0, 4.0, 8.0],
            [44.0, 20.0, a, 12.0, 4.0 - a, 8.0],
            [36.0, 52.0, a, 12.0, 12.0, 8.0],
            [4.0, 20.0, 4.0, 12.0, 4.0, 20.0],
            [20.0, 52.0, 4.0, 12.0, 8.0, 20.0],
            [40.0, 8.0, 8.0, 8.0, 4.0, 0.0],
            [20.0, 36.0, 8.0, 12.0, 4.0, 8.0],
            [44.0, 36.0, a, 12.0, 4.0 - a, 8.0],
            [52.0, 52.0, a, 12.0, 12.0, 8.0],
            [4.0, 36.0, 4.0, 12.0, 4.0, 20.0],
            [4.0, 52.0, 4.0, 12.0, 8.0, 20.0],
        ]
    };
    for [u, v, sw, sh, ax, ay] in parts {
        blit(batch, atlas, skin, [x + ax * scale, y + ay * scale, sw * scale, sh * scale], [u, v, sw, sh], [64.0, 64.0]);
    }
    // The cape's outer face hangs from the shoulders over the back.
    if back && let Some(cape) = cape {
        blit(batch, atlas, cape, [x + 3.0 * scale, y + 8.0 * scale, 10.0 * scale, 16.0 * scale], [1.0, 1.0, 10.0, 16.0], [64.0, 32.0]);
    }
}
