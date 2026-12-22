//! Accounts (Edit Profile > Sign in with Microsoft), the same screens as 1.14.4's AccountsScreen.java: use the
//! Eaglercraft Online profile, sign in with Java (microsoft.com/link) or play Offline, and switch between saved
//! accounts. Inside the Eaglercraft Online launcher the account is the one picked on its Accounts page.
use crate::eo_account::{self, page};
use crate::hud::{HudAtlas, HudBatch, argb};

pub const NAME_FIELD: crate::clipboard::FieldId = ("accounts.offline", 0);
pub const NAME_MAX: usize = 16;

pub const PROFILE: u8 = 160;
pub const JAVA: u8 = 161;
pub const OFFLINE: u8 = 162;
pub const DONE: u8 = 163;
pub const LAUNCHER: u8 = 164;
pub const BACK: u8 = 165;
pub const USE_OFFLINE: u8 = 166;
pub const OPEN_LINK: u8 = 167;
pub const COPY_CODE: u8 = 168;
/// Rows: use `USE + i`.
pub const USE: u8 = 170;
const ROWS: usize = 6;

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
    /// What the last choice did, in green over Done.
    note: Option<String>,
}

fn kind_name(kind: &str) -> &'static str {
    match kind {
        "java" => "Java",
        "offline" => "Offline",
        _ => "Eaglercraft Online profile",
    }
}
/// "Playing with your Eaglercraft Online profile", or as whom.
fn playing_as() -> String {
    match eo_account::current() {
        Some(c) if c.kind == "java" || c.kind == "offline" => format!("Playing as {} ({})", c.name, kind_name(&c.kind)),
        _ => "Playing with your Eaglercraft Online profile".into(),
    }
}
/// The sign-in's code and page, once Microsoft gave them.
fn code() -> Option<(String, String)> {
    let state = page::java_state();
    let mut parts = state.split('\t');
    (parts.next() == Some("code")).then(|| {
        let code = parts.next().unwrap_or("").to_owned();
        (code, parts.next().unwrap_or("https://www.microsoft.com/link").to_owned())
    })
}

impl Accounts {
    pub fn open() -> Self {
        Self::default()
    }

    pub fn name_rect(&self, w: f32, h: f32) -> Option<[f32; 4]> {
        (self.page == Page::Offline).then(|| [(w / 2.0).floor() - 100.0, (h / 2.0).floor() - 20.0, 200.0, 20.0])
    }

    pub fn buttons(&self, w: f32, h: f32) -> Vec<(f32, f32, f32, String, bool, u8)> {
        let (cx, cy) = ((w / 2.0).floor(), (h / 2.0).floor());
        let cancel = crate::lang::get_or("gui.cancel", "Cancel");
        let mut out = Vec::new();
        match self.page {
            Page::List => {
                if eo_account::in_launcher() {
                    out.push((cx - 100.0, cy + 4.0, 200.0, "Open Accounts in the launcher".into(), true, LAUNCHER));
                } else {
                    out.push((cx - 100.0, 46.0, 200.0, "Use my Eaglercraft Online profile".into(), true, PROFILE));
                    out.push((cx - 100.0, 70.0, 200.0, "Login with Java".into(), true, JAVA));
                    out.push((cx - 100.0, 94.0, 200.0, "Login with Offline".into(), true, OFFLINE));
                    for (i, (_, kind, name, active)) in eo_account::saved().iter().take(ROWS).enumerate() {
                        let y = 130.0 + i as f32 * 22.0;
                        if y + 20.0 > h - 42.0 {
                            break;
                        }
                        let green = if *active { "§a" } else { "" };
                        out.push((cx - 100.0, y, 200.0, format!("{green}{name} §7({})", kind_name(kind)), true, USE + i as u8));
                    }
                }
                out.push((cx - 100.0, h - 26.0, 200.0, crate::lang::get_or("gui.done", "Done"), true, DONE));
            }
            Page::SignIn => {
                let ready = code().is_some();
                out.push((cx - 100.0, cy + 18.0, 200.0, "Open microsoft.com/link".into(), ready, OPEN_LINK));
                out.push((cx - 100.0, cy + 42.0, 98.0, "Copy code".into(), ready, COPY_CODE));
                out.push((cx + 2.0, cy + 42.0, 98.0, cancel, true, BACK));
            }
            Page::Offline => {
                out.push((cx - 100.0, cy + 10.0, 98.0, "Use".into(), true, USE_OFFLINE));
                out.push((cx + 2.0, cy + 10.0, 98.0, cancel, true, BACK));
            }
        }
        out
    }

