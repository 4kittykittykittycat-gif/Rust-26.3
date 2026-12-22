//! Regions (the Multiplayer screen's chip), the same screen as 1.14.4's RegionsScreen.java: which of our Wisp
//! servers Java servers are joined through (New York or Los Angeles), or a Custom Wisp. The list and the choice
//! are the page's (web/relay.js), shared with every version by localStorage `eaglercraftonline.wisp.url`.
use crate::hud::{HudAtlas, HudBatch, argb};

pub const WISP_FIELD: crate::clipboard::FieldId = ("regions.wisp", 0);
/// The chip's right edge on the Multiplayer screen.
pub const CHIP_RIGHT: f32 = 146.0;
pub const WISP_MAX: usize = 256;
pub const CUSTOM: u8 = 250;
pub const LAN: u8 = 251;
pub const DONE: u8 = 252;
pub const USE: u8 = 253;
pub const CANCEL: u8 = 254;
const CARD_W: f32 = 260.0;
const CARD_H: f32 = 37.0;

#[derive(Clone, Debug, Default)]
pub struct Regions {
    /// The Custom Wisp page is open.
    custom: bool,
    pub field: String,
    pub focused: bool,
    error: Option<String>,
}

struct Region {
    name: String,
    url: String,
    players: String,
}

#[cfg(target_family = "wasm")]
mod page {
    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoRegionList)]
        pub fn list() -> String;
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoWispGet)]
        pub fn current() -> String;
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoWispSet)]
        pub fn choose(url: &str) -> String;
    }
}
#[cfg(not(target_family = "wasm"))]
mod page {
    pub fn list() -> String {
        String::new()
    }
    pub fn current() -> String {
        String::new()
    }
    pub fn choose(_: &str) -> String {
        "Regions are for the browser".into()
    }
}

fn regions() -> Vec<Region> {
    page::list()
        .lines()
        .filter_map(|line| {
            let mut p = line.split('\t').skip(1).map(str::to_owned);
            Some(Region { name: p.next()?, url: p.next()?, players: p.next()? })
        })
        .collect()
}
fn norm(url: &str) -> String {
    url.trim().trim_end_matches('/').to_ascii_lowercase()
}
/// The region in use, or "Custom Wisp".
fn current_name() -> String {
    let current = norm(&page::current());
    regions().into_iter().find(|r| norm(&r.url) == current).map_or("Custom Wisp".into(), |r| r.name)
}

/// Small US flag, 14x8.
pub fn draw_flag(batch: &mut HudBatch, atlas: &HudAtlas, x: f32, y: f32) {
    for i in 0..8 {
        batch.fill(atlas, x, y + i as f32, 14.0, 1.0, argb(if i & 1 == 0 { 0xFFD0_3030 } else { 0xFFFF_FFFF }));
    }
    batch.fill(atlas, x, y, 6.0, 4.0, argb(0xFF3C_3B6E));
}
/// Small globe, 10x10.
pub fn draw_globe(batch: &mut HudBatch, atlas: &HudAtlas, x: f32, y: f32) {
    for ([dx, dy, w, h], color) in [
        ([2.0, 0.0, 6.0, 10.0], 0xFF3D_8BE0),
        ([0.0, 2.0, 10.0, 6.0], 0xFF3D_8BE0),
        ([1.0, 1.0, 8.0, 8.0], 0xFF3D_8BE0),
        ([2.0, 2.0, 3.0, 3.0], 0xFF4C_C36A),
        ([5.0, 5.0, 3.0, 3.0], 0xFF4C_C36A),
    ] {
        batch.fill(atlas, x + dx, y + dy, w, h, argb(color));
    }
}

