//! `ExtremeCraftingManager`, `ExtremeShapedRecipe`, `ExtremeShapedOreRecipe`, `ExtremeShapelessRecipe` and the
//! `ShapelessOreRecipe`s Avaritia adds to the 9x9 table: the matching, kept free of the game so `cargo test` runs it.
//!
//! The recipes themselves are data (`data/avaritia/recipe/extreme/*.json`, written by `tools/make_content.py`):
//! - `avaritia:extreme_shaped`: `pattern` (up to 9 rows of up to 9 cells, all one width), `key`, `result`;
//! - `avaritia:extreme_shapeless`: `ingredients`, each `{"ingredient": ...}` and optionally
//!   `"only_if_tag_has_members": "<tag>"` (Grinder adds a singularity to the catalyst only when its ore name has
//!   members), and `result`.
//!
//! `src/dire.rs` compiles them against the game (`Host::recipe_ingredient`, `Host::recipe_result`) and matches the
//! table's grid with [`find`].

use mod_api::serde_json::Value;

/// The grid's side: `InventoryDireCrafting` is 9 by 9.
pub const SIDE: usize = 9;
/// Its cells, row-major (`getStackInRowAndColumn(col, row)` is cell `col + row * 9`).
pub const CELLS: usize = SIDE * SIDE;

/// A recipe's shape, its ingredients as indices into the recipe's own ingredient list.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// `ExtremeShapedRecipe`: `width` x `height` cells, row-major, `None` for an empty cell.
    Shaped { width: usize, height: usize, cells: Vec<Option<usize>> },
    /// `ExtremeShapelessRecipe` / `ShapelessOreRecipe`: each ingredient once, any cells.
    Shapeless(Vec<usize>),
}

/// A recipe file read into its shape and the JSON of each of its ingredients, before the game resolves them.
#[derive(Clone, Debug, PartialEq)]
pub struct RecipeData {
    pub shape: Shape,
    /// Each ingredient's JSON (`"minecraft:iron_block"`, `"#minecraft:logs"`, a list), in index order.
    pub ingredients: Vec<Value>,
    /// For shapeless entries: the tag that must have members for the entry to count, by ingredient index.
    pub only_if: Vec<Option<String>>,
    pub result: Value,
}

/// Why a recipe file was refused.
#[derive(Debug, PartialEq)]
pub struct BadRecipe(pub String);

fn bad(s: impl Into<String>) -> BadRecipe {
    BadRecipe(s.into())
}

/// `addRecipe` / `addExtremeShapedOreRecipe` / `addShapelessOreRecipe`: read one recipe file.
pub fn parse(json: &Value) -> Result<RecipeData, BadRecipe> {
    let kind = json.get("type").and_then(Value::as_str).unwrap_or_default();
    let result = json.get("result").cloned().ok_or_else(|| bad("no result"))?;
    match kind {
        "avaritia:extreme_shaped" => {
            let rows: Vec<&str> = json
                .get("pattern")
                .and_then(Value::as_array)
                .ok_or_else(|| bad("no pattern"))?
                .iter()
                .map(|r| r.as_str().ok_or_else(|| bad("a pattern row is not text")))
                .collect::<Result<_, _>>()?;
            let height = rows.len();
            let width = rows.first().map_or(0, |r| r.chars().count());
            if height == 0 || height > SIDE || width == 0 || width > SIDE {
                return Err(bad(format!("pattern is {width}x{height}, not within 9x9")));
            }
            if rows.iter().any(|r| r.chars().count() != width) {
                return Err(bad("pattern rows differ in width"));
            }
            let key = json.get("key").and_then(Value::as_object).ok_or_else(|| bad("no key"))?;
            let mut symbols: Vec<char> = Vec::new();
            let mut ingredients = Vec::new();
            for (k, v) in key {
                let mut chars = k.chars();
                let (Some(c), None) = (chars.next(), chars.next()) else { return Err(bad(format!("key `{k}` is not one character"))) };
                if c == ' ' {
                    return Err(bad("the space is the empty cell, not a key"));
                }
                symbols.push(c);
                ingredients.push(v.clone());
            }
            let mut cells = Vec::with_capacity(width * height);
            for row in &rows {
                for c in row.chars() {
                    if c == ' ' {
                        cells.push(None);
                    } else {
                        let i = symbols.iter().position(|s| *s == c).ok_or_else(|| bad(format!("`{c}` is not in the key")))?;
                        cells.push(Some(i));
                    }
                }
            }
            let only_if = vec![None; ingredients.len()];
            Ok(RecipeData { shape: Shape::Shaped { width, height, cells }, ingredients, only_if, result })
        }
        "avaritia:extreme_shapeless" => {
            let list = json.get("ingredients").and_then(Value::as_array).ok_or_else(|| bad("no ingredients"))?;
            if list.is_empty() || list.len() > CELLS {
                return Err(bad(format!("{} ingredients, not 1 to 81", list.len())));
            }
            let mut ingredients = Vec::new();
            let mut only_if = Vec::new();
            for e in list {
                let (ing, cond) = match e {
                    Value::Object(o) if o.contains_key("ingredient") => (
                        o["ingredient"].clone(),
                        o.get("only_if_tag_has_members").and_then(Value::as_str).map(str::to_owned),
                    ),
                    other => (other.clone(), None),
                };
                ingredients.push(ing);
                only_if.push(cond);
            }
            let order = (0..ingredients.len()).collect();
            Ok(RecipeData { shape: Shape::Shapeless(order), ingredients, only_if, result })
        }
        other => Err(bad(format!("`{other}` is not an extreme recipe"))),
    }
}

