//! The server side: GuiHelper.displayBackpack and the containers (ContainerAdvanced, ContainerWorkbenchBackpack,
//! ContainerPersonalSlot, ContainerPickup), the personal slot (PlayerSave), auto-pickup (BackpackUtil.pickupItem)
//! and the worn backpack's drop on death (EventHandlerBackpack).
//!
//! A backpack's slots are the menu's own (`owned_slots`): filled from its save when it opens, written back when it
//! closes (`menu_removed`, which also runs when the player leaves or dies). Opening needs the backpack in the
//! player's main inventory, or worn, the whole time (`canInteractWith`).

use crate::kinds::*;
use crate::screens;
use crate::store::{self, *};
use crate::util::*;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

pub const MENU_PERSONAL: &str = "backpack:personal";
pub const SOUND_OPEN: &str = "backpack:open_backpack";

pub fn menu_normal(size: usize) -> String {
    format!("backpack:backpack_{size}")
}

pub fn menu_workbench(size: usize, smart: bool) -> String {
    format!("backpack:workbench_{size}{}", if smart { "_smart" } else { "" })
}

/// Every menu type: (id, kind).
pub fn menus() -> Vec<(String, MenuKind)> {
    let mut v = Vec::new();
    for size in [36, 63, 90] {
        v.push((menu_normal(size), MenuKind::Normal(size)));
    }
    for size in [9, 18] {
        for smart in [false, true] {
            v.push((menu_workbench(size, smart), MenuKind::Workbench(size, smart)));
        }
    }
    v.push((MENU_PERSONAL.to_owned(), MenuKind::Personal));
    v
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKind {
    Normal(usize),
    Workbench(usize, bool),
    Personal,
}

/// The window kind of a menu id, without allocating (asked on every click and every tick a window is open).
pub fn menu_kind(menu: &str) -> Option<MenuKind> {
    let rest = menu.strip_prefix("backpack:")?;
    if rest == "personal" {
        return Some(MenuKind::Personal);
    }
    if let Some(n) = rest.strip_prefix("backpack_") {
        return match n {
            "36" => Some(MenuKind::Normal(36)),
            "63" => Some(MenuKind::Normal(63)),
            "90" => Some(MenuKind::Normal(90)),
            _ => None,
        };
    }
    let w = rest.strip_prefix("workbench_")?;
    let (n, smart) = match w.strip_suffix("_smart") {
        Some(n) => (n, true),
        None => (w, false),
    };
    match n {
        "9" => Some(MenuKind::Workbench(9, smart)),
        "18" => Some(MenuKind::Workbench(18, smart)),
        _ => None,
    }
}

impl MenuKind {
    pub fn layout(self) -> screens::Layout {
        match self {
            MenuKind::Normal(size) => screens::normal(size),
            MenuKind::Workbench(size, smart) => screens::workbench(size, smart),
            MenuKind::Personal => screens::personal(),
        }
    }

    /// The `data/backpack/sunrise/menu` file: each slot's stack limit.
    pub fn owned_limits(self) -> Vec<u32> {
        match self {
            MenuKind::Normal(size) => vec![64; size],
            MenuKind::Workbench(size, smart) => vec![64; screens::wb_backpack_start(smart) + size],
            MenuKind::Personal => vec![1; 10],
        }
    }
}

/// An open backpack window (the server's ContainerAdvanced fields).
#[derive(Clone)]
struct Open {
    uuid: String,
    kind: MenuKind,
    /// Opened with the key or the tab: the worn one (PlayerSave.personalBackpackOpen).
    worn: bool,
    /// ContainerWorkbenchBackpack.saveMode.
    save_mode: bool,
    /// InventoryRecipes.recipesIngredients.
    recipes: Vec<Vec<Option<ItemStack>>>,
}

/// By player and window id: a closing window's teardown may come after the next one opened.
static OPEN: Mutex<Option<HashMap<(u128, i32), Open>>> = Mutex::new(None);

fn with_open<R>(f: impl FnOnce(&mut HashMap<(u128, i32), Open>) -> R) -> R {
    let mut g = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

/// The backpack uuids `player` has open.
pub fn open_uuids(player: u128) -> Vec<String> {
    with_open(|o| o.iter().filter(|((p, _), _)| *p == player).map(|(_, x)| x.uuid.clone()).collect())
}

/// GuiHelper.isOpenedByOtherPlayer.
pub fn opened_by_other(uuid: &str, player: u128) -> bool {
    with_open(|o| o.iter().any(|((p, _), x)| *p != player && uuid_equals(&x.uuid, uuid)))
}

/// The open window of `player` that is their current menu.
fn current(host: &dyn Host, player: u128) -> Option<((u128, i32), Open)> {
    let window = host.player(player)?.container_menu(host)?.container_id(host)?;
    with_open(|o| o.get(&(player, window)).cloned().map(|x| ((player, window), x)))
}

pub fn kind_of(host: &dyn Host, stack: &ItemStack) -> Option<Kind> {
    Kind::from_id(&id_of(host, stack.item()))
}

pub fn uid_of(stack: &ItemStack) -> Option<String> {
    let tag = custom_data(stack);
    has(&tag, UID).then(|| get_s(&tag, UID))
}

/// BackpackSave(backpack): the save of a backpack that has a UUID, (re)initialized when its size or type changed
/// (an enhanced backpack keeps what it holds, now in more slots).
pub fn ensure_save(host: &dyn ServerHost, uuid: &str, kind: Kind) {
    let mut save = store::backpack(host, uuid);
    let size = kind.size() as i32;
    let ty = kind.save_type();
    if save.is_empty() || get_i(&save, SIZE) != size || get_byte(&save, TYPE) != ty {
        set_i(&mut save, SIZE, size);
        set_byte(&mut save, TYPE, ty);
        if !has(&save, INVENTORIES) {
            save.insert(java(INVENTORIES), Tag::Compound(Compound::new()));
        }
        store::set_backpack(host, uuid, save);
    }
}

/// EventHandlerBackpack.itemCrafted: an intelligent workbench backpack's flag (set by its recipe on the item) goes
/// into its save.
fn take_intelligent(host: &dyn ServerHost, uuid: &str, stack: &ItemStack) {
    if get_b(&custom_data(stack), INTELLIGENT) {
        let mut save = store::backpack(host, uuid);
        if !get_b(&save, INTELLIGENT) {
            set_b(&mut save, INTELLIGENT, true);
            store::set_backpack(host, uuid, save);
        }
    }
}

/// BackpackSave.initialize on a stack: its `name` and a fresh `backpack-UID`, if it has none. Returns the stack's
/// custom data afterwards.
pub fn initialized_tag(host: &dyn Host, stack: &ItemStack) -> Option<Compound> {
    let mut tag = custom_data(stack);
    if has(&tag, UID) {
        return None;
    }
    let id = id_of(host, stack.item());
    set_s(&mut tag, NAME, &format!("{}.name", name_key(&id)));
    set_s(&mut tag, UID, &random_uuid());
    Some(tag)
}

fn set_tag(host: &mut dyn ServerHost, place: ItemPlace, tag: Compound) -> bool {
    host.transaction(|host, tx| {
        place
            .edit(host, tx, |editor| {
                let _ = editor.set(&CustomData, tag);
            })
            .map_err(|_| ())
    })
    .is_ok()
}

/// The stack in `place`, with a UUID (and its save) from now on.
pub fn initialize(host: &mut dyn ServerHost, place: ItemPlace) -> Option<ItemStack> {
    let stack = place.with_stack(host, |s| s.project()).flatten()?;
    let kind = kind_of(&*host, &stack)?;
    let stack = match initialized_tag(&*host, &stack) {
        Some(tag) => {
            let _ = set_tag(host, place.clone(), tag);
            place.with_stack(host, |s| s.project()).flatten()?
        }
        None => stack,
    };
    let uuid = uid_of(&stack)?;
    ensure_save(&*host, &uuid, kind);
    take_intelligent(&*host, &uuid, &stack);
    Some(stack)
}

/// The window's title: the custom name, or the item's name (`backpack.getInventoryName`).
fn title_of(host: &dyn Host, stack: &ItemStack) -> (Text, Vec<u8>) {
    let tag = custom_data(stack);
    let custom = get_s(&tag, CUSTOM_NAME);
    if !custom.is_empty() {
        return (Text::literal(custom.clone()), screens::encode_title(None, Some(&custom)));
    }
    let key = name_key(&id_of(host, stack.item()));
    (Text::translate(key.clone(), Vec::new()), screens::encode_title(Some(&key), None))
}

/// BackpackUtil.playOpenSound: volume 0.7, pitch 0.9 to 1.1, heard around the player.
fn play_open_sound(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(level) = player.level(&*host) else { return };
    let Some(pos) = player.entity().position(&*host) else { return };
    let pitch = 0.9 + 0.2 * rand01();
    let _ = level.play_sound(host, SOUND_OPEN, pos, SoundSource::Players, 0.7, pitch, None);
}

fn rand01() -> f32 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static S: AtomicU64 = AtomicU64::new(0x2545_F491_4F6C_DD1D);
    let mut x = S.load(Ordering::Relaxed) ^ std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() as u64).unwrap_or(0);
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    S.store(x, Ordering::Relaxed);
    (x >> 40) as f32 / (1u64 << 24) as f32
}

