//! JEI's Spawner Modification category (`SpawnerCategory`) through the JEI fork's Rust API (`jei::api`,
//! ../jei-fork): one card per modifier on the Java category's own texture (`gui/spawner_jei.png`, 169 x 75), the
//! main hand's item at 11,11 and the off hand's at 11,48, the spawner at 31,29, the stat lines right-aligned at 168,
//! 11 apart round 37, as the Java category writes them. U on the spawner shows every modifier; R/U on an item its
//! modifiers.

#[cfg(feature = "jei")]
use crate::modifiers::{self, Lang};
#[cfg(feature = "jei")]
use mod_api::*;
#[cfg(feature = "jei")]
use std::sync::Mutex;

#[cfg(feature = "jei")]
const CATEGORY: &str = "apothic_spawners:spawner_modifier";
#[cfg(feature = "jei")]
const TEXTURE: &str = "apothic_spawners:gui/spawner_jei";

/// The translations, taken on the client before JEI asks for the cards (its recipe function gets no client host).
#[cfg(feature = "jei")]
static LANG: Mutex<Option<Lang>> = Mutex::new(None);

#[cfg(feature = "jei")]
pub(crate) fn register(host: &dyn ClientHost) {
    crate::debug("jei register");
    *LANG.lock().unwrap_or_else(|e| e.into_inner()) = Some(Lang::of(host));
    jei::api::register_category(jei::api::CategoryDef::new(CATEGORY, "title.apothic_spawners.spawner", crate::stats::SPAWNER));
    jei::api::register_recipes("apothic_spawners", cards);
}

#[cfg(not(feature = "jei"))]
pub(crate) fn register(_host: &dyn mod_api::ClientHost) {}

/// The width of a line in the GUI font (its glyph advances; most are 6, less one for the last).
#[cfg(feature = "jei")]
pub(crate) fn text_width(text: &str) -> f32 {
    text.chars()
        .map(|c| match c {
            'i' | '!' | '.' | ',' | ':' | ';' | '|' => 2.0,
            'l' | '`' | '\'' => 3.0,
            'I' | 't' | '[' | ']' | ' ' => 4.0,
            'f' | 'k' | '<' | '>' | '(' | ')' | '"' | '*' => 5.0,
            _ => 6.0,
        })
        .sum::<f32>()
        - 1.0
}

#[cfg(feature = "jei")]
fn cards(host: &dyn Host) -> Vec<(String, jei::api::RecipeDef)> {
    let lang = LANG.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    let mut out = Vec::new();
    for m in modifiers::all(host).iter() {
        let main = modifiers::ingredient_items(host, &m.main);
        let main: Vec<(&str, u32)> = main.iter().map(|i| (i.as_str(), 1)).collect();
        let mut card = jei::api::RecipeDef::new(&m.id, [169.0, 75.0]).background(TEXTURE, [0.0, 0.0, 169.0, 75.0]).input(11.0, 11.0, &main);
        if let Some(off) = &m.off {
            let off = modifiers::ingredient_items(host, off);
            let off: Vec<(&str, u32)> = off.iter().map(|i| (i.as_str(), 1)).collect();
            card = if m.consumes_offhand() { card.input(11.0, 48.0, &off) } else { card.other(11.0, 48.0, &off) };
        }
        card = card.other(31.0, 29.0, &[(crate::stats::SPAWNER, 1)]);
        // The "?"s say which hand; the spawner says to right-click it (SpawnerCategory.getTooltip).
        let misc = |key: &str, english: &str| lang.get(&format!("misc.apothic_spawners.{key}")).unwrap_or_else(|| english.to_owned());
        card = card.hover([-1.0, 13.0, 10.0, 12.0], &[&misc("mainhand", "Held in Main Hand")]);
        if m.off.is_some() {
            let not = format!("§7{}", misc("not_consumed", "This item is not consumed"));
            let mut lines = vec![misc("offhand", "Held in Off Hand")];
            if !m.consumes_offhand() {
                lines.push(not);
            }
            let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
            card = card.hover([-1.0, 50.0, 10.0, 12.0], &lines);
        }
        card = card.hover([33.0, 30.0, 14.0, 14.0], &[&misc("rclick_spawner", "Right-Click the Spawner")]);
        let top = 37.0 - (m.changes.len() as f32 * 11.0 / 2.0).floor() + 2.0;
        for (i, c) in m.changes.iter().enumerate() {
            let text = modifiers::stat_message(&lang, c);
            let w = text_width(&text);
            let y = top + i as f32 * 11.0;
            let tip = modifiers::stat_tip(&lang, c);
            let tip: Vec<&str> = tip.iter().map(String::as_str).collect();
            card = card.text(168.0 - w, y, &text).hover([168.0 - w, y - 1.0, w, 10.0], &tip);
        }
        out.push((CATEGORY.to_owned(), card));
    }
    out
}
