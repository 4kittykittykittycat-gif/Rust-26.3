//! The offline player name, when neither `--name`, `CHROMIUM_PLAYER_NAME` nor a
//! signed-in account gives one. Vanilla's client defaults `--username` to
//! `"Player" + System.currentTimeMillis() % 1000` (net.minecraft.client.main.Main)
//! and the official launcher always passes the account's name, so two players
//! rarely share one. Chromium used plain `Player` for everyone, which is also
//! the LAN host's own profile: every guest got the host's offline UUID and was
//! refused with "You logged in from another location". The generated name is
//! kept in `chromium-player.txt` next to `options.txt` so the same player gets
//! the same offline UUID (and inventory on a friend's world) every time.
use std::{fs, path::Path};

/// The browser's name, read once and changed by the Wardrobe (`set`).
#[cfg(target_family = "wasm")]
static BROWSER_NAME: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub const FILE: &str = "chromium-player.txt";
const KEY: &str = "name:";

/// StringUtil.isValidPlayerName, plus not empty (the login screen sends at least one character).
pub fn is_valid(name: &str) -> bool {
    crate::lan::conn::valid_name(name)
}

/// `Player` and five digits (vanilla's default has three: one shared name in a
/// thousand pairs is too many for a game that keeps it).
pub fn generate(seed: u64) -> String {
    format!("Player{:05}", seed % 100_000)
}

/// The name kept in `dir`, created on first use. A file that can't be written
/// still yields a name for this run.
pub fn load_or_create(dir: &Path) -> String {
    let path = dir.join(FILE);
    if let Some(name) = chromium_core::session_io::read_to_string(&path).ok().and_then(|text| parse(&text)) {
        return name;
    }
    let name = generate(seed());
    if let Err(e) = chromium_core::session_io::write(&path, format!("{KEY}{name}\n")) {
        log::warn!(
            "Chromium: could not keep the player name in {}: {e}",
            path.display()
        );
    }
    name
}

/// The pause menu asks for the local name while drawing. Resolve the browser
/// session file once, before render-time UI paths can race the server Worker.
#[cfg(target_family = "wasm")]
pub fn browser_name(dir: &Path) -> String {
    BROWSER_NAME
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(|| load_or_create(dir))
        .clone()
}

/// The offline name now: what the next world or server join uses.
pub fn current(dir: &Path) -> String {
    #[cfg(target_family = "wasm")]
    {
        browser_name(dir)
    }
    #[cfg(not(target_family = "wasm"))]
    {
        load_or_create(dir)
    }
}

/// The Wardrobe's new name: kept in `dir` and used from the next join on.
pub fn set(dir: &Path, name: &str) -> Result<(), String> {
    if !is_valid(name) {
        return Err(format!("{name} is not a valid player name"));
    }
    chromium_core::session_io::write(dir.join(FILE), format!("{KEY}{name}\n"))
        .map_err(|e| e.to_string())?;
    #[cfg(target_family = "wasm")]
    {
        *BROWSER_NAME.lock().unwrap_or_else(|e| e.into_inner()) = Some(name.to_owned());
    }
    Ok(())
}

fn parse(text: &str) -> Option<String> {
    text.lines()
        .find_map(|line| line.trim_end_matches('\r').strip_prefix(KEY))
        .filter(|name| is_valid(name))
        .map(str::to_owned)
}

fn seed() -> u64 {
    let nanos = chromium_core::resource_io::system_time_now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    // Two players starting the game in the same millisecond still differ.
    let mut x = nanos ^ u64::from(chromium_core::resource_io::process_id()).rotate_left(32);
    x ^= x >> 33;
    x = x.wrapping_mul(0xff51_afd7_ed55_8ccd);
    x ^ (x >> 33)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!(
            "chromium-offline-name-{name}-{}",
            chromium_core::resource_io::process_id()
        ));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn generated_names_are_valid_and_never_the_hosts_profile() {
        for seed in [0, 7, 99_999, 100_000, u64::MAX] {
            let name = generate(seed);
            assert!(is_valid(&name), "{name}");
            // The LAN host's own profile (game/chat.rs PLAYER_NAME).
            assert_ne!(name, "Player");
            assert_eq!(name.len(), 11);
        }
        assert_eq!(generate(42), "Player00042");
    }

    #[test]
    fn the_name_is_kept_and_reused() {
        let d = dir("kept");
        let first = load_or_create(&d);
        assert_eq!(
            chromium_core::session_io::read_to_string(d.join(FILE)).unwrap(),
            format!("name:{first}\n")
        );
        assert_eq!(load_or_create(&d), first);
        // An edited name is used as it is.
        chromium_core::session_io::write(d.join(FILE), "name:Alex_2\r\n").unwrap();
        assert_eq!(load_or_create(&d), "Alex_2");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn invalid_names_are_replaced() {
        for text in [
            "",
            "name:",
            "name:has space",
            "name:ThisNameIsTooLong17",
            "name:été",
        ] {
            let d = dir("invalid");
            chromium_core::session_io::write(d.join(FILE), text).unwrap();
            let name = load_or_create(&d);
            assert!(
                name.starts_with("Player") && is_valid(&name),
                "{text:?} -> {name}"
            );
            assert_eq!(load_or_create(&d), name);
            let _ = fs::remove_dir_all(&d);
        }
    }
}
