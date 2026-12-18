//! The essence apples' glue (upstream `EssenceAppleItem`): `finishUsingItem`'s buffs, added to any running ones, and the
//! shift-aware tooltip Part.

use crate::apple_rules::{self, EFFECTS, TIERS};
use crate::{config, seam};
use mod_api::{
    ActiveEffect, ClientHost, EffectKey, HostSide, ItemKey, ItemPart,
    LivingEntityUseItemFinishEvent, Registrar, ServerHost, Text, TooltipEvent, text::TextStyle,
};
use std::sync::OnceLock;

/// Every buff is applied at amplifier 1, shown as "II".
const AMPLIFIER: i32 = 1;
/// `AMPLIFIER`'s roman numeral in the tooltip.
const AMPLIFIER_NUMERAL: &str = "II";
/// The tooltip's colour, `ChatFormatting.GRAY`.
const TOOLTIP_COLOR: &str = "gray";

/// [`EFFECTS`]' keys, in the same order, resolved once in [`register`].
static EFFECT_KEYS: OnceLock<[EffectKey; 6]> = OnceLock::new();
/// The six apples' keys in tier order, resolved once in [`register`].
static APPLE_KEYS: OnceLock<[ItemKey; 6]> = OnceLock::new();

/// Resolve the effect and apple keys and attach the tooltip to each apple.
pub(crate) fn register(r: &mut dyn Registrar) {
    let _ = EFFECT_KEYS.set(EFFECTS.map(|id| r.effect_key(id)));
    let apples = TIERS.map(|t| r.item_key(&format!("{}:{}_apple", seam::NAMESPACE, t.name)));
    for (tier, &apple) in (1..).zip(&apples) {
        r.item_part(apple, AppleTooltip { tier });
    }
    let _ = APPLE_KEYS.set(apples);
}

/// `EssenceAppleItem.finishUsingItem`'s buffs, on the server: each of the tier's effects at amplifier 1 for
/// `essenceAppleDuration` seconds plus what is left of a running one; an infinite running effect stays infinite.
pub(crate) fn on_use_item_finish(host: HostSide, event: &mut LivingEntityUseItemFinishEvent<'_>) {
    let HostSide::Server(host) = host else {
        return;
    };
    let (Some(apples), Some(id)) = (APPLE_KEYS.get(), event.entity) else {
        return;
    };
    let Some(tier) = apples.iter().position(|&apple| apple == event.stack.item()) else {
        return;
    };
    apply_buffs(host, id, tier as i32 + 1);
}

fn apply_buffs(host: &mut dyn ServerHost, id: i32, tier: i32) {
    let Some(keys) = EFFECT_KEYS.get() else {
        return;
    };
    let Some(user) = u32::try_from(id)
        .ok()
        .and_then(|id| host.entity(id))
        .and_then(|entity| host.living(entity))
    else {
        return;
    };
    let seconds = config::current().essence_apple_duration;
    // `effects(tier)` is a prefix of `EFFECTS`, so zipping pairs each id with its own key.
    for (&key, _) in keys.iter().zip(apple_rules::effects(tier)) {
        let current = user.effect(host, key).map_or(0, |effect| effect.duration);
        let duration = if current == -1 {
            -1
        } else {
            apple_rules::new_duration(current, seconds)
        };
        let _ = user.add_effect(
            host,
            &ActiveEffect::new(key, duration, AMPLIFIER, false, true, true),
        );
    }
}

/// An apple's `appendHoverText`: the shift hint, or with Shift the buffs it gives.
struct AppleTooltip {
    tier: i32,
}

#[mod_api::sunrise_part]
impl ItemPart for AppleTooltip {
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let lines = if host.modifiers().shift() {
            buff_lines(self.tier, config::current().essence_apple_duration)
        } else {
            vec![Text::translate(
                "tooltip.cucumber.hold_shift_for_info",
                vec![],
            )]
        };
        for line in lines {
            let _ = event.lines.push((line.with_style(gray()), u32::MAX));
        }
    }
}

/// "Gives Buffs:" then ` - <effect> II (m:ss)` per effect of the tier.
fn buff_lines(tier: i32, seconds: i32) -> Vec<Text> {
    let time = apple_rules::tooltip_time(seconds);
    let buffs = apple_rules::effects(tier).iter().map(|id| {
        Text::translate(
            "tooltip.mysticalagradditions.buff_line",
            vec![
                Text::translate(effect_name_key(id), vec![]),
                Text::literal(AMPLIFIER_NUMERAL),
                Text::literal(time.clone()),
            ],
        )
    });
    std::iter::once(Text::translate(
        "tooltip.mysticalagradditions.gives_buffs",
        vec![],
    ))
    .chain(buffs)
    .collect()
}

/// `minecraft:speed` → `effect.minecraft.speed`.
fn effect_name_key(id: &str) -> String {
    format!("effect.{}", id.replacen(':', ".", 1))
}

fn gray() -> TextStyle {
    let mut style = TextStyle::default();
    style.color = Some(TOOLTIP_COLOR.into());
    style
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_effect_id_names_its_vanilla_translation_key() {
        assert_eq!(
            effect_name_key("minecraft:absorption"),
            "effect.minecraft.absorption"
        );
        assert_eq!(effect_name_key("minecraft:haste"), "effect.minecraft.haste");
    }

    #[test]
    fn the_buff_lines_start_with_the_header_and_follow_the_tier() {
        let lines = buff_lines(6, 180);
        assert_eq!(lines.len(), 1 + apple_rules::effects(6).len());
        assert_eq!(
            lines[0],
            Text::translate("tooltip.mysticalagradditions.gives_buffs", vec![])
        );
        assert_eq!(buff_lines(0, 180).len(), 1);
    }
}