    /// A button: true when the screen closes.
    pub fn click(&mut self, id: u8) -> bool {
        self.error = None;
        match id {
            DONE => return true,
            LAUNCHER => eo_account::open_launcher("accounts"),
            PROFILE => {
                page::use_profile();
                self.note = Some("Using your Eaglercraft Online profile name and skin".into());
            }
            JAVA => {
                page::java_start();
                self.page = Page::SignIn;
            }
            OPEN_LINK => page::open_sign_in(),
            COPY_CODE => page::copy_code(),
            OFFLINE => {
                self.page = Page::Offline;
                self.focused = true;
                let dir = chromium_core::resource_io::current_dir().unwrap_or_default();
                self.name = crate::offline_name::current(&dir);
            }
            BACK => {
                self.escape();
            }
            USE_OFFLINE => self.use_offline(),
            id if (USE..USE + ROWS as u8).contains(&id) => {
                if let Some((account, _, name, _)) = eo_account::saved().get((id - USE) as usize) {
                    page::use_account(account);
                    self.note = Some(format!("Playing as {name}"));
                }
            }
            _ => {}
        }
        false
    }
    /// Escape: true when the screen closes, false when a page of it did.
    pub fn escape(&mut self) -> bool {
        if self.page == Page::SignIn {
            page::java_cancel();
        }
        self.focused = false;
        std::mem::take(&mut self.page) == Page::List
    }

    /// Enter on the Offline page.
    pub fn use_offline(&mut self) {
        if self.page != Page::Offline {
            return;
        }
        let name = self.name.trim().to_owned();
        if page::offline(&name).is_empty() {
            self.page = Page::List;
            self.focused = false;
            self.note = Some(format!("Playing offline as {name}"));
        } else {
            self.error = Some("3 to 16 letters, numbers or _".into());
        }
    }

    /// Every frame: a finished Java sign-in goes back to the list.
    pub fn poll(&mut self) {
        if self.page == Page::SignIn
            && let Some(name) = page::java_state().strip_prefix("done\t")
        {
            self.page = Page::List;
            self.note = Some(format!("Signed in as {name} (Java)"));
        }
    }

    pub fn draw(&self, atlas: &HudAtlas, batch: &mut HudBatch) {
        let (w, h) = (batch.width.ceil(), batch.height.ceil());
        crate::ui::menu_background(batch, atlas, 0.0, 0.0, w, h, false);
        let (cx, cy) = ((w / 2.0).floor(), (h / 2.0).floor());
        let centered = |batch: &mut HudBatch, text: &str, y: f32, color: u32| {
            let tw = HudBatch::text_width(atlas, text);
            batch.text(atlas, text, cx - (tw / 2.0).floor(), y, argb(color), true);
        };
        const WHITE: u32 = 0xFFFF_FFFF;
        const GRAY: u32 = 0xFFA0_A0A0;
        const PURPLE: u32 = 0xFFB0_70C0;
        const RED: u32 = 0xFFFF_5555;
        match self.page {
            Page::List => {
                centered(batch, "Accounts", 12.0, WHITE);
                if eo_account::in_launcher() {
                    centered(batch, &playing_as(), cy - 34.0, PURPLE);
                    centered(batch, "§7Your account is chosen on the launcher's Accounts page.", cy - 18.0, WHITE);
                    return;
                }
                centered(batch, &playing_as(), 28.0, PURPLE);
                if !eo_account::saved().is_empty() {
                    centered(batch, "§7Your accounts", 118.0, WHITE);
                }
                let failed = eo_account::current().filter(|c| c.kind == "java" && !c.signed_in && !c.error.is_empty());
                if let Some(c) = failed {
                    centered(batch, &c.error, h - 40.0, RED);
                } else if let Some(note) = &self.note {
                    centered(batch, note, h - 40.0, 0xFF55_FF55);
                }
            }
            Page::SignIn => {
                centered(batch, "Login with Java", cy - 66.0, WHITE);
                let state = page::java_state();
                if let Some((code, _)) = code() {
                    centered(batch, "Go to §fmicrosoft.com/link§7 and enter this code:", cy - 46.0, GRAY);
                    let text = crate::text::Text::literal(&code);
                    let tw = atlas.font.width_text(&text);
                    let half = tw.ceil() + 12.0;
                    batch.fill(atlas, cx - half, cy - 32.0, half * 2.0, 36.0, argb(0xFF7B_4DFF));
                    batch.fill(atlas, cx - half + 1.0, cy - 31.0, half * 2.0 - 2.0, 34.0, argb(0xFF20_2028));
                    crate::ui::text_scaled(batch, atlas, &text, cx - tw.floor(), cy - 22.0, 2.0, u32::MAX);
                    centered(batch, "§8This continues by itself once you've signed in", cy + 68.0, WHITE);
                } else if let Some(error) = state.strip_prefix("error\t") {
                    centered(batch, error, cy - 30.0, RED);
                } else {
                    centered(batch, "Getting a code from Microsoft...", cy - 30.0, GRAY);
                }
            }
            Page::Offline => {
                centered(batch, "Login with Offline", cy - 50.0, WHITE);
                centered(batch, "§7Cracked servers only. Premium servers need Java.", cy - 36.0, WHITE);
                if let Some(error) = &self.error {
                    centered(batch, error, cy + 36.0, RED);
                }
            }
        }
    }
}
