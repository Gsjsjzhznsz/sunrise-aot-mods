// Storage Delight for Horizon — the storage-furniture model (pure).
//
// Ported from Storage Delight 26.07.01-1.21.11 (axperty/storagedelight, MIT)
// for Minecraft 26.3. Upstream source was read for behaviour only; this is a
// clean-room Rust rewrite. The model now covers every block upstream registers:
// twelve wood families of barrel-like 27-slot containers (drawers, drawers with
// doors/books, small drawers, bookshelves with doors, glass cabinets, cabinets
// with glass/single doors and six countertop cabinets per wood), plus the
// pale-oak-only `pale_oak_cabinet`. The ids, container shape and menu layout
// live here so the native glue and the content generator share one source of
// truth.
//
// Upstream `BlockRegistry` gives every one of these blocks
// `BlockBehaviour.Properties.ofFullCopy(Blocks.BARREL)` and a
// `RandomizableContainerBlockEntity` with 27 slots and `ChestMenu.threeRows`.
// `oak_pantry_cabinet` has assets upstream but is not registered; it is not
// part of the port.

/// The mod id.
pub const MOD_ID: &str = "storagedelight";

/// The twelve wood families, in upstream's `BlockRegistry` order.
pub const FAMILIES: &[&str] = &[
    "oak", "birch", "spruce", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak",
    "bamboo", "crimson", "warped",
];

