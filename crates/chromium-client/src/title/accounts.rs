//! Accounts (the title screen's button under the Wardrobe), as in the 1.14.4 game: use the Eaglercraft Online
//! profile, sign in with Java (microsoft.com/link) or play Offline, and switch between saved accounts. Opened from
//! the Eaglercraft Online launcher, accounts are the launcher's: this screen says so and opens its page.
use crate::eo_account::{self, page};
use crate::hud::{HudAtlas, HudBatch, rgba};

pub const NAME_FIELD: crate::clipboard::FieldId = ("accounts.offline", 0);
pub const NAME_MAX: usize = 16;

pub const PROFILE: u8 = 160;
pub const JAVA: u8 = 161;
pub const OFFLINE: u8 = 162;
pub const DONE: u8 = 163;
pub const LAUNCHER: u8 = 164;
pub const BACK: u8 = 165;
pub const USE_OFFLINE: u8 = 166;
/// Rows: use `USE + i`, remove `REMOVE + i`.
pub const USE: u8 = 170;
pub const REMOVE: u8 = 185;
const ROWS: usize = 5;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    List,
    /// microsoft.com/link and its code.
    SignIn,
    /// A name for an Offline account.
    Offline,
}

#[derive(Clone, Debug, Default)]
pub struct Accounts {
    page: Page,
    pub name: String,
    pub focused: bool,
    error: Option<String>,
}

impl Accounts {
    pub fn open() -> Self {
        Self::default()
    }

    pub fn name_rect(&self, w: f32) -> Option<[f32; 4]> {
        (self.page == Page::Offline).then(|| [(w / 2.0).floor() - 100.0, 76.0, 200.0, 20.0])
    }

    fn rows_top() -> f32 {
        112.0
    }

    pub fn buttons(&self, w: f32, h: f32) -> Vec<(f32, f32, f32, String, bool, u8)> {
        let cx = (w / 2.0).floor();
        let mut out = Vec::new();
        if eo_account::in_launcher() {
            out.push((cx - 100.0, 76.0, 200.0, "Open Accounts in the launcher".into(), true, LAUNCHER));
            out.push((cx - 100.0, h - 28.0, 200.0, crate::lang::get_or("gui.done", "Done"), true, DONE));
            return out;
        }
        match self.page {
            Page::List => {
                out.push((cx - 154.0, 48.0, 308.0, "Use my Eaglercraft Online profile".into(), true, PROFILE));
                out.push((cx - 154.0, 72.0, 150.0, "Login with Java".into(), true, JAVA));
                out.push((cx + 4.0, 72.0, 150.0, "Login with Offline".into(), true, OFFLINE));
                for (i, (_, _, _, active)) in eo_account::saved().iter().take(ROWS).enumerate() {
                    let y = Self::rows_top() + i as f32 * 24.0;
                    out.push((cx + 62.0, y, 46.0, if *active { "In use".into() } else { "Use".into() }, !active, USE + i as u8));
                    out.push((cx + 112.0, y, 46.0, "Remove".into(), true, REMOVE + i as u8));
                }
                out.push((cx - 100.0, h - 28.0, 200.0, crate::lang::get_or("gui.done", "Done"), true, DONE));
            }
            Page::SignIn => {
                out.push((cx - 100.0, h - 28.0, 200.0, crate::lang::get_or("gui.cancel", "Cancel"), true, BACK));
            }
            Page::Offline => {
                out.push((cx - 100.0, 104.0, 98.0, "Use".into(), crate::title::wardrobe::valid_name(self.name.trim()), USE_OFFLINE));
                out.push((cx + 2.0, 104.0, 98.0, crate::lang::get_or("gui.cancel", "Cancel"), true, BACK));
            }
        }
        out
    }

