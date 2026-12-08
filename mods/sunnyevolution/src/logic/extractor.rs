//! The enchant extractor (11 "Enchant extractor"): the level cost of moving one enchantment onto a book, the
//! repair cost left on the item, and when a click does anything.

/// Base cost in levels: floor((20 - k) x 0.35 x `extractorCostMultiplier`), k = 0 for a max level of 1, 7 for 2,
/// 10 for 3 or more.
pub fn base_cost(max_level: u32, multiplier: f64) -> u32 {
    let k = match max_level {
        0 | 1 => 0.0,
        2 => 7.0,
        _ => 10.0,
    };
    let v = ((20.0 - k) * 0.35 * multiplier).floor();
    if v.is_finite() && v > 0.0 { v.min(f64::from(u32::MAX)) as u32 } else { 0 }
}

/// The cost of extracting `level` of an enchantment whose max level is `max_level`: base x level.
pub fn cost(max_level: u32, level: u32, multiplier: f64) -> u32 {
    base_cost(max_level, multiplier).saturating_mul(level)
}

/// The item's anvil repair cost after one of its `enchantments` is taken: r - floor(r / n), never below 0 (only
/// when r > 0).
pub fn repair_cost_after(r: i32, enchantments: usize) -> i32 {
    if r <= 0 || enchantments == 0 {
        return r;
    }
    (r - r / enchantments as i32).max(0)
}

/// What the slots hold when an enchantment button is clicked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Click {
    pub item_enchanted: bool,
    pub books: u32,
    pub result_empty: bool,
    pub has_enchantment: bool,
}

/// Why a click does nothing, or Ok when it may go on to the level check.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    /// Nothing happens (no message).
    Silent,
    /// Too few levels: the red chat line with the cost.
    TooFewLevels(u32),
}

/// The checks of a click, in order: the slots, then the player's levels (creative is free).
pub fn check(c: Click, cost: u32, levels: i32, creative: bool) -> Result<(), Refusal> {
    if !c.item_enchanted || c.books == 0 || !c.result_empty || !c.has_enchantment {
        return Err(Refusal::Silent);
    }
    if !creative && i64::from(levels) < i64::from(cost) {
        return Err(Refusal::TooFewLevels(cost));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_costs() {
        assert_eq!(base_cost(1, 1.0), 7);
        assert_eq!(base_cost(2, 1.0), 4);
        assert_eq!(base_cost(3, 1.0), 3);
        assert_eq!(base_cost(5, 1.0), 3);
        assert_eq!(base_cost(1, 2.0), 14);
        assert_eq!(base_cost(1, 0.0), 0);
        assert_eq!(cost(5, 4, 1.0), 12);
        assert_eq!(cost(1, 1, 1.0), 7);
    }

    #[test]
    fn repair_cost() {
        assert_eq!(repair_cost_after(7, 2), 4);
        assert_eq!(repair_cost_after(7, 1), 0);
        assert_eq!(repair_cost_after(0, 3), 0);
        assert_eq!(repair_cost_after(-1, 3), -1);
    }

    #[test]
    fn click_checks() {
        let ok = Click { item_enchanted: true, books: 1, result_empty: true, has_enchantment: true };
        assert_eq!(check(ok, 7, 7, false), Ok(()));
        assert_eq!(check(ok, 7, 6, false), Err(Refusal::TooFewLevels(7)));
        assert_eq!(check(ok, 7, 0, true), Ok(()));
        assert_eq!(check(Click { books: 0, ..ok }, 7, 30, false), Err(Refusal::Silent));
        assert_eq!(check(Click { result_empty: false, ..ok }, 7, 30, false), Err(Refusal::Silent));
        assert_eq!(check(Click { has_enchantment: false, ..ok }, 7, 30, true), Err(Refusal::Silent));
    }
}
