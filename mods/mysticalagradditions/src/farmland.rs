//! The game-side glue for [`farm_rules`]: the insanium farmland's random tick, trample answer and item tooltip, and
//! the insanium essence's farmland conversion (`InfusedFarmlandBlock`, `EssenceItem.useOn`).

use crate::farm_rules::{self, Conversion, Soil};
use crate::{runtime, seam};
use mod_api::{
    BlockKey, BlockMetadata, BlockPart, BlockState, BlockUpdateFlags, ClientHost,
    FarmlandTrampleEvent, Flow, FluidKey, Host, HostBlockStates, HostSide, Identifier,
    InteractionResult, ItemPart, ItemStack, LevelRef, LevelWriteHost, LivingRef, RandomTickEvent,
    Registrar, ServerHost, SoundSource, TagKey, Text, TooltipEvent, UseOnEvent, text::TextStyle,
};
use std::sync::OnceLock;

/// `SoundEvents.SAND_BREAK`, which a conversion plays.
const CONVERT_SOUND: &str = "minecraft:block.sand.break";
/// `FarmlandBlock.MOISTURE`.
const MOISTURE: &str = "moisture";
/// `ModCropTiers.SIX`'s text colour, `ChatFormatting.DARK_PURPLE`.
const TIER_TEXT_COLOR: &str = "dark_purple";

/// What the hooks compare, resolved once in [`register`].
struct Keys {
    farmland: BlockKey,
    water: TagKey<FluidKey>,
}

static KEYS: OnceLock<Keys> = OnceLock::new();

/// Attach the farmland's tick, its item's tooltip and the insanium essence's conversion.
pub(crate) fn register(r: &mut dyn Registrar) {
    let farmland = r.block_key(runtime::FARMLAND);
    let keys = Keys {
        farmland,
        water: r.tag_key("minecraft:water").typed(),
    };
    let _ = KEYS.set(keys);
    r.block_part(farmland, Farmland);
    let farmland_item = r.item_key(runtime::FARMLAND);
    r.item_part(farmland_item, FarmlandTooltip);
    let essence = r.item_key(farm_rules::INSANIUM_ESSENCE);
    r.item_part(essence, Essence);
}

/// A landing on farmland: the insanium farmland is never trampled (`InfusedFarmlandBlock.fallOn` only takes the fall
/// damage, which the game deals either way). Every other farmland is left to its own listeners.
pub(crate) fn on_trample(_: &mut dyn ServerHost, event: &mut FarmlandTrampleEvent) -> Flow {
    match KEYS.get() {
        Some(keys) if event.state.block() == keys.farmland => Flow::Cancel,
        _ => Flow::Continue,
    }
}

/// The insanium farmland's own Part: `InfusedFarmlandBlock.randomTick`.
struct Farmland;

#[mod_api::sunrise_part]
impl BlockPart for Farmland {
    /// Moisten near water or rain, else dry one step; the template's own tick (which dries to dirt) never runs.
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let Some(keys) = KEYS.get() else {
            return Flow::Cancel;
        };
        let Some(moisture) = moisture(&level.block_states(), event.state) else {
            return Flow::Cancel;
        };
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let near_water = farm_rules::water_scan(pos).any(|pos| {
            level
                .fluid_state(pos)
                .is_some_and(|fluid| fluid.is_in_tag(level.tags(), keys.water) == Some(true))
        });
        let raining = level.is_raining_at([pos[0], pos[1] + 1, pos[2]]);
        if let Some(next) = farm_rules::farmland_tick(moisture, near_water, raining) {
            // A refused write leaves the farmland as it was, as a failed `setBlock` does.
            let _ = level.set_block_property(
                pos,
                MOISTURE,
                &next.to_string(),
                BlockUpdateFlags::CLIENTS,
            );
        }
        Flow::Cancel
    }
}

/// A farmland state's moisture, 0 through [`farm_rules::MAX_MOISTURE`].
fn moisture(states: &impl BlockMetadata, state: BlockState) -> Option<u8> {
    states.property(state, MOISTURE).ok()??.parse().ok()
}

/// The farmland item's `appendHoverText`: "Tier: 6", the tier name in dark purple.
struct FarmlandTooltip;