impl RecipeData {
    /// The shapeless entries whose condition holds (`catalyst.getInput().add(...)` only when the ore name has
    /// members); a shaped recipe is unchanged.
    pub fn keep_entries(mut self, has_members: impl Fn(&str) -> bool) -> Self {
        if let Shape::Shapeless(order) = &mut self.shape {
            order.retain(|&i| self.only_if[i].as_deref().is_none_or(&has_members));
        }
        self
    }
}

/// `ExtremeShapedRecipe.matches`: every placement of the pattern in the grid, each mirrored then as written;
/// every cell outside the pattern must be empty.
pub fn shaped_matches<S>(width: usize, height: usize, cells: &[Option<usize>], grid: &[Option<S>], test: &dyn Fn(usize, &S) -> bool) -> bool {
    for x in 0..=SIDE - width {
        for y in 0..=SIDE - height {
            if check(width, height, cells, grid, x, y, true, test) || check(width, height, cells, grid, x, y, false, test) {
                return true;
            }
        }
    }
    false
}

/// `ExtremeShapedRecipe.checkMatch`.
#[allow(clippy::too_many_arguments)]
fn check<S>(width: usize, height: usize, cells: &[Option<usize>], grid: &[Option<S>], x: usize, y: usize, mirrored: bool, test: &dyn Fn(usize, &S) -> bool) -> bool {
    for col in 0..SIDE {
        for row in 0..SIDE {
            let want = if col >= x && row >= y && col - x < width && row - y < height {
                let (i, j) = (col - x, row - y);
                if mirrored { cells[width - i - 1 + j * width] } else { cells[i + j * width] }
            } else {
                None
            };
            let have = grid.get(col + row * SIDE).and_then(Option::as_ref);
            match (want, have) {
                (None, None) => {}
                (Some(w), Some(h)) if test(w, h) => {}
                _ => return false,
            }
        }
    }
    true
}

/// `ExtremeShapelessRecipe.matches` / `ShapelessOreRecipe.matches`: each stack in the grid, row by row, takes the
/// first unused ingredient it fits (greedily, as Java does); every ingredient must be used.
pub fn shapeless_matches<S>(order: &[usize], grid: &[Option<S>], test: &dyn Fn(usize, &S) -> bool) -> bool {
    let mut left: Vec<usize> = order.to_vec();
    for stack in grid.iter().flatten() {
        match left.iter().position(|&i| test(i, stack)) {
            Some(p) => {
                left.remove(p);
            }
            None => return false,
        }
    }
    left.is_empty()
}

/// Whether `shape` matches the grid, its ingredients tested by `test(index, stack)`.
pub fn matches<S>(shape: &Shape, grid: &[Option<S>], test: &dyn Fn(usize, &S) -> bool) -> bool {
    match shape {
        Shape::Shaped { width, height, cells } => shaped_matches(*width, *height, cells, grid, test),
        Shape::Shapeless(order) => shapeless_matches(order, grid, test),
    }
}

