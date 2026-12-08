//! The Sigil of Suppression (milestone 3): ItemSigilSuppression, BlockSpectral and TileSpectral.
//!
//! While on, the sigil turns every liquid block within 5.5 blocks of its holder (a ball about the player's position,
//! cast to whole numbers as Java's `(int)` does) into a spectral block that keeps the liquid, and keeps the ones
//! there from leaking. A spectral block is solid for 100 ticks, then leaking for 100, then gives its liquid back;
//! the sigil's touch turns a leaking one solid again. Its upkeep is 400 LP every 5 seconds.
//!
//! Differences: Java's two stages are scheduled block ticks; the block entity counts them instead (`bmTicks`), and a
//! refreshed block's solid stage starts anew. (sunrise#6215 now schedules ticks; moving to it is a later step.)
//! The liquid is kept as its block id and `level` (Java: the whole state, `BlockState`).

use crate::util::*;
use mod_api::*;

pub const SPECTRAL: &str = "bloodmagic:spectral";
/// BlockSpectral.DECAY_RATE.
const DECAY: i32 = 100;

/// ItemSigilSuppression.onSigilUpdate.
pub fn suppress(host: &mut dyn ServerHost, p: PlayerRef) {
    let (Some(level), Some(at)) = (p.level(&*host), p.entity().position(&*host)) else { return };
    let centre = [at[0] as i32, at[1] as i32, at[2] as i32];
    let radius = 5;
    let limit = (radius as f32 + 0.5) * (radius as f32 + 0.5);
    for i in -radius..=radius {
        for j in -radius..=radius {
            for k in -radius..=radius {
                if (i * i + j * j + k * k) as f32 >= limit {
                    continue;
                }
                create_or_refresh(host, level, [centre[0] + i, centre[1] + j, centre[2] + k]);
            }
        }
    }
}

/// TileSpectral.createOrRefreshSpectralBlock.
fn create_or_refresh(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let Some(state) = level.block_state(&*host, pos) else { return };
    if host.block_states().is_air(state).unwrap_or(true) {
        return;
    }
    let Some(id) = block_id(&*host, level, pos) else { return };
    if id == SPECTRAL {
        if state.property(&host.block_states(), "spectral") == Ok(Some("leaking"))
            && let Some(solid) = host.block_state_id("bloodmagic:spectral[spectral=solid]")
        {
            let _ = level.set_block(host, pos, solid, BlockUpdateFlags::from_bits_retain(0));
            if let Some(entity) = host.block_entity(level, pos) {
                let mut tag = Compound::new();
                set_i(&mut tag, "bmTicks", 0);
                let _ = entity.merge_data(host, tag);
            }
        }
        return;
    }
    // isFluidBlock: a LiquidBlock, the block of a fluid's own (not a waterlogged block).
    let states = host.block_states();
    let liquid = state.fluid_state(&states).is_some_and(|f| !f.is_empty() && host.fluid_states().legacy_block(f) == Some(state));
    if !liquid {
        return;
    }
    let level_value = state.property(&states, "level").ok().flatten().unwrap_or("0").to_owned();
    let Some(solid) = host.block_state_id("bloodmagic:spectral[spectral=solid]") else { return };
    if !matches!(level.set_block(host, pos, solid, BlockUpdateFlags::from_bits_retain(3)), Ok(true)) {
        return;
    }
    if let Some(entity) = host.block_entity(level, pos) {
        let mut tag = Compound::new();
        set_s(&mut tag, "bmBlock", &format!("{id}[level={level_value}]"));
        set_i(&mut tag, "bmTicks", 0);
        let _ = entity.merge_data(host, tag);
    }
}

/// BlockSpectral.tick, counted by the block entity: solid to leaking, then the liquid back.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, fields: &mut item::containers::ModBlockEntityFields) {
    let ticks = get_i(&fields.nbt, "bmTicks") + 1;
    set_i(&mut fields.nbt, "bmTicks", ticks);
    if ticks < DECAY {
        return;
    }
    let Some(state) = level.block_state(&*host, pos) else { return };
    let leaking = state.property(&host.block_states(), "spectral") == Ok(Some("leaking"));
    if !leaking {
        if let Some(next) = host.block_state_id("bloodmagic:spectral[spectral=leaking]") {
            set_i(&mut fields.nbt, "bmTicks", 0);
            let _ = level.set_block(host, pos, next, BlockUpdateFlags::from_bits_retain(3));
        }
        return;
    }
    // TileSpectral.revertToFluid (nothing stored: the spectral block stays, as Java's).
    let stored = get_s(&fields.nbt, "bmBlock");
    if let Some(back) = (!stored.is_empty()).then(|| host.block_state_id(&stored)).flatten() {
        let _ = level.set_block(host, pos, back, BlockUpdateFlags::from_bits_retain(3));
    }
}
