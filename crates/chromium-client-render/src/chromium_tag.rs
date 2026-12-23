//! Chromium tag, as in the 1.14.4 game (ChromiumTag.java): the Chromium logo in front of the names of people who
//! play on Chromium Client, in the tab list, in chat and over heads. Red logo: owner, pink: media, gray: everyone
//! else. Who is on this server comes from the page (web/tag.js, `eoTag`). The logo is an inline picture in the
//! text, so it keeps its own colours whatever the name's are.
use crate::text::{ClickEvent, InlineObject, Span, Style, Text};
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tag {
    Owner,
    Media,
    Player,
}
impl Tag {
    fn sprite(self) -> &'static str {
        match self {
            Self::Owner => "chromium/tag_owner",
            Self::Media => "chromium/tag_media",
            Self::Player => "chromium/tag_player",
        }
    }
}

/// The three logos for the GUI atlas, from one 24x8 picture.
pub fn sprites() -> Vec<(String, u32, u32, Vec<u8>)> {
    let Ok((24, 8, rgba)) = crate::hud::decode_bytes(include_bytes!("chromium_logo.png")) else {
        return Vec::new();
    };
    [Tag::Owner, Tag::Media, Tag::Player]
        .into_iter()
        .enumerate()
        .map(|(i, tag)| {
            let pixels = (0..8).flat_map(|y| rgba[(y * 24 + i * 8) * 4..][..32].to_vec()).collect();
            (tag.sprite().to_owned(), 8, 8, pixels)
        })
        .collect()
}

/// Lower-case names on this server, and the page's answer they came from.
static HERE: Mutex<Option<(String, HashMap<String, Tag>)>> = Mutex::new(None);

fn page(server: &str, name: &str) -> String {
    #[cfg(target_family = "wasm")]
    {
        #[wasm_bindgen::prelude::wasm_bindgen]
        extern "C" {
            #[wasm_bindgen(js_namespace = globalThis, js_name = eoTag)]
            fn tag(server: &str, name: &str) -> Option<String>;
        }
        tag(server, name).unwrap_or_default()
    }
    #[cfg(not(target_family = "wasm"))]
    {
        let _ = (server, name);
        String::new()
    }
}

/// About once a second on the window's thread; the page asks the server every 30 seconds.
/// `server`: the address played on, or empty.
pub fn tick(server: &str, name: &str) {
    set(&page(server, name));
}
fn set(answer: &str) {
    let mut here = HERE.lock().unwrap_or_else(PoisonError::into_inner);
    if here.as_ref().is_some_and(|(last, _)| last == answer) {
        return;
    }
    let names = answer
        .lines()
        .filter_map(|l| l.split_once(':'))
        .map(|(name, kind)| {
            let tag = match kind {
                "owner" => Tag::Owner,
                "media" => Tag::Media,
                _ => Tag::Player,
            };
            (name.to_owned(), tag)
        })
        .collect();
    *here = Some((answer.to_owned(), names));
}
fn tag_of(name: &str) -> Option<Tag> {
    let here = HERE.lock().unwrap_or_else(PoisonError::into_inner);
    here.as_ref()?.1.get(&name.to_ascii_lowercase()).copied()
}

fn logo(tag: Tag) -> Text {
    let style = Style {
        inline_object: Some(InlineObject::Atlas {
            atlas: "minecraft:gui".into(),
            sprite: tag.sprite().into(),
            fallback: String::new(),
        }),
        ..Style::default()
    };
    let mut text = Text::empty();
    text.spans.push(Span { text: "\u{fffc}".into(), style });
    text.spans.push(Span { text: " ".into(), style: Style::default() });
    text
}
fn before(tag: Tag, mut text: Text) -> Text {
    let mut spans = logo(tag).spans;
    spans.append(&mut text.spans);
    text.spans = spans;
    text
}

/// `shown` with the logo of the player `name` in front, when they play on Chromium Client.
pub fn name(name: &str, shown: Text) -> Text {
    match tag_of(name) {
        Some(tag) => before(tag, shown),
        None => shown,
    }
}