/// `ExtremeCraftingManager.findMatchingRecipe`: the first recipe, in order, that matches.
pub fn find<'r, R, S>(recipes: &'r [R], grid: &[Option<S>], shape: impl Fn(&R) -> &Shape, test: impl Fn(&R, usize, &S) -> bool) -> Option<&'r R> {
    if grid.iter().all(Option::is_none) {
        return None;
    }
    recipes.iter().find(|r| matches(shape(r), grid, &|i, s| test(r, i, s)))
}

// ---- What a stack must answer for the rules below, so they run on `ItemStack` in the game and on plain values
// in the tests.

/// A nonempty stack.
pub trait Stack: Clone {
    fn count(&self) -> u32;
    /// The same stack with `count` items (`count` is never 0).
    fn with_count(&self, count: u32) -> Self;
    /// `getItem() ==`: the same item, whatever its components.
    fn same_item(&self, other: &Self) -> bool;
    /// Whether the two merge into one slot: the same item and components (`areItemStackTagsEqual`).
    fn stacks_with(&self, other: &Self) -> bool;
    /// `getItemDamageForDisplay`.
    fn damage(&self) -> u32;
}

impl Stack for mod_api::ItemStack {
    fn count(&self) -> u32 {
        mod_api::ItemStack::count(self)
    }
    fn with_count(&self, count: u32) -> Self {
        let mut s = self.clone();
        let _ = s.set_count(count);
        s
    }
    fn same_item(&self, other: &Self) -> bool {
        mod_api::ItemStack::same_item(self, other)
    }
    fn stacks_with(&self, other: &Self) -> bool {
        self.is_stackable_with(other)
    }
    fn damage(&self) -> u32 {
        mod_api::ItemStack::damage(self)
    }
}

// ---- `ExtremeCraftingManager.findMatchingRecipe`'s first half: the 1.7 repair rule.

/// `findMatchingRecipe` (ExtremeCraftingManager.java:165-200): when the grid holds exactly two stacks, of the same
/// item, one item each, and the item `isRepairable` (it has durability: `max_damage > 0`), the result is one of
/// that item, without its components, at the damage this returns. It is checked before any recipe, and it does
/// not ask that either stack be damaged. `max_damage(stack)` answers 0 for an item without durability.
pub fn repair<S: Stack>(grid: &[Option<S>], max_damage: impl Fn(&S) -> u32) -> Option<(&S, u32)> {
    let mut stacks = grid.iter().flatten();
    let (a, b) = (stacks.next()?, stacks.next()?);
    if stacks.next().is_some() || !a.same_item(b) || a.count() != 1 || b.count() != 1 {
        return None;
    }
    let max = max_damage(a);
    (max > 0).then(|| (a, repaired_damage(max, a.damage(), b.damage())))
}

/// ExtremeCraftingManager.java:191-199, in Java's `int` arithmetic: the durability left in each plus 5% of the
/// whole (rounded down), taken from the whole, never below 0.
pub fn repaired_damage(max: u32, a: u32, b: u32) -> u32 {
    let max = i64::from(max);
    let left = (max - i64::from(a)) + (max - i64::from(b)) + max * 5 / 100;
    (max - left).max(0) as u32
}

// ---- Moving stacks: `Container.mergeItemStack` and `InventoryPlayer.addItemStackToInventory`.

/// `Container.mergeItemStack(stack, ...)` over `slots`, visiting them in `order`: first it tops up the stacks it
/// merges with (only when the stack stacks at all, `max > 1`), then the whole rest goes into the first empty slot.
/// `count` of `stack` moves; the answer is how many did not fit.
pub fn merge<S: Stack>(slots: &mut [Option<S>], order: &[usize], stack: &S, count: u32, max: u32) -> u32 {
    let mut left = count;
    if max > 1 {
        for &k in order {
            if left == 0 {
                break;
            }
            if let Some(s) = &mut slots[k]
                && s.stacks_with(stack)
            {
                let sum = s.count() + left;
                if sum <= max {
                    *s = s.with_count(sum);
                    left = 0;
                } else if s.count() < max {
                    left -= max - s.count();
                    *s = s.with_count(max);
                }
            }
        }
    }
    if left > 0
        && let Some(&k) = order.iter().find(|&&k| slots[k].is_none())
    {
        slots[k] = Some(stack.with_count(left));
        left = 0;
    }
    left
}

