//! Realms (the title screen's button), the same screens as 1.14.4's RealmsScreen.java: the public realms of every
//! Eaglercraft Online version with their pictures, and Join with Code. A realm is a world someone opened from its
//! pause menu (Realms); players join it at `<code>.eaglerhost.xyz` through the Realms hub, like any server. The
//! list comes from the account server through the page (`realms.js`, `eoRealmsList`).
use crate::hud::{HudAtlas, HudBatch, argb};

pub const CODE_FIELD: crate::clipboard::FieldId = ("realms.code", 0);
pub const CODE_MAX: usize = 30;

pub const JOIN: u8 = 230;
pub const WITH_CODE: u8 = 231;
pub const REFRESH: u8 = 232;
pub const BACK: u8 = 233;
pub const JOIN_CODE: u8 = 234;
pub const CANCEL: u8 = 235;

/// The Realms hub's domain: a realm's address is `<code>.eaglerhost.xyz`.
pub const DOMAIN: &str = "eaglerhost.xyz";
const ROW_WIDTH: f32 = 305.0;
const ROW_HEIGHT: f32 = 36.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Realm {
    /// As the hub names it, upper case.
    pub code: String,
    pub version: String,
    pub mode: String,
    pub players: u32,
    pub max: u32,
    pub secure: bool,
    /// The world's picture, 32x32 RGB in base64, or empty.
    pub icon: String,
}

#[derive(Clone, Debug, Default)]
pub struct Realms {
    /// The Join with Code page is open.
    with_code: bool,
    pub code: String,
    pub focused: bool,
    selected: Option<String>,
    scroll: std::cell::Cell<crate::ui::Scroll>,
}

/// What a press asks the title screen to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    None,
    Close,
    Join(String),
}

#[cfg(target_family = "wasm")]
mod page {
    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoRealmsList)]
        fn list_raw(now: bool) -> Option<String>;
    }
    pub fn list(now: bool) -> String {
        list_raw(now).unwrap_or_default()
    }
}
#[cfg(not(target_family = "wasm"))]
mod page {
    pub fn list(_: bool) -> String {
        String::new()
    }
}

/// The public realms the page last fetched (it fetches again at most every 15 seconds).
pub fn public() -> Vec<Realm> {
    page::list(false)
        .lines()
        .filter_map(|line| {
            let mut p = line.split('\t');
            let code: String = p.next()?.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
            if code.is_empty() {
                return None;
            }
            let version = p.next().unwrap_or("").chars().take(12).collect();
            let mode = p.next().unwrap_or("").chars().take(12).collect();
            let players = p.next().and_then(|n| n.parse().ok()).unwrap_or(0);
            let max = p.next().and_then(|n| n.parse().ok()).unwrap_or(0);
            let secure = p.next() == Some("1");
            let icon = p.next().unwrap_or("").to_owned();
            Some(Realm { code: code.to_ascii_uppercase(), version, mode, players, max, secure, icon })
        })
        .collect()
}

/// `foxmap`, `FOXMAP` or a pasted `foxmap.eaglerhost.xyz`: the realm's server address, or None.
pub fn address(typed: &str) -> Option<String> {
    let t = typed.trim().to_ascii_lowercase();
    let t = t.strip_prefix("java://").unwrap_or(&t);
    let code: String = t.split(['.', ':']).next().unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
    (code.len() >= 4).then(|| format!("{code}.{DOMAIN}"))
}

fn mode_name(mode: &str) -> String {
    let mut c = mode.chars();
    c.next().map_or("Survival".into(), |first| first.to_uppercase().chain(c).collect())
}

/// Java's String.hashCode, so a realm has the same picture in every version.
fn java_hash(s: &str) -> i32 {
    s.encode_utf16().fold(0i32, |h, c| h.wrapping_mul(31).wrapping_add(i32::from(c)))
}

