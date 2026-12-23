//! Realms in the game: the pause menu's Realms screen (`realm_host`), opening the world to the realm's guests and
//! closing it, and the Chromium tag's once-a-second question to the page.
use super::{Game, Screen, lan::LanSettings};
use chromium_client::{chromium_tag, hud::HudBatch, realm_guard, realm_host};

impl Game<'_> {
    pub(super) fn draw_realm_screen(&mut self, batch: &mut HudBatch) {
        realm_host::draw(batch, &self.gui.atlas, self.cursor);
    }
    pub(super) fn realm_screen_click(&mut self) {
        let (w, h) = self.gui_size();
        let (pressed, closes) = realm_host::click(w, h, self.cursor);
        if pressed {
            self.audio.play_button_click();
        }
        if closes {
            self.screen = Screen::Paused;
        }
    }
    pub(super) fn realm_screen_back(&mut self) {
        if realm_host::back() {
            self.screen = Screen::Paused;
        }
    }

    /// The page opens a realm: guests may come (over its pipes) once the guard knows the world's accounts,
    /// bans and host.
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(super) fn realm_publish(&mut self, secure: bool) {
        let host = self.tag_name();
        let settings = LanSettings { port: 25565, guest_commands: false, force_game_mode: false };
        if let Some(server) = &self.integrated {
            // The answer may come later (the page's thread never waits); the server opens all the same.
            let _ = server.call(move |g| {
                realm_guard::open(&g.world_root, secure, &host);
                if let Err(e) = g.publish(settings) {
                    log::warn!("Eaglercraft Online: could not open the realm's world: {e}");
                }
            });
        }
    }
    #[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
    pub(super) fn realm_unpublish(&mut self) {
        if let Some(server) = &self.integrated {
            let _ = server.call(|g| {
                g.unpublish();
                realm_guard::close();
            });
        }
    }

    /// The name this game plays under.
    fn tag_name(&self) -> String {
        match self.remote.as_ref() {
            Some(r) if !r.profile_name.is_empty() => r.profile_name.clone(),
            _ => self.options.player_name(),
        }
    }
    /// A chat line with the logo in front when who sent it plays on Chromium Client.
    pub(super) fn with_chromium_logo(&self, line: chromium_client::text::Text) -> chromium_client::text::Text {
        if !chromium_tag::any() {
            return line;
        }
        let players: std::collections::HashSet<String> = self
            .remote
            .iter()
            .flat_map(|r| r.tab_players.values())
            .map(|p| p.name.to_ascii_lowercase())
            .collect();
        chromium_tag::chat(line, &|name| players.contains(&name.to_ascii_lowercase()))
    }
    /// Once a second: who else on this server plays on Chromium Client.
    pub(super) fn tick_chromium_tag(&mut self) {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let now = self.started.elapsed().as_secs();
        if now < NEXT.load(std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        NEXT.store(now + 1, std::sync::atomic::Ordering::Relaxed);
        let server = if self.title.is_some() {
            String::new()
        } else if self.external_server() {
            self.remote.as_ref().map(|r| r.session.address.clone()).unwrap_or_default()
        } else {
            realm_host::address()
        };
        chromium_tag::tick(&server, &self.tag_name());
    }
}
