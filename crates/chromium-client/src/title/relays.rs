//! Relays (the Multiplayer screen's top-left button, in the browser): the WebSocket
//! relays Java servers are joined through. The list, the choice and whether each relay
//! answers are the page's (web/relay.js); this screen shows and changes them.
use crate::hud::{HudAtlas, HudBatch, rgba};

pub const ADD_FIELD: crate::clipboard::FieldId = ("relays.add", 0);
pub const ADD_MAX: usize = 200;
/// Rows: choose `CHOOSE + i`, remove `REMOVE + i`.
pub const CHOOSE: u8 = 220;
pub const REMOVE: u8 = 235;
pub const ADD: u8 = 250;
pub const CHECK: u8 = 251;
pub const DONE: u8 = 252;
const ROWS: usize = 6;

#[derive(Clone, Debug, Default)]
pub struct Relays {
    pub field: String,
    pub focused: bool,
    error: Option<String>,
}

struct Relay {
    url: String,
    /// `online`, `offline` or `checking`.
    status: String,
    chosen: bool,
}

#[cfg(target_family = "wasm")]
mod page {
    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = globalThis, js_name = chromiumRelayList)]
        pub fn list() -> String;
        #[wasm_bindgen(js_namespace = globalThis, js_name = chromiumRelayChoose)]
        pub fn choose(url: &str);
        #[wasm_bindgen(js_namespace = globalThis, js_name = chromiumRelayAdd)]
        pub fn add(url: &str) -> String;
        #[wasm_bindgen(js_namespace = globalThis, js_name = chromiumRelayRemove)]
        pub fn remove(url: &str);
        #[wasm_bindgen(js_namespace = globalThis, js_name = chromiumRelayRecheck)]
        pub fn recheck();
    }
}
#[cfg(not(target_family = "wasm"))]
mod page {
    pub fn list() -> String {
        String::new()
    }
    pub fn choose(_: &str) {}
    pub fn add(_: &str) -> String {
        "Relays are for the browser".into()
    }
    pub fn remove(_: &str) {}
    pub fn recheck() {}
}

fn relays() -> Vec<Relay> {
    page::list()
        .lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let url = parts.next()?.trim();
            (!url.is_empty()).then(|| Relay {
                url: url.to_owned(),
                status: parts.next().unwrap_or("checking").to_owned(),
                chosen: parts.next() == Some("1"),
            })
        })
        .take(ROWS)
        .collect()
}

/// `wss://relay.example.com` as `relay.example.com`, kept to the button's width.
fn short(url: &str) -> String {
    let host = url.split_once("://").map_or(url, |(_, rest)| rest);
    if host.chars().count() > 34 {
        format!("{}...", host.chars().take(33).collect::<String>())
    } else {
        host.to_owned()
    }
}

impl Relays {
    pub fn open() -> Self {
        page::recheck();
        Self::default()
    }

    fn left(w: f32) -> f32 {
        (w / 2.0).floor() - 180.0
    }
    fn row_y(i: usize) -> f32 {
        36.0 + i as f32 * 24.0
    }
    fn add_y(rows: usize) -> f32 {
        Self::row_y(rows) + 14.0
    }
    pub fn field_rect(&self, w: f32) -> [f32; 4] {
        [Self::left(w), Self::add_y(relays().len()), 296.0, 20.0]
    }

    pub fn buttons(&self, w: f32, h: f32) -> Vec<(f32, f32, f32, String, bool, u8)> {
        let x = Self::left(w);
        let list = relays();
        let mut out = Vec::new();
        for (i, relay) in list.iter().enumerate() {
            let label = if relay.chosen { format!("> {} <", short(&relay.url)) } else { short(&relay.url) };
            out.push((x, Self::row_y(i), 240.0, label, true, CHOOSE + i as u8));
            out.push((x + 300.0, Self::row_y(i), 60.0, "Remove".into(), list.len() > 1, REMOVE + i as u8));
        }
        out.push((x + 300.0, Self::add_y(list.len()), 60.0, "Add".into(), !self.field.trim().is_empty(), ADD));
        out.push(((w / 2.0).floor() - 154.0, h - 28.0, 150.0, "Check Again".into(), true, CHECK));
        out.push(((w / 2.0).floor() + 4.0, h - 28.0, 150.0, crate::lang::get_or("gui.done", "Done"), true, DONE));
        out
    }

    /// A button: true when the screen closes.
    pub fn click(&mut self, id: u8) -> bool {
        let list = relays();
        match id {
            DONE => return true,
            CHECK => page::recheck(),
            ADD => self.add(),
            id if (CHOOSE..CHOOSE + ROWS as u8).contains(&id) => {
                if let Some(relay) = list.get((id - CHOOSE) as usize) {
                    page::choose(&relay.url);
                }
            }
            id if (REMOVE..REMOVE + ROWS as u8).contains(&id) => {
                if let Some(relay) = list.get((id - REMOVE) as usize) {
                    page::remove(&relay.url);
                }
            }
            _ => {}
        }
        false
    }

    /// Add: the typed relay joins the list and is chosen.
    pub fn add(&mut self) {
        let url = self.field.trim().to_owned();
        if url.is_empty() {
            return;
        }
        let error = page::add(&url);
        if error.is_empty() {
            self.field.clear();
            self.error = None;
        } else {
            self.error = Some(error);
        }
    }

    pub fn draw(&self, atlas: &HudAtlas, batch: &mut HudBatch) {
        let (w, h) = (batch.width.ceil(), batch.height.ceil());
        crate::ui::menu_background(batch, atlas, 0.0, 0.0, w, h, false);
        let centered = |batch: &mut HudBatch, text: &str, y: f32, color: u32| {
            let tw = HudBatch::text_width(atlas, text);
            batch.text(atlas, text, ((w - tw) / 2.0).floor(), y, color, true);
        };
        centered(batch, "Relays", 15.0, u32::MAX);
        let x = Self::left(w);
        let list = relays();
        for (i, relay) in list.iter().enumerate() {
            let (text, color) = match relay.status.as_str() {
                "online" => ("Online", rgba(85, 255, 85, 255)),
                "offline" => ("Offline", rgba(255, 85, 85, 255)),
                _ => ("Checking", rgba(160, 160, 160, 255)),
            };
            batch.text(atlas, text, x + 246.0, Self::row_y(i) + 6.0, color, true);
        }
        let add_y = Self::add_y(list.len());
        batch.text(atlas, "Add a relay (wss://...)", x, add_y - 11.0, rgba(160, 160, 160, 255), true);
        if let Some(error) = &self.error {
            batch.text(atlas, error, x, add_y + 24.0, rgba(255, 85, 85, 255), true);
        }
        centered(
            batch,
            "Servers are joined through the chosen relay",
            h - 42.0,
            rgba(128, 128, 128, 255),
        );
    }
}

/// The Multiplayer screen's Relays button asked for this screen.
static WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn request() {
    WANTED.store(true, std::sync::atomic::Ordering::Relaxed);
}
pub fn take_request() -> bool {
    WANTED.swap(false, std::sync::atomic::Ordering::Relaxed)
}
