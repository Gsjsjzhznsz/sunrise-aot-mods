//! The drawer screen (GuiDrawers, ContainerDrawers*, SlotUpgrade, SlotStorage, InventoryUpgrade): the drawer's slots
//! shown (not taken), its five upgrade slots, the player's inventory. The upgrade slots are the block entity's
//! item slots 0..4; `drawers::store` and `sync_upgrades` keep the saved `Upgrades` copy the client draws from.

use crate::config;
use crate::data::*;
use crate::util::*;
use crate::{Drawers, drawers};
use mod_api::*;
use std::sync::Arc;

pub(crate) const MENU: &str = "storagedrawers:drawers";

pub(crate) fn register(r: &mut dyn Registrar) {
    for id in drawers::all_drawer_ids() {
        let block = r.block_key(&id);
        r.block_container(
            &block,
            ModContainer {
                slots: 5,
                faces: std::array::from_fn(|_| Vec::new()),
                inputs: Vec::new(),
                outputs: Vec::new(),
                insert_rules: Vec::new(),
                menu: Some(MENU.to_owned()),
            },
        );
    }
    r.menu_part(MENU, Drawers);
    let _ = r.register_menu_screen(MENU, Arc::new(create));
}

/// InventoryUpgrade.isItemValidForSlot: storage, status and void upgrades (the others go in by hand only).
fn valid_upgrade(id: &str) -> bool {
    matches!(Upgrade::of(id), Some(Upgrade::Storage(_) | Upgrade::Status(_) | Upgrade::Void))
}

/// canRemoveStorageUpgrade: a storage upgrade comes out only if what the drawers hold still fits.
pub(crate) fn can_remove_storage(d: &Drawer, level: u8) -> bool {
    let mut mult = config::storage_multiplier(level);
    if d.effective_storage_multiplier() == mult {
        mult -= 1;
    }
    let added = mult.saturating_mul(d.drawer_capacity());
    for i in 0..d.slots.len() {
        if !d.enabled(i) || d.is_empty(i) {
            continue;
        }
        let item_cap = added.saturating_mul(d.stack_size(i));
        if d.max_capacity(i) - item_cap < d.count(i) {
            return false;
        }
    }
    true
}

pub(crate) fn slot_rules(host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
    if event.container != MenuContainer::Main || event.menu != MENU {
        return;
    }
    event.max_stack = event.max_stack.min(1);
    let id = stack_id(event.stack);
    if !valid_upgrade(&id) {
        event.may_place = false;
    }
    let Some(pos) = event.context.pos else { return };
    let Some(level) = here(host) else { return };
    let Some((_, d)) = drawers::at(host, level, pos) else { return };
    match Upgrade::of(&id) {
        Some(Upgrade::Storage(l)) if d.upgrades.get(event.slot).is_some_and(|u| u.as_ref().is_some_and(|u| same(u, event.stack))) => {
            if !can_remove_storage(&d, l) {
                event.may_pickup = false;
            }
        }
        Some(Upgrade::Creative(_)) => {
            let creative = event.context.player.and_then(|p| host.player(p)).is_some_and(|p| creative(host, p));
            if !creative {
                event.may_pickup = false;
            }
        }
        _ => {}
    }
}

/// The upgrade slots changed (through the screen): the saved copy, the state and the client follow.
pub(crate) fn sync_upgrades(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let Some((at, before)) = drawers::at(&*host, level, pos) else { return };
    let mut d = before.clone();
    for i in 0..5 {
        let s = at.entity.item_slot(&*host, i as u32).ok().flatten();
        d.set_upgrade(i, s);
    }
    if d != before {
        let _ = at.entity.merge_data(host, d.save());
        let _ = at.entity.sync(host);
        drawers::update_state(host, &at, &d);
        crate::network::invalidate();
    }
}

/// Writes the upgrades into the block entity's slots (a right click added one).
pub(crate) fn write_upgrade_slots(host: &mut dyn ServerHost, entity: BlockEntityRef, d: &Drawer) {
    let _ = host.transaction(|host, tx| {
        for i in 0..5 {
            let _ = entity.set_item_slot(host, tx, i as u32, d.upgrades[i].clone());
        }
        Ok::<(), ()>(())
    });
}