/// Every block upstream registers, in `BlockRegistry` order: fourteen furniture
/// kinds per family, and pale oak's extra `pale_oak_cabinet` (169 in total).
pub const BLOCKS: &[&str] = &[
    "storagedelight:oak_drawer",
    "storagedelight:oak_drawer_with_door",
    "storagedelight:oak_drawer_with_books",
    "storagedelight:small_oak_drawers",
    "storagedelight:oak_bookshelf_with_door",
    "storagedelight:glass_oak_cabinet",
    "storagedelight:oak_cabinet_with_glass_doors",
    "storagedelight:oak_single_door_cabinet",
    "storagedelight:oak_cabinet_with_polished_deepslate_countertop",
    "storagedelight:oak_cabinet_with_polished_andesite_countertop",
    "storagedelight:oak_cabinet_with_polished_tuff_countertop",
    "storagedelight:oak_cabinet_with_polished_blackstone_countertop",
    "storagedelight:oak_cabinet_with_polished_diorite_countertop",
    "storagedelight:oak_cabinet_with_stone_bricks_countertop",
    "storagedelight:birch_drawer",
    "storagedelight:birch_drawer_with_door",
    "storagedelight:birch_drawer_with_books",
    "storagedelight:small_birch_drawers",
    "storagedelight:birch_bookshelf_with_door",
    "storagedelight:glass_birch_cabinet",
    "storagedelight:birch_cabinet_with_glass_doors",
    "storagedelight:birch_single_door_cabinet",
    "storagedelight:birch_cabinet_with_polished_deepslate_countertop",
    "storagedelight:birch_cabinet_with_polished_andesite_countertop",
    "storagedelight:birch_cabinet_with_polished_tuff_countertop",
    "storagedelight:birch_cabinet_with_polished_blackstone_countertop",
    "storagedelight:birch_cabinet_with_polished_diorite_countertop",
    "storagedelight:birch_cabinet_with_stone_bricks_countertop",
    "storagedelight:spruce_drawer",
    "storagedelight:spruce_drawer_with_door",
    "storagedelight:spruce_drawer_with_books",
    "storagedelight:small_spruce_drawers",
    "storagedelight:spruce_bookshelf_with_door",
    "storagedelight:glass_spruce_cabinet",
    "storagedelight:spruce_cabinet_with_glass_doors",
    "storagedelight:spruce_single_door_cabinet",
    "storagedelight:spruce_cabinet_with_polished_deepslate_countertop",
    "storagedelight:spruce_cabinet_with_polished_andesite_countertop",
    "storagedelight:spruce_cabinet_with_polished_tuff_countertop",
    "storagedelight:spruce_cabinet_with_polished_blackstone_countertop",
    "storagedelight:spruce_cabinet_with_polished_diorite_countertop",
    "storagedelight:spruce_cabinet_with_stone_bricks_countertop",
    "storagedelight:jungle_drawer",
    "storagedelight:jungle_drawer_with_door",
    "storagedelight:jungle_drawer_with_books",
    "storagedelight:small_jungle_drawers",
    "storagedelight:jungle_bookshelf_with_door",
    "storagedelight:glass_jungle_cabinet",
    "storagedelight:jungle_cabinet_with_glass_doors",
    "storagedelight:jungle_single_door_cabinet",
    "storagedelight:jungle_cabinet_with_polished_deepslate_countertop",
    "storagedelight:jungle_cabinet_with_polished_andesite_countertop",
    "storagedelight:jungle_cabinet_with_polished_tuff_countertop",
    "storagedelight:jungle_cabinet_with_polished_blackstone_countertop",
    "storagedelight:jungle_cabinet_with_polished_diorite_countertop",
    "storagedelight:jungle_cabinet_with_stone_bricks_countertop",
    "storagedelight:acacia_drawer",
    "storagedelight:acacia_drawer_with_door",
    "storagedelight:acacia_drawer_with_books",
    "storagedelight:small_acacia_drawers",
    "storagedelight:acacia_bookshelf_with_door",
    "storagedelight:glass_acacia_cabinet",
    "storagedelight:acacia_cabinet_with_glass_doors",
    "storagedelight:acacia_single_door_cabinet",
    "storagedelight:acacia_cabinet_with_polished_deepslate_countertop",
    "storagedelight:acacia_cabinet_with_polished_andesite_countertop",
    "storagedelight:acacia_cabinet_with_polished_tuff_countertop",
    "storagedelight:acacia_cabinet_with_polished_blackstone_countertop",
    "storagedelight:acacia_cabinet_with_polished_diorite_countertop",
    "storagedelight:acacia_cabinet_with_stone_bricks_countertop",
    "storagedelight:dark_oak_drawer",
    "storagedelight:dark_oak_drawer_with_door",
    "storagedelight:dark_oak_drawer_with_books",
    "storagedelight:small_dark_oak_drawers",
    "storagedelight:dark_oak_bookshelf_with_door",
    "storagedelight:glass_dark_oak_cabinet",
    "storagedelight:dark_oak_cabinet_with_glass_doors",
    "storagedelight:dark_oak_single_door_cabinet",
    "storagedelight:dark_oak_cabinet_with_polished_deepslate_countertop",
    "storagedelight:dark_oak_cabinet_with_polished_andesite_countertop",
    "storagedelight:dark_oak_cabinet_with_polished_tuff_countertop",
    "storagedelight:dark_oak_cabinet_with_polished_blackstone_countertop",
    "storagedelight:dark_oak_cabinet_with_polished_diorite_countertop",
    "storagedelight:dark_oak_cabinet_with_stone_bricks_countertop",
    "storagedelight:mangrove_drawer",
    "storagedelight:mangrove_drawer_with_door",
    "storagedelight:mangrove_drawer_with_books",
    "storagedelight:small_mangrove_drawers",
    "storagedelight:mangrove_bookshelf_with_door",
    "storagedelight:glass_mangrove_cabinet",
    "storagedelight:mangrove_cabinet_with_glass_doors",
    "storagedelight:mangrove_single_door_cabinet",
    "storagedelight:mangrove_cabinet_with_polished_deepslate_countertop",
    "storagedelight:mangrove_cabinet_with_polished_andesite_countertop",
    "storagedelight:mangrove_cabinet_with_polished_tuff_countertop",
    "storagedelight:mangrove_cabinet_with_polished_blackstone_countertop",
    "storagedelight:mangrove_cabinet_with_polished_diorite_countertop",
    "storagedelight:mangrove_cabinet_with_stone_bricks_countertop",
    "storagedelight:cherry_drawer",
    "storagedelight:cherry_drawer_with_door",
    "storagedelight:cherry_drawer_with_books",
    "storagedelight:small_cherry_drawers",
    "storagedelight:cherry_bookshelf_with_door",
    "storagedelight:glass_cherry_cabinet",
    "storagedelight:cherry_cabinet_with_glass_doors",
    "storagedelight:cherry_single_door_cabinet",
    "storagedelight:cherry_cabinet_with_polished_deepslate_countertop",
    "storagedelight:cherry_cabinet_with_polished_andesite_countertop",
    "storagedelight:cherry_cabinet_with_polished_tuff_countertop",
    "storagedelight:cherry_cabinet_with_polished_blackstone_countertop",
    "storagedelight:cherry_cabinet_with_polished_diorite_countertop",
    "storagedelight:cherry_cabinet_with_stone_bricks_countertop",
    "storagedelight:pale_oak_cabinet",
    "storagedelight:pale_oak_drawer",
    "storagedelight:pale_oak_drawer_with_door",
    "storagedelight:pale_oak_drawer_with_books",
    "storagedelight:small_pale_oak_drawers",
    "storagedelight:pale_oak_bookshelf_with_door",
    "storagedelight:glass_pale_oak_cabinet",
    "storagedelight:pale_oak_cabinet_with_glass_doors",
    "storagedelight:pale_oak_single_door_cabinet",
    "storagedelight:pale_oak_cabinet_with_polished_deepslate_countertop",
    "storagedelight:pale_oak_cabinet_with_polished_andesite_countertop",
    "storagedelight:pale_oak_cabinet_with_polished_tuff_countertop",
    "storagedelight:pale_oak_cabinet_with_polished_blackstone_countertop",
    "storagedelight:pale_oak_cabinet_with_polished_diorite_countertop",
    "storagedelight:pale_oak_cabinet_with_stone_bricks_countertop",
    "storagedelight:bamboo_drawer",
    "storagedelight:bamboo_drawer_with_door",
    "storagedelight:bamboo_drawer_with_books",
    "storagedelight:small_bamboo_drawers",
    "storagedelight:bamboo_bookshelf_with_door",
    "storagedelight:glass_bamboo_cabinet",
    "storagedelight:bamboo_cabinet_with_glass_doors",
    "storagedelight:bamboo_single_door_cabinet",
    "storagedelight:bamboo_cabinet_with_polished_deepslate_countertop",
    "storagedelight:bamboo_cabinet_with_polished_andesite_countertop",
    "storagedelight:bamboo_cabinet_with_polished_tuff_countertop",
    "storagedelight:bamboo_cabinet_with_polished_blackstone_countertop",
    "storagedelight:bamboo_cabinet_with_polished_diorite_countertop",
    "storagedelight:bamboo_cabinet_with_stone_bricks_countertop",
    "storagedelight:crimson_drawer",
    "storagedelight:crimson_drawer_with_door",
    "storagedelight:crimson_drawer_with_books",
    "storagedelight:small_crimson_drawers",
    "storagedelight:crimson_bookshelf_with_door",
    "storagedelight:glass_crimson_cabinet",
    "storagedelight:crimson_cabinet_with_glass_doors",
    "storagedelight:crimson_single_door_cabinet",
    "storagedelight:crimson_cabinet_with_polished_deepslate_countertop",
    "storagedelight:crimson_cabinet_with_polished_andesite_countertop",
    "storagedelight:crimson_cabinet_with_polished_tuff_countertop",
    "storagedelight:crimson_cabinet_with_polished_blackstone_countertop",
    "storagedelight:crimson_cabinet_with_polished_diorite_countertop",
    "storagedelight:crimson_cabinet_with_stone_bricks_countertop",
    "storagedelight:warped_drawer",
    "storagedelight:warped_drawer_with_door",
    "storagedelight:warped_drawer_with_books",
    "storagedelight:small_warped_drawers",
    "storagedelight:warped_bookshelf_with_door",
    "storagedelight:glass_warped_cabinet",
    "storagedelight:warped_cabinet_with_glass_doors",
    "storagedelight:warped_single_door_cabinet",
    "storagedelight:warped_cabinet_with_polished_deepslate_countertop",
    "storagedelight:warped_cabinet_with_polished_andesite_countertop",
    "storagedelight:warped_cabinet_with_polished_tuff_countertop",
    "storagedelight:warped_cabinet_with_polished_blackstone_countertop",
    "storagedelight:warped_cabinet_with_polished_diorite_countertop",
    "storagedelight:warped_cabinet_with_stone_bricks_countertop",
];

