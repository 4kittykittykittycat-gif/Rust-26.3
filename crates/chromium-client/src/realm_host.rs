//! Realms in the pause menu, the same screens as 1.14.4's RealmHostScreen.java and RealmPlayersScreen.java: open
//! this world as a Private (code) or Public (listed) realm, then its code, its players and its bans. The page
//! (web/realms.js) carries the players between the Realms hub and the world; logins and bans are the world's
//! server's (`realm_guard`).
use crate::hud::{HudAtlas, HudBatch, argb};
use crate::realm_guard as guard;
use crate::text::Text;
use crate::ui;
use std::sync::{Mutex, MutexGuard, PoisonError};

#[cfg(target_family = "wasm")]
mod page {
    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoRealmStart)]
        pub fn start(public: bool, secure: bool);
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoRealmHostClose)]
        pub fn close();
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoRealmState)]
        pub fn state() -> String;
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoCopy)]
        pub fn copy(text: &str);
    }
}
#[cfg(not(target_family = "wasm"))]
mod page {
    pub fn start(_: bool, _: bool) {}
    pub fn close() {}
    pub fn state() -> String {
        String::new()
    }
    pub fn copy(_: &str) {}
}

/// The realm as the page has it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Realm {
    pub hosting: bool,
    /// Lower case; empty until the hub answers.
    pub code: String,
    pub players: u32,
    pub public: bool,
    pub secure: bool,
    pub error: String,
}
pub fn realm() -> Realm {
    let state = page::state();
    let p: Vec<&str> = state.split('\t').collect();
    let at = |i: usize| p.get(i).copied().unwrap_or("");
    Realm {
        hosting: matches!(at(0), "opening" | "open"),
        code: at(1).to_owned(),
        players: at(2).parse().unwrap_or(1).max(1),
        public: at(3) == "1",
        secure: at(4) == "1",
        error: at(5).to_owned(),
    }
}
/// Leaving the world closes its realm.
pub fn close() {
    page::close();
}
/// The address players of this realm are on, for the Chromium tag.
pub fn address() -> String {
    let code = realm().code;
    if code.is_empty() { code } else { format!("{code}.{}", crate::title::realms::DOMAIN) }
}

struct State {
    players_page: bool,
    /// The Secure Mode choice: on unless the host turns it off.
    secure: bool,
    /// When a realm was closed here.
    closed: Option<web_time::Instant>,
}
static STATE: Mutex<State> = Mutex::new(State { players_page: false, secure: true, closed: None });

/// Private and Public sit where "Close Realm" was: the second press of a double click must not open a new realm.
fn just_closed() -> bool {
    state().closed.is_some_and(|at| at.elapsed().as_millis() < 750)
}

/// Where Done goes: as in the game's menus, but never over the lowest button ("Players & Bans"), which is where the
/// game's place would be on a big screen with a small GUI.
fn done_y(h: f32) -> f32 {
    ((h / 4.0).floor() + 144.0).max((h / 2.0).floor() + 74.0).min(h - 26.0)
}
fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Action {
    Secure,
    Private,
    Public,
    Copy,
    Close,
    Players,
    Done,
    Command(String),
}
type Button = (f32, f32, f32, String, Action);
const ROWS: usize = 5;
const BAN_ROWS: usize = 4;
const TOP: f32 = 52.0;

/// How many guests and bans fit: 5 and 4, fewer in a small window so nothing meets Done.
fn fits(h: f32, guests: usize) -> (usize, usize) {
    let space = ((h - 32.0 - TOP - 26.0) / 22.0).floor().max(2.0) as usize;
    let rows = ROWS.min(space.saturating_sub(1)).max(1);
    let shown = guests.min(rows).max(1);
    (rows, BAN_ROWS.min(space - shown.min(space - 1)))
}
fn bans_top(shown: usize) -> f32 {
    TOP + shown.max(1) as f32 * 22.0 + 26.0
}

