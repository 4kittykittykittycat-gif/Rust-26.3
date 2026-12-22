//! Realms Secure Mode and bans, as in the 1.14.4 game (RealmGuard.java), inside the world's own server.
//! Guests must /register once and /login every time they join; only salted, stretched hashes are kept, in the
//! world's save, so accounts survive closing and reopening the realm. Login commands are taken here
//! (`lan/hub/realm.rs`) before chat, commands or any log see them. The host plays through memory in this
//! browser: it never logs in, and nobody else can use its name.
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// In the world's folder: `{"accounts": {name: "salt:hash"}, "banned": [name]}`.
const FILE: &str = "eaglercraftonline_realm_accounts.json";
const ITERATIONS: u32 = 20_000;
pub const LOGIN_TICKS: u32 = 90 * 20;
pub const MAX_TRIES: u32 = 3;

/// A guest who hasn't logged in yet: held where they joined.
#[derive(Clone, Copy, Debug)]
pub struct Waiting {
    pub position: [f64; 3],
    pub ticks: u32,
    pub tries: u32,
    pub last_hold: u32,
}

#[derive(Default)]
pub struct State {
    pub open: bool,
    pub secure: bool,
    file: Option<PathBuf>,
    /// The host's name; nobody from outside may use it.
    host: String,
    accounts: BTreeMap<String, String>,
    pub banned: BTreeSet<String>,
    pub waiting: HashMap<u32, Waiting>,
    pub authed: BTreeSet<u32>,
    /// Names in the realm besides the host, for the Players & Bans screen.
    pub guests: Vec<String>,
    /// The Players & Bans screen's presses, run by the server: `kick <name>` ...
    pub commands: VecDeque<String>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// The page's main thread uses this too: never parked (Atomics.wait), only spun.
fn lock() -> MutexGuard<'static, Option<State>> {
    loop {
        match STATE.try_lock() {
            Ok(guard) => return guard,
            Err(std::sync::TryLockError::Poisoned(error)) => return error.into_inner(),
            Err(std::sync::TryLockError::WouldBlock) => std::hint::spin_loop(),
        }
    }
}
pub fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    f(lock().get_or_insert_with(State::default))
}

/// The world opens as a realm; called before any guest can arrive.
pub fn open(world: &Path, secure: bool, host: &str) {
    let file = world.join(FILE);
    let saved: serde_json::Value = chromium_core::session_io::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let accounts = saved["accounts"]
        .as_object()
        .map(|o| o.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect())
        .unwrap_or_default();
    let banned = saved["banned"]
        .as_array()
        .map(|l| l.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    with(|s| {
        *s = State {
            open: true,
            secure,
            file: Some(file),
            host: host.to_ascii_lowercase(),
            accounts,
            banned,
            ..State::default()
        };
    });
}

/// The realm closed (its guests are sent away with it).
pub fn close() {
    with(|s| *s = State::default());
}

impl State {
    pub fn save(&self) {
        let Some(file) = &self.file else { return };
        let json = serde_json::json!({"accounts": self.accounts, "banned": self.banned});
        if let Err(e) = chromium_core::session_io::write(file, json.to_string()) {
            log::warn!("Eaglercraft Online: could not save the realm's accounts: {e}");
        }
    }
    pub fn registered(&self, name: &str) -> bool {
        self.accounts.contains_key(&name.to_ascii_lowercase())
    }
    pub fn account(&self, name: &str) -> Option<String> {
        self.accounts.get(&name.to_ascii_lowercase()).cloned()
    }
    pub fn set_account(&mut self, name: &str, hash: String) {
        self.accounts.insert(name.to_ascii_lowercase(), hash);
        self.save();
    }
    pub fn reset(&mut self, name: &str) -> bool {
        let had = self.accounts.remove(&name.to_ascii_lowercase()).is_some();
        if had {
            self.save();
        }
        had
    }
}

/// A guest who still has to log in: nothing may hurt them.
pub fn waiting(conn: u32) -> bool {
    with(|s| s.waiting.contains_key(&conn))
}

/// A guest's login: a name that can't take over the host's player (`maz_35` becomes `maz_35_2`), or why they
/// can't join.
pub fn admit(name: &str) -> Result<String, String> {
    with(|s| {
        if !s.open {
            return Ok(name.to_owned());
        }
        if s.banned.contains(&name.to_ascii_lowercase()) {
            return Err("You're banned from this realm.".into());
        }
        if name.eq_ignore_ascii_case(&s.host) {
            let short: String = name.chars().take(14).collect();
            return Ok(format!("{short}_2"));
        }
        Ok(name.to_owned())
    })
}

pub fn check_password(password: &str, name: &str) -> Option<&'static str> {
    match password.chars().count() {
        0..5 => Some("Use at least 5 characters."),
        65.. => Some("That password is too long (64 characters max)."),
        _ if password.eq_ignore_ascii_case(name) => Some("Don't use your name as your password."),
        _ => None,
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn stretch(password: &str, salt: &[u8]) -> String {
    let mut h = Sha256::new().chain_update(salt).chain_update(password.as_bytes()).finalize();
    for _ in 0..ITERATIONS {
        h = Sha256::new().chain_update(h).chain_update(salt).finalize();
    }
    format!("{}:{}", hex(salt), hex(&h))
}

/// A new account's `salt:hash`.
pub fn hash(password: &str) -> String {
    use std::hash::{BuildHasher, Hasher};
    // 128 random bits from the standard library's OS-seeded hasher keys, and the clock.
    let mut salt = Vec::with_capacity(16);
    for i in 0..2u64 {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u64(i);
        h.write_u128(
            chromium_core::resource_io::system_time_now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos()),
        );
        salt.extend(h.finish().to_be_bytes());
    }
    stretch(password, &salt)
}

pub fn matches(password: &str, stored: &str) -> bool {
    let salt: Option<Vec<u8>> = stored.split_once(':').and_then(|(s, _)| {
        (0..s.len() / 2).map(|i| u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()).collect()
    });
    let Some(salt) = salt.filter(|s| !s.is_empty()) else {
        return false;
    };
    let test = stretch(password, &salt);
    test.len() == stored.len() && test.bytes().zip(stored.bytes()).fold(0, |d, (a, b)| d | (a ^ b)) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passwords_match_only_their_own_hash() {
        let stored = hash("hunter22");
        assert!(matches("hunter22", &stored));
        assert!(!matches("hunter23", &stored));
        assert!(!matches("hunter22", "nonsense"));
        assert_ne!(stored, hash("hunter22"), "salted");
        assert!(check_password("abcd", "bob").is_some());
        assert!(check_password("BobBob", "bobbob").is_some());
        assert!(check_password("longenough", "bob").is_none());
    }

    /// One test for the shared state, so tests running side by side don't take turns with it.
    #[test]
    fn the_hosts_name_and_banned_names_stay_out_and_accounts_are_kept() {
        let dir = std::env::temp_dir().join(format!("eo-realm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        open(&dir, true, "Maz_35");
        assert_eq!(admit("MAZ_35").as_deref(), Ok("MAZ_35_2"));
        assert_eq!(admit("friend1").as_deref(), Ok("friend1"));
        with(|s| {
            s.banned.insert("griefer".into());
            s.set_account("Friend1", "aa:bb".into());
        });
        assert!(admit("Griefer").is_err());
        close();
        assert_eq!(admit("griefer").as_deref(), Ok("griefer"));
        open(&dir, true, "Maz_35");
        assert!(admit("griefer").is_err(), "bans are kept with the world");
        assert!(with(|s| s.registered("FRIEND1") && s.reset("friend1") && !s.registered("friend1")));
        close();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