    /// A button: true when the screen closes.
    pub fn click(&mut self, id: u8) -> bool {
        match id {
            DONE => return true,
            LAUNCHER => {
                eo_account::open_launcher("accounts");
            }
            PROFILE => {
                page::use_profile();
                self.error = None;
            }
            JAVA => {
                page::java_start();
                self.page = Page::SignIn;
                self.error = None;
            }
            OFFLINE => {
                self.page = Page::Offline;
                self.focused = true;
                self.name.clear();
                self.error = None;
            }
            BACK => {
                if self.page == Page::SignIn {
                    page::java_cancel();
                }
                self.page = Page::List;
                self.focused = false;
            }
            USE_OFFLINE => self.use_offline(),
            id if (USE..USE + ROWS as u8).contains(&id) => {
                if let Some((acc, ..)) = eo_account::saved().get((id - USE) as usize) {
                    page::use_account(acc);
                }
            }
            id if (REMOVE..REMOVE + ROWS as u8).contains(&id) => {
                if let Some((acc, ..)) = eo_account::saved().get((id - REMOVE) as usize) {
                    page::remove(acc);
                }
            }
            _ => {}
        }
        false
    }

    /// Enter on the Offline page.
    pub fn use_offline(&mut self) {
        if self.page != Page::Offline {
            return;
        }
        let error = page::offline(self.name.trim());
        if error.is_empty() {
            self.page = Page::List;
            self.focused = false;
            self.error = None;
        } else {
            self.error = Some(error);
        }
    }

    /// Every frame: a finished Java sign-in goes back to the list.
    pub fn poll(&mut self) {
        if self.page == Page::SignIn && page::java_state().starts_with("done") {
            self.page = Page::List;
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
        centered(batch, "Accounts", 15.0, u32::MAX);
        centered(batch, &format!("Current Account: {}", eo_account::label()), 30.0, gray);
        if eo_account::in_launcher() {
            centered(batch, "You're playing from the Eaglercraft Online launcher.", 104.0, u32::MAX);
            centered(batch, "Switch accounts, sign in with Java and change your skin there:", 116.0, gray);
            centered(batch, "they come into the game straight away.", 128.0, gray);
            return;
        }
        let cx = (w / 2.0).floor();
        match self.page {
            Page::List => {
                let saved = eo_account::saved();
                if saved.is_empty() {
                    centered(batch, "No saved accounts yet. Log in with Java or Offline above.", Self::rows_top() + 6.0, gray);
                }
                for (i, (_, kind, name, active)) in saved.iter().take(ROWS).enumerate() {
                    let y = Self::rows_top() + i as f32 * 24.0 + 6.0;
                    let tag = if kind == "java" { "§aJava" } else { "§7Offline" };
                    let mark = if *active { "§e> §f" } else { "§f" };
                    batch.text(atlas, &format!("{mark}{name}  {tag}"), cx - 154.0, y, u32::MAX, true);
                }
                if let Some(c) = eo_account::current()
                    && c.kind == "java"
                    && !c.signed_in
                    && !c.error.is_empty()
                {
                    centered(batch, &format!("§c{}", c.error), h - 42.0, u32::MAX);
                }
            }
            Page::SignIn => {
                let state = page::java_state();
                let mut parts = state.split('\t');
                match parts.next().unwrap_or("") {
                    "code" => {
                        let code = parts.next().unwrap_or("");
                        let url = parts.next().unwrap_or("https://www.microsoft.com/link");
                        centered(batch, "Sign in with Java", 52.0, u32::MAX);
                        centered(batch, &format!("Go to §b{}", url.trim_start_matches("https://").trim_start_matches("www.")), 76.0, u32::MAX);
                        centered(batch, "and enter this code:", 88.0, gray);
                        centered(batch, &format!("§l{code}"), 108.0, rgba(255, 255, 85, 255));
                        centered(batch, "Use the Microsoft account that owns Minecraft: Java Edition.", 132.0, gray);
                        centered(batch, "Waiting for you to sign in...", 152.0, gray);
                    }
                    "error" => {
                        centered(batch, "Sign in with Java", 52.0, u32::MAX);
                        centered(batch, &format!("§c{}", parts.next().unwrap_or("Sign-in failed.")), 88.0, u32::MAX);
                    }
                    _ => centered(batch, "Getting a code from Microsoft...", 88.0, gray),
                }
            }
            Page::Offline => {
                centered(batch, "Login with Offline", 52.0, u32::MAX);
                batch.text(atlas, "Username", cx - 100.0, 65.0, gray, true);
                if let Some(error) = &self.error {
                    centered(batch, &format!("§c{error}"), 132.0, u32::MAX);
                } else {
                    centered(batch, "Offline accounts can join servers that don't check accounts.", 132.0, gray);
                }
            }
        }
    }
}