fn layout(w: f32, h: f32) -> Vec<Button> {
    let (cx, cy) = ((w / 2.0).floor(), (h / 2.0).floor());
    let done = crate::lang::get_or("gui.done", "Done");
    let mut out: Vec<Button> = Vec::new();
    if state().players_page {
        let (guests, bans) = guard::with(|s| (s.guests.clone(), s.banned.iter().cloned().collect::<Vec<_>>()));
        let (rows, ban_rows) = fits(h, guests.len());
        for (k, name) in guests.iter().take(rows).enumerate() {
            let y = TOP + k as f32 * 22.0;
            out.push((cx + 2.0, y, 44.0, "Kick".into(), Action::Command(format!("kick {name}"))));
            out.push((cx + 48.0, y, 44.0, "§cBan".into(), Action::Command(format!("ban {name}"))));
            out.push((cx + 94.0, y, 64.0, "Reset login".into(), Action::Command(format!("reset {name}"))));
        }
        let top = bans_top(guests.len().min(rows));
        for (k, name) in bans.iter().take(ban_rows).enumerate() {
            out.push((cx + 48.0, top + k as f32 * 22.0, 110.0, "Unban".into(), Action::Command(format!("unban {name}"))));
        }
        out.push((cx - 100.0, h - 28.0, 200.0, done, Action::Done));
        return out;
    }
    if realm().hosting {
        out.push((cx - 100.0, cy + 24.0, 98.0, "Copy Code".into(), Action::Copy));
        out.push((cx + 2.0, cy + 24.0, 98.0, "Close Realm".into(), Action::Close));
        out.push((cx - 100.0, cy + 48.0, 200.0, "Players & Bans".into(), Action::Players));
    } else {
        let secure = if state().secure { "§aON" } else { "§cOFF" };
        out.push((cx - 100.0, cy - 30.0, 200.0, format!("Secure Mode: {secure}"), Action::Secure));
        out.push((cx - 100.0, cy + 14.0, 98.0, "Private".into(), Action::Private));
        out.push((cx + 2.0, cy + 14.0, 98.0, "Public".into(), Action::Public));
    }
    out.push((cx - 100.0, done_y(h), 200.0, done, Action::Done));
    out
}

pub fn open() {
    state().players_page = false;
}
/// Escape or Done: true when the screen closes, false when Players & Bans went back to the realm.
pub fn back() -> bool {
    !std::mem::take(&mut state().players_page)
}

/// A press: whether a button took it, and whether the screen closes.
pub fn click(w: f32, h: f32, cursor: (f32, f32)) -> (bool, bool) {
    let hit = layout(w, h).into_iter().find(|b| ui::hovered(cursor, b.0, b.1, b.2, 20.0));
    let Some((.., action)) = hit else { return (false, false) };
    let secure = state().secure;
    match action {
        Action::Secure => state().secure = !secure,
        Action::Private | Action::Public if just_closed() => {}
        Action::Private => page::start(false, secure),
        Action::Public => page::start(true, secure),
        Action::Copy => page::copy(&address()),
        Action::Close => {
            page::close();
            state().closed = Some(web_time::Instant::now());
        }
        Action::Players => state().players_page = true,
        Action::Command(command) => guard::with(|s| s.commands.push_back(command)),
        Action::Done => return (true, back()),
    }
    (true, false)
}