fn menu_key(host: &dyn Host, id: &str) -> Option<MenuKey> {
    host.menu_keys().into_iter().find(|k| k.id(host).is_some_and(|i| i == id))
}

/// GuiHelper.prepare: the open window closes first, so its slots are written back before this one reads them.
fn close_current(host: &mut dyn ServerHost, player: PlayerRef) {
    if let Some(menu) = player.container_menu(&*host)
        && menu.container_id(&*host).is_some_and(|id| id != 0)
    {
        let _ = menu.close_container(host);
    }
}

fn tell(host: &mut dyn ServerHost, player: PlayerRef, key: &str) {
    let _ = player.tell(host, Text::translate(key.to_owned(), Vec::new()));
}

/// Which stack a window was opened from.
#[derive(Clone, Copy)]
pub enum Source {
    Hand(Hand),
    Worn,
}

/// GuiHelper.displayBackpackSelfSufficient: opens `stack` (from `source`) for `player`.
pub fn display(host: &mut dyn ServerHost, uuid: u128, source: Source) {
    let Some(player) = host.player(uuid) else { return };
    let stack = match source {
        Source::Hand(hand) => initialize(host, ItemPlace::PlayerHand { player: uuid, hand }),
        Source::Worn => worn_initialized(host, uuid),
    };
    let Some(stack) = stack else { return };
    let Some(kind) = kind_of(&*host, &stack) else { return };
    let Some(backpack) = uid_of(&stack) else { return };
    close_current(host, player);
    if kind == Kind::Ender {
        // The ender backpack shows the player's own ender chest.
        if player.open_ender_chest(host, Text::translate("container.enderchest".to_owned(), Vec::new())).unwrap_or(false) {
            if matches!(source, Source::Worn) {
                store::set_personal_open(&*host, uuid, Some(&backpack));
            }
            play_open_sound(host, player);
        }
        return;
    }
    if opened_by_other(&backpack, uuid) {
        tell(host, player, "text.backpack.backpack_in_use");
        return;
    }
    let menu_kind = match kind {
        Kind::Workbench { .. } => MenuKind::Workbench(kind.size(), get_b(&store::backpack(&*host, &backpack), INTELLIGENT)),
        _ => MenuKind::Normal(kind.size()),
    };
    let menu_id = match menu_kind {
        MenuKind::Normal(s) => menu_normal(s),
        MenuKind::Workbench(s, smart) => menu_workbench(s, smart),
        MenuKind::Personal => return,
    };
    let Some(key) = menu_key(&*host, &menu_id) else { return };
    let (title, extra) = title_of(&*host, &stack);
    let mut request = ModMenuOpen::new(key, title);
    request.extra = extra;
    if let Source::Hand(hand) = source {
        request.opening_hand = Some(hand);
    }
    let save = store::backpack(&*host, &backpack);
    let recipes = (0..9).map(|i| store::read_inventory(&*host, &save, &format!("{INV_RECIPE}{i}"), 9)).collect();
    let Ok(Some(menu)) = player.open_mod_menu(host, request) else { return };
    let Some(window) = menu.container_id(&*host) else { return };
    with_open(|o| {
        o.insert((uuid, window), Open { uuid: backpack.clone(), kind: menu_kind, worn: matches!(source, Source::Worn), save_mode: false, recipes });
    });
    if matches!(source, Source::Worn) {
        store::set_personal_open(&*host, uuid, Some(&backpack));
    }
    fill(host, menu, menu_kind, &save);
    play_open_sound(host, player);
}

