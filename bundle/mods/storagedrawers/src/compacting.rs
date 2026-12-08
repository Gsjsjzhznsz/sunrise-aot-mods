//! The compacting drawer's tiers (TileEntityDrawersComp.populateSlots, findHigherTier, findLowerTier,
//! CompTierRegistry): up to two tiers above the item (what 3x3, else 2x2, of it crafts into, when one of that
//! crafts back into the same count of it) and the tiers below (what one of it crafts into, when that many craft back
//! into it). The registry's fixed pairs come first, as in Java.

use crate::util::*;
use mod_api::*;

/// CompTierRegistry's defaults: (upper, lower, rate).
const REGISTRY: [(&str, &str, i32); 8] = [
    ("minecraft:clay", "minecraft:clay_ball", 4),
    ("minecraft:snow_block", "minecraft:snowball", 4),
    ("minecraft:glowstone", "minecraft:glowstone_dust", 4),
    ("minecraft:bricks", "minecraft:brick", 4),
    ("minecraft:nether_bricks", "minecraft:nether_brick", 4),
    ("minecraft:quartz_block", "minecraft:quartz", 4),
    ("minecraft:melon", "minecraft:melon_slice", 9),
    ("minecraft:sandstone", "minecraft:sand", 4),
];

fn crafting() -> Identifier {
    Identifier::parse("minecraft:crafting").expect("a valid id")
}

fn craft(host: &dyn Host, grid: u32, stack: &ItemStack) -> Option<ItemStack> {
    let level = here(host)?;
    let one = with_count(stack, 1)?;
    let slots = vec![Some(one); (grid * grid) as usize];
    let input = RecipeInput::Crafting { width: grid, height: grid, slots };
    level.recipe_for(host, &crafting(), &input).ok().flatten().map(|m| m.output)
}

/// findHigherTier: (the upper item, its rate).
fn higher(host: &dyn Host, stack: &ItemStack) -> Option<(ItemStack, i32)> {
    let id = stack_id(stack);
    if let Some((u, _, r)) = REGISTRY.iter().find(|(_, l, _)| *l == id) {
        return Some((new_stack(u, 1)?, *r));
    }
    for grid in [3u32, 2] {
        let Some(up) = craft(host, grid, stack) else { continue };
        let size = (grid * grid) as i32;
        // The back check: one of it crafts into `size` of the original.
        let back = craft(host, 1, &up);
        if back.is_some_and(|b| b.count() as i32 == size && same(&with_count(&b, 1).unwrap_or(b.clone()), &with_count(stack, 1).unwrap_or(stack.clone())))
        {
            return Some((with_count(&up, 1)?, size));
        }
        // A forward match that fails its back check ends the search (Java tries 2x2 only without a 3x3 match).
        return None;
    }
    None
}

/// findLowerTier: (the lower item, its rate).
fn lower(host: &dyn Host, stack: &ItemStack) -> Option<(ItemStack, i32)> {
    let id = stack_id(stack);
    if let Some((_, l, r)) = REGISTRY.iter().find(|(u, _, _)| *u == id) {
        return Some((new_stack(l, 1)?, *r));
    }
    let down = craft(host, 1, stack)?;
    let n = down.count() as i32;
    let grid = match n {
        9 => 3,
        4 => 2,
        _ => return None,
    };
    let unit = with_count(&down, 1)?;
    let up = craft(host, grid, &unit)?;
    let one = with_count(stack, 1)?;
    (same(&with_count(&up, 1)?, &one)).then_some((unit, n))
}

/// populateSlots: the tiers from the top, each with its conversion rate to the smallest.
pub(crate) fn tiers(host: &dyn Host, stack: &ItemStack) -> Vec<(ItemStack, i32)> {
    let Some(base) = with_count(stack, 1) else { return Vec::new() };
    let mut out: Vec<(ItemStack, i32)> = Vec::new();
    if let Some((u1, c1)) = higher(host, &base) {
        if let Some((u2, c2)) = higher(host, &u1) {
            out.push((u2, c2 * c1));
        }
        out.push((u1, c1));
    }
    out.push((base.clone(), 1));
    if out.len() == 3 {
        return out;
    }
    let Some((l1, r1)) = lower(host, &base) else { return out };
    for t in &mut out {
        t.1 *= r1;
    }
    out.push((l1.clone(), 1));
    if out.len() == 3 {
        return out;
    }
    if let Some((l2, r2)) = lower(host, &l1) {
        for t in &mut out {
            t.1 *= r2;
        }
        out.push((l2, 1));
    }
    out
}