// ---- The client's screen

const COORDS_1: [[f32; 2]; 1] = [[80.0, 36.0]];
const COORDS_2: [[f32; 2]; 2] = [[80.0, 23.0], [80.0, 49.0]];
const COORDS_4: [[f32; 2]; 4] = [[67.0, 23.0], [67.0, 49.0], [93.0, 23.0], [93.0, 49.0]];
const COORDS_3: [[f32; 2]; 3] = [[80.0, 23.0], [67.0, 49.0], [93.0, 49.0]];

fn coords(kind: Kind) -> &'static [[f32; 2]] {
    match (kind, kind.drawer_count()) {
        (Kind::Compacting, _) => &COORDS_3,
        (_, 1) => &COORDS_1,
        (_, 2) => &COORDS_2,
        _ => &COORDS_4,
    }
}

fn texture(kind: Kind) -> &'static str {
    match (kind, kind.drawer_count()) {
        (Kind::Compacting, _) => "storagedrawers:gui/drawers_comp",
        (_, 1) => "storagedrawers:gui/drawers_1",
        (_, 2) => "storagedrawers:gui/drawers_2",
        _ => "storagedrawers:gui/drawers_4",
    }
}

fn create(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let block = open.block?.to_owned();
    let kind = Kind::of(&block)?;
    let pos = open.pos?;
    let title = open.title.cloned();
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 199.0,
        slots: (0..5).map(|i| Some(slot_at([44.0 + i as f32 * 18.0, 86.0]))).collect(),
        inventory_x: 8.0,
        inventory_y: 117.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    };
    Some(MenuScreen::new(layout).with_draw(move |host, frame, ctx| draw(host, kind, pos, title.as_ref(), ctx, frame.origin)))
}

fn draw(host: &dyn ClientHost, kind: Kind, pos: Pos, title: Option<&Text>, ctx: &mut dyn DrawContext, o: [f32; 2]) {
    let tex = texture(kind);
    ctx.sprite(tex, [0.0, 0.0, 176.0, 199.0], [o[0], o[1], 176.0, 199.0], None);
    let d = here(host)
        .and_then(|l| host.block_entity(l, pos))
        .and_then(|e| e.data(host))
        .map(|n| Drawer::load(kind, &n));
    // The drawer's slots: their items over the slot, then the disabled mark (smDisabled 176,0).
    if let Some(d) = &d {
        for (i, c) in coords(kind).iter().enumerate() {
            if d.enabled(i)
                && let Some(p) = d.proto(i)
            {
                ctx.item_stack(p, [o[0] + c[0], o[1] + c[1]], 16.0);
            }
            ctx.sprite(tex, [176.0, 0.0, 16.0, 16.0], [o[0] + c[0], o[1] + c[1], 16.0, 16.0], None);
        }
        // Upgrade slots the player can't take from.
        for (i, u) in d.upgrades.iter().enumerate() {
            let locked = match (u, d.upgrade_kinds[i]) {
                (Some(_), Some(Upgrade::Storage(l))) => !can_remove_storage(d, l),
                (Some(_), Some(Upgrade::Creative(_))) => !host.local_player().is_some_and(|p| creative(host, p)),
                _ => false,
            };
            if locked {
                ctx.sprite(tex, [176.0, 0.0, 16.0, 16.0], [o[0] + 44.0 + i as f32 * 18.0, o[1] + 86.0, 16.0, 16.0], None);
            }
        }
    }
    let name = d
        .as_ref()
        .and_then(|d| d.custom_name.clone())
        .or_else(|| title.map(|t| host.text_string(t)))
        .unwrap_or_else(|| {
            let key = if kind == Kind::Compacting { "storageDrawers.container.compDrawers" } else { "storageDrawers.container.drawers" };
            lang(host, key, "Drawers")
        });
    ctx.text(&name, [o[0] + 8.0, o[1] + 6.0], 0xFF40_4040, false);
    ctx.text(&lang(host, "storageDrawers.container.upgrades", "Upgrades"), [o[0] + 8.0, o[1] + 75.0], 0xFF40_4040, false);
    ctx.text(&lang(host, "container.inventory", "Inventory"), [o[0] + 8.0, o[1] + 105.0], 0xFF40_4040, false);
}
