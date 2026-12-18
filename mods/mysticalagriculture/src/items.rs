//! The fertilizer, crystal and tooltip Parts (MA-2 `ma-2-rust-items`); the rules they apply are in [`item_rules`].

use crate::item_rules::{self, Action, Fertilizer, Remainder, Target};
use crate::seam;
use crate::support::next_f64;
use mod_api::{
    BlockKey, BlockMetadata, BlockState, BlockUpdateFlags, ClientHost, Component,
    CraftingRemainderEvent, Host, HostBlockStates, HostSide, InteractionResult, ItemBarEvent,
    ItemPart, ItemStack, LivingRef, Registrar, ServerHost, Tag, TagKey, Text, TooltipEvent,
    UseOnEvent, text::TextStyle,
};
use std::sync::OnceLock;

const FERTILIZED_ESSENCE: &str = "mysticalagriculture:fertilized_essence";
const MYSTICAL_FERTILIZER: &str = "mysticalagriculture:mystical_fertilizer";
const INFUSION_CRYSTAL: &str = "mysticalagriculture:infusion_crystal";
const MASTER_INFUSION_CRYSTAL: &str = "mysticalagriculture:master_infusion_crystal";
const MOD_CROPS: &str = "mysticalagriculture:crops";
const ADDON_CROPS: &str = "mysticalagriculture:addon_crops";
const UNBREAKING: &str = "minecraft:unbreaking";

/// `setBlock(…, 2)`, as `CropBlock.growCrops` and the mystical fertilizer write.
const CLIENTS: BlockUpdateFlags = BlockUpdateFlags::from_bits_retain(2);

/// The tags and blocks the fertilizers classify a target by, resolved once in [`register`].
struct Keys {
    mod_crops: TagKey<BlockKey>,
    addon_crops: TagKey<BlockKey>,
    crops: TagKey<BlockKey>,
    saplings: TagKey<BlockKey>,
    not_crop_blocks: Vec<BlockKey>,
}

static KEYS: OnceLock<Keys> = OnceLock::new();

/// Resolve the tags and ids and attach the four item Parts and the farmland item's tooltip.
pub(crate) fn register(r: &mut dyn Registrar) {
    let keys = Keys {
        mod_crops: r.tag_key(MOD_CROPS).typed(),
        addon_crops: r.tag_key(ADDON_CROPS).typed(),
        crops: r.tag_key("minecraft:crops").typed(),
        saplings: r.tag_key("minecraft:saplings").typed(),
        not_crop_blocks: item_rules::NOT_CROP_BLOCKS
            .iter()
            .map(|id| r.block_key(id))
            .collect(),
    };
    let _ = KEYS.set(keys);
    let essence = r.item_key(FERTILIZED_ESSENCE);
    r.item_part(essence, Fertilizing(Fertilizer::Essence));
    let mystical = r.item_key(MYSTICAL_FERTILIZER);
    r.item_part(mystical, Fertilizing(Fertilizer::Mystical));
    let crystal = r.item_key(INFUSION_CRYSTAL);
    r.item_part(
        crystal,
        Crystal {
            uses: item_rules::INFUSION_CRYSTAL_USES,
        },
    );
    let master = r.item_key(MASTER_INFUSION_CRYSTAL);
    r.item_part(master, Crystal { uses: 0 });
    for tier in seam::shipped_tiers() {
        let farmland = r.item_key(tier.farmland);
        r.item_part(farmland, FarmlandTooltip { tier: tier.level });
    }
}

/// Both fertilizers' `useOn` and `appendHoverText`.
struct Fertilizing(Fertilizer);

#[mod_api::sunrise_part]
impl ItemPart for Fertilizing {
    /// The client predicts the crop paths; the server applies the plan, and alone answers bone meal.
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let keys = KEYS.get()?;
        match host {
            HostSide::Client(host) => {
                let host: &dyn Host = host;
                let level = host.player(event.player)?.level(host)?;
                let state = level.block_state(host, event.pos)?;
                match decide(host, keys, self.0, state, || 0.0) {
                    Action::SetAge(_) | Action::Replace(_) => Some(InteractionResult::Success),
                    Action::Pass | Action::BoneMeal => None,
                }
            }
            HostSide::Server(host) => apply(host, keys, self.0, event),
        }
    }

    fn tooltip(&self, _: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let line = match self.0 {
            Fertilizer::Essence => {
                let chance = item_rules::percent(item_rules::FERTILIZED_ESSENCE_DROP_CHANCE);
                gray(
                    "tooltip.mysticalagriculture.fertilized_essence_chance",
                    vec![Text::literal(format!("{chance}%"))],
                )
            }
            Fertilizer::Mystical => gray("tooltip.mysticalagriculture.mystical_fertilizer", vec![]),
        };
        let _ = event.lines.push((line, u32::MAX));
    }
}

