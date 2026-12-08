//! The special crafting recipes (RecipeEnhanceBackpack, RecipeRecolorBackpack, RecipeIntelligentWorkbenchBackpack):
//! each keeps the backpack's data, so what it holds stays with it.

use crate::kinds::*;
use crate::store::{INTELLIGENT, UID};
use crate::util::*;
use mod_api::*;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Item keys of the items these recipes read, by id (filled at registration, when keys resolve).
static IDS: OnceLock<HashMap<ItemKey, String>> = OnceLock::new();
static KEYS: OnceLock<HashMap<String, ItemKey>> = OnceLock::new();

/// The 1.7.10 dye damages (ItemDye: 0 black ... 15 white) as 26.3 items: each dye, and the four items that were
/// dyes then (ink sac, lapis lazuli, cocoa beans, bone meal).
pub fn dye_color(id: &str) -> Option<u8> {
    let extra = [("minecraft:ink_sac", "black"), ("minecraft:lapis_lazuli", "blue"), ("minecraft:cocoa_beans", "brown"), ("minecraft:bone_meal", "white")];
    let name = extra.iter().find(|(i, _)| *i == id).map(|(_, c)| *c).or_else(|| id.strip_prefix("minecraft:")?.strip_suffix("_dye"))?;
    COLORS.iter().position(|c| *c == name).map(|i| i as u8 + 1)
}

pub fn watched_ids() -> Vec<String> {
    let mut v: Vec<String> = Kind::all().into_iter().map(Kind::id).collect();
    v.push(BOUND_LEATHER.into());
    v.push(TANNED_LEATHER.into());
    v.push("minecraft:leather".into());
    v.push("minecraft:writable_book".into());
    for c in COLORS {
        v.push(format!("minecraft:{c}_dye"));
    }
    for i in ["minecraft:ink_sac", "minecraft:lapis_lazuli", "minecraft:cocoa_beans", "minecraft:bone_meal"] {
        v.push(i.into());
    }
    v
}

pub fn remember(keys: Vec<(String, ItemKey)>) {
    let _ = IDS.set(keys.iter().map(|(i, k)| (*k, i.clone())).collect());
    let _ = KEYS.set(keys.into_iter().collect());
}

fn id(stack: &ItemStack) -> &'static str {
    IDS.get().and_then(|m| m.get(&stack.item())).map_or("", String::as_str)
}

pub fn key(id: &str) -> Option<ItemKey> {
    KEYS.get()?.get(id).copied()
}

/// The same stack as another item (`setItemDamage` on the 1.7.10 one): its data kept.
fn as_item(stack: &ItemStack, kind: Kind) -> Option<ItemStack> {
    let mut out = ItemStack::new(key(&kind.id())?, 1)?;
    if let Some(c) = stack.components() {
        let _ = out.set_components(c.as_nbt().clone());
    }
    Some(out)
}

#[derive(Clone, Copy)]
pub enum Special {
    Enhance,
    Recolor,
    Intelligent,
}

impl Special {
    fn result(self, grid: &CraftingGrid) -> Option<ItemStack> {
        match self {
            Special::Enhance => {
                // All nine filled: a backpack below big in the middle, tanned leather around it.
                if grid.width != 3 || grid.height != 3 {
                    return None;
                }
                let mut backpack = None;
                for (i, cell) in grid.cells.iter().enumerate() {
                    let s = cell.as_ref()?;
                    if i == 4 {
                        // The workbench backpack has no middle size (its damage 117 was no item), so only the
                        // backpacks themselves grow.
                        let Some(Kind::Normal { tier, color }) = Kind::from_id(id(s)) else { return None };
                        if tier > 1 {
                            return None;
                        }
                        backpack = Some((s, Kind::Normal { tier: tier + 1, color }));
                    } else if id(s) != TANNED_LEATHER {
                        return None;
                    }
                }
                let (s, kind) = backpack?;
                as_item(s, kind)
            }
            Special::Recolor => {
                let mut backpack = None;
                let mut dye: Option<&ItemStack> = None;
                for s in grid.cells.iter().flatten() {
                    let i = id(s);
                    if let Some(k @ Kind::Normal { .. }) = Kind::from_id(i) {
                        if backpack.is_some() {
                            return None;
                        }
                        backpack = Some((s, k));
                    } else if dye_color(i).is_some() || i == "minecraft:leather" || i == TANNED_LEATHER {
                        if dye.is_some() {
                            return None;
                        }
                        dye = Some(s);
                    } else {
                        return None;
                    }
                }
                let ((s, Kind::Normal { tier, .. }), dye) = (backpack?, dye?) else { return None };
                let d = id(dye);
                if tier != 0 && d == "minecraft:leather" {
                    return None;
                }
                if tier == 0 && d == TANNED_LEATHER {
                    return None;
                }
                as_item(s, Kind::Normal { tier, color: dye_color(d).unwrap_or(0) })
            }
            Special::Intelligent => {
                let mut backpack = None;
                let mut book = false;
                for s in grid.cells.iter().flatten() {
                    match Kind::from_id(id(s)) {
                        Some(Kind::Workbench { .. }) => {
                            if backpack.is_some() {
                                return None;
                            }
                            backpack = Some(s);
                        }
                        _ if id(s) == "minecraft:writable_book" => {
                            if book {
                                return None;
                            }
                            book = true;
                        }
                        _ => return None,
                    }
                }
                let s = backpack?;
                if !book {
                    return None;
                }
                let mut out = s.clone();
                let _ = out.set_count(1);
                let mut tag = custom_data(&out);
                set_b(&mut tag, INTELLIGENT, true);
                let _ = out.set(&CustomData, tag);
                Some(out)
            }
        }
    }
}

impl CraftingRecipeKind for Special {
    type Value = ();

    fn decode(&self, _json: &str) -> Result<(), String> {
        Ok(())
    }

    fn write(&self, _value: &()) -> Result<String, String> {
        Ok("{\"category\":\"equipment\"}".to_owned())
    }

    fn matches(&self, _context: &dyn LoopContext, _value: &(), grid: CraftingGrid) -> bool {
        self.result(&grid).is_some()
    }

    fn assemble(&self, _context: &dyn LoopContext, _value: &(), grid: CraftingGrid) -> Option<ItemStack> {
        self.result(&grid)
    }
}

/// Whether a stack already carries a backpack's UUID (kept by these recipes).
pub fn has_uid(stack: &ItemStack) -> bool {
    has(&custom_data(stack), UID)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dyes_map_to_the_1_7_10_order() {
        assert_eq!(dye_color("minecraft:black_dye"), Some(1));
        assert_eq!(dye_color("minecraft:ink_sac"), Some(1));
        assert_eq!(dye_color("minecraft:white_dye"), Some(16));
        assert_eq!(dye_color("minecraft:light_blue_dye"), Some(13));
        assert_eq!(dye_color("minecraft:leather"), None);
    }
}
