//! jeix: JEI's "+" on the wireless crafting terminal (AE2's UseCraftingRecipeTransfer for WirelessCraftingTermMenu and
//! FillCraftingGridFromRecipePacket), and Ctrl + "+" (craft what's missing), as `ct_transfer` does for the crafting
//! terminal block. The terminal is a menu (`wireless`), so JEI asks its part's `menu_transfer`, which keeps the
//! recipe id for the player's tick, with Ctrl as the client last said (`ct_transfer::ctrl_held`).
//!
//! Server rules: in the player's tick the wireless crafting terminal's menu is open (its item in its slot), linked,
//! powered and in range of a working access point (`wireless::checked`, which closes the menu on a failure); the
//! recipe exists and is a crafting recipe that fits the 3x3 grid (`ct_transfer::layout`, by id: nothing but the id
//! comes from the client). The grid's old contents go back first (into the network, the rest into the inventory; if
//! some can't go anywhere they stay and nothing moves), then each cell takes one item its ingredient accepts from the
//! network, else from the inventory. Every move is a storage insert/extract or an inventory transaction, and the
//! grid (the menu's slots, which the item follows) is written in one transaction; a failed write puts what was taken
//! back, so nothing is made twice or lost, and no cell holds more than one.

use crate::cells::*;
use crate::core::KeyType;
use crate::storage::{self, Scope};
use crate::wireless::{self, Kind};
use mod_api::*;
use crate::util::PlaceCopy;
use std::collections::HashMap;

/// The longest recipe id taken.
pub(crate) const MAX_ID: usize = 120;

/// A recipe id JEI may ask for (pure): `namespace:path`, vanilla's id characters, not too long.
pub(crate) fn valid_recipe_id(id: &str) -> bool {
    let Some((ns, path)) = id.split_once(':') else {
        return false;
    };
    !ns.is_empty()
        && !path.is_empty()
        && id.len() <= MAX_ID
        && ns
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-.".contains(c))
        && path
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-./".contains(c))
}

/// Where each cell's item comes from (pure): `(id, from the network)` per cell (None for an empty cell or one nothing
/// fills), and the choices of the cells nothing filled. The network first, then the inventory (`ct_transfer::
/// pick_source`); `network` and `inventory` are counted down.
pub(crate) fn plan_cells(
    cells: &[Option<Vec<String>>],
    network: &mut HashMap<String, i64>,
    inventory: &mut HashMap<String, i64>,
) -> (Vec<Option<(String, bool)>>, Vec<Vec<String>>) {
    let mut plan = Vec::with_capacity(9);
    let mut missing = Vec::new();
    for cell in cells.iter().take(9) {
        match cell {
            None => plan.push(None),
            Some(choices) => match crate::ct_transfer::pick_source(choices, network, inventory) {
                Some(p) => plan.push(Some(p)),
                None => {
                    missing.push(choices.clone());
                    plan.push(None);
                }
            },
        }
    }
    while plan.len() < 9 {
        plan.push(None);
    }
    (plan, missing)
}