/// One server-side use: grow the target, spend one outside creative, and send the growth event.
fn apply(
    host: &mut dyn ServerHost,
    keys: &Keys,
    fertilizer: Fertilizer,
    event: &UseOnEvent<'_>,
) -> Option<InteractionResult> {
    let player = host.player(event.player)?;
    let level = player.level(&*host)?;
    let state = level.block_state(&*host, event.pos)?;
    let grown = match decide(&*host, keys, fertilizer, state, next_f64) {
        Action::Pass => return None,
        Action::SetAge(age) => host
            .block_states()
            .with(state, "age", &age.to_string())
            .ok()?,
        Action::Replace(id) => {
            let states = host.block_states();
            states.default_state(states.key(id)?).ok()?
        }
        Action::BoneMeal => {
            if !level.bone_meal(host, event.pos) {
                return None;
            }
            spend(host, event);
            return Some(InteractionResult::SuccessServer);
        }
    };
    let _ = level.set_block(host, event.pos, grown, CLIENTS);
    spend(host, event);
    let _ = level.level_event(host, item_rules::PLANT_GROWTH_EVENT, event.pos, 0);
    Some(InteractionResult::Success)
}

/// Classify the block at the click and plan the use.
fn decide(
    host: &dyn Host,
    keys: &Keys,
    fertilizer: Fertilizer,
    state: BlockState,
    draw: impl FnOnce() -> f64,
) -> Action {
    let tags = host.tags();
    let states = host.block_states();
    let in_tag = |tag: TagKey<BlockKey>| state.is_in_tag(tags, tag) == Some(true);
    let crop = || {
        let age = states.property(state, "age").ok()??.parse().ok()?;
        let definition = states.definition(state.block())?;
        let values = definition
            .iter()
            .find(|property| property.name == "age")?
            .values;
        Some((age, item_rules::max_age(values.iter().map(String::as_str))?))
    };
    let block = state.block();
    let target = if in_tag(keys.addon_crops) {
        Target::Addon
    } else if in_tag(keys.mod_crops) {
        crop().map_or(Target::Other, |(age, max)| Target::ModCrop { age, max })
    } else if in_tag(keys.crops) && !keys.not_crop_blocks.contains(&block) {
        match (states.name(block).ok(), crop()) {
            (Some(id), Some((age, max))) => Target::VanillaCrop { id, age, max },
            _ => Target::Other,
        }
    } else if in_tag(keys.saplings) {
        Target::Sapling
    } else {
        Target::Other
    };
    item_rules::plan(fertilizer, target, draw)
}

/// `stack.shrink(1)`; a creative player's count is restored, as `ServerPlayerGameMode.useItemOn` does.
fn spend(host: &mut dyn ServerHost, event: &UseOnEvent<'_>) {
    let Some(player) = host.player(event.player) else {
        return;
    };
    if player.is_creative(&*host) == Some(true) {
        return;
    }
    let _ = LivingRef::new(player.entity()).set_hand_item(
        host,
        event.hand,
        event.stack.clone().shrink(1),
    );
}

/// Cucumber's `BaseReusableItem(id, uses)`: `uses` 0 is the unbreakable master crystal.
struct Crystal {
    uses: u32,
}

impl Crystal {
    fn unbreakable(&self) -> bool {
        self.uses < 1
    }

    fn max_damage(&self) -> u32 {
        self.uses.saturating_sub(1)
    }
}

#[mod_api::sunrise_part]
impl ItemPart for Crystal {
    /// A bare crystal: fresh, one damage more, or nothing once used up.
    fn crafting_remainder(&self, _: &dyn Host, event: &mut CraftingRemainderEvent<'_>) {
        let stack = &event.stack;
        let unbreaking = stack
            .get(&Enchantments)
            .map_or(0, |levels| unbreaking_level(&levels));
        let remainder = item_rules::crystal_remainder(
            stack.damage(),
            self.max_damage(),
            unbreaking,
            self.unbreakable(),
            next_f64,
        );
        *event.remainder = remainder.map(|remainder| {
            let mut crystal = ItemStack::of(stack.item());
            if let Remainder::Damaged(damage) = remainder {
                crystal.set_damage(damage);
            }
            crystal
        });
    }