/// The Multiplayer screen's chip in the top-left corner: the region in use.
pub fn over_chip((x, y): (f32, f32)) -> bool {
    (4.0..CHIP_RIGHT).contains(&x) && (3.0..31.0).contains(&y)
}
pub fn draw_chip(batch: &mut HudBatch, atlas: &HudAtlas, cursor: (f32, f32)) {
    let border = if over_chip(cursor) { 0xFFC8_C8D8 } else { 0xFF6A_6A7A };
    batch.fill(atlas, 4.0, 3.0, 142.0, 28.0, argb(border));
    batch.fill(atlas, 5.0, 4.0, 140.0, 26.0, argb(0xD020_2028));
    batch.fill(atlas, 4.0, 3.0, 2.0, 28.0, argb(0xFF7B_4DFF));
    draw_globe(batch, atlas, 11.0, 12.0);
    batch.text(atlas, "Regions", 27.0, 6.0, argb(0xFFA0_A0A0), true);
    draw_flag(batch, atlas, 27.0, 18.0);
    batch.text(atlas, &current_name(), 44.0, 18.0, u32::MAX, true);
}

impl Regions {
    pub fn open() -> Self {
        Self::default()
    }
    fn card(w: f32, i: usize) -> [f32; 4] {
        [(w / 2.0).floor() - CARD_W / 2.0, 56.0 + i as f32 * (CARD_H + 7.0), CARD_W, CARD_H]
    }
    pub fn field_rect(&self, w: f32, h: f32) -> Option<[f32; 4]> {
        self.custom.then(|| [(w / 2.0).floor() - 150.0, (h / 2.0).floor() - 20.0, 300.0, 20.0])
    }

    pub fn buttons(&self, w: f32, h: f32) -> Vec<(f32, f32, f32, String, bool, u8)> {
        let (cx, cy) = ((w / 2.0).floor(), (h / 2.0).floor());
        if self.custom {
            return vec![
                (cx - 154.0, cy + 20.0, 150.0, "Use".into(), true, USE),
                (cx + 4.0, cy + 20.0, 150.0, crate::lang::get_or("gui.cancel", "Cancel"), true, CANCEL),
            ];
        }
        vec![
            (cx - 154.0, h - 52.0, 150.0, "Custom Wisp...".into(), true, CUSTOM),
            // 1.14.4's relays for shared LAN worlds: this version has none (its worlds are shared as realms).
            (cx + 4.0, h - 52.0, 150.0, "LAN Relays...".into(), false, LAN),
            (cx - 100.0, h - 28.0, 200.0, crate::lang::get_or("gui.done", "Done"), true, DONE),
        ]
    }

    /// A button: true when the screen closes.
    pub fn click(&mut self, id: u8) -> bool {
        match id {
            DONE => return true,
            CUSTOM => {
                let current = page::current();
                let ours = regions().iter().any(|r| norm(&r.url) == norm(&current));
                *self = Self { custom: true, field: if ours { "wss://".into() } else { current }, focused: true, error: None };
            }
            USE => self.confirm(),
            CANCEL => *self = Self::default(),
            _ => {}
        }
        false
    }
    /// A press beside the buttons: a region's card chooses it. True when it did.
    pub fn press(&mut self, (x, y): (f32, f32), w: f32, h: f32) -> bool {
        if let Some([fx, fy, fw, fh]) = self.field_rect(w, h) {
            self.focused = crate::ui::hovered((x, y), fx, fy, fw, fh);
            return false;
        }
        for (i, region) in regions().iter().enumerate() {
            let [cx, cy, cw, ch] = Self::card(w, i);
            if crate::ui::hovered((x, y), cx, cy, cw, ch) {
                page::choose(&region.url);
                return true;
            }
        }
        false
    }
    /// Use, or Enter: the typed Wisp server is the one in use.
    pub fn confirm(&mut self) {
        if !self.custom {
            return;
        }
        let error = page::choose(self.field.trim());
        if error.is_empty() {
            *self = Self::default();
        } else {
            self.error = Some(error);
        }
    }
    /// Escape: true when the screen closes, false when a page of it did.
    pub fn escape(&mut self) -> bool {
        let closes = !self.custom;
        *self = Self::default();
        closes
    }

