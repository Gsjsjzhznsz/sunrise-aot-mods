// SPDX-License-Identifier: GPL-3.0-or-later
//! Client rendering for every chest tier.
//!
//! The body and animated lid are submitted as ordinary model elements; a
//! crystal chest additionally floats up to eight items read from the synced
//! `top_items` list.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use ironchest_core::{ChestTier, ItemDisplay, tier_by_block_id};
use mod_api::{
    BlockEntityDataView, BlockEntityDrawContext, ClientHost, CubeFace, HostBlockStates, Identifier,
    ItemDisplayContext, ItemStack,
};

/// Client-only lid animation state, keyed by block position.
fn lids() -> &'static Mutex<HashMap<[i32; 3], f32>> {
    static LIDS: OnceLock<Mutex<HashMap<[i32; 3], f32>>> = OnceLock::new();
    LIDS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Ease one chest's lid toward `target` (0 closed, 1 open).
pub fn update_lid(pos: [i32; 3], target: f32) {
    let mut map = lids().lock().unwrap_or_else(|error| error.into_inner());
    let angle = map.entry(pos).or_insert(0.0);
    let step = 0.18;
    if *angle < target {
        *angle = (*angle + step).min(target);
    } else if *angle > target {
        *angle = (*angle - step).max(target);
    }
}

/// Forget a chest that unloaded.
pub fn forget_lid(pos: [i32; 3]) {
    let mut map = lids().lock().unwrap_or_else(|error| error.into_inner());
    map.remove(&pos);
}

fn lid_angle(pos: [i32; 3]) -> f32 {
    lids()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .get(&pos)
        .copied()
        .unwrap_or(0.0)
}

/// Draw one chest block entity.
pub fn submit(
    host: &dyn ClientHost,
    pos: [i32; 3],
    block: &str,
    state: mod_api::BlockState,
    entity: BlockEntityDataView<'_>,
    draw: &mut dyn BlockEntityDrawContext,
) {
    let Some(tier) = tier_by_block_id(block) else {
        return;
    };
    let texture = tier.spec().texture;
    let side = format!("ironchest:block/{texture}_side");
    let top = format!("ironchest:block/{texture}_top");
    let front = format!("ironchest:block/{texture}_front");
    let latch = format!("ironchest:block/{texture}_latch");
    let interior = format!("ironchest:block/{texture}_interior");

    draw.push();
    let states = host.block_states();
    let facing = state
        .property(&states, "facing")
        .ok()
        .flatten()
        .unwrap_or("north");
    draw.rotate_about([0.0, 1.0, 0.0], facing_degrees(facing), [0.5, 0.5, 0.5]);

    // Base body: 14x14x9, with a dark interior visible once the lid lifts.
    let base_up = if tier == ChestTier::Crystal {
        None
    } else {
        Some(CubeFace::new(&interior))
    };
    draw.cube(
        [1.0, 0.0, 1.0],
        [15.0, 9.0, 15.0],
        [
            Some(CubeFace::new(&side)),
            base_up,
            Some(CubeFace::new(&front)),
            Some(CubeFace::new(&side)),
            Some(CubeFace::new(&side)),
            Some(CubeFace::new(&side)),
        ],
        0xFFFFFF,
    );

    // Lid: 14x14x5, hinged at the rear (south) edge. The front points toward
    // -Z, so +90 degrees around +X lifts it out of the base.
    // The latch is drawn inside the same transform so it lifts with the lid.
    let angle = lid_angle(pos);
    draw.push();
    draw.rotate_about(
        [1.0, 0.0, 0.0],
        90.0 * angle,
        [0.5, 9.0 / 16.0, 15.0 / 16.0],
    );
    draw.cube(
        [1.0, 9.0, 1.0],
        [15.0, 14.0, 15.0],
        [
            // No bottom face: it would be coplanar with the base interior.
            None,
            Some(CubeFace::new(&top)),
            Some(CubeFace::new(&front)),
            Some(CubeFace::new(&side)),
            Some(CubeFace::new(&side)),
            Some(CubeFace::new(&side)),
        ],
        0xFFFFFF,
    );
    draw.cube(
        [7.0, 7.0, 0.0],
        [9.0, 11.0, 1.0],
        [
            Some(CubeFace::new(&latch).with_uv([5.0, 2.0, 11.0, 6.0])),
            Some(CubeFace::new(&latch).with_uv([5.0, 10.0, 11.0, 14.0])),
            Some(CubeFace::new(&latch).with_uv([5.0, 2.0, 11.0, 14.0])),
            Some(CubeFace::new(&latch).with_uv([5.0, 2.0, 11.0, 14.0])),
            Some(CubeFace::new(&latch).with_uv([5.0, 2.0, 11.0, 14.0])),
            Some(CubeFace::new(&latch).with_uv([5.0, 2.0, 11.0, 14.0])),
        ],
        0xFFFFFF,
    );
    draw.pop();
    draw.pop();

    if tier == ChestTier::Crystal {
        render_floating_items(host, pos, draw, &entity, facing);
    }
}

fn facing_degrees(facing: &str) -> f32 {
    // Minecraft blockstate `y` is clockwise seen from above, while
    // `rotate_about` is counterclockwise from the axis' positive end.
    // East and west therefore need the opposite sign to the blockstate table.
    match facing {
        "east" => -90.0,
        "south" => 180.0,
        "west" => 90.0,
        _ => 0.0,
    }
}

fn render_floating_items(
    host: &dyn ClientHost,
    pos: [i32; 3],
    draw: &mut dyn BlockEntityDrawContext,
    entity: &BlockEntityDataView<'_>,
    facing: &str,
) {
    let items = crate::nbt::parse_top_items(entity.nbt());
    if items.is_empty() {
        return;
    }
    let owner_yaw = facing_degrees(facing);
    let time = draw.animation_time() as f32;
    for (index, display) in items.iter().enumerate().take(8) {
        let Some(item) = resolve_item(host, display) else {
            continue;
        };
        let shelf = index / 4;
        let column = index % 4;
        let x = 0.28 + 0.15 * column as f32;
        let y = if shelf == 0 { 0.52 } else { 0.76 };
        let z = 0.5;
        draw.push();
        draw.translate([x, y, z]);
        draw.rotate_about(
            [0.0, 1.0, 0.0],
            time * 22.0 + index as f32 * 45.0,
            [0.0, 0.0, 0.0],
        );
        draw.scale([0.32, 0.32, 0.32]);
        draw.item(
            &item,
            ItemDisplayContext::Fixed,
            Some(owner_yaw),
            (pos[0] ^ pos[2]) + index as i32,
        );
        draw.pop();
    }
}

fn resolve_item(host: &dyn ClientHost, display: &ItemDisplay) -> Option<ItemStack> {
    let id = Identifier::parse_namespaced(&display.item)?;
    let key = host.item_key(&id)?;
    ItemStack::new(key, display.count)
}