    /// `InfusionCrystalItem.isBarVisible`: no durability bar.
    fn item_bar(&self, _: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        if !self.unbreakable() {
            *event.bar = None;
        }
    }

    fn tooltip(&self, _: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let line = if self.unbreakable() {
            gray("tooltip.cucumber.unlimited_uses", vec![])
        } else {
            match item_rules::uses_left(event.stack.damage(), self.max_damage()) {
                1 => gray("tooltip.cucumber.one_use_left", vec![]),
                uses => gray(
                    "tooltip.cucumber.uses_left",
                    vec![Text::literal(uses.to_string())],
                ),
            }
        };
        let _ = event.lines.push((line, u32::MAX));
    }
}

/// `InfusedFarmlandBlock.appendHoverText` on the farmland's block item: the tier, its name in the tier colour.
struct FarmlandTooltip {
    tier: u8,
}

#[mod_api::sunrise_part]
impl ItemPart for FarmlandTooltip {
    fn tooltip(&self, _: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let Some((key, color)) = item_rules::tier_tooltip(self.tier) else {
            return;
        };
        let name = Text::translate(key, vec![]).with_style(colored(color));
        let line = gray("tooltip.mysticalagriculture.tier", vec![name]);
        let _ = event.lines.push((line, u32::MAX));
    }
}

/// Cucumber's `Tooltip.toComponent`: the translated line in gray.
fn gray(key: &str, arguments: Vec<Text>) -> Text {
    Text::translate(key, arguments).with_style(colored("gray"))
}

fn colored(color: &str) -> TextStyle {
    let mut style = TextStyle::default();
    style.color = Some(color.into());
    style
}

/// The stack's own `minecraft:enchantments` levels, read whole.
struct Enchantments;

impl Component for Enchantments {
    type Value = Tag;

    fn id(&self) -> &str {
        "minecraft:enchantments"
    }

    fn decode(&self, value: &Tag) -> Option<Tag> {
        matches!(value, Tag::Compound(_)).then(|| value.clone())
    }

    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// The Unbreaking level in an enchantments compound, 0 when absent.
fn unbreaking_level(levels: &Tag) -> u32 {
    match levels.get(UNBREAKING) {
        Some(Tag::Int(level)) => u32::try_from(*level).unwrap_or(0),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_unbreaking_level_is_read_from_the_enchantments_compound() {
        let levels = Tag::compound([
            ("minecraft:sharpness", Tag::Int(5)),
            (UNBREAKING, Tag::Int(3)),
        ]);
        assert_eq!(unbreaking_level(&levels), 3);
        let none = Tag::compound([("minecraft:mending", Tag::Int(1))]);
        assert_eq!(unbreaking_level(&none), 0);
        assert_eq!(unbreaking_level(&Tag::Int(3)), 0);
    }

    #[test]
    fn the_enchantments_descriptor_takes_only_a_compound() {
        let levels = Tag::compound([(UNBREAKING, Tag::Int(2))]);
        assert_eq!(Enchantments.decode(&levels), Some(levels.clone()));
        assert_eq!(Enchantments.decode(&Tag::Int(2)), None);
        assert_eq!(Enchantments.encode(levels.clone()), levels);
    }

    #[test]
    fn the_crystals_follow_the_reusable_item_constructor() {
        let crystal = Crystal {
            uses: item_rules::INFUSION_CRYSTAL_USES,
        };
        assert!(!crystal.unbreakable());
        assert_eq!(crystal.max_damage(), 999);
        let master = Crystal { uses: 0 };
        assert!(master.unbreakable());
        assert_eq!(master.max_damage(), 0);
    }

    #[test]
    fn the_item_ids_are_in_this_namespace() {
        for id in [
            FERTILIZED_ESSENCE,
            MYSTICAL_FERTILIZER,
            INFUSION_CRYSTAL,
            MASTER_INFUSION_CRYSTAL,
            MOD_CROPS,
            ADDON_CROPS,
        ] {
            assert!(id.starts_with(&format!("{}:", seam::NAMESPACE)), "{id}");
        }
    }
}
