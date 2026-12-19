//! Realms (the title screen's button where vanilla's Realms is), as in the 1.14.4 game: the public realms of every
//! Eaglercraft Online version, and Join with Code. A realm is a world someone opened from its pause menu (Realms);
//! players join it at `<code>.eaglerhost.xyz` through the Realms hub, like any server. The list comes from the
//! account server through the page (`realms.js`, `eoRealmsList`).
use crate::hud::{HudAtlas, HudBatch, rgba};

pub const CODE_FIELD: crate::clipboard::FieldId = ("realms.code", 0);
pub const CODE_MAX: usize = 32;

pub const JOIN_CODE: u8 = 230;
pub const REFRESH: u8 = 231;
pub const BACK: u8 = 232;
pub const UP: u8 = 233;
pub const DOWN: u8 = 234;
/// Rows: join `ROW + i`.
pub const ROW: u8 = 240;
const ROWS: usize = 6;

/// The Realms hub's domain: a realm's address is `<code>.eaglerhost.xyz`.
pub const DOMAIN: &str = "eaglerhost.xyz";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Realm {
    pub code: String,
    pub version: String,
    pub mode: String,
    pub players: u32,
    pub max: u32,
    pub secure: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Realms {
    pub code: String,
    pub focused: bool,
    scroll: usize,
    error: Option<String>,
}

#[cfg(target_family = "wasm")]
mod page {
    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoRealmsList)]
        fn list_raw() -> Option<String>;
    }
    pub fn list() -> String {
        list_raw().unwrap_or_default()
    }
}
#[cfg(not(target_family = "wasm"))]
mod page {
    pub fn list() -> String {
        String::new()
    }
}

/// The public realms the page last fetched (it fetches again at most every 15 seconds).
pub fn public() -> Vec<Realm> {
    page::list()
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
            Some(Realm { code: code.to_ascii_lowercase(), version, mode, players, max, secure })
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

impl Realms {
    pub fn open() -> Self {
        let _ = page::list(); // starts the first fetch
        Self::default()
    }

    pub fn code_rect(w: f32, h: f32) -> [f32; 4] {
        [(w / 2.0).floor() - 154.0, h - 52.0, 200.0, 20.0]
    }

    fn rows_top() -> f32 {
        44.0
    }

    pub fn buttons(&self, w: f32, h: f32) -> Vec<(f32, f32, f32, String, bool, u8)> {
        let cx = (w / 2.0).floor();
        let list = public();
        let fit = (((h - 60.0 - Self::rows_top()) / 24.0).floor().max(1.0) as usize).min(ROWS);
        let mut out = Vec::new();
        for (i, realm) in list.iter().skip(self.scroll).take(fit).enumerate() {
            let y = Self::rows_top() + i as f32 * 24.0;
            out.push((cx + 104.0, y, 50.0, "Join".into(), true, ROW + i as u8));
            let _ = realm;
        }
        if self.scroll > 0 {
            out.push((cx + 158.0, Self::rows_top(), 20.0, "^".into(), true, UP));
        }
        if self.scroll + fit < list.len() {
            out.push((cx + 158.0, Self::rows_top() + (fit as f32 - 1.0) * 24.0, 20.0, "v".into(), true, DOWN));
        }
        let [fx, fy, fw, _] = Self::code_rect(w, h);
        out.push((fx + fw + 4.0, fy, 104.0, "Join with Code".into(), address(&self.code).is_some(), JOIN_CODE));
        out.push((cx - 154.0, h - 28.0, 150.0, "Refresh".into(), true, REFRESH));
        out.push((cx + 4.0, h - 28.0, 150.0, crate::lang::get_or("gui.back", "Back"), true, BACK));
        out
    }

    /// A button: `Some(Some(address))` joins, `Some(None)` closes the screen.
    pub fn click(&mut self, id: u8) -> Option<Option<String>> {
        self.error = None;
        match id {
            BACK => return Some(None),
            REFRESH => {
                let _ = page::list();
            }
            UP => self.scroll = self.scroll.saturating_sub(1),
            DOWN => self.scroll += 1,
            JOIN_CODE => return self.join_code(),
            id if (ROW..ROW + ROWS as u8).contains(&id) => {
                if let Some(realm) = public().get(self.scroll + (id - ROW) as usize) {
                    return Some(Some(format!("{}.{DOMAIN}", realm.code)));
                }
            }
            _ => {}
        }
        None
    }

    /// Enter in the code box, or Join with Code.
    pub fn join_code(&mut self) -> Option<Option<String>> {
        match address(&self.code) {
            Some(address) => Some(Some(address)),
            None => {
                self.error = Some("Type a realm code, like foxmap".into());
                None
            }
        }
    }

    pub fn draw(&self, atlas: &HudAtlas, batch: &mut HudBatch) {
        let (w, h) = (batch.width.ceil(), batch.height.ceil());
        crate::ui::menu_background(batch, atlas, 0.0, 0.0, w, h, false);
        let centered = |batch: &mut HudBatch, text: &str, y: f32, color: u32| {
            let tw = HudBatch::text_width(atlas, text);
            batch.text(atlas, text, ((w - tw) / 2.0).floor(), y, color, true);
        };
        let gray = rgba(160, 160, 160, 255);
        centered(batch, "Realms", 12.0, u32::MAX);
        centered(batch, "Public realms from every version. Open your own from a world's pause menu.", 26.0, gray);
        let cx = (w / 2.0).floor();
        let list = public();
        let fit = (((h - 60.0 - Self::rows_top()) / 24.0).floor().max(1.0) as usize).min(ROWS);
        if list.is_empty() {
            centered(batch, "No public realms right now", Self::rows_top() + 30.0, u32::MAX);
        }
        for (i, realm) in list.iter().skip(self.scroll).take(fit).enumerate() {
            let y = Self::rows_top() + i as f32 * 24.0;
            batch.fill(atlas, cx - 154.0, y, 254.0, 20.0, rgba(0, 0, 0, 110));
            let lock = if realm.secure { "§aSecure" } else { "§6Not secure" };
            batch.text(atlas, &format!("§f{}.{DOMAIN}", realm.code), cx - 150.0, y + 2.0, u32::MAX, true);
            let mode = if realm.mode.is_empty() { String::new() } else { format!(" · {}", realm.mode) };
            batch.text(
                atlas,
                &format!("§7{}{mode} · {}/{} · {lock}", realm.version, realm.players, realm.max.max(realm.players)),
                cx - 150.0,
                y + 11.0,
                u32::MAX,
                false,
            );
        }
        let [fx, fy, _, _] = Self::code_rect(w, h);
        batch.text(atlas, "Realm code", fx, fy - 10.0, gray, true);
        if let Some(e) = &self.error {
            centered(batch, &format!("§c{e}"), h - 64.0, u32::MAX);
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
}