pub fn draw(batch: &mut HudBatch, atlas: &HudAtlas, cursor: (f32, f32)) {
    let (w, h) = (batch.width, batch.height);
    ui::menu_background(batch, atlas, 0.0, 0.0, w, h, true);
    let (cx, cy) = ((w / 2.0).floor(), (h / 2.0).floor());
    let centered = |batch: &mut HudBatch, text: &str, y: f32| {
        let tw = HudBatch::text_width(atlas, text);
        batch.text(atlas, text, cx - (tw / 2.0).floor(), y, u32::MAX, true);
    };
    if state().players_page {
        draw_players(batch, atlas, cx, h, centered);
    } else {
        centered(batch, "Realms", 20.0);
        let r = realm();
        if r.hosting {
            centered(batch, if r.secure { "§aSecure Mode on §7– players must /register or /login" } else { "§eSecure Mode off" }, cy - 66.0);
            centered(batch, if r.public { "§aPublic realm §7– anyone can find it in Realms" } else { "§ePrivate realm §7– only people with the code can join" }, cy - 52.0);
            if r.code.is_empty() {
                centered(batch, "§7Opening...", cy - 22.0);
            } else {
                let code = Text::literal(&r.code);
                let cw = atlas.font.width_text(&code);
                ui::text_scaled(batch, atlas, &code, cx - (cw * 1.5).floor(), cy - 30.0, 3.0, u32::MAX);
            }
            let address = if r.code.is_empty() { "...".into() } else { address() };
            centered(batch, &format!("§7Players: §f{}§7   Any version can join, Java too: §f{address}", r.players), cy + 4.0);
        } else {
            centered(batch, "Let friends on any version join this world", cy - 70.0);
            centered(batch, "§7Private: share a code.   Public: listed in everyone's Realms.", cy - 56.0);
            centered(
                batch,
                if state().secure {
                    "§7Players /register once, then /login each time. Accounts stay with this world."
                } else {
                    "§eAnyone can join as any name. Turn Secure Mode on for public realms."
                },
                cy - 6.0,
            );
            if !r.error.is_empty() {
                centered(batch, &format!("§c{}", r.error), cy + 42.0);
            }
        }
    }
    for (x, y, bw, label, _) in layout(w, h) {
        ui::button(batch, atlas, x, y, bw, 20.0, &Text::legacy(&label), true, ui::hovered(cursor, x, y, bw, 20.0));
    }
}

fn draw_players(batch: &mut HudBatch, atlas: &HudAtlas, cx: f32, h: f32, centered: impl Fn(&mut HudBatch, &str, f32)) {
    let (guests, bans) = guard::with(|s| (s.guests.clone(), s.banned.iter().cloned().collect::<Vec<_>>()));
    let (rows, ban_rows) = fits(h, guests.len());
    let left = cx - 158.0;
    let white = argb(0xFFFF_FFFF);
    centered(batch, "Players & Bans", 16.0);
    centered(batch, "§7Reset login lets a guest who forgot their password /register again.", 28.0);
    batch.text(atlas, "§lIn your realm", left, TOP - 12.0, white, true);
    if guests.is_empty() {
        batch.text(atlas, "§7Nobody has joined yet.", left, TOP + 6.0, white, true);
    }
    for (k, name) in guests.iter().take(rows).enumerate() {
        batch.text(atlas, name, left, TOP + k as f32 * 22.0 + 6.0, white, true);
    }
    let shown = guests.len().min(rows);
    if guests.len() > rows {
        let more = format!("§8+{} more: /realm kick|ban|reset <name>", guests.len() - rows);
        batch.text(atlas, &more, left, TOP + rows as f32 * 22.0 + 1.0, white, true);
    }
    let top = bans_top(shown);
    batch.text(atlas, "§lBanned", left, top - 12.0, white, true);
    if bans.is_empty() {
        batch.text(atlas, "§7Nobody is banned.", left, top + 6.0, white, true);
    }
    for (k, name) in bans.iter().take(ban_rows).enumerate() {
        batch.text(atlas, &format!("§c{name}"), left, top + k as f32 * 22.0 + 6.0, white, true);
    }
    if bans.len() > ban_rows {
        let more = format!("§8+{} more: /realm unban <name>", bans.len() - ban_rows);
        batch.text(atlas, &more, left + 50.0, top - 12.0, white, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn done_is_under_the_other_buttons_at_every_size() {
        for h in [240.0, 256.0, 270.0, 300.0, 360.0, 480.0, 540.0, 720.0, 1080.0, 1440.0] {
            let lowest = (h / 2.0_f32).floor() + 48.0 + 20.0;
            assert!(done_y(h) >= lowest, "height {h}: Done at {} over a button ending at {lowest}", done_y(h));
            assert!(done_y(h) + 20.0 <= h, "height {h}: Done runs off the screen");
        }
    }
}