/// A kept "+" (`wireless`'s `menu_transfer`), in the player's tick.
pub(crate) fn fill(host: &mut dyn ServerHost, player: u128, ctrl: bool, recipe: &str) {
    if !valid_recipe_id(recipe) {
        return;
    }
    let Some((s, _)) = wireless::checked(host, player) else {
        return;
    };
    if s.kind != Kind::WirelessCrafting {
        return;
    }
    let Some(wap) = s.wap else { return };
    let Some(cells) = crate::ct_transfer::layout(&*host, recipe) else {
        return;
    };
    let scope = Scope::Grid(wap);

    // The old grid back: out of the menu in one transaction, then into the network, the rest into the inventory.
    let Some(old) = wireless::grid_now(host, player) else { return };
    if old.iter().any(Option::is_some) {
        let empty: Vec<Option<ItemStack>> = vec![None; 9];
        if !wireless::set_grid_now(host, player, &empty) {
            return;
        }
        let mut left: Vec<Option<ItemStack>> = vec![None; 9];
        for (i, cell) in old.iter().enumerate() {
            let Some(st) = cell else { continue };
            let key = key_of(&*host, st);
            let count = st.count();
            let stored = storage::insert(host, scope, None, &key, i64::from(count))
                .clamp(0, i64::from(count)) as u32;
            let rest = count - stored;
            if rest > 0 && !crate::ct_transfer::give(host, player, st, rest) {
                left[i] = with_count(st, rest);
            }
        }
        if left.iter().any(Option::is_some) {
            // No room for all of it: what is left goes back into the grid, and nothing moves (as the block's).
            if !wireless::set_grid_now(host, player, &left) {
                for st in left.into_iter().flatten() {
                    wireless::give_back(host, player, st);
                }
            }
            return;
        }
    }

    // What the network and the inventory hold of the choices (not the terminal's own slot).
    let wanted: std::collections::HashSet<String> =
        cells.iter().flatten().flatten().cloned().collect();
    let mut network: HashMap<String, i64> = HashMap::new();
    for (k, n) in storage::contents(host, scope, None) {
        if k.key_type() == KeyType::Items && k.components().is_empty() && wanted.contains(k.id()) {
            *network.entry(k.id().to_owned()).or_default() += n;
        }
    }
    let mut inventory: HashMap<String, i64> = HashMap::new();
    let mut inv_slots: Vec<(i32, ItemStack, u32)> = Vec::new();
    for slot in (0..36).filter(|slot| *slot != s.slot) {
        if let Some(st) = (ItemPlace::PlayerSlot { player, slot }).stack_owned(host)
            && wanted.contains(sid(&st))
        {
            *inventory.entry(sid(&st).to_owned()).or_default() += i64::from(st.count());
            let n = st.count();
            inv_slots.push((slot, st, n));
        }
    }
    let (plan, mut missing) = plan_cells(&cells, &mut network, &mut inventory);
    let mut grid: Vec<Option<ItemStack>> = vec![None; 9];
    for (i, p) in plan.iter().enumerate() {
        let Some((id, from_network)) = p else {
            continue;
        };
        let got = if *from_network {
            new_stack(&*host, id, 1).and_then(|one| {
                let key = key_of(&*host, &one);
                (storage::extract(host, scope, None, &key, 1) == 1).then_some(one)
            })
        } else {
            crate::ct_transfer::take_one(host, player, &mut inv_slots, id)
        };
        match got {
            Some(one) => grid[i] = Some(one),
            None => missing.extend(cells.get(i).cloned().flatten()),
        }
    }
    if grid.iter().any(Option::is_some) && !wireless::set_grid_now(host, player, &grid) {
        // The menu went (it was checked this tick: not expected): everything back where it can go.
        for one in grid.into_iter().flatten() {
            let key = key_of(&*host, &one);
            if storage::insert(host, scope, None, &key, 1) < 1 {
                wireless::give_back(host, player, one);
            }
        }
        return;
    }
    // Ctrl: the missing ingredients the network can craft, one plan after the other (CraftConfirmMenu).
    if ctrl && !missing.is_empty() {
        let dim = host.dimension();
        let craftables: std::collections::HashSet<String> = crate::autocraft::craftables(dim, wap)
            .0
            .into_iter()
            .filter(|k| k.key_type() == KeyType::Items && k.components().is_empty())
            .map(|k| k.id().to_owned())
            .collect();
        let list = crate::ct_transfer::to_craft(&missing, &|id| craftables.contains(id));
        // CraftConfirmMenu.openWithCraftingList: the confirm menu for the first, the rest after it.
        let keys: Vec<(crate::core::AeKey, i64)> = list.into_iter().filter_map(|(id, n)| Some((key_of(&*host, &new_stack(&*host, &id, 1)?), n))).collect();
        crate::submenu::open_confirm_list(host, player, keys);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn recipe_ids_from_the_client() {
        assert!(valid_recipe_id("minecraft:oak_planks"));
        assert!(valid_recipe_id("ae2:network/cables/glass_fluix"));
        assert!(!valid_recipe_id("oak_planks"));
        assert!(!valid_recipe_id("minecraft:"));
        assert!(!valid_recipe_id(":x"));
        assert!(!valid_recipe_id("Minecraft:Oak"));
        assert!(!valid_recipe_id("a:b c"));
        assert!(!valid_recipe_id("a:../x
"));
        assert!(!valid_recipe_id(&format!("a:{}", "x".repeat(MAX_ID))));
    }

    /// Each cell takes one item, the network's first; what nothing has is missing; empty cells stay empty.
    #[test]
    fn grid_fill_plan() {
        let cells = vec![
            Some(ids(&["a:plank"])),
            Some(ids(&["a:plank"])),
            None,
            Some(ids(&["a:gem", "a:plank"])),
            Some(ids(&["a:stone"])),
            None,
            None,
            None,
            None,
        ];
        let mut net: HashMap<String, i64> = [("a:plank".to_owned(), 1)].into_iter().collect();
        let mut inv: HashMap<String, i64> = [("a:plank".to_owned(), 2)].into_iter().collect();
        let (plan, missing) = plan_cells(&cells, &mut net, &mut inv);
        assert_eq!(plan.len(), 9);
        assert_eq!(plan[0], Some(("a:plank".to_owned(), true)));
        assert_eq!(plan[1], Some(("a:plank".to_owned(), false)));
        assert_eq!(plan[2], None);
        assert_eq!(plan[3], Some(("a:plank".to_owned(), false)));
        assert_eq!(plan[4], None);
        assert_eq!(missing, vec![ids(&["a:stone"])]);
        // Nothing is counted twice: all three planks used, none left.
        assert_eq!(net["a:plank"] + inv["a:plank"], 0);
        assert!(plan.iter().flatten().count() <= 9);
    }
}