#[mod_api::sunrise_part]
impl ItemPart for FarmlandTooltip {
    fn tooltip(&self, _: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let name = Text::translate(
            format!("cropTier.{}.{}", seam::NAMESPACE, seam::INSANIUM_TIER),
            vec![],
        )
        .with_style(colored(TIER_TEXT_COLOR));
        let line = Text::translate("tooltip.mysticalagriculture.tier", vec![name])
            .with_style(colored("gray"));
        let _ = event.lines.push((line, u32::MAX));
    }
}

fn colored(color: &str) -> TextStyle {
    let mut style = TextStyle::default();
    style.color = Some(color.into());
    style
}

/// The insanium essence's own Part: `EssenceItem.useOn`, which is `FarmlandConverter.convert`.
struct Essence;

#[mod_api::sunrise_part]
impl ItemPart for Essence {
    /// On a farmland it converts, both sides answer Success and the server writes; elsewhere it passes.
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(client) => {
                target(client, event)?;
                Some(InteractionResult::Success)
            }
            HostSide::Server(server) => {
                let target = target(server, event)?;
                convert(server, event, target);
                Some(InteractionResult::Success)
            }
        }
    }
}

/// The block the essence is used on, when it converts.
struct Target {
    level: LevelRef,
    state: BlockState,
    conversion: Conversion,
}

/// The clicked block and what the essence does to it, read the same way on both sides.
fn target(host: &dyn Host, event: &UseOnEvent<'_>) -> Option<Target> {
    let level = host.player(event.player)?.level(host)?;
    let state = level.block_state(host, event.pos)?;
    let states = host.block_states();
    let soil = Soil::from_block(states.name(state.block()).ok()?);
    let conversion = farm_rules::convert(soil)?;
    Some(Target {
        level,
        state,
        conversion,
    })
}

/// `FarmlandConverter.convert` on the server: the insanium farmland with the old moisture, the sand sound, one essence
/// spent (none for a player with infinite materials, as vanilla restores the count), then the old essence's roll.
fn convert(host: &mut dyn ServerHost, event: &UseOnEvent<'_>, target: Target) {
    let Target {
        level,
        state,
        conversion,
    } = target;
    let Some(converted) = converted_state(host, state) else {
        return;
    };
    let pos = event.pos;
    if !matches!(
        level.set_block(
            host,
            pos,
            converted,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
        ),
        Ok(true)
    ) {
        return;
    }
    let centre = pos.map(|c| f64::from(c) + 0.5);
    level.play_sound(
        host,
        CONVERT_SOUND,
        centre,
        SoundSource::Blocks,
        1.0,
        1.0,
        None,
    );
    if let Some(player) = host.player(event.player)
        && player.has_infinite_materials(host) != Some(true)
    {
        // The hand write refuses only for a stale player, who has nothing left to spend.
        let _ = LivingRef::new(player.entity()).set_hand_item(
            host,
            event.hand,
            event.stack.clone().shrink(1),
        );
    }
    let Some(old) = conversion.pop_old_essence_roll else {
        return;
    };
    // `Math.random()` drawn from the level's own random, as `support`'s Wither roll is.
    let roll = level
        .with_random(host, |random| random.next_double())
        .unwrap_or(1.0);
    if farm_rules::pops_old_essence(roll)
        && let Some(essence) = Identifier::parse(old)
            .ok()
            .and_then(|id| host.item_key(&id))
    {
        // A refused pop (the `block_drops` rule off, a mod keeping it out) drops nothing, as upstream's would.
        let _ = level.pop_resource(host, [pos[0], pos[1] + 1, pos[2]], ItemStack::of(essence));
    }
}

/// The insanium farmland's default state carrying `old`'s moisture.
fn converted_state(host: &dyn Host, old: BlockState) -> Option<BlockState> {
    let states = host.block_states();
    let fresh = states.default_state(KEYS.get()?.farmland).ok()?;
    match states.property(old, MOISTURE).ok()? {
        Some(moisture) => states.with(fresh, MOISTURE, moisture).ok(),
        None => Some(fresh),
    }
}