/// Slots in a drawer/cabinet (`RandomizableContainerBlockEntity` with
/// `NonNullList.withSize(27, …)` and `ChestMenu.threeRows`).
pub const SLOTS: usize = 27;

/// The vanilla menu that shows 27 slots (`ChestMenu.threeRows`; `MOD_MENUS`).
pub const MENU: &str = "minecraft:generic_9x3";

/// The container declaration the engine reads (`native_block_entity_container`,
/// API 16/17).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Container {
    pub slots: usize,
    pub menu: &'static str,
}

/// The one container shape every block in the port shares.
pub const CONTAINER: Container = Container {
    slots: SLOTS,
    menu: MENU,
};

/// Whether a container with `viewers` open menus shows its `open` state, as
/// vanilla's `ContainerOpenersCounter` does (0 means closed).
#[must_use]
pub fn is_open(viewers: u32) -> bool {
    viewers > 0
}

/// Whether `block` is one of this port's blocks.
pub fn is_our_block(block: &str) -> bool {
    block.starts_with(MOD_ID) && BLOCKS.contains(&block)
}

/// The wood family `block` belongs to, or `None` for a block of another mod (or
/// the unregistered pantry). Family names are upstream's, `dark_oak`/`pale_oak`
/// included.
#[must_use]
pub fn family_of(block: &str) -> Option<&'static str> {
    if !is_our_block(block) {
        return None;
    }
    // The id carries the family as a `_`-bounded word. The longest match wins,
    // so `dark_oak`/`pale_oak` are not read as `oak`.
    let name = &block[MOD_ID.len() + 1..];
    FAMILIES
        .iter()
        .copied()
        .filter(|family| {
            name == *family
                || name.starts_with(&format!("{family}_"))
                || name.ends_with(&format!("_{family}"))
                || name.contains(&format!("_{family}_"))
        })
        .max_by_key(|family| family.len())
}