fn fill(batch: &mut HudBatch, atlas: &HudAtlas, (x, y): (f32, f32), [x0, y0, x1, y1]: [i32; 4], color: u32) {
    batch.fill(atlas, x + x0 as f32, y + y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32, argb(color));
}
/// The yellow padlock in a Secure realm's corner.
fn draw_lock(batch: &mut HudBatch, atlas: &HudAtlas, at: (f32, f32)) {
    for (rect, color) in [
        ([21, 17, 30, 18], 0xFF40_4040),
        ([22, 13, 24, 18], 0xFF40_4040),
        ([27, 13, 29, 18], 0xFF40_4040),
        ([22, 12, 29, 14], 0xFF40_4040),
        ([20, 18, 31, 27], 0xFF30_3030),
        ([21, 19, 30, 26], 0xFFE8_B830),
        ([25, 21, 26, 24], 0xFF6A_4A10),
    ] {
        fill(batch, atlas, at, rect, color);
    }
}
/// A little world picture (sky, sun, grass, dirt) tinted per realm, for one without a picture yet.
fn draw_landscape(batch: &mut HudBatch, atlas: &HudAtlas, at: (f32, f32), code: &str) {
    const SKIES: [u32; 5] = [0xFF6F_A8FF, 0xFF7F_B8F0, 0xFFF0_A070, 0xFF88_90E8, 0xFF60_C0D8];
    let h = java_hash(code);
    let u = h as u32;
    let sky = SKIES[(h & 0x7FFF_FFFF) as usize % SKIES.len()];
    fill(batch, atlas, at, [0, 0, 32, 32], 0xFF00_0000);
    fill(batch, atlas, at, [1, 1, 31, 19], sky);
    fill(batch, atlas, at, [1, 1, 31, 6], (sky & 0x00FF_FFFF) | (0xFF00_0000 ^ 0x0010_1010));
    let sx = 5 + ((u >> 3) & 15) as i32;
    fill(batch, atlas, at, [sx, 4, sx + 5, 9], 0xFFFF_F070);
    fill(batch, atlas, at, [1, 19, 31, 23], 0xFF5D_A832);
    fill(batch, atlas, at, [1, 23, 31, 31], 0xFF8B_5A2B);
    for i in 0..6u32 {
        let px = 2 + ((u >> (i * 4)) & 0xF) as i32 * 27 / 15;
        let py = 24 + ((u >> (i * 3 + 2)) & 5) as i32;
        fill(batch, atlas, at, [px, py, px + 2, py + 1], 0xFF6E_4520);
    }
    for i in 0..5u32 {
        let gx = 2 + i as i32 * 6 + ((u >> i) & 2) as i32;
        fill(batch, atlas, at, [gx, 18, gx + 2, 19], 0xFF4C_8E28);
    }
}
/// The realm's own picture (32x32 RGB) drawn from world icon slot `slot`; false when it has none.
fn draw_picture(batch: &mut HudBatch, atlas: &HudAtlas, (x, y): (f32, f32), icon: &str, slot: usize) -> bool {
    let sprite = format!("chromium/world-icon{}", slot % crate::hud::WORLD_ICON_SLOTS);
    let rgb = if icon.is_empty() { None } else { crate::skins::base64_decode(icon) };
    let (Some(rgb), Some(rect)) = (rgb.filter(|p| p.len() == 32 * 32 * 3), atlas.sprites.get(&sprite)) else {
        return false;
    };
    // The slots are 64x64: each pixel twice both ways.
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for row in 0..64 {
        for column in 0..64 {
            let at = (row / 2 * 32 + column / 2) * 3;
            rgba.extend_from_slice(&[rgb[at], rgb[at + 1], rgb[at + 2], 255]);
        }
    }
    batch.patches.push(crate::font::Patch {
        x: (rect.u0 * atlas.width as f32).round() as u32,
        y: (rect.v0 * atlas.height as f32).round() as u32,
        width: 64,
        height: 64,
        rgba,
    });
    batch.sprite_scaled(atlas, &sprite, x, y, 32.0, 32.0, u32::MAX);
    true
}

impl Realms {
    pub fn open() -> Self {
        let _ = page::list(false); // starts the first fetch
        Self::default()
    }

    /// The list's top, bottom and its rows' left edge.
    fn area(w: f32, h: f32) -> (f32, f32, f32) {
        (48.0, h - 64.0, (w / 2.0).floor() - (ROW_WIDTH / 2.0).floor())
    }
    fn content(rows: usize) -> f32 {
        rows as f32 * ROW_HEIGHT + 4.0
    }
    fn scrolled(&self, rows: usize, (w, h): (f32, f32)) -> crate::ui::Scroll {
        let (top, bottom, _) = Self::area(w, h);
        let mut scroll = self.scroll.get();
        scroll.clamp(top, bottom, Self::content(rows));
        self.scroll.set(scroll);
        scroll
    }
    pub fn code_rect(&self, w: f32, h: f32) -> Option<[f32; 4]> {
        self.with_code.then(|| [(w / 2.0).floor() - 100.0, (h / 2.0).floor() - 10.0, 200.0, 20.0])
    }