    pub fn draw(&self, atlas: &HudAtlas, batch: &mut HudBatch, cursor: (f32, f32)) {
        let (w, h) = (batch.width.ceil(), batch.height.ceil());
        crate::ui::menu_background(batch, atlas, 0.0, 0.0, w, h, false);
        let (cx, cy) = ((w / 2.0).floor(), (h / 2.0).floor());
        let centered = |batch: &mut HudBatch, text: &str, y: f32, color: u32| {
            let tw = HudBatch::text_width(atlas, text);
            batch.text(atlas, text, cx - (tw / 2.0).floor(), y, argb(color), true);
        };
        if self.custom {
            centered(batch, "Custom Wisp", cy - 60.0, 0xFFFF_FFFF);
            centered(batch, "Java servers will connect through this Wisp server.", cy - 44.0, 0xFFA0_A0A0);
            if let Some(error) = &self.error {
                centered(batch, error, cy + 6.0, 0xFFFF_5555);
            }
            return;
        }
        let tw = HudBatch::text_width(atlas, "Regions") + 14.0;
        let x = cx - (tw / 2.0).floor();
        draw_globe(batch, atlas, x, 14.0);
        batch.text(atlas, "Regions", x + 14.0, 15.0, u32::MAX, true);
        let hint = if w < 380.0 {
            "Pick the region closest to you."
        } else {
            "Java servers connect through this region. Pick the one closest to you."
        };
        centered(batch, hint, 31.0, 0xFFA0_A0A0);
        let current = norm(&page::current());
        for (i, region) in regions().iter().enumerate() {
            let [x, y, cw, ch] = Self::card(w, i);
            let selected = norm(&region.url) == current;
            let hover = crate::ui::hovered(cursor, x, y, cw, ch);
            crate::widgets::record(&region.name, [x, y, cw, ch], true);
            crate::widgets::widget_cursor(hover, true);
            let border = match (selected, hover) {
                (true, _) => 0xFF3C_CB7F,
                (_, true) => 0xFFC8_C8D8,
                _ => 0xFF8A_8A9A,
            };
            // The border as four edges: the card itself is see-through.
            for [ex, ey, ew, eh] in [[x, y, cw, 1.0], [x, y + ch - 1.0, cw, 1.0], [x, y + 1.0, 1.0, ch - 2.0], [x + cw - 1.0, y + 1.0, 1.0, ch - 2.0]] {
                batch.fill(atlas, ex, ey, ew, eh, argb(border));
            }
            batch.fill(atlas, x + 1.0, y + 1.0, cw - 2.0, ch - 2.0, argb(0xC030_2838));
            if !selected {
                batch.fill(atlas, x, y, 2.0, ch, argb(0xFF7B_4DFF));
            }
            draw_flag(batch, atlas, x + 11.0, y + 9.0);
            let gray = argb(0xFF9A_9AAA);
            batch.text(atlas, &region.name, x + 33.0, y + 8.0, u32::MAX, true);
            batch.text(atlas, "United States  ·  Wisp", x + 33.0, y + 22.0, gray, true);
            let players = format!("{} players today", if region.players == "-" { "–" } else { &region.players });
            let px = x + cw - 10.0 - HudBatch::text_width(atlas, &players).ceil();
            batch.text(atlas, &players, px, y + 22.0, gray, true);
            batch.fill(atlas, px - 8.0, y + 24.0, 4.0, 4.0, argb(0xFF8A_8AAA));
            if selected {
                let sx = x + cw - 10.0 - HudBatch::text_width(atlas, "Selected").ceil();
                batch.text(atlas, "Selected", sx, y + 8.0, argb(0xFF3C_CB7F), true);
            }
        }
    }
}

/// The Multiplayer screen's chip asked for this screen.
static WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn request() {
    WANTED.store(true, std::sync::atomic::Ordering::Relaxed);
}
pub fn take_request() -> bool {
    WANTED.swap(false, std::sync::atomic::Ordering::Relaxed)
}