/// The block entity type id for `block`: one per block, named after it as
/// API 45 asks. `None` for a block outside the port.
pub fn block_entity_id(block: &str) -> Option<&str> {
    is_our_block(block).then_some(block)
}

/// A vanilla chest panel is 176 wide and 166 high.
pub const SCREEN_WIDTH: f32 = 176.0;
pub const SCREEN_HEIGHT: f32 = 166.0;
/// The player inventory's first row and left column on a 3-row chest screen.
pub const INVENTORY_Y: f32 = 84.0;
pub const INVENTORY_X: f32 = 8.0;

/// Where container slot `index` sits on the screen: the 9x3 grid a
/// `ChestMenu` uses (`8 + 18 * column`, `18 + 18 * row`). `None` past 27.
pub fn slot_position(index: usize) -> Option<[f32; 2]> {
    (index < SLOTS).then_some([
        INVENTORY_X + (index % 9) as f32 * 18.0,
        18.0 + (index / 9) as f32 * 18.0,
    ])
}

/// The screen's slot list, in container-slot order.
pub fn screen_slots() -> Vec<Option<[f32; 2]>> {
    (0..SLOTS).map(slot_position).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_port_carries_every_block_upstream_registers() {
        assert_eq!(BLOCKS.len(), 169);
        let mut ids = BLOCKS.to_vec();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), BLOCKS.len(), "block ids must be unique");
        for id in BLOCKS {
            assert!(id.starts_with("storagedelight:"), "{id}");
        }
    }

    #[test]
    fn every_family_contributes_its_furniture() {
        for family in FAMILIES {
            let of_family: Vec<&str> = BLOCKS
                .iter()
                .copied()
                .filter(|block| family_of(block) == Some(*family))
                .collect();
            let want = if *family == "pale_oak" { 15 } else { 14 };
            assert_eq!(of_family.len(), want, "{family} has {of_family:?}");
            for kind in [
                "_drawer",
                "_drawer_with_door",
                "_drawer_with_books",
                "_bookshelf_with_door",
                "_cabinet_with_glass_doors",
                "_single_door_cabinet",
            ] {
                let id = format!("storagedelight:{family}{kind}");
                assert!(is_our_block(&id), "{id}");
            }
            for kind in ["small_", "glass_"] {
                let suffixes = if kind == "small_" {
                    "_drawers"
                } else {
                    "_cabinet"
                };
                let id = format!("storagedelight:{kind}{family}{suffixes}");
                assert!(is_our_block(&id), "{id}");
            }
        }
        assert_eq!(FAMILIES.len(), 12);
        assert!(is_our_block("storagedelight:pale_oak_cabinet"));
    }

    #[test]
    fn the_other_eleven_families_are_ours() {
        for family in [
            "birch", "spruce", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak",
            "bamboo", "crimson", "warped",
        ] {
            let block = format!("storagedelight:{family}_drawer");
            assert!(
                is_our_block(&block),
                "{block} is registered upstream but is not ours"
            );
        }
        assert!(
            is_our_block("storagedelight:pale_oak_cabinet"),
            "the pale-oak-only cabinet is registered upstream"
        );
    }

    #[test]
    fn only_the_registered_blocks_are_ours() {
        for id in BLOCKS {
            assert!(is_our_block(id), "{id}");
        }
        for other in [
            "minecraft:barrel",
            "storagedelight:oak_pantry_cabinet",
            "storagedelight:acacia_pantry_cabinet",
            "storagedelight:oak_drawer_",
            "storagedelight:",
            "storagedelightland:oak_drawer",
            "",
        ] {
            assert!(!is_our_block(other), "{other}");
        }
    }

    #[test]
    fn every_block_names_its_wood_family() {
        assert_eq!(family_of("storagedelight:oak_drawer"), Some("oak"));
        assert_eq!(
            family_of("storagedelight:small_dark_oak_drawers"),
            Some("dark_oak")
        );
        assert_eq!(
            family_of("storagedelight:glass_pale_oak_cabinet"),
            Some("pale_oak")
        );
        assert_eq!(
            family_of("storagedelight:bamboo_cabinet_with_polished_tuff_countertop"),
            Some("bamboo")
        );
        assert_eq!(family_of("minecraft:barrel"), None);
        assert_eq!(family_of("storagedelight:oak_pantry_cabinet"), None);
        for id in BLOCKS {
            assert!(family_of(id).is_some(), "{id} names no family");
        }
    }

    #[test]
    fn every_block_gets_its_own_block_entity_id() {
        for id in BLOCKS {
            assert_eq!(block_entity_id(id), Some(*id));
        }
        assert_eq!(block_entity_id("minecraft:barrel"), None);
        assert_eq!(block_entity_id("storagedelight:oak_pantry_cabinet"), None);
    }

    #[test]
    fn the_open_state_follows_the_viewer_count() {
        assert!(!is_open(0));
        assert!(is_open(1));
        assert!(is_open(7));
    }

    #[test]
    fn the_container_is_27_slots_and_a_three_row_chest_menu() {
        assert_eq!(CONTAINER.slots, 27);
        assert_eq!(CONTAINER.menu, "minecraft:generic_9x3");
    }

    #[test]
    fn the_screen_places_all_27_slots_on_vanilla_chest_positions() {
        let slots = screen_slots();
        assert_eq!(slots.len(), SLOTS);
        assert!(slots.iter().all(Option::is_some));
        assert_eq!(slot_position(0), Some([8.0, 18.0]));
        assert_eq!(slot_position(8), Some([152.0, 18.0]));
        assert_eq!(slot_position(9), Some([8.0, 36.0]));
        assert_eq!(slot_position(26), Some([152.0, 54.0]));
        assert_eq!(slot_position(27), None);
        assert_eq!(slot_position(usize::MAX), None);
        assert_eq!((SCREEN_WIDTH, SCREEN_HEIGHT), (176.0, 166.0));
        assert_eq!((INVENTORY_X, INVENTORY_Y), (8.0, 84.0));
    }
}