/// `InventoryPlayer.addItemStackToInventory` (`storePartialItemStack`): the first slot in `order` (the main
/// inventory, 0 to 35) whose stack it tops up, again and again, then the first empty ones. Returns how many did
/// not fit.
pub fn add_to_inventory<S: Stack>(inventory: &mut [Option<S>], order: &[usize], stack: &S, max: u32) -> u32 {
    let mut left = stack.count();
    if max > 1 {
        for &k in order {
            if left == 0 {
                return 0;
            }
            if let Some(s) = &mut inventory[k]
                && s.stacks_with(stack)
                && s.count() < max
            {
                let n = left.min(max - s.count());
                *s = s.with_count(s.count() + n);
                left -= n;
            }
        }
    }
    for &k in order {
        if left == 0 {
            break;
        }
        if inventory[k].is_none() {
            let n = left.min(max.max(1));
            inventory[k] = Some(stack.with_count(n));
            left -= n;
        }
    }
    left
}

// ---- Taking the result: `SlotCrafting.onPickupFromSlot` and `ContainerExtremeCrafting.transferStackInSlot`.

/// `SlotCrafting.onPickupFromSlot`'s grid half, one craft: each grid stack gives up one item
/// (`InventoryDireCrafting.decrStackSize`); an item with a container (`getContainerItem`, 26.3's crafting
/// remainder: a bucket, a bottle) gives it to the player's inventory first, as 1.7's
/// `doesContainerItemLeaveCraftingGrid` is true for every vanilla item; when the inventory is full it goes back
/// into its own cell if that cell is now empty, and is dropped otherwise. Returns what is dropped.
///
/// `inventory_order` is the main inventory's slots in `addItemStackToInventory`'s order (0 to 35);
/// `remainder(stack)` is the remainder of `stack` as it was before the take; `max(stack)` its stack limit.
pub fn use_grid<S: Stack>(
    grid: &mut [Option<S>],
    inventory: &mut [Option<S>],
    inventory_order: &[usize],
    remainder: &dyn Fn(&S) -> Option<S>,
    max: &dyn Fn(&S) -> u32,
) -> Vec<S> {
    let mut drops = Vec::new();
    for cell in grid.iter_mut() {
        let Some(before) = cell.take() else { continue };
        *cell = (before.count() > 1).then(|| before.with_count(before.count() - 1));
        let Some(container) = remainder(&before) else { continue };
        let left = add_to_inventory(inventory, inventory_order, &container, max(&container));
        if left == 0 {
            continue;
        }
        let container = container.with_count(left);
        if cell.is_none() {
            *cell = Some(container);
        } else {
            drops.push(container);
        }
    }
    drops
}

/// What a shift-click on the result did.
#[derive(Debug, PartialEq)]
pub struct Crafted<S> {
    /// How many crafts were taken (each one stack of the result).
    pub crafts: u32,
    /// The containers that fitted neither the inventory nor their cell.
    pub drops: Vec<S>,
}

/// The most crafts one shift-click makes, a guard against a grid whose remainders feed its recipe forever.
pub const MAX_CRAFTS: u32 = 4096;

