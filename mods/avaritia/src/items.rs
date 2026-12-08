//! `ItemResource.addInformation`, `ItemSwordSkulls.addInformation`, `ItemSingularity.addInformation`, and
//! `ItemArmorInfinity.addInformation`: the resources' and the Skullfire Sword's grey italic line, the Clay
//! Singularity's rainbow (`makeFabulous`) line, and the Infinity Boots' `+SANIC% Speed` line when `Config.fast` is
//! enabled.

use crate::text;
use mod_api::text::TextContent;
use mod_api::*;

/// `ItemResource.types` with a tooltip (`meta != 0 && meta < 9`).
pub(crate) const RESOURCE_TOOLTIPS: [(&str, &str); 8] = [
    ("avaritia:crystal_matrix_ingot", "tooltip.crystal_matrix_ingot.desc"),
    ("avaritia:neutron_pile", "tooltip.neutron_pile.desc"),
    ("avaritia:neutron_nugget", "tooltip.neutron_nugget.desc"),
    ("avaritia:neutronium_ingot", "tooltip.neutronium_ingot.desc"),
    ("avaritia:infinity_catalyst", "tooltip.infinity_catalyst.desc"),
    ("avaritia:infinity_ingot", "tooltip.infinity_ingot.desc"),
    ("avaritia:record_fragment", "tooltip.record_fragment.desc"),
    ("avaritia:starfuel", "tooltip.starfuel.desc"),
];

pub(crate) fn tooltip_key(id: &str) -> Option<&'static str> {
    if id == "avaritia:clay_singularity" {
        return Some("tooltip.claybalance.desc");
    }
    // `ItemSwordSkulls.addInformation`, the same grey italic line.
    if id == "avaritia:skull_sword" {
        return Some("tooltip.skullfire_sword.desc");
    }
    RESOURCE_TOOLTIPS.iter().find(|(i, _)| *i == id).map(|(_, k)| *k)
}

pub(crate) fn tooltip(host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>, fast_boots: bool) {
    let Some(id) = event.stack.item().id(host) else { return };
    if id == crate::cluster::ITEM {
        crate::cluster::tooltip(host, event);
        return;
    }
    if id == "avaritia:infinity_sword" {
        let attribute = host.translate(ATTACK_DAMAGE).unwrap_or_else(|| "Attack Damage".to_owned());
        let index = event.lines.iter().position(|line| {
            line.is_ok_and(|(line, _)| attack_damage_line(&line, &attribute))
        });
        if let Some(index) = index {
            let infinity = host.translate("tip.infinity").unwrap_or_else(|| "Infinity".to_owned());
            let _ = event.lines.set(index, infinity_damage_line(&infinity), u32::MAX);
        }
        return;
    }
    if id == "avaritia:infinity_shoes" && fast_boots {
        let _ = event.lines.push(Text::literal(""), 0xFF_FFFFFF);
        let _ = event.lines.push(text::sanic_boots_line(), 0xFF_FFFFFF);
        return;
    }
    let Some(key) = tooltip_key(id) else { return };
    let Some(line) = host.translate(key) else { return };
    // `addInformation` runs right after the name, before the attribute lines (`ItemStack.getTooltip`), so the
    // Skullfire Sword's line goes above its "When in Main Hand" block.
    let at = event.lines.len().min(1);
    if id == "avaritia:clay_singularity" {
        let _ = event.lines.insert(at, text::make_fabulous(&line), 0xFF_FFFFFF);
    } else {
        // EnumChatFormatting.DARK_GRAY + ITALIC.
        let mut t = Text::literal(line);
        t.style.italic = Some(true);
        let _ = event.lines.insert(at, t, 0xFF_555555);
    }
}

const ATTACK_DAMAGE: &str = "attribute.name.attack_damage";

fn attack_damage_line(line: &Text, attribute: &str) -> bool {
    let matches = match &line.content {
        TextContent::Literal(value) => value.contains(attribute),
        TextContent::Translatable { key, arguments, .. } => {
            key == ATTACK_DAMAGE || arguments.iter().any(|arg| attack_damage_line(arg, attribute))
        }
        _ => false,
    };
    matches || line.children.iter().any(|child| attack_damage_line(child, attribute))
}

/// LudicrousEvents.java:178-194.
fn infinity_damage_line(infinity: &str) -> Text {
    let mut line = Text::literal("+");
    line.style.color = Some("blue".to_owned());
    line.append(text::make_fabulous(infinity))
        .append(Text::literal(" "))
        .append(Text::translate(ATTACK_DAMAGE, Vec::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diamond_lattice_and_gear_have_no_line() {
        assert_eq!(super::tooltip_key("avaritia:diamond_lattice"), None);
        assert_eq!(super::tooltip_key("avaritia:neutronium_gear"), None);
        assert_eq!(super::tooltip_key("avaritia:infinity_ingot"), Some("tooltip.infinity_ingot.desc"));
        assert_eq!(super::tooltip_key("avaritia:skull_sword"), Some("tooltip.skullfire_sword.desc"));
    }

    #[test]
    fn only_the_damage_stat_matches_the_cosmos_tooltip_replacement() {
        let translated = Text::translate("attribute.modifier.equals.0", vec![
            Text::literal("8"),
            Text::translate(ATTACK_DAMAGE, Vec::new()),
        ]);
        assert!(attack_damage_line(&translated, "Урон при атаке"));
        assert!(attack_damage_line(&Text::literal("8 Attack Damage"), "Attack Damage"));
        assert!(!attack_damage_line(&Text::literal("1.6 Attack Speed"), "Attack Damage"));
        let replacement = infinity_damage_line("Infinity");
        assert_eq!(replacement.style.color.as_deref(), Some("blue"));
        assert_eq!(replacement.children[0].children.len(), 8);
        assert!(attack_damage_line(&replacement, "Attack Damage"));
    }
}
