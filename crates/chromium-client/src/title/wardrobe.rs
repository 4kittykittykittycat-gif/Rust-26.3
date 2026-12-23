//! Edit Profile (the title screen's button beside Realms): the offline profile's
//! name, skin and cape, in the spirit of Eaglercraft's Edit Profile screen. Skins are the
//! nine vanilla defaults, wide or slim, and pictures the player adds (`chromium-skins/`);
//! capes are the player's own (`chromium-capes/`). Done saves the choice beside
//! `options.txt`, where `skins::offline_skin` and `offline_cape` read it, and the new name
//! is used from the next join. Adding a picture goes through the page's file picker
//! (`chromiumPickImage`), which hands the bytes back to [`upload`].
use crate::{
    hud::{HudAtlas, HudBatch, argb, rgba},
    skins::{self, CAPE_LIBRARY, DEFAULT_CHARACTERS, SKIN_LIBRARY, SkinChoice},
};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const NAME_FIELD: crate::clipboard::FieldId = ("wardrobe.name", 0);
pub const NAME_MAX: usize = 16;

// Button ids (the title screen's ids are a u8 space shared by every mode).
pub const ADD: u8 = 203;
pub const CLEAR: u8 = 207;
pub const DONE: u8 = 209;
/// Sign in with Microsoft: the Accounts screen (Java, Offline, the Eaglercraft Online profile), as in 1.14.4.
pub const SIGN_IN: u8 = 211;
/// Rows of the open list.
const LIST_ROWS: usize = 9;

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
    /// The Capes page (the link over the preview): the cape instead of the name and skin, seen from behind.
    capes_page: bool,
    /// The list under the skin (or cape) box is open, scrolled by this many rows.
    list: Option<usize>,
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
    // The signed-in account's own (eo_account.rs), named as in our other versions.
    match file {
        "eo-account.png" => return "Account skin".into(),
        "eo-account-cape.png" => return "Account cape".into(),
        _ => {}
    }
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
            capes_page: false,
            list: None,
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
        } else {
            self.select_skin(&Skin::Custom(up.name));
            self.slim = up.slim;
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

    /// The list's entries: every skin wide and slim, or no cape and each cape.
    fn options(&self) -> Vec<String> {
        if self.capes_page {
            return std::iter::once("No Cape".to_owned()).chain(self.capes.iter().map(|f| file_label(f))).collect();
        }
        self.skins
            .iter()
            .flat_map(|skin| {
                let name = match skin {
                    Skin::Default(c) => title_case(c),
                    Skin::Custom(file) => file_label(file),
                };
                [name.clone(), format!("{name} (Slim)")]
            })
            .collect()
    }
    fn chosen(&self) -> usize {
        if self.capes_page { self.cape.map_or(0, |c| c + 1) } else { self.skin * 2 + usize::from(self.slim) }
    }
    fn choose(&mut self, option: usize) {
        if self.capes_page {
            self.cape = option.checked_sub(1);
        } else {
            self.skin = option / 2;
            self.slim = option % 2 == 1;
        }
    }

    // ---- Layout (GuiScreenEditProfile.java in the 1.14.4 game) ----
    fn sixth(h: f32) -> f32 {
        (h / 6.0).floor()
    }
    fn preview_box(w: f32, h: f32) -> [f32; 4] {
        [(w / 2.0).floor() - 120.0, Self::sixth(h) + 8.0, 80.0, 130.0]
    }
    fn capes_link(w: f32, h: f32) -> [f32; 4] {
        [(w / 2.0).floor() - 120.0, Self::sixth(h) - 3.0, 40.0, 10.0]
    }
    pub fn name_rect(&self, w: f32, h: f32) -> Option<[f32; 4]> {
        (!self.capes_page).then(|| [(w / 2.0).floor() - 20.0, Self::sixth(h) + 24.0, 140.0, 20.0])
    }
    fn choice_box(w: f32, h: f32) -> [f32; 4] {
        [(w / 2.0).floor() - 20.0, Self::sixth(h) + 82.0, 140.0, 22.0]
    }
    /// The open list's rows: nine, or what fits above the bottom of the window.
    fn list_rows(h: f32) -> usize {
        let [_, y, _, bh] = Self::choice_box(0.0, h);
        (((h - y - bh - 10.0) / 10.0).floor().max(3.0) as usize).min(LIST_ROWS)
    }
    fn list_box(&self, w: f32, h: f32) -> [f32; 4] {
        let [x, y, bw, bh] = Self::choice_box(w, h);
        [x, y + bh - 1.0, bw, self.options().len().min(Self::list_rows(h)) as f32 * 10.0 + 8.0]
    }

    pub fn buttons(&self, w: f32, h: f32) -> Vec<(f32, f32, f32, String, bool, u8)> {
        let cx = (w / 2.0).floor();
        let y = Self::sixth(h) + 110.0;
        let done = (Self::sixth(h) + 168.0).min(h - 48.0);
        let what = if self.capes_page { "Cape" } else { "Skin" };
        let any = if self.capes_page { !self.capes.is_empty() } else { self.skins.iter().any(|s| matches!(s, Skin::Custom(_))) };
        let ok = self.capes_page || valid_name(self.name.trim());
        let mut out = Vec::new();
        // The open list covers them.
        if self.list.is_none() {
            out.push((cx - 21.0, y, 70.0, format!("Add {what}"), cfg!(target_family = "wasm"), ADD));
            out.push((cx + 51.0, y, 70.0, "Clear List".into(), any, CLEAR));
        }
        out.push((cx - 100.0, done, 200.0, crate::lang::get_or("gui.done", "Done"), ok, DONE));
        if !self.capes_page {
            out.push((cx - 100.0, done + 24.0, 200.0, "Sign in with Microsoft".into(), true, SIGN_IN));
        }
        out
    }

    /// A button: true when the screen closes (saved).
    pub fn click(&mut self, id: u8) -> bool {
        self.error = None;
        self.list = None;
        match id {
            ADD => pick_image(self.capes_page),
            CLEAR => self.clear(),
            DONE if self.capes_page => self.capes_page = false,
            DONE => return self.save(),
            _ => {}
        }
        false
    }
    /// A press: the open list takes it first, over the buttons under it. True when it was taken.
    pub fn press_list(&mut self, at: (f32, f32), w: f32, h: f32) -> bool {
        let Some(scroll) = self.list else { return false };
        let [x, y, bw, bh] = self.list_box(w, h);
        self.list = None;
        if crate::ui::hovered(at, x, y, bw, bh) {
            let option = scroll + ((at.1 - y - 4.0) / 10.0).floor().max(0.0) as usize;
            if option < self.options().len() {
                self.choose(option);
            }
        }
        true
    }
    /// A press beside the buttons: the name box, the choice box or the Capes link.
    pub fn press(&mut self, at: (f32, f32), w: f32, h: f32) -> bool {
        let over = |[x, y, bw, bh]: [f32; 4]| crate::ui::hovered(at, x, y, bw, bh);
        self.focused = self.name_rect(w, h).is_some_and(over);
        if over(Self::choice_box(w, h)) {
            let rows = Self::list_rows(h);
            self.list = Some(self.chosen().saturating_sub(rows / 2).min(self.options().len().saturating_sub(rows)));
            return true;
        }
        if !self.capes_page && over(Self::capes_link(w, h)) {
            self.capes_page = true;
            return true;
        }
        false
    }
    pub fn wheel(&mut self, delta: f32, h: f32) {
        let last = self.options().len().saturating_sub(Self::list_rows(h));
        if let Some(scroll) = &mut self.list {
            *scroll = if delta < 0.0 { (*scroll + 1).min(last) } else { scroll.saturating_sub(1) };
        }
    }
    /// Escape: true when the screen closes, false when its list or the Capes page did.
    pub fn escape(&mut self) -> bool {
        if self.list.take().is_some() {
            return false;
        }
        !std::mem::take(&mut self.capes_page)
    }

    /// Clear List: the added skins (or capes) are deleted.
    fn clear(&mut self) {
        let folder = if self.capes_page { CAPE_LIBRARY } else { SKIN_LIBRARY };
        for file in library(&self.dir, folder) {
            if let Err(e) = chromium_core::session_io::remove_file(self.dir.join(folder).join(&file)) {
                self.error = Some(format!("Could not delete {file}: {e}"));
            }
        }
        if self.capes_page {
            self.cape = None;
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
    /// The screen under the buttons. The name box itself is the title screen's caret field.
    pub fn draw(&self, atlas: &HudAtlas, batch: &mut HudBatch, cursor: (f32, f32)) {
        let (w, h) = (batch.width.ceil(), batch.height.ceil());
        crate::ui::menu_background(batch, atlas, 0.0, 0.0, w, h, false);
        let title = if self.capes_page { "Edit Cape" } else { "Edit Profile" };
        let tw = HudBatch::text_width(atlas, title);
        batch.text(atlas, title, ((w - tw) / 2.0).floor(), 15.0, u32::MAX, true);
        let gray = argb(0xFFA0_A0A0);
        let sixth = Self::sixth(h);
        let x = (w / 2.0).floor() - 20.0;

        let [px, py, pw, ph] = Self::preview_box(w, h);
        batch.fill(atlas, px, py, pw, ph, gray);
        batch.fill(atlas, px + 1.0, py + 1.0, pw - 2.0, ph - 2.0, argb(0xFF00_0015));
        let (skin, _) = self.skin_texture();
        let cape = self.cape_texture().map(|(location, _)| location);
        // The player looks at the pointer, or away from it on the Capes page.
        let (ex, ey) = (px + pw / 2.0, py + 28.0);
        let yaw = ((cursor.0 - ex) / 60.0).atan() * 0.8 + if self.capes_page { std::f32::consts::PI } else { 0.0 };
        let pitch = ((cursor.1 - ey) / 60.0).atan() * 0.35 * if self.capes_page { -1.0 } else { 1.0 };
        draw_player(batch, atlas, &skin, cape.as_deref(), self.slim, [ex, py + ph - 11.0], 3.4, yaw, pitch);
        if !self.capes_page {
            let [lx, ly, lw, lh] = Self::capes_link(w, h);
            let hover = crate::ui::hovered(cursor, lx, ly, lw, lh);
            crate::widgets::record("Capes", [lx, ly, lw, lh], true);
            crate::widgets::widget_cursor(hover, true);
            batch.text(atlas, "§nCapes", lx + 1.0, ly, argb(if hover { 0xFFEE_EE22 } else { 0xFFCC_CCCC }), true);
            batch.text(atlas, "Username", x, sixth + 8.0, gray, true);
        }
        batch.text(atlas, if self.capes_page { "Player Cape" } else { "Player Skin" }, x, sixth + 66.0, gray, true);
        let message = match &self.error {
            Some(e) => Some(e.as_str()),
            None if !self.capes_page && !valid_name(self.name.trim()) => Some("3 to 16 letters, numbers or _"),
            None => None,
        };
        if let Some(text) = message {
            batch.text(atlas, text, x, sixth + 48.0, argb(0xFFFF_5555), true);
        }
        let [bx, by, bw, bh] = Self::choice_box(w, h);
        crate::widgets::record("Player Skin", [bx, by, bw, bh], true);
        batch.fill(atlas, bx, by, bw, bh, gray);
        batch.fill(atlas, bx + 1.0, by + 1.0, bw - 22.0, bh - 2.0, argb(0xFF00_0000));
        batch.fill(atlas, bx + bw - 20.0, by + 1.0, 19.0, bh - 2.0, argb(0xFF00_0000));
        for i in 0..6 {
            let i = i as f32;
            batch.fill(atlas, bx + bw - 16.0 + i, by + 8.0 + i, 1.0, 2.0, gray);
            batch.fill(atlas, bx + bw - 6.0 - i, by + 8.0 + i, 1.0, 2.0, gray);
        }
        let options = self.options();
        let label = options.get(self.chosen()).map_or("", String::as_str);
        batch.text(atlas, label, bx + 5.0, by + 7.0, argb(0xFFE0_E0E0), true);
    }

    /// The open list, over the buttons.
    pub fn draw_list(&self, atlas: &HudAtlas, batch: &mut HudBatch, cursor: (f32, f32)) {
        let Some(scroll) = self.list else { return };
        let (w, h) = (batch.width.ceil(), batch.height.ceil());
        let [x, y, bw, bh] = self.list_box(w, h);
        batch.fill(atlas, x, y, bw, bh, argb(0xFFA0_A0A0));
        batch.fill(atlas, x + 1.0, y + 1.0, bw - 2.0, bh - 2.0, argb(0xFF00_0000));
        let options = self.options();
        let rows = Self::list_rows(h);
        for (i, option) in options.iter().enumerate().skip(scroll).take(rows) {
            let row = y + 4.0 + (i - scroll) as f32 * 10.0;
            if i == self.chosen() {
                batch.fill(atlas, x + 1.0, row, bw - 2.0, 10.0, argb(0x77FF_FFFF));
            } else if crate::ui::hovered(cursor, x, row, bw, 10.0) {
                batch.fill(atlas, x + 1.0, row, bw - 2.0, 10.0, argb(0x55FF_FFFF));
            }
            batch.text(atlas, option, x + 5.0, row + 1.0, argb(0xFFE0_E0E0), true);
        }
        if options.len() > rows {
            let size = (bh - 2.0) * rows as f32 / options.len() as f32;
            let at = (bh - 2.0) * scroll as f32 / options.len() as f32;
            batch.fill(atlas, x + bw - 4.0, y + 1.0 + at, 3.0, size, argb(0xFF88_8888));
        }
    }
}

fn character_static(name: &str) -> &'static str {
    DEFAULT_CHARACTERS.iter().copied().find(|c| *c == name).unwrap_or("steve")
}

/// The player as a 3D model, its feet at `feet`, `scale` GUI pixels to a texel, turned by `yaw` and `pitch`
/// (radians): the skin's boxes, their outer layers and the cape, seen straight on, the far faces first.
#[allow(clippy::too_many_arguments)]
fn draw_player(batch: &mut HudBatch, atlas: &HudAtlas, skin: &str, cape: Option<&str>, slim: bool, feet: [f32; 2], scale: f32, yaw: f32, pitch: f32) {
    // x is the viewer's right, y up from the feet, z towards the viewer.
    // [x, y, z of the lowest corner; width, height, depth; u, v; how far the layer stands out]
    let a = if slim { 3.0 } else { 4.0 };
    let head = [
        [-4.0, 24.0, -4.0, 8.0, 8.0, 8.0, 0.0, 0.0, 0.0],
        [-4.0, 24.0, -4.0, 8.0, 8.0, 8.0, 32.0, 0.0, 0.5],
    ];
    let body = [
        [-4.0, 12.0, -2.0, 8.0, 12.0, 4.0, 16.0, 16.0, 0.0],
        [-4.0, 12.0, -2.0, 8.0, 12.0, 4.0, 16.0, 32.0, 0.25],
        [-4.0 - a, 12.0, -2.0, a, 12.0, 4.0, 40.0, 16.0, 0.0],
        [-4.0 - a, 12.0, -2.0, a, 12.0, 4.0, 40.0, 32.0, 0.25],
        [4.0, 12.0, -2.0, a, 12.0, 4.0, 32.0, 48.0, 0.0],
        [4.0, 12.0, -2.0, a, 12.0, 4.0, 48.0, 48.0, 0.25],
        [-4.0, 0.0, -2.0, 4.0, 12.0, 4.0, 0.0, 16.0, 0.0],
        [-4.0, 0.0, -2.0, 4.0, 12.0, 4.0, 0.0, 32.0, 0.25],
        [0.0, 0.0, -2.0, 4.0, 12.0, 4.0, 16.0, 48.0, 0.0],
        [0.0, 0.0, -2.0, 4.0, 12.0, 4.0, 0.0, 48.0, 0.25],
    ];
    let turn = |[x, y, z]: [f32; 3], yaw: f32, pitch: f32, pivot: f32| {
        let (sin, cos) = yaw.sin_cos();
        let (x, z) = (x * cos + z * sin, z * cos - x * sin);
        let (sin, cos) = pitch.sin_cos();
        let y = y - pivot;
        [x, y * cos - z * sin + pivot, z * cos + y * sin]
    };
    // Each face on screen: its depth, corners from the top left, texture rectangle and brightness.
    let mut faces: Vec<(f32, [[f32; 2]; 4], &str, [f32; 4], [f32; 2], f32)> = Vec::new();
    let mut add = |texture, [x, y, z, w, h, d, u, v, out]: [f32; 9], size: [f32; 2], yaw: f32, pitch: f32, pivot: f32, cape: bool| {
        let (x0, y0, z0) = (x - out, y - out, z - out);
        let (x1, y1, z1) = (x + w + out, y + h + out, z + d + out);
        // A cape hangs with its picture outwards.
        let (front, back) = if cape { (d + w + d, d) } else { (d, d + w + d) };
        for (corners, uv, light) in [
            ([[x0, y1, z1], [x1, y1, z1], [x1, y0, z1], [x0, y0, z1]], [u + front, v + d, w, h], 1.0),
            ([[x1, y1, z0], [x0, y1, z0], [x0, y0, z0], [x1, y0, z0]], [u + back, v + d, w, h], 0.9),
            ([[x0, y1, z0], [x0, y1, z1], [x0, y0, z1], [x0, y0, z0]], [u, v + d, d, h], 0.75),
            ([[x1, y1, z1], [x1, y1, z0], [x1, y0, z0], [x1, y0, z1]], [u + d + w, v + d, d, h], 0.75),
            ([[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]], [u + d, v, w, d], 1.0),
            ([[x0, y0, z1], [x1, y0, z1], [x1, y0, z0], [x0, y0, z0]], [u + d + w, v, w, d], 0.6),
        ] {
            let p = corners.map(|c| turn(c, yaw, pitch, pivot));
            let at = p.map(|[x, y, _]| [feet[0] + x * scale, feet[1] - y * scale]);
            // Clockwise on screen: it faces the viewer.
            let ([ax, ay], [bx, by], [cx, cy]) = (at[0], at[1], at[2]);
            if (bx - ax) * (cy - by) - (by - ay) * (cx - bx) > 0.01 {
                let depth = p.iter().map(|c| c[2]).sum::<f32>() / 4.0 + out * 0.01;
                faces.push((depth, at, texture, uv, size, light));
            }
        }
    };
    for part in body {
        add(skin, part, [64.0, 64.0], yaw, pitch * 0.4, 12.0, false);
    }
    for part in head {
        add(skin, part, [64.0, 64.0], yaw, pitch * 1.6, 24.0, false);
    }
    if let Some(cape) = cape {
        add(cape, [-5.0, 8.0, -3.4, 10.0, 16.0, 1.0, 0.0, 0.0, 0.0], [64.0, 32.0], yaw, pitch * 0.4, 12.0, true);
    }
    faces.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, corners, texture, [u, v, w, h], [tw, th], light) in faces {
        let Some(r) = atlas.sprites.get(texture).copied() else { continue };
        let (du, dv) = ((r.u1 - r.u0) / tw, (r.v1 - r.v0) / th);
        let (u0, v0, u1, v1) = (r.u0 + du * u, r.v0 + dv * v, r.u0 + du * (u + w), r.v0 + dv * (v + h));
        let shade = (light * 255.0) as u8;
        batch.quad(corners, [[u0, v0], [u1, v0], [u1, v1], [u0, v1]], rgba(shade, shade, shade, 255));
    }
}