    pub fn buttons(&self, w: f32, h: f32) -> Vec<(f32, f32, f32, String, bool, u8)> {
        let (cx, cy) = ((w / 2.0).floor(), (h / 2.0).floor());
        if self.with_code {
            return vec![
                (cx - 100.0, cy + 22.0, 98.0, "Join".into(), address(&self.code).is_some(), JOIN_CODE),
                (cx + 2.0, cy + 22.0, 98.0, crate::lang::get_or("gui.cancel", "Cancel"), true, CANCEL),
            ];
        }
        let selected = self.selected.as_ref().is_some_and(|s| public().iter().any(|r| r.code == *s));
        vec![
            (cx - 154.0, h - 52.0, 150.0, "Join Realm".into(), selected, JOIN),
            (cx + 4.0, h - 52.0, 150.0, "Join with Code".into(), true, WITH_CODE),
            (cx - 154.0, h - 28.0, 150.0, crate::lang::get_or("selectServer.refresh", "Refresh"), true, REFRESH),
            (cx + 4.0, h - 28.0, 150.0, crate::lang::get_or("gui.back", "Back"), true, BACK),
        ]
    }

    pub fn click(&mut self, id: u8) -> Outcome {
        match id {
            BACK => return Outcome::Close,
            REFRESH => {
                let _ = page::list(true);
            }
            WITH_CODE => {
                self.with_code = true;
                self.focused = true;
                self.code.clear();
            }
            CANCEL => {
                self.with_code = false;
                self.focused = false;
            }
            JOIN => return self.join_selected(),
            JOIN_CODE => return self.confirm(),
            _ => {}
        }
        Outcome::None
    }
    fn join_selected(&self) -> Outcome {
        self.selected.as_deref().and_then(address).map_or(Outcome::None, Outcome::Join)
    }
    /// Enter: the typed code, or the selected realm.
    pub fn confirm(&mut self) -> Outcome {
        if self.with_code {
            return address(&self.code).map_or(Outcome::None, Outcome::Join);
        }
        self.join_selected()
    }
    /// A press beside the buttons: the code box, the scrollbar or a row; a selected row pressed again joins.
    pub fn press(&mut self, (x, y): (f32, f32), size: (f32, f32)) -> Outcome {
        if let Some([fx, fy, fw, fh]) = self.code_rect(size.0, size.1) {
            self.focused = crate::ui::hovered((x, y), fx, fy, fw, fh);
            return Outcome::None;
        }
        let list = public();
        let (top, bottom, left) = Self::area(size.0, size.1);
        let mut scroll = self.scrolled(list.len(), size);
        let bar = scroll.press((x, y), left + ROW_WIDTH + 12.0, top, bottom, Self::content(list.len()));
        self.scroll.set(scroll);
        if bar || y < top || y >= bottom || x < left || x >= left + ROW_WIDTH {
            return Outcome::None;
        }
        let row = ((y - top - 2.0 + scroll.amount.trunc()) / ROW_HEIGHT).floor();
        let Some(realm) = (row >= 0.0).then(|| list.get(row as usize)).flatten() else {
            return Outcome::None;
        };
        if self.selected.as_deref() == Some(realm.code.as_str()) {
            return self.join_selected();
        }
        self.selected = Some(realm.code.clone());
        Outcome::None
    }
    pub fn wheel(&mut self, delta: f32, cursor: (f32, f32), size: (f32, f32)) {
        let (top, bottom, _) = Self::area(size.0, size.1);
        if !self.with_code && (top..bottom).contains(&cursor.1) {
            self.scroll.get_mut().wheel(delta, ROW_HEIGHT / 2.0, top, bottom, Self::content(public().len()));
        }
    }
    pub fn drag(&mut self, y: f32, size: (f32, f32)) {
        let (top, bottom, _) = Self::area(size.0, size.1);
        self.scroll.get_mut().drag(y, top, bottom, Self::content(public().len()));
    }
    pub fn release(&mut self) {
        self.scroll.get_mut().release();
    }
    /// Escape: true when the screen closes, false when its code page did.
    pub fn escape(&mut self) -> bool {
        let closes = !self.with_code;
        self.with_code = false;
        self.focused = false;
        closes
    }

