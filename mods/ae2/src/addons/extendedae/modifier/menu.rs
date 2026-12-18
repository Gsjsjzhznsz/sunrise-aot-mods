//! The item menu (upstream `ItemPatternModifier`, `ContainerPatternModifier`): its slots mirror the item's lists.

use super::actions::{self, Patterns};
use super::{Button, ITEM, MENU, PAGES, REPLACE_PAGE, SLOTS, inventory};
use crate::api::AeKey;
use crate::api::crafting::{PatternCells, encode_pattern, pattern_cells};
use crate::api::menu::{rate_ok, slot_accepts};
use crate::api::storage::{key_of_stack, stack_of_key};
use mod_api::*;
use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Mutex;

const BLANK_PATTERN: &str = "ae2:blank_pattern";
const OFF_HAND_SLOT: i32 = -106;
const OFF_HAND_INDEX: usize = 40;
const PICKUP: i32 = 0;
const SWAP: i32 = 2;
const QUICK_CRAFT: i32 = 5;
const SEED_TICKS: u32 = 40;

#[derive(Clone, Copy)]
struct Session {
    slot: i32,
    window: Option<i32>,
    page: u8,
    /// The menu's slots hold the item's lists; nothing is clicked or saved before.
    seeded: bool,
    waited: u32,
}

static SESSIONS: Mutex<Option<HashMap<u128, Session>>> = Mutex::new(None);
/// The locked inventory index and the page, for the client's click prediction.
static CLIENT: Mutex<(Option<usize>, u8)> = Mutex::new((None, 0));

fn with_sessions<R>(f: impl FnOnce(&mut HashMap<u128, Session>) -> R) -> R {
    let mut g = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

fn session(player: u128) -> Option<Session> {
    with_sessions(|m| m.get(&player).copied())
}

fn update(player: u128, f: impl FnOnce(&mut Session)) {
    with_sessions(|m| {
        if let Some(s) = m.get_mut(&player) {
            f(s);
        }
    });
}

pub(super) fn forget_all() {
    *SESSIONS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub(super) fn client_forget() {
    set_client(None, 0);
}

pub(super) fn set_client(locked: Option<usize>, page: u8) {
    *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = (locked, page);
}

fn inventory_index(slot: i32) -> Option<usize> {
    if slot == OFF_HAND_SLOT { Some(OFF_HAND_INDEX) } else { usize::try_from(slot).ok() }
}

/// The server's session, else what the client's screen knows.
fn locked_and_page(player: Option<u128>) -> (Option<usize>, u8) {
    match player.and_then(session) {
        Some(s) => (inventory_index(s.slot), s.page),
        None => *CLIENT.lock().unwrap_or_else(|e| e.into_inner()),
    }
}

fn is_item(host: &dyn Host, stack: &ItemStack, id: &str) -> bool {
    stack.item().id(host) == Some(id)
}

/// AE2's `PatternDetailsHelper.isEncodedPattern`, as its provider's pattern slot asks it.
fn is_encoded(stack: &ItemStack) -> bool {
    slot_accepts("ae2:pattern_provider", 0, stack).0
}

struct Game<'a> {
    host: &'a dyn Host,
    level: LevelRef,
}

impl Patterns for Game<'_> {
    type Stack = ItemStack;

    fn is_encoded(&self, stack: &ItemStack) -> bool {
        is_encoded(stack)
    }

    fn decodes(&self, stack: &ItemStack) -> bool {
        // An addon's pattern item has no cells of AE2's four kinds.
        self.cells(stack).is_some() || (is_encoded(stack) && stack.item().id(self.host).is_some_and(|id| !id.starts_with("ae2:")))
    }

    fn is_blank(&self, stack: &ItemStack) -> bool {
        is_item(self.host, stack, BLANK_PATTERN)
    }

    fn blank(&self) -> Option<ItemStack> {
        ItemStack::new(self.host.item_key(&Identifier::parse(BLANK_PATTERN).ok()?)?, 1)
    }

    fn one_less(&self, stack: ItemStack) -> Option<ItemStack> {
        stack.shrink(1)
    }

    fn key(&self, stack: &ItemStack) -> AeKey {
        key_of_stack(self.host, stack)
    }

    fn cells(&self, stack: &ItemStack) -> Option<PatternCells> {
        pattern_cells(self.host, stack)
    }

    fn encode(&self, cells: &PatternCells) -> Option<ItemStack> {
        encode_pattern(self.host, self.level, cells)
    }

    fn recipe(&self, cells: &PatternCells) -> Option<String> {
        let slots = (0..9).map(|i| cells.inputs.get(i).and_then(Option::as_ref).and_then(|(k, _)| stack_of_key(self.host, k, 1))).collect();
        let kind = Identifier::parse("minecraft:crafting").ok()?;
        let found = self.level.recipe_for(self.host, &kind, &RecipeInput::Crafting { width: 3, height: 3, slots }).ok()??;
        Some(found.recipe.to_string())
    }
}