/// Chat formats are long, but the sender is never further in than this many characters.
const SEARCHED: usize = 160;
/// How near after the sender's name the end of the "who" part is, past a level or a title.
const NEAR: usize = 40;
/// The first word after a name in news about a player ("maz_35 joined the game"), which isn't chat.
const NEWS: &[&str] = &[
    "joined", "left", "quit", "was", "died", "has", "made", "completed", "reached", "fell", "drowned", "burned", "blew",
    "hit", "tried", "went", "walked", "suffocated", "starved", "froze", "withered", "discovered", "experienced",
    "didn't", "connected", "disconnected", "logged", "voted", "earned", "unlocked",
];

/// Whether a sign that ends a sender's name is in `text`: a colon, a bracket, or any arrow or pointer.
fn ends(text: &[char]) -> bool {
    text.iter().any(|&c| {
        matches!(c, ':' | '>' | '»' | '›' | '\u{2190}'..='\u{21ff}' | '\u{2794}'..='\u{27be}' | '\u{25b6}'..='\u{25ba}')
    })
}

/// Whether the name at `start..end` is who sent `line`. After the end of somebody else's name ("<someone> ...") only
/// a name with an end of its own is.
fn is_sender(line: &[char], start: usize, end: usize) -> bool {
    if start >= line.len() {
        return false;
    }
    if ends(&line[end..line.len().min(end + NEAR)]) {
        return true;
    }
    let after: String = line[end..].iter().collect();
    let word = after.strip_prefix(' ').and_then(|a| a.split(|c: char| !c.is_alphabetic() && c != '\'').next());
    !ends(&line[..start]) && !word.is_some_and(|w| NEWS.contains(&w.to_ascii_lowercase().as_str()))
}

