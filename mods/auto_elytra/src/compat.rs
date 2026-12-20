//! Calls whose signature differs between Sunrise builds, kept in one place.
use mod_api::{ClientHost, ItemKey, ItemStack, PlayerRef};

pub fn jump_down(host: &dyn ClientHost) -> bool {
    host.vanilla_key_mapping("key.jump")
        .is_ok_and(|jump| jump.is_down(host).unwrap_or(false))
}

pub fn toggle_clicked(host: &mut dyn ClientHost) -> bool {
    let Ok(toggle) = host.mod_key_mapping("auto_elytra", "toggle") else {
        return false;
    };
    toggle.consume_click(host).unwrap_or(false)
}

pub fn inventory(host: &dyn ClientHost, player: PlayerRef) -> Vec<(u32, ItemStack)> {
    player
        .with_inventory(host, |view| {
            (0..36)
                .chain([38, 40])
                .filter_map(|slot| Some((slot, view.get(slot)?.project()?)))
                .collect()
        })
        .unwrap_or_default()
}

pub fn item_id(host: &dyn ClientHost, item: ItemKey) -> String {
    item.id(host).map(str::to_owned).unwrap_or_default()
}
