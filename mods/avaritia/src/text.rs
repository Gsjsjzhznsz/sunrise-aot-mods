//! `LudicrousText.java` and `LudicrousItems.cosmic` rarity: animated rainbow ("fabulous") and
//! SANIC formatting for tooltips, plus the red COSMIC rarity name for Avaritia's endgame items.

use mod_api::*;
use std::time::{SystemTime, UNIX_EPOCH};

// Minecraft's EnumChatFormatting colour names (as TextStyle.color expects).
const RED: &str = "red";
const GOLD: &str = "gold";
const YELLOW: &str = "yellow";
const GREEN: &str = "green";
const AQUA: &str = "aqua";
const BLUE: &str = "blue";
const LIGHT_PURPLE: &str = "light_purple";
const WHITE: &str = "white";
const GRAY: &str = "gray";

/// `LudicrousText.fabulousness`: 7-colour rainbow cycle.
pub(crate) const FABULOUS: [&str; 7] = [RED, GOLD, YELLOW, GREEN, AQUA, BLUE, LIGHT_PURPLE];

/// `LudicrousText.sanic`: 30-entry blue/white/red/grey speed trail.
pub(crate) const SANIC: [&str; 30] = [
    BLUE, BLUE, BLUE, BLUE, WHITE, BLUE, WHITE, WHITE, BLUE, WHITE, WHITE, BLUE, RED, WHITE, GRAY,
    GRAY, GRAY, GRAY, GRAY, GRAY, GRAY, GRAY, GRAY, GRAY, GRAY, GRAY, GRAY, GRAY, GRAY, GRAY,
];

/// Items with `LudicrousItems.cosmic` rarity in Java (red name: `EnumChatFormatting.RED`).
/// Mirrors `ItemResource` meta 6 (`infinity_ingot`), `ItemSingularity` meta 11 (`clay_singularity`),
/// `ItemArmorInfinity` and the 5 Infinity tools. Matter Clusters handle their own fill-dependent name.
pub(crate) const COSMIC_ITEMS: [(&str, &str); 11] = [
    ("avaritia:infinity_ingot", "item.avaritia.infinity_ingot"),
    ("avaritia:clay_singularity", "item.avaritia.clay_singularity"),
    ("avaritia:infinity_pickaxe", "item.avaritia.infinity_pickaxe"),
    ("avaritia:infinity_sword", "item.avaritia.infinity_sword"),
    ("avaritia:infinity_shovel", "item.avaritia.infinity_shovel"),
    ("avaritia:infinity_axe", "item.avaritia.infinity_axe"),
    ("avaritia:infinity_bow", "item.avaritia.infinity_bow"),
    ("avaritia:infinity_helm", "item.avaritia.infinity_helm"),
    ("avaritia:infinity_chest", "item.avaritia.infinity_chest"),
    ("avaritia:infinity_pants", "item.avaritia.infinity_pants"),
    ("avaritia:infinity_shoes", "item.avaritia.infinity_shoes"),
];

pub(crate) fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `LudicrousText.ludicrousFormatting` at an explicit millisecond timestamp (pure, unit-tested).
pub(crate) fn ludicrous_formatting(
    input: &str,
    colours: &[&str],
    delay_ms: f64,
    _step: usize,
    pos_step: usize,
    sys_ms: u64,
    italic: bool,
) -> Text {
    let delay = if delay_ms <= 0.0 { 0.001 } else { delay_ms };
    let n = colours.len().max(1);
    let offset = ((sys_ms as f64 / delay).floor() as usize) % n;

    let mut root = Text::literal("");
    for (i, ch) in input.chars().enumerate() {
        let col = ((i * pos_step) + n - offset) % n;
        let mut span = Text::literal(ch.to_string());
        span.style.color = Some(colours[col].to_string());
        if italic {
            span.style.italic = Some(true);
        }
        root.children.push(span);
    }
    root
}

/// `LudicrousText.makeFabulous`: animated 7-colour rainbow text (80 ms per step).
pub(crate) fn make_fabulous(input: &str) -> Text {
    ludicrous_formatting(input, &FABULOUS, 80.0, 1, 1, now_millis(), false)
}

/// `LudicrousText.makeSANIC`: animated SANIC text (50 ms per step, italic in `ItemArmorInfinity`).
pub(crate) fn make_sanic(input: &str, italic: bool) -> Text {
    ludicrous_formatting(input, &SANIC, 50.0, 2, 1, now_millis(), italic)
}

/// `ItemArmorInfinity.addInformation` boots line: `BLUE + "+" + ITALIC + makeSANIC("SANIC") + RESET + BLUE + "% Speed"`.
pub(crate) fn sanic_boots_line() -> Text {
    let mut root = Text::literal("");
    let mut plus = Text::literal("+");
    plus.style.color = Some(BLUE.to_string());
    root.children.push(plus);
    root.children.push(make_sanic("SANIC", true));
    let mut suffix = Text::literal("% Speed");
    suffix.style.color = Some(BLUE.to_string());
    suffix.style.italic = Some(false);
    root.children.push(suffix);
    root
}

/// `ItemPart` giving COSMIC rarity items their `EnumChatFormatting.RED` name (`"red"`).
pub(crate) struct CosmicItemName(pub(crate) &'static str);

#[mod_api::sunrise_part]
impl ItemPart for CosmicItemName {
    fn item_name(&self, _cx: &dyn LoopContext, event: &mut ItemNameEvent<'_>) {
        let mut t = Text::translate(self.0, Vec::new());
        t.style.color = Some(RED.to_string());
        *event.name = Some(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fabulous_cycles_seven_colors_with_time_offset() {
        let t0 = ludicrous_formatting("ABC", &FABULOUS, 80.0, 1, 1, 0, false);
        assert_eq!(t0.children.len(), 3);
        assert_eq!(t0.children[0].style.color.as_deref(), Some(RED));
        assert_eq!(t0.children[1].style.color.as_deref(), Some(GOLD));
        assert_eq!(t0.children[2].style.color.as_deref(), Some(YELLOW));

        // After 80 ms, offset advances by 1: index 0 wraps to LIGHT_PURPLE.
        let t1 = ludicrous_formatting("ABC", &FABULOUS, 80.0, 1, 1, 80, false);
        assert_eq!(t1.children[0].style.color.as_deref(), Some(LIGHT_PURPLE));
        assert_eq!(t1.children[1].style.color.as_deref(), Some(RED));
        assert_eq!(t1.children[2].style.color.as_deref(), Some(GOLD));
    }

    #[test]
    fn sanic_preserves_italic_and_palette() {
        let t = ludicrous_formatting("SANIC", &SANIC, 50.0, 2, 1, 0, true);
        assert_eq!(t.children.len(), 5);
        assert_eq!(t.children[0].style.color.as_deref(), Some(BLUE));
        assert_eq!(t.children[4].style.color.as_deref(), Some(WHITE));
        assert!(t.children.iter().all(|c| c.style.italic == Some(true)));
    }

    #[test]
    fn cosmic_item_table_has_all_fixed_names() {
        assert_eq!(COSMIC_ITEMS.len(), 11);
        assert!(COSMIC_ITEMS.iter().any(|(id, _)| *id == "avaritia:infinity_sword"));
        assert!(COSMIC_ITEMS.iter().any(|(id, _)| *id == "avaritia:clay_singularity"));
    }
}