fn is_name(name: &str) -> bool {
    (2..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// The player's name a piece of text carries: its "/msg name" click, or what Shift-click types.
fn marked(style: &Style) -> Option<String> {
    if let Some(ClickEvent::SuggestCommand(c) | ClickEvent::RunCommand(c)) = &style.click {
        let mut words = c.trim_start_matches('/').split_whitespace();
        let command = words.next().unwrap_or_default().to_ascii_lowercase();
        if matches!(command.as_str(), "tell" | "msg" | "w" | "m" | "whisper" | "message" | "pm" | "dm" | "t")
            && let Some(name) = words.next().filter(|n| is_name(n))
        {
            return Some(name.to_owned());
        }
    }
    style.insertion.clone().filter(|i| is_name(i))
}

/// Who sent a chat line, whatever ranks, arrows and colours are around the name: the first player here (`online`)
/// in it, by a clickable name (which finds nicknames too) or by its words.
fn sender(line: &Text, online: &dyn Fn(&str) -> bool) -> Option<String> {
    let mut said: Vec<char> = Vec::new();
    let mut found: Option<(String, usize, usize)> = None;
    for span in &line.spans {
        let from = said.len();
        let mut chars = span.text.chars();
        while let Some(c) = chars.next() {
            if c == '§' {
                chars.next();
            } else {
                said.push(c);
            }
        }
        if found.is_none()
            && !span.text.trim().is_empty()
            && let Some(name) = marked(&span.style).filter(|n| online(n))
        {
            found = Some((name, from, said.len()));
        }
    }
    said.truncate(SEARCHED);
    if said.starts_with(&['Y', 'o', 'u', ' ', 'w', 'h', 'i', 's', 'p', 'e', 'r']) {
        return None;
    }
    let mut start = None;
    for i in 0..=said.len() {
        if said.get(i).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_') {
            start.get_or_insert(i);
            continue;
        }
        let Some(from) = start.take() else { continue };
        if found.as_ref().is_some_and(|f| f.1 <= from) {
            break;
        }
        let word: String = said[from..i].iter().collect();
        if is_name(&word) && online(&word) {
            return is_sender(&said, from, i).then_some(word);
        }
    }
    let (name, from, to) = found?;
    is_sender(&said, from, to.min(said.len())).then_some(name)
}

/// The logo in front of a tab list entry: by the player's name, or in a list a server makes up (entries like
/// "slot_3") by a name in what it shows.
pub fn in_tab_list(name: &str, shown: Text) -> Text {
    let tag = tag_of(name).or_else(|| {
        shown.plain().split(|c: char| !c.is_ascii_alphanumeric() && c != '_').find_map(tag_of)
    });
    match tag {
        Some(tag) => before(tag, shown),
        None => shown,
    }
}

/// Whether anyone's logo is known: chat isn't searched for one otherwise.
pub fn any() -> bool {
    let here = HERE.lock().unwrap_or_else(PoisonError::into_inner);
    here.as_ref().is_some_and(|(_, names)| !names.is_empty())
}

/// A chat line from the server, with the sender's logo in front. Logos other people put in their text are taken
/// out, so nobody can fake a tag. `online`: whether a player of that name is here.
pub fn chat(mut line: Text, online: &dyn Fn(&str) -> bool) -> Text {
    let fake = |s: &Span| {
        matches!(&s.style.inline_object, Some(InlineObject::Atlas { sprite, .. })
            if sprite.trim_start_matches("minecraft:").starts_with("chromium/"))
    };
    if line.spans.iter().any(fake) {
        line.spans.retain(|s| !fake(s));
    }
    let known = |name: &str| tag_of(name).is_some() || online(name);
    match sender(&line, &known).and_then(|name| tag_of(&name)) {
        Some(tag) => before(tag, line),
        None => line,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logos_go_to_the_sender_only() {
        assert_eq!(sprites().len(), 3);
        set("maz_35:owner\nfriend1:player\nclip:media");
        let online = |n: &str| ["maz_35", "friend1", "clip", "bob"].contains(&n.to_ascii_lowercase().as_str());
        let sent = |line: &str| sender(&Text::literal(line), &online);
        for line in [
            "<maz_35> hi",
            "[VIP] maz_35: hi",
            "[VIP] maz_35 : hi",
            "[Lobby] Owner | maz_35 » hi",
            "maz_35 ➜ hi",
            "★ maz_35 [Lv. 50] hi",
            "§c[§4Owner§c] §lmaz_35§r §8» §fhi",
            "§x§f§f§0§0§0§0m§1a§2z§3_§43§55 hi",
            "Global > maz_35: hi",
            "maz_35 hi bob",
        ] {
            assert_eq!(sent(line).as_deref(), Some("maz_35"), "{line}");
        }
        assert_eq!(sent("[VIP] Clip: maz_35 is here").as_deref(), Some("Clip"));
        assert_eq!(sent("<Bob> maz_35 is cool").as_deref(), Some("Bob"));
        for line in ["<stranger> maz_35", "[MOD] Stranger: hi maz_35", "hello everyone", "friend1 joined the game",
            "[+] friend1 has joined!", "maz_35 was slain by Zombie", "You whisper to maz_35: hi"] {
            assert_eq!(sent(line), None, "{line}");
        }
        // A name with a colour of its own on every letter, and a nickname with a "/msg" click.
        let mut rainbow = Text::literal("[Owner] ");
        for (i, c) in "maz_35".chars().enumerate() {
            rainbow.spans.push(Span { text: c.to_string(), style: Style::color(i as u32 * 0x10_2030) });
        }
        rainbow.spans.push(Span { text: " hi".into(), style: Style::default() });
        assert_eq!(sender(&rainbow, &online).as_deref(), Some("maz_35"));
        let mut nick = Text::literal("[Owner] ");
        let click = Some(ClickEvent::SuggestCommand("/msg maz_35 ".into()));
        nick.spans.push(Span { text: "~The Boss".into(), style: Style { click, ..Style::default() } });
        nick.spans.push(Span { text: " » hi".into(), style: Style::default() });
        assert_eq!(sender(&nick, &online).as_deref(), Some("maz_35"));
        let entry = in_tab_list("slot_3", Text::literal("[VIP] maz_35"));
        assert_eq!(entry.spans.len(), 3);
        let line = chat(Text::literal("<friend1> hi"), &online);
        assert_eq!(line.spans.len(), 3);
        // A pasted logo from someone without a tag is removed.
        let fake = before(Tag::Owner, Text::literal("<stranger> look"));
        assert_eq!(chat(fake, &online).spans.iter().filter(|s| s.style.inline_object.is_some()).count(), 0);
        assert_eq!(name("Maz_35", Text::literal("Maz_35")).spans.len(), 3);
        set("");
        assert_eq!(name("maz_35", Text::literal("maz_35")).spans.len(), 1);
    }
}
