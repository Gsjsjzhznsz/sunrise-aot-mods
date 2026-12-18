//! The trailing Parts on Mystical Agriculture's two fertilizers: their use on a tier-6 crop, per [`fert_rules`].
//!
//! The parent's own Part answers first (dependency order) and steps aside for the six crops, which
//! it tags `#mysticalagriculture:addon_crops`; every other block gets `None` here, so the parent's
//! and vanilla's behaviour are untouched.

use std::sync::OnceLock;

use mod_api::{
    BlockKey, BlockMetadata, BlockState, BlockUpdateFlags, Host, HostBlockStates, HostSide,
    InteractionResult, ItemPart, LevelRef, LivingRef, Registrar, ServerHost, UseOnEvent,
};

use crate::config;
use crate::fert_rules::{self, Action, Fertilizer};
use crate::runtime::{self, Crop};
use crate::seam::ma;

/// The state property a crop's age is read from (vanilla `CropBlock.AGE`).
const AGE: &str = "age";

/// `setBlock(…, 2)`, as `CropBlock.growCrops` and the mystical fertilizer write.
const CLIENTS: BlockUpdateFlags = BlockUpdateFlags::from_bits_retain(2);

/// The six crop blocks, resolved once in [`register`] and indexed like `runtime::CROPS`.
static CROP_BLOCKS: OnceLock<[BlockKey; runtime::CROPS.len()]> = OnceLock::new();

/// Resolve the six crops and attach one Part to each of the parent's fertilizers.
pub(crate) fn register(r: &mut dyn Registrar) {
    let blocks = std::array::from_fn(|index| r.block_key(runtime::CROPS[index].block));
    let _ = CROP_BLOCKS.set(blocks);
    let essence = r.item_key(ma::FERTILIZED_ESSENCE);
    r.item_part(essence, Fertilizing(Fertilizer::Essence));
    let mystical = r.item_key(ma::MYSTICAL_FERTILIZER);
    r.item_part(mystical, Fertilizing(Fertilizer::Mystical));
}

/// Both fertilizers' `useOn` on a tier-6 crop.
struct Fertilizing(Fertilizer);

#[mod_api::sunrise_part]
impl ItemPart for Fertilizing {
    /// The client predicts a valid target; the server applies the plan.
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(host) => {
                let host: &dyn Host = host;
                let level = host.player(event.player)?.level(host)?;
                let target = target(host, level, event.pos)?;
                fert_rules::is_target(target.age, target.can_grow)
                    .then_some(InteractionResult::Success)
            }
            HostSide::Server(host) => apply(host, self.0, event),
        }
    }
}

/// The tier-6 crop at a click: its age and `MysticalCropBlock.canGrow`.
struct Target {
    state: BlockState,
    age: u8,
    can_grow: bool,
}

/// The crop at `pos`, or `None` for any block that is not one of the six.
fn target(host: &dyn Host, level: LevelRef, [x, y, z]: [i32; 3]) -> Option<Target> {
    let state = level.block_state(host, [x, y, z])?;
    let crop = crop_of(state)?;
    let states = host.block_states();
    let age = states.property(state, AGE).ok()??.parse().ok()?;
    let name = |pos| {
        level
            .block_state(host, pos)
            .and_then(|below: BlockState| states.name(below.block()).ok())
            .unwrap_or_default()
    };
    let can_grow = runtime::can_grow(
        crop,
        name([x, y - 2, z]),
        name([x, y - 1, z]),
        runtime::REQUIRES_EFFECTIVE_FARMLAND,
    );
    Some(Target {
        state,
        age,
        can_grow,
    })
}

/// The tier-6 crop whose block `state` is.
fn crop_of(state: BlockState) -> Option<Crop> {
    let block = state.block();
    let index = CROP_BLOCKS.get()?.iter().position(|&key| key == block)?;
    Some(runtime::CROPS[index])
}

/// One server-side use: grow the crop when the tier allows it, spend one, and send the growth event.
fn apply(
    host: &mut dyn ServerHost,
    fertilizer: Fertilizer,
    event: &UseOnEvent<'_>,
) -> Option<InteractionResult> {
    let level = host.player(event.player)?.level(&*host)?;
    let target = target(&*host, level, event.pos)?;
    let fertilizable = config::current().fertilizable_tier6_crops;
    let action = level.with_random(host, |random| {
        fert_rules::plan(
            fertilizer,
            target.age,
            target.can_grow,
            fertilizable,
            || random.next_double(),
        )
    })?;
    match action {
        Action::Pass => return None,
        Action::Spend => {}
        Action::Grow(age) => {
            let grown = host
                .block_states()
                .with(target.state, AGE, &age.to_string())
                .ok()?;
            let _ = level.set_block(host, event.pos, grown, CLIENTS);
        }
    }
    spend(host, event);
    let _ = level.level_event(host, fert_rules::PLANT_GROWTH_EVENT, event.pos, 0);
    Some(InteractionResult::Success)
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
