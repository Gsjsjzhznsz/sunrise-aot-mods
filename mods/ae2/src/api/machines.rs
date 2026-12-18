//! Read-only views of AE2's inscriber and charger rules (InscriberRecipes, ChargerRecipes, IAEItemPowerStorage).

use mod_api::{Host, ItemStack};

/// One of the inscriber's three input slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InscriberSlot {
    Top,
    Bottom,
    Middle,
}

impl InscriberSlot {
    /// The slot's place in `held` and in AE2's inscriber: 0 top, 1 middle, 2 bottom.
    fn index(self) -> usize {
        match self {
            Self::Top => 0,
            Self::Middle => 1,
            Self::Bottom => 2,
        }
    }
}

/// What an inscriber makes of its slots.
#[derive(Clone, Debug, PartialEq)]
pub struct InscriberResult {
    pub result: ItemStack,
    /// The recipe's `press` mode: it uses up the top and bottom items as well as the middle one.
    pub press: bool,
}

/// `InscriberRecipes.findRecipe` (a Name Press included); the presses go either way up; None for no recipe.
pub fn inscriber_recipe(host: &dyn Host, top: Option<&ItemStack>, middle: &ItemStack, bottom: Option<&ItemStack>) -> Option<InscriberResult> {
    let slots = [top.cloned(), Some(middle.clone()), bottom.cloned()];
    let (result, press) = crate::inscriber::task(host, &crate::inscriber::recipes(host), &slots)?;
    Some(InscriberResult { result, press })
}

/// The inscriber's `BaseFilter.allowInsert` for `slot`; `held` is top, middle, bottom; yes while no recipes are known.
pub fn inscriber_accepts(host: &dyn Host, slot: InscriberSlot, stack: &ItemStack, held: [Option<&ItemStack>; 3]) -> bool {
    let ids = held.map(|s| s.map(crate::cells::sid));
    crate::inscriber::can_insert(&crate::inscriber::recipes(host), slot.index(), crate::cells::sid(stack), ids)
}

/// AE2's inscriber speed factor by speed cards installed: 2, 3, 5, 10, 50.
pub fn inscriber_speed(cards: usize) -> i32 {
    crate::inscriber::speed_factor(cards)
}

/// `ChargerRecipes.findRecipe`: the item `item` charges into; None when no charger recipe takes it.
pub fn charger_result(host: &dyn Host, item: &str) -> Option<String> {
    crate::world::charger_result(host, item)
}

/// A chargeable stack's (stored AE, capacity, charge rate a tick before `charger_charge_rate`); None without a battery.
pub fn item_charge(stack: &ItemStack) -> Option<(f64, f64, f64)> {
    let (_, rate) = crate::world::item_battery(crate::cells::sid(stack))?;
    Some((crate::world::item_power(stack), crate::powered::capacity(stack)?, rate))
}

/// Writes `ae` (at least 0, at most the capacity) as the stack's stored AE; nothing for an item with no battery.
pub fn set_item_charge(stack: &mut ItemStack, ae: f64) {
    if let Some(max) = crate::powered::capacity(stack) {
        crate::world::set_item_power(stack, ae.clamp(0.0, max));
    }
}

/// `AEConfig.chargerChargeRate`: the factor on every item's charge rate.
pub fn charger_charge_rate() -> f64 {
    crate::config::config().charger_charge_rate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inscriber_slots_index_as_ae2s() {
        assert_eq!(InscriberSlot::Top.index(), 0);
        assert_eq!(InscriberSlot::Middle.index(), 1);
        assert_eq!(InscriberSlot::Bottom.index(), 2);
    }

    #[test]
    fn speed_is_ae2s_table() {
        let table: Vec<i32> = (0..7).map(inscriber_speed).collect();
        assert_eq!(table, [2, 3, 5, 10, 50, 50, 50]);
    }

    #[test]
    fn charger_rate_defaults_to_one() {
        assert_eq!(charger_charge_rate(), 1.0);
    }
}