    pub fn draw(&self, atlas: &HudAtlas, batch: &mut HudBatch) {
        let (w, h) = (batch.width.ceil(), batch.height.ceil());
        crate::ui::menu_background(batch, atlas, 0.0, 0.0, w, h, false);
        let (cx, cy) = ((w / 2.0).floor(), (h / 2.0).floor());
        let centered = |batch: &mut HudBatch, text: &str, y: f32| {
            let tw = HudBatch::text_width(atlas, text);
            batch.text(atlas, text, cx - (tw / 2.0).floor(), y, u32::MAX, true);
        };
        if self.with_code {
            centered(batch, "Join with Code", cy - 50.0);
            centered(batch, "§7Type the code the host shared with you, like foxmap", cy - 34.0);
            return;
        }
        let list = public();
        let (top, bottom, left) = Self::area(w, h);
        let scroll = self.scrolled(list.len(), (w, h));
        crate::ui::list_background(batch, atlas, top, bottom, false);
        let first = batch.vertices.len();
        for (i, realm) in list.iter().enumerate() {
            let y = top + 2.0 + i as f32 * ROW_HEIGHT - scroll.amount.trunc();
            if y + ROW_HEIGHT < top || y > bottom {
                continue;
            }
            crate::widgets::record_as(&realm.code, [left, y, ROW_WIDTH, ROW_HEIGHT], true, crate::widgets::Kind::Row);
            if self.selected.as_deref() == Some(realm.code.as_str()) {
                batch.fill(atlas, left, y, ROW_WIDTH, ROW_HEIGHT, u32::MAX);
                batch.fill(atlas, left + 1.0, y + 1.0, ROW_WIDTH - 2.0, ROW_HEIGHT - 2.0, argb(0xFF00_0000));
            }
            let (x, y) = (left + 2.0, y + 2.0);
            if !draw_picture(batch, atlas, (x, y), &realm.icon, i) {
                draw_landscape(batch, atlas, (x, y), &realm.code);
            }
            if realm.secure {
                draw_lock(batch, atlas, (x, y));
            }
            let code = realm.code.to_ascii_lowercase();
            let lock = if realm.secure { "§aSecure" } else { "§6Not secure" };
            batch.text(atlas, &format!("Realm {code}"), x + 35.0, y + 1.0, u32::MAX, true);
            batch.text(atlas, &format!("§7{}  ·  {}", realm.version, mode_name(&realm.mode)), x + 35.0, y + 12.0, u32::MAX, true);
            batch.text(atlas, &format!("{lock} §8· {code}.{DOMAIN}"), x + 35.0, y + 23.0, u32::MAX, true);
            let right = x + ROW_WIDTH - 4.0;
            let players = format!("§7{}§8/§7{}", realm.players, realm.max);
            batch.text(atlas, &players, right - 15.0 - HudBatch::text_width(atlas, &players).ceil(), y + 1.0, u32::MAX, true);
            for (dx, up) in [(12.0, 5.0), (9.0, 7.0), (6.0, 9.0)] {
                batch.fill(atlas, right - dx, y + 8.0 - up, 2.0, up, argb(0xFF55_FF55));
            }
        }
        batch.clip_since(first, 0.0, top, w, bottom);
        crate::ui::separators(batch, atlas, top, bottom, false);
        crate::ui::scrollbar(batch, atlas, left + ROW_WIDTH + 12.0, top, bottom, Self::content(list.len()), scroll.amount);
        centered(batch, "Realms", 14.0);
        let hint = if w < 400.0 {
            "§7Open your own from a world's pause menu."
        } else {
            "§7Public realms from every version. Open your own from a world's pause menu."
        };
        centered(batch, hint, 28.0);
        if list.is_empty() {
            centered(batch, "No public realms right now", cy - 16.0);
            centered(batch, "§7Got a code? Use Join with Code.", cy);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_from_what_players_type() {
        assert_eq!(address("foxmap").as_deref(), Some("foxmap.eaglerhost.xyz"));
        assert_eq!(address(" FOXMAP ").as_deref(), Some("foxmap.eaglerhost.xyz"));
        assert_eq!(address("foxmap.eaglerhost.xyz:25565").as_deref(), Some("foxmap.eaglerhost.xyz"));
        assert_eq!(address("java://foxmap.eaglerhost.xyz:25565").as_deref(), Some("foxmap.eaglerhost.xyz"));
        assert_eq!(address("ab"), None);
    }
    #[test]
    fn hashes_as_java_does() {
        assert_eq!(java_hash("hello"), 99_162_322);
        assert_eq!(mode_name("creative"), "Creative");
        assert_eq!(mode_name(""), "Survival");
    }
}