struct CustomData;

impl Component for CustomData {
    type Value = Compound;

    fn id(&self) -> &str {
        "minecraft:custom_data"
    }

    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(c) => Some(c.clone()),
            _ => None,
        }
    }

    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

fn stack_at(host: &mut dyn ServerHost, place: ItemPlace) -> Option<ItemStack> {
    place.with_stack(host, |s| s.project()).flatten()
}

/// The modifier, if it is still in `slot`.
fn held(host: &mut dyn ServerHost, player: u128, slot: i32) -> Option<ItemStack> {
    let stack = stack_at(host, ItemPlace::PlayerSlot { player, slot })?;
    is_item(&*host, &stack, ITEM).then_some(stack)
}

fn open_menu(host: &dyn Host, player: u128, s: &Session) -> Option<MenuRef> {
    let menu = host.player(player)?.container_menu(host)?;
    if menu.kind(host).flatten().as_deref() != Some(MENU) {
        return None;
    }
    let id = menu.container_id(host)?;
    s.window.is_none_or(|w| w == id).then_some(menu)
}

fn read_slots(host: &dyn Host, menu: MenuRef) -> Vec<Option<ItemStack>> {
    (0..SLOTS).map(|i| menu.slot(host, i).flatten()).collect()
}

thread_local! {
    /// Set during the modifier's own slot writes, which `ItemPlace::MenuSlot` also puts to `menu_slot_rules`.
    static WRITING: Cell<bool> = const { Cell::new(false) };
}

/// The menu's slots changed from `now` to `new`, all or nothing.
fn write_slots(host: &mut dyn ServerHost, menu: MenuRef, now: &[Option<ItemStack>], new: &[Option<ItemStack>]) -> bool {
    if now == new {
        return true;
    }
    WRITING.set(true);
    let done = host.transaction(|host, tx| {
        for (slot, (a, b)) in now.iter().zip(new).enumerate().filter(|(_, (a, b))| a != b) {
            let place = ItemPlace::MenuSlot { menu, slot };
            if let Some(a) = a
                && place.extract(host, tx, &ItemResource::of(a), a.count()).unwrap_or(0) != a.count()
            {
                return Err(());
            }
            if let Some(b) = b
                && place.insert(host, tx, &ItemResource::of(b), b.count()).unwrap_or(0) != b.count()
            {
                return Err(());
            }
        }
        Ok::<(), ()>(())
    })
    .is_ok();
    WRITING.set(false);
    done
}

/// The slots onto the item (upstream's inventories save on each change).
fn save(host: &mut dyn ServerHost, player: u128, slot: i32, slots: &[Option<ItemStack>]) -> bool {
    if held(host, player, slot).is_none() {
        return false;
    }
    let Some(lists) = inventory::save(slots, |s| s.to_nbt(&*host)) else { return false };
    let place = ItemPlace::PlayerSlot { player, slot };
    host.transaction(|host, tx| {
        place.edit(host, tx, |editor| {
            let mut data = editor.get(&CustomData).unwrap_or_default();
            for (name, list) in lists {
                match list {
                    Some(list) => data.insert(JavaString::from(name), list),
                    None => data.remove(&JavaString::from(name)),
                };
            }
            if data.is_empty() {
                editor.remove(&CustomData);
            } else {
                let _ = editor.set(&CustomData, data);
            }
        })
    })
    .is_ok()
}