/// `transferStackInSlot(0)` as `slotClick` repeats it (`retrySlotClick` while the result slot holds the same
/// item): each round merges the result into the player's slots in `merge_order` (ContainerExtremeCrafting.java:99,
/// slots 82 to 117 backwards), then uses the grid (`onPickupFromSlot`, [`use_grid`]), then the grid's new result
/// (`find`) goes round again while it is of `first`'s item.
///
/// One change from 1.7: a round whose result does not wholly fit is not made. Java merged what fitted, used the
/// grid, and the result's leftover was overwritten by the next match and lost.
#[allow(clippy::too_many_arguments)]
pub fn craft_all<S: Stack>(
    first: &S,
    grid: &mut [Option<S>],
    inventory: &mut [Option<S>],
    merge_order: &[usize],
    inventory_order: &[usize],
    find: &dyn Fn(&[Option<S>]) -> Option<S>,
    remainder: &dyn Fn(&S) -> Option<S>,
    max: &dyn Fn(&S) -> u32,
) -> Crafted<S> {
    let mut done = Crafted { crafts: 0, drops: Vec::new() };
    let mut result = first.clone();
    while done.crafts < MAX_CRAFTS {
        let mut after = inventory.to_vec();
        if merge(&mut after, merge_order, &result, result.count(), max(&result)) != 0 {
            break;
        }
        inventory.clone_from_slice(&after);
        done.drops.extend(use_grid(grid, inventory, inventory_order, remainder, max));
        done.crafts += 1;
        match find(grid) {
            Some(next) if next.same_item(first) => result = next,
            _ => break,
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::{self, json};

    fn grid(cells: &[(usize, usize, &'static str)]) -> Vec<Option<&'static str>> {
        let mut g = vec![None; CELLS];
        for &(col, row, s) in cells {
            g[col + row * SIDE] = Some(s);
        }
        g
    }

    fn by_name(r: &RecipeData) -> impl Fn(usize, &&str) -> bool + '_ {
        move |i, s| r.ingredients[i].as_str() == Some(*s)
    }

    #[test]
    fn reads_a_shaped_recipe() {
        let r = parse(&json!({"type": "avaritia:extreme_shaped", "pattern": ["AB", " A"], "key": {"A": "a", "B": "b"}, "result": {"id": "x"}})).unwrap();
        let Shape::Shaped { width, height, cells } = &r.shape else { panic!() };
        assert_eq!((*width, *height), (2, 2));
        let names: Vec<_> = cells.iter().map(|c| c.map(|i| r.ingredients[i].as_str().unwrap())).collect();
        assert_eq!(names, [Some("a"), Some("b"), None, Some("a")]);
    }

    #[test]
    fn refuses_bad_patterns() {
        assert!(parse(&json!({"type": "avaritia:extreme_shaped", "pattern": ["AAAAAAAAAA"], "key": {"A": "a"}, "result": {}})).is_err());
        assert!(parse(&json!({"type": "avaritia:extreme_shaped", "pattern": ["AA", "A"], "key": {"A": "a"}, "result": {}})).is_err());
        assert!(parse(&json!({"type": "avaritia:extreme_shaped", "pattern": ["AC"], "key": {"A": "a"}, "result": {}})).is_err());
        assert!(parse(&json!({"type": "minecraft:crafting_shaped", "result": {}})).is_err());
    }

    #[test]
    fn shaped_matches_anywhere_and_mirrored() {
        let r = parse(&json!({"type": "avaritia:extreme_shaped", "pattern": ["AB"], "key": {"A": "a", "B": "b"}, "result": {}})).unwrap();
        let t = by_name(&r);
        assert!(matches(&r.shape, &grid(&[(0, 0, "a"), (1, 0, "b")]), &t));
        assert!(matches(&r.shape, &grid(&[(7, 8, "a"), (8, 8, "b")]), &t));
        // Mirrored: B A.
        assert!(matches(&r.shape, &grid(&[(3, 4, "b"), (4, 4, "a")]), &t));
        // An extra stack outside the pattern.
        assert!(!matches(&r.shape, &grid(&[(0, 0, "a"), (1, 0, "b"), (5, 5, "a")]), &t));
        // A gap.
        assert!(!matches(&r.shape, &grid(&[(0, 0, "a"), (2, 0, "b")]), &t));
    }

    #[test]
    fn a_full_9x9_pattern_matches_only_in_place() {
        let rows: Vec<String> = (0..9).map(|r| if r == 4 { "IIIINIIII".into() } else { "IIIIIIIII".into() }).collect();
        let r = parse(&json!({"type": "avaritia:extreme_shaped", "pattern": rows, "key": {"I": "i", "N": "n"}, "result": {}})).unwrap();
        let mut g = vec![Some("i"); CELLS];
        g[4 + 4 * 9] = Some("n");
        assert!(matches(&r.shape, &g, &by_name(&r)));
        g[0] = None;
        assert!(!matches(&r.shape, &g, &by_name(&r)));
    }

    #[test]
    fn shapeless_uses_each_ingredient_once() {
        let r = parse(&json!({"type": "avaritia:extreme_shapeless", "ingredients": [{"ingredient": "a"}, {"ingredient": "a"}, {"ingredient": "b"}], "result": {}})).unwrap();
        let t = by_name(&r);
        assert!(matches(&r.shape, &grid(&[(8, 8, "a"), (0, 0, "b"), (4, 2, "a")]), &t));
        assert!(!matches(&r.shape, &grid(&[(0, 0, "a"), (1, 0, "b")]), &t));
        assert!(!matches(&r.shape, &grid(&[(0, 0, "a"), (1, 0, "b"), (2, 0, "a"), (3, 0, "a")]), &t));
    }

    #[test]
    fn optional_catalyst_entries_follow_their_tags() {
        let r = parse(&json!({"type": "avaritia:extreme_shapeless", "ingredients": [
            {"ingredient": "a"},
            {"ingredient": "tin", "only_if_tag_has_members": "c:storage_blocks/tin"},
            {"ingredient": "copper", "only_if_tag_has_members": "c:storage_blocks/copper"}], "result": {}})).unwrap();
        let r = r.keep_entries(|tag| tag == "c:storage_blocks/copper");
        let t = by_name(&r);
        assert!(matches(&r.shape, &grid(&[(0, 0, "a"), (1, 0, "copper")]), &t));
        assert!(!matches(&r.shape, &grid(&[(0, 0, "a"), (1, 0, "copper"), (2, 0, "tin")]), &t));
    }

    #[test]
    fn find_takes_the_first_match_and_nothing_for_an_empty_grid() {
        let a = parse(&json!({"type": "avaritia:extreme_shapeless", "ingredients": ["a"], "result": {"id": "first"}})).unwrap();
        let b = parse(&json!({"type": "avaritia:extreme_shaped", "pattern": ["A"], "key": {"A": "a"}, "result": {"id": "second"}})).unwrap();
        let recipes = [a, b];
        let g = grid(&[(2, 2, "a")]);
        let hit = find(&recipes, &g, |r| &r.shape, |r, i, s| r.ingredients[i].as_str() == Some(*s)).unwrap();
        assert_eq!(hit.result["id"], "first");
        let empty: Vec<Option<&str>> = vec![None; CELLS];
        assert!(find(&recipes, &empty, |r| &r.shape, |r, i, s| r.ingredients[i].as_str() == Some(*s)).is_none());
    }

    /// Every extreme recipe the generator writes reads, fits 9x9, and its own pattern matches itself.
    #[test]
    fn the_shipped_recipes_read_and_match_themselves() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/avaritia/recipe/extreme");
        let mut n = 0;
        for entry in std::fs::read_dir(&dir).expect("data/avaritia/recipe/extreme (run tools/make_content.py)") {
            let path = entry.unwrap().path();
            let json: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let r = parse(&json).unwrap_or_else(|e| panic!("{}: {}", path.display(), e.0)).keep_entries(|_| true);
            // Lay the recipe in the grid, its ingredients by index.
            let mut g: Vec<Option<usize>> = vec![None; CELLS];
            match &r.shape {
                Shape::Shaped { width, cells, .. } => {
                    for (k, c) in cells.iter().enumerate() {
                        g[k % width + (k / width) * SIDE] = *c;
                    }
                }
                Shape::Shapeless(order) => {
                    for (k, i) in order.iter().enumerate() {
                        g[k] = Some(*i);
                    }
                }
            }
            assert!(matches(&r.shape, &g, &|i, s| i == *s), "{} does not match its own layout", path.display());
            n += 1;
        }
        assert!(n >= 18, "only {n} extreme recipes");
    }

    // ---- The repair rule, merging and taking the result.

    #[derive(Clone, Debug, PartialEq)]
    struct T {
        item: &'static str,
        n: u32,
        dmg: u32,
    }

    fn t(item: &'static str, n: u32) -> T {
        T { item, n, dmg: 0 }
    }

    impl Stack for T {
        fn count(&self) -> u32 {
            self.n
        }
        fn with_count(&self, n: u32) -> Self {
            assert!(n > 0);
            T { n, ..self.clone() }
        }
        fn same_item(&self, o: &Self) -> bool {
            self.item == o.item
        }
        fn stacks_with(&self, o: &Self) -> bool {
            self.item == o.item && self.dmg == o.dmg
        }
        fn damage(&self) -> u32 {
            self.dmg
        }
    }

    fn worn(item: &'static str, dmg: u32) -> T {
        T { item, n: 1, dmg }
    }

    fn durability(s: &T) -> u32 {
        match s.item {
            "pick" => 250,
            "sword" => 1561,
            _ => 0,
        }
    }

    fn cells(list: &[(usize, T)]) -> Vec<Option<T>> {
        let mut g = vec![None; CELLS];
        for (i, s) in list {
            g[*i] = Some(s.clone());
        }
        g
    }

    #[test]
    fn repair_sums_durability_plus_five_percent() {
        // 250 max: 100 + 50 left, + 12 (250 * 5 / 100) = 162 left, so damage 88.
        let g = cells(&[(3, worn("pick", 150)), (70, worn("pick", 200))]);
        let (s, dmg) = repair(&g, durability).unwrap();
        assert_eq!((s.item, dmg), ("pick", 88));
        // More than whole: damage 0, never below.
        assert_eq!(repaired_damage(250, 10, 20), 0);
        // 1561 * 5 / 100 = 78 (Java int division).
        assert_eq!(repaired_damage(1561, 1000, 1000), 1561 - (561 + 561 + 78));
        // Two undamaged ones still combine (Java asks no damage).
        let g = cells(&[(0, worn("pick", 0)), (1, worn("pick", 0))]);
        assert_eq!(repair(&g, durability).map(|(_, d)| d), Some(0));
    }

    #[test]
    fn repair_needs_exactly_two_single_damageable_stacks_of_one_item() {
        let p = worn("pick", 100);
        // One, or three.
        assert!(repair(&cells(&[(0, p.clone())]), durability).is_none());
        assert!(repair(&cells(&[(0, p.clone()), (1, p.clone()), (2, p.clone())]), durability).is_none());
        // Different items.
        assert!(repair(&cells(&[(0, p.clone()), (1, worn("sword", 5))]), durability).is_none());
        // A stack of two.
        assert!(repair(&cells(&[(0, p.clone()), (1, T { n: 2, ..p.clone() })]), durability).is_none());
        // No durability.
        assert!(repair(&cells(&[(0, t("stick", 1)), (1, t("stick", 1))]), durability).is_none());
    }

    #[test]
    fn merge_tops_up_in_order_then_fills_one_empty_slot() {
        let mut slots = vec![Some(t("a", 60)), None, Some(t("a", 10)), Some(t("b", 1)), None];
        // Forward: 4 into slot 0, then 6 into slot 2.
        assert_eq!(merge(&mut slots, &[0, 1, 2, 3, 4], &t("a", 10), 10, 64), 0);
        assert_eq!(slots[0], Some(t("a", 64)));
        assert_eq!(slots[2], Some(t("a", 16)));
        assert_eq!(slots[1], None);
        // Backwards with nothing to top up: the last empty slot first.
        let mut slots = vec![None, Some(t("b", 1)), None];
        assert_eq!(merge(&mut slots, &[2, 1, 0], &t("a", 5), 5, 64), 0);
        assert_eq!(slots, vec![None, Some(t("b", 1)), Some(t("a", 5))]);
        // An unstackable item never tops up.
        let mut slots = vec![Some(worn("pick", 0)), None];
        assert_eq!(merge(&mut slots, &[0, 1], &worn("pick", 0), 1, 1), 0);
        assert_eq!(slots[1], Some(worn("pick", 0)));
        // Nowhere to go.
        let mut slots = vec![Some(t("b", 1))];
        assert_eq!(merge(&mut slots, &[0], &t("a", 5), 5, 64), 5);
    }

    #[test]
    fn add_to_inventory_tops_up_first_then_empties() {
        let mut inv = vec![None, Some(t("bucket", 15)), Some(t("bucket", 16))];
        assert_eq!(add_to_inventory(&mut inv, &[0, 1, 2], &t("bucket", 1), 16), 0);
        assert_eq!(inv, vec![None, Some(t("bucket", 16)), Some(t("bucket", 16))]);
        assert_eq!(add_to_inventory(&mut inv, &[0, 1, 2], &t("bucket", 1), 16), 0);
        assert_eq!(inv[0], Some(t("bucket", 1)));
        let mut full = vec![Some(t("x", 64))];
        assert_eq!(add_to_inventory(&mut full, &[0], &t("bucket", 1), 16), 1);
    }

    fn bucket(s: &T) -> Option<T> {
        matches!(s.item, "milk_bucket" | "water_bucket").then(|| t("bucket", 1))
    }

    fn max64(s: &T) -> u32 {
        if s.item == "bucket" || s.item.ends_with("_bucket") { 16 } else { 64 }
    }

    #[test]
    fn taking_the_result_uses_one_of_each_and_sends_containers_to_the_inventory() {
        let mut grid = cells(&[(0, t("milk_bucket", 1)), (1, t("sugar", 3)), (2, t("water_bucket", 1))]);
        let mut inv = vec![None, None];
        let drops = use_grid(&mut grid, &mut inv, &[0, 1], &bucket, &max64);
        assert!(drops.is_empty());
        assert_eq!(&grid[..3], &[None, Some(t("sugar", 2)), None]);
        assert_eq!(inv, vec![Some(t("bucket", 2)), None]);
    }

    #[test]
    fn a_container_with_no_room_stays_in_its_emptied_cell_or_drops() {
        // Inventory full: the first bucket goes back to its (now empty) cell.
        let mut grid = cells(&[(0, t("milk_bucket", 1)), (1, t("milk_bucket", 2))]);
        let mut inv = vec![Some(t("dirt", 64))];
        let drops = use_grid(&mut grid, &mut inv, &[0], &bucket, &max64);
        assert_eq!(grid[0], Some(t("bucket", 1)));
        // The second cell still holds a milk bucket, so its bucket drops.
        assert_eq!(grid[1], Some(t("milk_bucket", 1)));
        assert_eq!(drops, vec![t("bucket", 1)]);
    }

    /// A one-ingredient recipe: one "ingot" anywhere gives 9 "nugget"s; a milk bucket gives a "cake".
    fn find_simple(grid: &[Option<T>]) -> Option<T> {
        let mut it = grid.iter().flatten();
        let first = it.next()?;
        if it.next().is_some() {
            return None;
        }
        match first.item {
            "ingot" => Some(t("nugget", 9)),
            "milk_bucket" => Some(t("cake", 1)),
            _ => None,
        }
    }

    #[test]
    fn shift_click_crafts_while_the_result_fits() {
        let mut grid = cells(&[(40, t("ingot", 5))]);
        let mut inv = vec![None, None];
        let done = craft_all(&t("nugget", 9), &mut grid, &mut inv, &[1, 0], &[0, 1], &find_simple, &bucket, &max64);
        assert_eq!(done.crafts, 5);
        assert_eq!(grid[40], None);
        // Backwards: the last slot takes the first craft, then is topped up.
        assert_eq!(inv, vec![None, Some(t("nugget", 45))]);
        // 64 + 64 nuggets hold 14 crafts (126), not 15.
        let mut grid = cells(&[(40, t("ingot", 64))]);
        let mut inv = vec![None, None];
        let done = craft_all(&t("nugget", 9), &mut grid, &mut inv, &[1, 0], &[0, 1], &find_simple, &bucket, &max64);
        assert_eq!(done.crafts, 14);
        assert_eq!(grid[40], Some(t("ingot", 50)));
        assert_eq!(inv, vec![Some(t("nugget", 62)), Some(t("nugget", 64))]);
    }

    #[test]
    fn shift_click_stops_when_nothing_fits_or_the_result_changes() {
        let mut grid = cells(&[(0, t("ingot", 3))]);
        let mut inv = vec![Some(t("dirt", 1))];
        let done = craft_all(&t("nugget", 9), &mut grid, &mut inv, &[0], &[0], &find_simple, &bucket, &max64);
        assert_eq!(done.crafts, 0);
        assert_eq!(grid[0], Some(t("ingot", 3)));
        // Milk bucket -> cake; its bucket goes to the inventory; the grid is then empty, so it stops.
        let mut grid = cells(&[(0, t("milk_bucket", 1))]);
        let mut inv = vec![None, None];
        let done = craft_all(&t("cake", 1), &mut grid, &mut inv, &[1, 0], &[0, 1], &find_simple, &bucket, &max64);
        assert_eq!(done.crafts, 1);
        assert_eq!(inv, vec![Some(t("bucket", 1)), Some(t("cake", 1))]);
        assert_eq!(grid[0], None);
    }
}