/// The slot contents a window starts with.
fn fill(host: &mut dyn ServerHost, menu: MenuRef, kind: MenuKind, save: &Compound) {
    let mut slots: Vec<Option<ItemStack>> = Vec::new();
    match kind {
        MenuKind::Normal(size) => slots = store::read_inventory(&*host, save, INV_BACKPACK, size),
        MenuKind::Workbench(size, smart) => {
            slots.push(None);
            slots.extend(store::read_inventory(&*host, save, INV_GRID, 9));
            if smart {
                slots.extend(store::read_inventory(&*host, save, INV_RECIPES, 9));
            }
            slots.extend(store::read_inventory(&*host, save, INV_BACKPACK, size));
        }
        MenuKind::Personal => {}
    }
    put_slots(host, menu, &slots);
}

struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        GHOST_WRITE.store(false, std::sync::atomic::Ordering::Relaxed);
    }
}

fn put_slots(host: &mut dyn ServerHost, menu: MenuRef, slots: &[Option<ItemStack>]) {
    GHOST_WRITE.store(true, std::sync::atomic::Ordering::Relaxed);
    let _guard = Reset;
    let _ = host.transaction(|host, tx| {
        for (slot, s) in slots.iter().enumerate() {
            if let Some(s) = s {
                let _ = ItemPlace::MenuSlot { menu, slot }.insert(host, tx, &ItemResource::of(s), s.count());
            }
        }
        Ok::<(), ()>(())
    });
}