fn seed(host: &mut dyn ServerHost, player: u128) -> bool {
    let Some(s) = session(player) else { return false };
    if s.seeded {
        return true;
    }
    let Some(menu) = open_menu(&*host, player, &s) else { return false };
    let Some(stack) = held(host, player, s.slot) else { return false };
    let data = stack.components().and_then(|c| c.as_nbt().get(&JavaString::from(CustomData.id()))).and_then(|t| CustomData.decode(t)).unwrap_or_default();
    let slots = inventory::load(&data, |c| ItemStack::from_nbt(&*host, c));
    let window = menu.container_id(&*host);
    // Marked first: the writes' own change notice saves the same values back.
    update(player, |x| {
        x.seeded = true;
        x.window = window;
    });
    let now = read_slots(&*host, menu);
    let done = write_slots(host, menu, &now, &slots);
    if !done {
        update(player, |x| x.seeded = false);
    }
    done
}

fn open(host: &mut dyn ServerHost, player: u128, hand: Hand) {
    let slot = match hand {
        Hand::Main => host.player(player).and_then(|p| p.selected_slot(&*host)).and_then(|s| i32::try_from(s).ok()),
        Hand::Off => Some(OFF_HAND_SLOT),
    };
    let Some(slot) = slot.filter(|&slot| held(host, player, slot).is_some()) else { return };
    let Some(index) = inventory_index(slot).and_then(|i| u32::try_from(i).ok()) else { return };
    let Some(key) = host.menu_keys().into_iter().find(|k| k.id(&*host).is_some_and(|n| n.as_str() == MENU)) else { return };
    let mut request = ModMenuOpen::new(key, Text::translate("item.extendedae.pattern_modifier", Vec::new()));
    request.opening_hand = Some(hand);
    request.extra = index.to_le_bytes().to_vec();
    request.data = vec![0];
    with_sessions(|m| m.insert(player, Session { slot, window: None, page: 0, seeded: false, waited: 0 }));
    let opened = host.player(player).map(|p| p.open_mod_menu(host, request));
    match opened {
        Some(Ok(Some(menu))) => {
            let window = menu.container_id(&*host).filter(|w| *w >= 0);
            update(player, |s| s.window = window);
            seed(host, player);
        }
        Some(Ok(None)) => {}
        _ => {
            with_sessions(|m| m.remove(&player));
        }
    }
}

fn close(host: &mut dyn ServerHost, player: u128, s: &Session) {
    if let Some(menu) = open_menu(&*host, player, s)
        && menu.close_container(host)
    {
        return;
    }
    with_sessions(|m| m.remove(&player));
}

/// `ItemMenuHost.onBroadcastChanges`: the item still in its slot, and the slots of a staged open filled.
pub(super) fn tick(host: &mut dyn ServerHost, player: u128) {
    let Some(s) = session(player) else { return };
    if held(host, player, s.slot).is_none() {
        close(host, player, &s);
    } else if !s.seeded && !seed(host, player) {
        update(player, |x| x.waited += 1);
        if s.waited >= SEED_TICKS {
            close(host, player, &s);
        }
    }
}

fn press(host: &mut dyn ServerHost, player: u128, button: Button) {
    let Some(s) = session(player).filter(|s| s.seeded) else { return };
    if held(host, player, s.slot).is_none() {
        close(host, player, &s);
        return;
    }
    let Some(menu) = open_menu(&*host, player, &s) else { return };
    match button {
        Button::Page => {
            let page = (s.page + 1) % PAGES;
            if menu.set_data_slot(host, 0, i32::from(page)).is_ok() {
                update(player, |x| x.page = page);
            }
        }
        Button::Act(action) => {
            let Some(level) = host.level(host.dimension()) else { return };
            let now = read_slots(&*host, menu);
            let mut new = now.clone();
            actions::apply(&Game { host: &*host, level }, &mut new, action);
            write_slots(host, menu, &now, &new);
        }
    }
}

