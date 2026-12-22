//! Chromium tag, as in the 1.14.4 game (ChromiumTag.java): the Chromium logo in front of the names of people who
//! play on Chromium Client, in the tab list, in chat and over heads. Red logo: owner, pink: media, gray: everyone
//! else. Who is on this server comes from the page (web/tag.js, `eoTag`). The logo is an inline picture in the
//! text, so it keeps its own colours whatever the name's are.
use crate::text::{InlineObject, Span, Style, Text};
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

/// The sender in a chat line's plain text: the last tagged name before the first `:` or `>`
/// (`<name> hi`, `[VIP] name: hi`).
fn sender(text: &str) -> Option<Tag> {
    if text.starts_with("You whisper") {
        return None;
    }
    let end = text.char_indices().take(80).find(|(_, c)| matches!(c, ':' | '>' | '»' | '›' | '→'))?.0;
    let mut plain = String::new();
    let mut chars = text[..end].chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
            plain.push(' ');
        } else {
            plain.push(c);
        }
    }
    plain.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|w| !w.is_empty()).filter_map(tag_of).next_back()
}

/// A chat line from the server, with the sender's logo in front. Logos other people put in their text are taken
/// out, so nobody can fake a tag.
pub fn chat(mut line: Text) -> Text {
    let fake = |s: &Span| {
        matches!(&s.style.inline_object, Some(InlineObject::Atlas { sprite, .. })
            if sprite.trim_start_matches("minecraft:").starts_with("chromium/"))
    };
    if line.spans.iter().any(fake) {
        line.spans.retain(|s| !fake(s));
    }
    match sender(&line.plain()) {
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
        assert_eq!(sender("<maz_35> hello"), Some(Tag::Owner));
        assert_eq!(sender("[VIP] Clip: maz_35 is here"), Some(Tag::Media));
        assert_eq!(sender("§6[MOD] §ffriend1§7: hi"), Some(Tag::Player));
        assert_eq!(sender("<stranger> maz_35"), None);
        assert_eq!(sender("friend1 joined the game"), None);
        let line = chat(Text::literal("<friend1> hi"));
        assert_eq!(line.spans.len(), 3);
        // A pasted logo from someone without a tag is removed.
        let fake = before(Tag::Owner, Text::literal("<stranger> look"));
        assert_eq!(chat(fake).spans.iter().filter(|s| s.style.inline_object.is_some()).count(), 0);
        assert_eq!(name("Maz_35", Text::literal("Maz_35")).spans.len(), 3);
        set("");
        assert_eq!(name("maz_35", Text::literal("maz_35")).spans.len(), 1);
    }
}
