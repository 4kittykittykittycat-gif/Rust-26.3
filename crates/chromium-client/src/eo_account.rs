//! Eaglercraft Online accounts, as in the 1.14.4 game: the account the game plays as comes from the page
//! (web/eo-accounts.js). Opened from the Eaglercraft Online launcher, that is the launcher's account in use and its
//! Wardrobe outfit; on its own, a Java (microsoft.com/link) or Offline account kept in this browser.
//! Each change is applied here: the name the game plays under, the signed-in Java session online-mode servers
//! need (`auth`), and the skin and cape (written into the Wardrobe's library and chosen, so `skins::offline_skin`
//! and `offline_cape` draw them).
use crate::skins::{self, CAPE_LIBRARY, SKIN_LIBRARY, SkinChoice};
use std::sync::Mutex;

#[cfg(target_family = "wasm")]
pub(crate) mod page {
    #[wasm_bindgen::prelude::wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoInLauncher)]
        pub fn in_launcher() -> bool;
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoRealmHostOpen)]
        pub fn realm_host_open();
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoRealmHostClose)]
        pub fn realm_host_close();
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoOpenLauncher)]
        pub fn open_launcher(page: &str);
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoAccountRev)]
        pub fn rev() -> String;
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoAccountCurrent)]
        pub fn current() -> String;
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoAccountSkin)]
        pub fn skin() -> Option<Vec<u8>>;
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoAccountCape)]
        pub fn cape() -> Option<Vec<u8>>;
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoAccountsList)]
        pub fn list() -> String;
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoAccountUse)]
        pub fn use_account(id: &str);
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoAccountUseProfile)]
        pub fn use_profile();
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoAccountRemove)]
        pub fn remove(id: &str);
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoAccountOffline)]
        pub fn offline(name: &str) -> String;
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoJavaStart)]
        pub fn java_start();
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoJavaCancel)]
        pub fn java_cancel();
        #[wasm_bindgen(js_namespace = globalThis, js_name = eoJavaState)]
        pub fn java_state() -> String;
    }
}
#[cfg(not(target_family = "wasm"))]
pub(crate) mod page {
    pub fn realm_host_open() {}
    pub fn realm_host_close() {}
    pub fn in_launcher() -> bool {
        false
    }
    pub fn open_launcher(_: &str) {}
    pub fn rev() -> String {
        String::new()
    }
    pub fn current() -> String {
        String::new()
    }
    pub fn skin() -> Option<Vec<u8>> {
        None
    }
    pub fn cape() -> Option<Vec<u8>> {
        None
    }
    pub fn list() -> String {
        String::new()
    }
    pub fn use_account(_: &str) {}
    pub fn use_profile() {}
    pub fn remove(_: &str) {}
    pub fn offline(_: &str) -> String {
        "Accounts are for the browser".into()
    }
    pub fn java_start() {}
    pub fn java_cancel() {}
    pub fn java_state() -> String {
        "idle".into()
    }
}

/// The account the game plays as, as last applied.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Current {
    /// `default` (the Eaglercraft Online profile), `offline` or `java`.
    pub kind: String,
    pub name: String,
    /// A Java account with a live Minecraft session (online-mode servers let it in).
    pub signed_in: bool,
    /// Why a saved Java account has no session (shown on the Accounts screen).
    pub error: String,
}

static LAST_REV: Mutex<String> = Mutex::new(String::new());
static CURRENT: Mutex<Option<Current>> = Mutex::new(None);