/// AEBaseMenu.clicked keeps the host item in place; upstream's `SingleFakeSlot` copies the cursor.
fn clicked(host: &mut dyn ServerHost, event: &MenuClickedEvent<'_>) -> Flow {
    let player = event.uuid;
    let Some(s) = session(player) else { return Flow::Continue };
    if !s.seeded {
        return Flow::Cancel;
    }
    if held(host, player, s.slot).is_none() {
        close(host, player, &s);
        return Flow::Cancel;
    }
    if event.mode == SWAP && usize::try_from(event.button).ok() == inventory_index(s.slot) {
        return Flow::Cancel;
    }
    let Some(slot) = usize::try_from(event.slot).ok().filter(|&i| inventory::is_fake(i)) else { return Flow::Continue };
    if event.mode == QUICK_CRAFT {
        return Flow::Continue;
    }
    if event.mode == PICKUP
        && s.page == REPLACE_PAGE
        && let Some(menu) = open_menu(&*host, player, &s)
    {
        let ghost = stack_at(host, menu.cursor()).and_then(|mut c| c.set_count(1).is_ok().then_some(c));
        let now = read_slots(&*host, menu);
        let mut new = now.clone();
        new[slot] = ghost;
        write_slots(host, menu, &now, &new);
    }
    Flow::Cancel
}

pub(super) struct ModifierItem;

#[mod_api::sunrise_part]
impl ItemPart for ModifierItem {
    fn use_item(&self, side: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if let HostSide::Server(host) = side {
            open(host, event.player, event.hand);
        }
        Some(InteractionResult::Success)
    }
}

pub(super) struct ModifierMenu;

#[mod_api::sunrise_part]
impl MenuPart for ModifierMenu {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if Button::from_id(event.id).is_some() { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let player = event.context.player;
        if let Some(button) = Button::from_id(event.context.id)
            && rate_ok(player)
        {
            press(event.subject.host(), player, button);
        }
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent<'_>) -> Flow {
        clicked(host, event)
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        let (locked, page) = locked_and_page(event.context.player);
        match event.container {
            MenuContainer::Player if locked == Some(event.slot) => {
                event.may_place = false;
                event.may_pickup = false;
            }
            MenuContainer::Main if !WRITING.get() => {
                let blank = is_item(host, event.stack, BLANK_PATTERN);
                event.may_place &= inventory::may_place(event.slot, page, is_encoded(event.stack), blank);
                event.may_pickup &= inventory::may_pickup(event.slot, page);
            }
            _ => {}
        }
    }

    fn menu_pick_all(&self, _host: &dyn Host, event: &mut MenuPickAllEvent<'_>) {
        let (locked, page) = locked_and_page(event.context.player);
        match event.container {
            MenuContainer::Player if locked == Some(event.slot) => event.allowed = false,
            MenuContainer::Main => event.allowed &= inventory::may_pickup(event.slot, page),
            _ => {}
        }
    }

    fn menu_slot_changed(&self, host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
        let Some(player) = event.context.player else { return };
        let Some(s) = session(player).filter(|s| s.seeded) else { return };
        let slots: Vec<Option<ItemStack>> = (0..SLOTS).map(|i| event.context.slot(MenuContainer::Main, i)).collect();
        if !save(host, player, s.slot, &slots) {
            close(host, player, &s);
        }
    }

    fn menu_removed(&self, _host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        with_sessions(|m| {
            if m.get(&event.uuid).is_some_and(|s| s.window.is_none_or(|w| w == event.window)) {
                m.remove(&event.uuid);
            }
        });
    }

    fn menu_still_valid(&self, _cx: &dyn LoopContext, event: &mut MenuStillValidEvent<'_>) {
        event.valid = session(event.player).is_some();
    }
}