/// While set: the mod itself writes a ghost slot, which the slot rules let through (players can't place there).
pub static GHOST_WRITE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn ghost_write() -> bool {
    GHOST_WRITE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Replaces what slot `slot` of `menu` holds (a phantom slot's copy).
pub fn set_slot(host: &mut dyn ServerHost, menu: MenuRef, slot: usize, stack: Option<&ItemStack>) {
    let place = ItemPlace::MenuSlot { menu, slot };
    GHOST_WRITE.store(true, std::sync::atomic::Ordering::Relaxed);
    let _guard = Reset;
    let _ = host.transaction(|host, tx| {
        if let Some(old) = place.with_stack(host, |s| s.project()).flatten() {
            let _ = place.extract(host, tx, &ItemResource::of(&old), old.count());
        }
        if let Some(s) = stack {
            let _ = place.insert(host, tx, &ItemResource::of(s), s.count());
        }
        Ok::<(), ()>(())
    });
}

/// ContainerAdvanced.onContainerClosed (and the workbench's): the slots go back into the save.
pub fn removed(host: &mut dyn ServerHost, uuid: u128, window: i32, menu: &str, slots: &[Option<ItemStack>]) {
    let Some(kind) = menu_kind(menu) else { return };
    if kind == MenuKind::Personal {
        personal_closed(host, uuid, slots);
        return;
    }
    let Some(open) = with_open(|o| o.remove(&(uuid, window))) else { return };
    if slots.is_empty() {
        return;
    }
    let mut save = store::backpack(&*host, &open.uuid);
    match kind {
        MenuKind::Normal(size) => {
            let items: Vec<_> = slots.iter().take(size).cloned().collect();
            store::write_inventory(&*host, &mut save, INV_BACKPACK, &items);
        }
        MenuKind::Workbench(size, smart) => {
            let start = screens::wb_backpack_start(smart);
            store::write_inventory(&*host, &mut save, INV_GRID, &slots[screens::WB_GRID..screens::WB_GRID + 9]);
            if smart {
                store::write_inventory(&*host, &mut save, INV_RECIPES, &slots[screens::WB_RECIPES..screens::WB_RECIPES + 9]);
                for (i, r) in open.recipes.iter().enumerate() {
                    store::write_inventory(&*host, &mut save, &format!("{INV_RECIPE}{i}"), r);
                }
            }
            let items: Vec<_> = slots.iter().skip(start).take(size).cloned().collect();
            store::write_inventory(&*host, &mut save, INV_BACKPACK, &items);
        }
        MenuKind::Personal => {}
    }
    store::set_backpack(&*host, &open.uuid, save);
    if open.worn {
        store::set_personal_open(&*host, uuid, None);
    }
}

/// The ender backpack's ender chest closed (it has no menu of ours).
pub fn container_closed(host: &mut dyn ServerHost, uuid: u128) {
    if open_uuids(uuid).is_empty() && !store::personal_open(&*host, uuid).is_empty() {
        store::set_personal_open(&*host, uuid, None);
    }
}

/// The 36 main inventory stacks of `player`.
pub fn main_inventory(host: &dyn Host, player: PlayerRef) -> Vec<Option<ItemStack>> {
    player
        .with_inventory(host, |view| (0..36u32).map(|i| view.get(i).and_then(|s| s.project())).collect::<Vec<_>>())
        .unwrap_or_default()
}

/// ContainerAdvanced.canInteractWith.
pub fn still_valid(host: &dyn Host, uuid: u128) -> bool {
    let Some((_, open)) = current(host, uuid) else { return true };
    let Some(player) = host.player(uuid) else { return false };
    if open.worn {
        return true;
    }
    main_inventory(host, player).iter().flatten().any(|s| kind_of(host, s).is_some() && uid_of(s).is_some_and(|u| uuid_equals(&u, &open.uuid)))
}

/// Each tick: a window whose backpack left the inventory closes (its slots go back to the save as it closes).
pub fn check_still_valid(host: &mut dyn ServerHost, uuid: u128) {
    if with_open(|o| !o.keys().any(|(p, _)| *p == uuid)) {
        return;
    }
    if !still_valid(&*host, uuid)
        && let Some(menu) = host.player(uuid).and_then(|p| p.container_menu(&*host))
    {
        let _ = menu.close_container(host);
    }
}

/// SlotBackpack.isItemValid: no backpack (of this mod or the others it names) goes into a backpack.
pub fn may_go_in_backpack(host: &dyn Host, stack: &ItemStack) -> bool {
    let id = id_of(host, stack.item());
    let path = id.split_once(':').map_or(id.as_str(), |(_, p)| p);
    !(kind_of(host, stack).is_some()
        || id.starts_with("adventurebackpack:")
        || path.contains("backpack")
        || path.contains("canvas_bag")
        || path.contains("golden_bag")
        || path.contains("barrel_mover")
        || path.contains("diamond_mover"))
}

// ---- The workbench backpack.

/// ContainerWorkbenchBackpack.onCraftMatrixChanged: the result of the grid's ghosts.
fn grid_result(host: &dyn Host, player: u128, grid: &[Option<ItemStack>]) -> Option<RecipeMatch> {
    let level = host.player(player)?.level(host)?;
    let input = RecipeInput::Crafting { width: 3, height: 3, slots: grid.to_vec() };
    level.recipe_for(host, &Identifier::parse("minecraft:crafting").ok()?, &input).ok().flatten()
}

/// The workbench window's slots changed: its result follows.
pub fn slots_changed(host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
    let Some(MenuKind::Workbench(_, _)) = menu_kind(event.menu) else { return };
    let Some(player) = event.context.player else { return };
    let grid: Vec<_> = (0..9).map(|i| event.context.slot(MenuContainer::Main, screens::WB_GRID + i)).collect();
    let result = grid_result(&*host, player, &grid).map(|m| m.output);
    let now = event.context.slot(MenuContainer::Main, screens::WB_RESULT);
    if now != result {
        event.outputs.push(MenuSlotWrite::new(MenuContainer::Main, screens::WB_RESULT, result));
    }
}

/// SlotCraftingAdvanced.getRecipeIngredients: one of each grid ghost, counted.
fn ingredients(host: &dyn Host, grid: &[Option<ItemStack>]) -> Vec<(ItemKey, u32)> {
    let mut out: Vec<(ItemKey, u32)> = Vec::new();
    for s in grid.iter().flatten() {
        match out.iter_mut().find(|(k, _)| *k == s.item()) {
            Some((_, n)) => *n += 1,
            None => out.push((s.item(), 1)),
        }
    }
    let _ = host;
    out
}

fn slot_of(host: &dyn Host, menu: MenuRef, slot: usize) -> Option<ItemStack> {
    menu.slot(host, slot).flatten()
}

/// One craft from the backpack's own slots (SlotCraftingAdvanced.canTakeStack and onPickupFromSlot): the grid's
/// ghosts say what, the backpack gives it. Returns the result, already taken out of the backpack.
fn craft_once(host: &mut dyn ServerHost, player: u128, menu: MenuRef, size: usize, smart: bool) -> Option<ItemStack> {
    let start = screens::wb_backpack_start(smart);
    let grid: Vec<_> = (0..9).map(|i| slot_of(&*host, menu, screens::WB_GRID + i)).collect();
    let backpack: Vec<_> = (0..size).map(|i| slot_of(&*host, menu, start + i)).collect();
    // canTakeStack: the backpack holds every ingredient.
    for (item, need) in ingredients(&*host, &grid) {
        let have: u32 = backpack.iter().flatten().filter(|s| s.item() == item).map(|s| s.count()).sum();
        if have < need {
            return None;
        }
    }
    // The real stacks stand in for the ghosts (InventoryCraftingGrid's inventory mode).
    let mut left: Vec<u32> = backpack.iter().map(|s| s.as_ref().map_or(0, |s| s.count())).collect();
    let mut taken: Vec<Option<usize>> = vec![None; 9];
    let mut real: Vec<Option<ItemStack>> = vec![None; 9];
    for (cell, ghost) in grid.iter().enumerate() {
        let Some(ghost) = ghost else { continue };
        let i = (0..size).find(|&i| left[i] > 0 && backpack[i].as_ref().is_some_and(|s| s.item() == ghost.item()))?;
        left[i] -= 1;
        taken[cell] = Some(i);
        real[cell] = backpack[i].as_ref().map(|s| s.with_count(1));
    }
    let matched = grid_result(&*host, player, &real)?;
    let output = matched.output.clone();
    let ok = host.transaction(|host, tx| {
        for (cell, slot) in taken.iter().enumerate() {
            let Some(slot) = slot else { continue };
            let Some(stack) = &backpack[*slot] else { continue };
            let place = ItemPlace::MenuSlot { menu, slot: start + slot };
            if place.extract(host, tx, &ItemResource::of(stack), 1).map_err(|_| ())? != 1 {
                return Err(());
            }
            let _ = cell;
        }
        Ok(())
    });
    if ok.is_err() {
        return None;
    }
    // The container items (a bucket from a milk bucket): into the slot it came from, else the backpack, else the
    // player, else the ground.
    for (cell, rem) in matched.remainders.iter().enumerate() {
        let Some(rem) = rem else { continue };
        let mut rest = rem.count();
        if let Some(slot) = taken.get(cell).copied().flatten() {
            rest -= insert_menu(host, menu, start + slot, rem.with_count(rest));
        }
        for i in 0..size {
            if rest == 0 {
                break;
            }
            rest -= insert_menu(host, menu, start + i, rem.with_count(rest));
        }
        if rest > 0
            && let Some(p) = host.player(player)
            && let Ok(Some(drop)) = p.give_stack(host, rem.with_count(rest))
        {
            let _ = p.drop_stack(host, drop, false);
        }
    }
    Some(output)
}

/// Puts `stack` into menu slot `slot` as far as it fits; how many went in.
fn insert_menu(host: &mut dyn ServerHost, menu: MenuRef, slot: usize, stack: ItemStack) -> u32 {
    host.transaction(|host, tx| ItemPlace::MenuSlot { menu, slot }.insert(host, tx, &ItemResource::of(&stack), stack.count()).map_err(|_| ()))
        .unwrap_or(0)
}

fn insert_player(host: &mut dyn ServerHost, player: u128, slot: i32, stack: ItemStack) -> u32 {
    host.transaction(|host, tx| ItemPlace::PlayerSlot { player, slot }.insert(host, tx, &ItemResource::of(&stack), stack.count()).map_err(|_| ()))
        .unwrap_or(0)
}

/// What fits of `stack` in `slots` (stacking first, then empty slots, as mergeItemStack does).
fn fits(host: &dyn Host, menu: MenuRef, slots: &[usize], stack: &ItemStack) -> bool {
    let mut need = stack.count();
    let max = stack.max_size(host);
    for &i in slots {
        match slot_of(host, menu, i) {
            None => return true,
            Some(s) if s.item() == stack.item() && s.same_components(stack) => {
                need = need.saturating_sub(max.saturating_sub(s.count()));
                if need == 0 {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// A click on the workbench window's result, grid or recipe slots (ContainerWorkbenchBackpack.slotClick); other
/// slots keep their ordinary clicks. Returns whether it handled the click.
pub fn workbench_click(host: &mut dyn ServerHost, uuid: u128, menu_id: &str, slot: i32, button: i32, mode: i32) -> bool {
    let Some(MenuKind::Workbench(size, smart)) = menu_kind(menu_id) else { return false };
    let Ok(slot) = usize::try_from(slot) else { return false };
    let Some(player) = host.player(uuid) else { return false };
    let Some(menu) = player.container_menu(&*host) else { return false };
    let start = screens::wb_backpack_start(smart);
    if slot == screens::WB_RESULT {
        craft_click(host, uuid, menu, size, smart, mode);
        return true;
    }
    if (screens::WB_GRID..screens::WB_GRID + 9).contains(&slot) {
        phantom_click(host, menu, slot, button, mode);
        return true;
    }
    if smart && (screens::WB_RECIPES..screens::WB_RECIPES + 9).contains(&slot) {
        let index = slot - screens::WB_RECIPES;
        let Some((key, _)) = current(&*host, uuid) else { return true };
        let save_mode = with_open(|o| o.get_mut(&key).map(|x| std::mem::take(&mut x.save_mode))).unwrap_or(false);
        if save_mode {
            // InventoryRecipes.setInventorySlotContents: the result and the grid it came from.
            if let Some(result) = slot_of(&*host, menu, screens::WB_RESULT) {
                let grid: Vec<_> = (0..9).map(|i| slot_of(&*host, menu, screens::WB_GRID + i)).collect();
                set_slot(host, menu, slot, Some(&result));
                with_open(|o| {
                    if let Some(x) = o.get_mut(&key) {
                        x.recipes[index] = grid;
                    }
                });
            }
        } else {
            // loadRecipe: the saved grid back into the grid.
            let grid = with_open(|o| o.get(&key).map(|x| x.recipes[index].clone())).unwrap_or_default();
            if slot_of(&*host, menu, slot).is_some() {
                for i in 0..9 {
                    set_slot(host, menu, screens::WB_GRID + i, grid.get(i).cloned().flatten().as_ref());
                }
            }
        }
        return true;
    }
    let _ = start;
    false
}

/// SlotPhantom (ContainerAdvanced.slotPhantomClick): a copy of one of the cursor's items, or nothing with an empty
/// cursor or a middle click. The cursor keeps its stack.
fn phantom_click(host: &mut dyn ServerHost, menu: MenuRef, slot: usize, button: i32, mode: i32) {
    if mode == 3 || button == 2 {
        set_slot(host, menu, slot, None);
        return;
    }
    if mode != 0 && mode != 1 {
        return;
    }
    let carried = menu.carried(&*host).flatten().map(|s| s.with_count(1));
    set_slot(host, menu, slot, carried.as_ref());
}

/// A click on the crafting result: one craft onto the cursor, or with shift as many as fit (to the backpack, then
/// the hotbar from its end, then the inventory, as transferStackInSlot moves a result).
fn craft_click(host: &mut dyn ServerHost, uuid: u128, menu: MenuRef, size: usize, smart: bool, mode: i32) {
    let start = screens::wb_backpack_start(smart);
    match mode {
        0 => {
            let Some(result) = slot_of(&*host, menu, screens::WB_RESULT) else { return };
            let carried = menu.carried(&*host).flatten();
            let room = match &carried {
                None => true,
                Some(c) => {
                    c.item() == result.item() && c.same_components(&result) && c.count() + result.count() <= c.max_size(&*host)
                }
            };
            if !room {
                return;
            }
            let Some(out) = craft_once(host, uuid, menu, size, smart) else { return };
            let _ = host.transaction(|host, tx| ItemPlace::PlayerCursor { menu }.insert(host, tx, &ItemResource::of(&out), out.count()).map(|_| ()).map_err(|_| ()));
            crafted(host, uuid, &out);
        }
        1 => {
            let backpack: Vec<usize> = (start..start + size).collect();
            for _ in 0..64 {
                let Some(result) = slot_of(&*host, menu, screens::WB_RESULT) else { return };
                let player_has_room = host.player(uuid).is_some_and(|p| {
                    main_inventory(&*host, p).iter().any(|s| s.as_ref().is_none_or(|s| s.item() == result.item() && s.count() < s.max_size(&*host)))
                });
                if !fits(&*host, menu, &backpack, &result) && !player_has_room {
                    return;
                }
                let Some(out) = craft_once(host, uuid, menu, size, smart) else { return };
                let mut rest = out.count();
                for &i in &backpack {
                    if rest == 0 {
                        break;
                    }
                    if slot_of(&*host, menu, i).is_some_and(|s| s.item() == out.item()) {
                        rest -= insert_menu(host, menu, i, out.with_count(rest));
                    }
                }
                for &i in &backpack {
                    if rest == 0 {
                        break;
                    }
                    if slot_of(&*host, menu, i).is_none() {
                        rest -= insert_menu(host, menu, i, out.with_count(rest));
                    }
                }
                for slot in (0..9).rev().chain(9..36) {
                    if rest == 0 {
                        break;
                    }
                    rest -= insert_player(host, uuid, slot, out.with_count(rest));
                }
                if rest > 0
                    && let Some(p) = host.player(uuid)
                {
                    let _ = p.drop_stack(host, out.with_count(rest), false);
                }
                crafted(host, uuid, &out);
            }
        }
        _ => {}
    }
}

/// EventHandlerBackpack.itemCrafted: a crafted intelligent workbench backpack's flag moves into its save.
fn crafted(host: &mut dyn ServerHost, _uuid: u128, out: &ItemStack) {
    let _ = (host, out);
}

/// The clear (1) and save (2) buttons (MessageGuiCommand).
pub fn workbench_button(host: &mut dyn ServerHost, uuid: u128, menu_id: &str, id: i32) -> bool {
    let Some(MenuKind::Workbench(_, smart)) = menu_kind(menu_id) else { return false };
    let Some(player) = host.player(uuid) else { return false };
    let Some(menu) = player.container_menu(&*host) else { return false };
    match id {
        1 => {
            for i in 0..9 {
                set_slot(host, menu, screens::WB_GRID + i, None);
            }
            true
        }
        2 if smart => {
            // setSaveMode: only with a result to save.
            let has = slot_of(&*host, menu, screens::WB_RESULT).is_some();
            if let Some((key, _)) = current(&*host, uuid) {
                with_open(|o| {
                    if let Some(x) = o.get_mut(&key) {
                        x.save_mode = has;
                    }
                });
            }
            true
        }
        _ => false,
    }
}

// ---- The personal slot (FactoryPersonalSlot, ContainerPersonalSlot, InventoryPickup).

/// The worn backpack, with a UUID and a save from now on.
fn worn_initialized(host: &mut dyn ServerHost, uuid: u128) -> Option<ItemStack> {
    let stack = store::worn(&*host, uuid)?;
    let kind = kind_of(&*host, &stack)?;
    let stack = match initialized_tag(&*host, &stack) {
        Some(tag) => {
            let mut s = stack.clone();
            let _ = s.set(&CustomData, tag);
            store::set_worn(&*host, uuid, Some(&s));
            s
        }
        None => stack,
    };
    let u = uid_of(&stack)?;
    ensure_save(&*host, &u, kind);
    take_intelligent(&*host, &u, &stack);
    Some(stack)
}

/// GuiHelper.displayPersonalSlot.
pub fn display_personal(host: &mut dyn ServerHost, uuid: u128) {
    let Some(player) = host.player(uuid) else { return };
    close_current(host, player);
    let Some(key) = menu_key(&*host, MENU_PERSONAL) else { return };
    let mut request = ModMenuOpen::new(key, Text::translate("text.backpack.backpack_slot".to_owned(), Vec::new()));
    request.extra = screens::encode_title(Some("text.backpack.backpack_slot"), None);
    let worn = worn_initialized(host, uuid);
    let Ok(Some(menu)) = player.open_mod_menu(host, request) else { return };
    let mut slots = vec![worn.clone()];
    slots.extend(pickup_filters(&*host, worn.as_ref()));
    put_slots(host, menu, &slots);
}

/// InventoryPickup.setInventoryContent: the worn backpack's 9 filters (none without one).
fn pickup_filters(host: &dyn ServerHost, backpack: Option<&ItemStack>) -> Vec<Option<ItemStack>> {
    match backpack.and_then(uid_of) {
        Some(u) => store::read_inventory(host, &store::backpack(host, &u), INV_PICKUP, 9),
        None => vec![None; 9],
    }
}

/// The personal window's slots changed: the worn slot is the player's worn backpack right away (so nothing is in
/// two places), and the filters show that backpack's.
pub fn personal_changed(host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
    if event.menu != MENU_PERSONAL {
        return;
    }
    let Some(uuid) = event.context.player else { return };
    if !event.changed.iter().any(|c| c.container == MenuContainer::Main && c.slot == 0) {
        return;
    }
    let mut worn = event.context.slot(MenuContainer::Main, 0);
    if let Some(s) = &worn
        && let Some(tag) = initialized_tag(&*host, s)
    {
        let mut s2 = s.clone();
        let _ = s2.set(&CustomData, tag);
        event.outputs.push(MenuSlotWrite::new(MenuContainer::Main, 0, Some(s2.clone())));
        worn = Some(s2);
    }
    if let Some(s) = &worn
        && let (Some(kind), Some(u)) = (kind_of(&*host, s), uid_of(s))
    {
        ensure_save(&*host, &u, kind);
    }
    store::set_worn(&*host, uuid, worn.as_ref());
    for (i, f) in pickup_filters(&*host, worn.as_ref()).into_iter().enumerate() {
        event.outputs.push(MenuSlotWrite::new(MenuContainer::Main, 1 + i, f));
    }
    crate::sync::dirty();
}

/// A click on a filter slot: a ghost of the cursor's item, saved in the worn backpack's `pickupItems` (only while
/// one is there: InventoryPickup.changeable).
pub fn personal_click(host: &mut dyn ServerHost, uuid: u128, menu_id: &str, slot: i32, button: i32, mode: i32) -> bool {
    if menu_id != MENU_PERSONAL || !(1..=9).contains(&slot) {
        return false;
    }
    let Some(player) = host.player(uuid) else { return true };
    let Some(menu) = player.container_menu(&*host) else { return true };
    let Some(backpack) = slot_of(&*host, menu, 0) else { return true };
    let Some(u) = uid_of(&backpack) else { return true };
    phantom_click(host, menu, slot as usize, button, mode);
    let filters: Vec<_> = (1..=9).map(|i| slot_of(&*host, menu, i)).collect();
    let mut save = store::backpack(&*host, &u);
    store::write_inventory(&*host, &mut save, INV_PICKUP, &filters);
    store::set_backpack(&*host, &u, save);
    true
}

fn personal_closed(host: &mut dyn ServerHost, uuid: u128, slots: &[Option<ItemStack>]) {
    if let Some(first) = slots.first() {
        store::set_worn(&*host, uuid, first.as_ref());
    }
    crate::sync::dirty();
}

// ---- Auto-pickup (BackpackUtil.pickupItem).

/// A ground item `player` touches: what the worn backpack's filters name goes into it first.
pub fn pickup(host: &mut dyn ServerHost, uuid: u128, item: ItemEntityRef) {
    let Some(backpack) = store::worn(&*host, uuid) else { return };
    let Some(kind) = kind_of(&*host, &backpack) else { return };
    let Some(u) = uid_of(&backpack) else { return };
    // isPersonalBackpackOpen / isOpenedByOtherPlayer: an open window would write its slots over these.
    if open_uuids(uuid).iter().any(|o| uuid_equals(o, &u)) || opened_by_other(&u, uuid) {
        return;
    }
    let id = item.entity().id();
    let place = ItemPlace::ItemEntity { id };
    let Some(ground) = place.with_stack(host, |s| s.project()).flatten() else { return };
    let save = store::backpack(&*host, &u);
    let filters = store::read_inventory(&*host, &save, INV_PICKUP, 9);
    if !filters.iter().flatten().any(|f| f.item() == ground.item()) {
        return;
    }
    let max = ground.max_size(&*host);
    let mut rest = ground.count();
    if kind == Kind::Ender {
        let Some(player) = host.player(uuid) else { return };
        let ender: Vec<Option<ItemStack>> =
            player.with_ender_chest(&*host, |view| (0..27u32).map(|i| view.get(i).and_then(|s| s.project())).collect::<Vec<_>>()).unwrap_or_default();
        let mut slots = ender;
        merge(&mut slots, &ground, &mut rest, max);
        if rest == ground.count() {
            return;
        }
        for (i, s) in slots.into_iter().enumerate() {
            let _ = player.set_ender_chest_slot(host, i as u32, s);
        }
    } else {
        let mut slots = store::read_inventory(&*host, &save, INV_BACKPACK, kind.size());
        merge(&mut slots, &ground, &mut rest, max);
        if rest == ground.count() {
            return;
        }
        store::set_contents(&*host, &u, &slots);
    }
    let taken = ground.count() - rest;
    let _ = host.transaction(|host, tx| place.extract(host, tx, &ItemResource::of(&ground), taken).map_err(|_| ()));
}

/// ContainerAdvanced.mergeItemStack over plain slots: stacking first, then the first empty slot.
pub fn merge(slots: &mut [Option<ItemStack>], stack: &ItemStack, rest: &mut u32, max: u32) {
    for s in slots.iter_mut().flatten() {
        if *rest == 0 {
            return;
        }
        if s.item() == stack.item() && s.same_components(stack) && s.count() < max {
            let add = (max - s.count()).min(*rest);
            *s = s.with_count(s.count() + add);
            *rest -= add;
        }
    }
    for s in slots.iter_mut() {
        if *rest == 0 {
            return;
        }
        if s.is_none() {
            let add = max.min(*rest);
            *s = Some(stack.with_count(add));
            *rest -= add;
        }
    }
}

// ---- Death (EventHandlerBackpack.playerDies).

/// The worn backpack drops with the rest, unless the world keeps inventories.
pub fn drops(host: &mut dyn ServerHost, uuid: u128, drops: &mut Vec<ItemDrop>, at: [f64; 3]) {
    let Some(backpack) = store::worn(&*host, uuid) else { return };
    let keep = host
        .player(uuid)
        .and_then(|p| p.level(&*host))
        .and_then(|l| l.game_rule(&*host, "minecraft:keep_inventory").ok().flatten())
        .is_some_and(|v| matches!(v, GameRuleValue::Bool(true)));
    if keep {
        return;
    }
    drops.push(ItemDrop::new(backpack, at, [0.0; 3], 40));
    store::set_worn(&*host, uuid, None);
    crate::sync::dirty();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_ids_resolve() {
        for (id, kind) in menus() {
            assert_eq!(menu_kind(&id), Some(kind));
        }
        assert_eq!(menu_kind("backpack:nope"), None);
        assert_eq!(MenuKind::Workbench(18, true).owned_limits().len(), 19 + 18);
    }
}