/// The account in use, once the page has said.
pub fn current() -> Option<Current> {
    CURRENT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The game runs inside the Eaglercraft Online launcher: accounts and the Wardrobe are the launcher's.
pub fn in_launcher() -> bool {
    page::in_launcher()
}

/// The pause menu's Realms: the page's realm panel (realms.js), over the game.
pub fn open_realm_host() {
    page::realm_host_open();
}

/// Leaving the world closes its realm.
pub fn close_realm_host() {
    page::realm_host_close();
}

/// The launcher's own page (`wardrobe` or `accounts`), over the game.
pub fn open_launcher(page: &str) {
    page::open_launcher(page);
}

/// "Current Account: ..." as the title screen and the Accounts screen show it.
pub fn label() -> String {
    match current() {
        Some(c) if c.kind == "java" => format!("{} (Java)", c.name),
        Some(c) if c.kind == "offline" => format!("{} (Offline)", c.name),
        Some(c) if !c.name.is_empty() => format!("{} (Eaglercraft Online)", c.name),
        _ => {
            let dir = chromium_core::resource_io::current_dir().unwrap_or_default();
            format!("{} (Eaglercraft Online)", crate::offline_name::current(&dir))
        }
    }
}

/// Every frame on the title screen: a change on the page is applied once.
pub fn poll() {
    let rev = page::rev();
    if rev.is_empty() {
        return;
    }
    {
        let mut last = LAST_REV.lock().unwrap_or_else(|e| e.into_inner());
        if *last == rev {
            return;
        }
        *last = rev;
    }
    apply();
}

fn apply() {
    let text = page::current();
    let mut parts = text.split('\t');
    let mut next = || parts.next().unwrap_or("").to_owned();
    let (kind, name, uuid, token, slim, error) = (next(), next(), next(), next(), next() == "1", next());
    let dir = chromium_core::resource_io::current_dir().unwrap_or_default();
    let valid = crate::title::wardrobe::valid_name(&name);

    // The session online-mode servers check; any other account plays offline under its name.
    let session = (kind == "java" && valid && !token.is_empty())
        .then(|| crate::auth::parse_uuid(&uuid))
        .flatten();
    match session {
        Some(id) => crate::auth::set_current(crate::auth::AuthSession::new(&name, id, &token)),
        None => crate::auth::clear_current(),
    }
    if valid {
        if let Err(e) = crate::offline_name::set(&dir, &name) {
            log::warn!("Eaglercraft Online: could not keep the name {name}: {e}");
        }
    }

    // The skin and cape: the launcher's Wardrobe outfit, or a Java account's own skin.
    let mut changed = false;
    let skin = page::skin().filter(|b| !b.is_empty());
    if skin.is_none()
        && matches!(SkinChoice::read(), SkinChoice::Custom { ref file, .. } if file == "eo-account.png")
    {
        // The account that wore that skin is gone: back to the profile's own choice (the default).
        changed |= SkinChoice::Auto.write().is_ok();
    }
    if let Some(png) = skin {
        match keep(&dir, SKIN_LIBRARY, "eo-account.png", &png) {
            Ok(()) => {
                let choice = SkinChoice::Custom { file: "eo-account.png".into(), slim };
                changed |= choice.write().is_ok();
            }
            Err(e) => log::warn!("Eaglercraft Online: account skin not used: {e}"),
        }
    }
    // an Offline account chosen in the game keeps the cape picked in Edit Profile
    if (in_launcher() && kind != "offline") || kind == "java" {
        // The launcher's Wardrobe decides the cape (none is a choice too); a Java account wears none here.
        let cape = match page::cape().filter(|b| !b.is_empty()) {
            Some(png) => match keep(&dir, CAPE_LIBRARY, "eo-account-cape.png", &png) {
                Ok(()) => "eo-account-cape.png".to_owned(),
                Err(e) => {
                    log::warn!("Eaglercraft Online: account cape not used: {e}");
                    "none".to_owned()
                }
            },
            None => "none".to_owned(),
        };
        changed |= chromium_core::session_io::write(dir.join(skins::OFFLINE_CAPE_CHOICE_FILE), format!("{cape}\n")).is_ok();
    }
    if changed {
        skins::reload_offline();
    }
    log::info!("Eaglercraft Online: playing as {name} ({kind}{})", if session.is_some() { ", signed in" } else { "" });
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(Current { kind, name, signed_in: session.is_some(), error });
}

/// A picture checked the way the Wardrobe checks one, then kept in its library under `file`.
fn keep(dir: &std::path::Path, folder: &str, file: &str, png: &[u8]) -> Result<(), String> {
    let (w, h, rgba) = crate::hud::decode_bytes(png).map_err(|_| "not a PNG picture".to_owned())?;
    let fine = if folder == CAPE_LIBRARY {
        skins::process_cape(w, h, &rgba).is_some()
    } else {
        skins::process_legacy_skin(w, h, &rgba).is_some()
    };
    if !fine {
        return Err(format!("a {w}x{h} picture"));
    }
    chromium_core::session_io::create_dir_all(dir.join(folder)).map_err(|e| e.to_string())?;
    chromium_core::session_io::write(dir.join(folder).join(file), png).map_err(|e| e.to_string())
}

/// Saved accounts on this browser: id, kind, name, in use.
pub fn saved() -> Vec<(String, String, String, bool)> {
    page::list()
        .lines()
        .filter_map(|line| {
            let mut p = line.split('\t');
            let id = p.next()?.to_owned();
            let kind = p.next()?.to_owned();
            let name = p.next()?.to_owned();
            let active = p.next() == Some("1");
            (!id.is_empty()).then_some((id, kind, name, active))
        })
        .collect()
}
