//! The enchant extractor (11 "Enchant extractor", 13, 14): three slots (enchanted item, books, result), the screen with
//! its scrolling list of the item's enchantments, the server-checked click that moves one enchantment onto a book for
//! levels, and the look (the item floating and bobbing above the block, books on top). Rules: `logic::extractor`.

use super::util::*;
use super::{config, red, tr_args};
use crate::logic::extractor::{self as rules, Click, Refusal};
use mod_api::*;
use std::sync::{Arc, Mutex};

pub(crate) const BLOCK: &str = "sunnyevolution:enchant_extractor";
pub(crate) const MENU: &str = "sunnyevolution:enchant_extractor";
const BOOK: &str = "minecraft:book";
const ENCHANTED_BOOK: &str = "minecraft:enchanted_book";
const ENCHANTMENTS: &str = "minecraft:enchantments";
const STORED: &str = "minecraft:stored_enchantments";

const S_ITEM: usize = 0;
const S_BOOKS: usize = 1;
const S_RESULT: usize = 2;

pub(crate) struct ExtractorPart;
struct ExtractorMenu;

pub(crate) fn register(r: &mut dyn Registrar) {
    let t = r.block_entity_type("enchant_extractor").blocks(&[BLOCK]).ticker_when(super::sleep::ticks).build();
    r.block_entity_part(&t, ExtractorPart).expect("enchant extractor block entity");
    let k = r.block_key(BLOCK);
    r.block_container(&k, ModContainer {
        slots: 3,
        faces: std::array::from_fn(|_| vec![S_ITEM, S_BOOKS, S_RESULT]),
        inputs: vec![S_ITEM, S_BOOKS],
        outputs: vec![S_ITEM, S_BOOKS, S_RESULT],
        insert_rules: Vec::new(),
        menu: Some(MENU.to_owned()),
    });
    r.menu_part(MENU, ExtractorMenu);
    let _ = r.register_menu_screen(MENU, Arc::new(create));
}

// ---- Enchantments on stacks ----------------------------------------------------------------------------------------------

/// The (id, level) pairs of component `key` (`minecraft:enchantments` or `stored_enchantments`), sorted by id; the
/// list the screen shows and the button ids index. Both the plain map and the older `levels` wrapper are read.
pub(crate) fn enchantments_in(stack: &ItemStack, key: &str) -> Vec<(String, u32)> {
    let Some(c) = stack.components() else { return Vec::new() };
    let map = match c.as_nbt().get(&j(key)) {
        Some(Tag::Compound(e)) => match e.get(&j("levels")) {
            Some(Tag::Compound(l)) => l.clone(),
            _ => e.clone(),
        },
        _ => return Vec::new(),
    };
    let mut out: Vec<(String, u32)> = map.iter().filter_map(|(k, v)| {
        let level = match v {
            Tag::Int(v) => *v,
            Tag::Short(v) => i32::from(*v),
            Tag::Byte(v) => i32::from(*v),
            _ => return None,
        };
        (level > 0).then(|| (k.to_string_lossy(), level as u32))
    }).collect();
    out.sort();
    out
}

fn is_id(stack: &ItemStack, id: &str) -> bool {
    cached_item_id(stack.item()) == Some(id)
}

/// The item slot takes items with at least one applied enchantment (enchanted books store theirs, so they don't).
fn item_ok(stack: &ItemStack) -> bool {
    !is_id(stack, ENCHANTED_BOOK) && !enchantments_in(stack, ENCHANTMENTS).is_empty()
}

/// `stack` without enchantment `id`, the component kept in the form it had.
fn without(stack: &ItemStack, id: &str) -> ItemStack {
    let mut out = stack.clone();
    let mut patch: Compound = out.components().map(Compound::from).unwrap_or_default();
    if let Some(Tag::Compound(e)) = patch.get_mut(&j(ENCHANTMENTS)) {
        if let Some(Tag::Compound(l)) = e.get_mut(&j("levels")) {
            l.remove(&j(id));
        } else {
            e.remove(&j(id));
        }
    }
    let _ = out.set_components(patch);
    out
}

fn with_repair_cost(stack: &mut ItemStack, cost: i32) {
    let mut patch: Compound = stack.components().map(Compound::from).unwrap_or_default();
    if cost <= 0 {
        patch.remove(&j("minecraft:repair_cost"));
    } else {
        patch.insert(j("minecraft:repair_cost"), Tag::Int(cost));
    }
    let _ = stack.set_components(patch);
}

fn repair_cost(stack: &ItemStack) -> i32 {
    match stack.components().and_then(|c| c.as_nbt().get(&j("minecraft:repair_cost")).cloned()) {
        Some(Tag::Int(v)) => v,
        _ => 0,
    }
}

fn book_with(host: &dyn Host, id: &str, level: u32) -> Option<ItemStack> {
    let mut b = stack_of(host, ENCHANTED_BOOK, 1)?;
    let mut map = Compound::new();
    map.insert(j(id), Tag::Int(level as i32));
    let mut patch: Compound = b.components().map(Compound::from).unwrap_or_default();
    patch.insert(j(STORED), Tag::Compound(map));
    b.set_components(patch).ok()?;
    Some(b)
}

fn max_level(host: &dyn Host, id: &str) -> u32 {
    host.enchantments().into_iter().find(|e| e.id == id).map_or(1, |e| e.max_level.max(1))
}

// ---- The block -----------------------------------------------------------------------------------------------------------

#[mod_api::sunrise_part]
impl BlockPart for ExtractorPart {
    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        super::sleep::contents_changed(host, event);
    }

    /// Opens the screen, never placing the held block (session rules: UI blocks take no placements).
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        super::machines::open_at(host, event.click.player, pos(event.click.pos))
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        super::machines::open_at(host, event.click.player, pos(event.click.pos))
    }

    /// Items are kept on the dropped block (11).
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(stack) = event.stack else { return };
        let keep = get_c(&custom_data(stack), "extractor");
        let Some(Tag::List(items)) = keep.get(&j("Items")).cloned() else { return };
        let Some(e) = host.block_entity(event.level, event.pos) else { return };
        let _ = host.transaction(|host, tx| {
            for t in items.iter() {
                let Tag::Compound(c) = t else { continue };
                let slot = get_i(c, "Slot", -1);
                if (0..3).contains(&slot)
                    && let Some(s) = ItemStack::from_nbt(&*host, c)
                {
                    let _ = e.set_item_slot(host, tx, slot as u32, Some(s));
                }
            }
            Ok::<(), ()>(())
        });
    }
}

/// `block_drops`: the three slots (the saved `Items` list, as the game wrote it) ride on the dropped block; the
/// contents do not scatter (`pre_remove_side_effects`).
pub(crate) fn keep_on_drop(data: &Compound, drops: &mut [ItemDrop]) {
    let Some(items) = data.get(&j("Items")).filter(|t| matches!(t, Tag::List(l) if !l.is_empty())).cloned() else { return };
    let mut keep = Compound::new();
    keep.insert(j("Items"), items);
    for d in drops.iter_mut().filter(|d| cached_item_id(d.stack.item()) == Some(BLOCK)) {
        let mut c = custom_data(&d.stack);
        set_c(&mut c, "extractor", keep.clone());
        set_custom_data(&mut d.stack, c);
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for ExtractorPart {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    /// Hoppers follow the slot rules: enchanted items into the item slot, plain books into the book slot, nothing
    /// into the result.
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(match event.slot {
            S_ITEM => item_ok(event.stack),
            S_BOOKS => is_id(event.stack, BOOK),
            _ => false,
        })
    }

    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        super::sleep::on_load(event);
    }

    /// What the client draws (the floating item and the books) follows the slots.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        // Idle (perf budget): no item and no books, and the shown look already says so; it sleeps until the slots
        // change or it loads again (`sleep`).
        let idle = event.subject.with_view(|v| {
            let empty = v.item_slot(S_ITEM as u32).is_none()
                && v.item_slot(S_BOOKS as u32).is_none()
                && matches!(v.nbt().get(&j("shown")), Some(Tag::Compound(c)) if c.len() == 1 && is_int(c, "books", 0));
            (empty, v.level(), v.position())
        });
        if let Some((true, level, at)) = idle {
            super::sleep::doze(event.subject.host(), level, at);
            return;
        }
        let mut changed = None;
        tick_on_fields(&mut event.subject, |host, p, f| {
            let mut shown = Compound::new();
            if let Some(Some(s)) = f.items.get(S_ITEM)
                && let Some(c) = s.to_nbt(&*host)
            {
                set_c(&mut shown, "item", c);
            }
            set_i(&mut shown, "books", f.items.get(S_BOOKS).cloned().flatten().map_or(0, |b| b.count() as i32));
            if get_c(&f.nbt, "shown") != shown {
                set_c(&mut f.nbt, "shown", shown);
                changed = Some(arr(p));
            }
        });
        if let Some(at) = changed {
            sync_at(event.subject.host(), at);
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        set_c(&mut tag, "shown", get_c(event.entity.nbt(), "shown"));
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render(host, event);
    }

    /// The contents ride on the dropped block instead of scattering (11 "kept on the item").
    fn pre_remove_side_effects(&self, _level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        event.effects.set_keep_contents(true);
    }
}

// ---- The menu (server) ---------------------------------------------------------------------------------------------------

/// A click on enchantment `index` of the sorted list (11 "Clicking an enchantment").
fn extract(host: &mut dyn ServerHost, uuid: u128, index: usize, items: &mut Vec<Option<ItemStack>>) {
    if items.len() < 3 {
        items.resize(3, None);
    }
    let Some(pl) = host.player(uuid) else { return };
    let item = items[S_ITEM].clone();
    let list = item.as_ref().map(|s| enchantments_in(s, ENCHANTMENTS)).unwrap_or_default();
    let Some((id, level)) = list.get(index).cloned() else { return };
    let books = items[S_BOOKS].as_ref().filter(|b| is_id(b, BOOK)).map_or(0, ItemStack::count);
    let c = Click {
        item_enchanted: item.as_ref().is_some_and(item_ok),
        books,
        result_empty: items[S_RESULT].is_none(),
        has_enchantment: true,
    };
    let cost = rules::cost(max_level(&*host, &id), level, config().extractor_cost_multiplier);
    let creative = pl.is_creative(&*host).unwrap_or(false);
    let levels = pl.experience(&*host).map_or(0, |x| x.level);
    match rules::check(c, cost, levels, creative) {
        Err(Refusal::Silent) => {}
        Err(Refusal::TooFewLevels(n)) => {
            let _ = pl.tell(host, red(tr_args("msg.sunnyevolution.extractor.levels", &[n.to_string().as_str()])));
        }
        Ok(()) => {
            let Some(item) = item else { return };
            let Some(book) = book_with(&*host, &id, level) else { return };
            if !creative && cost > 0 {
                let _ = pl.give_levels(host, -(cost.min(i32::MAX as u32) as i32));
            }
            items[S_BOOKS] = items[S_BOOKS].as_ref().and_then(|b| with_count(b, b.count() - 1)).filter(|b| b.count() > 0);
            let mut rest = without(&item, &id);
            with_repair_cost(&mut rest, rules::repair_cost_after(repair_cost(&item), list.len()));
            items[S_ITEM] = Some(rest);
            items[S_RESULT] = Some(book);
            let at = pl.entity().position(&*host).unwrap_or([0.0; 3]);
            if let Some(level) = pl.level(&*host) {
                let _ = level.play_sound(host, "minecraft:block.enchantment_table.use", at, SoundSource::Blocks, 1.0, 1.0, None);
            }
        }
    }
}

#[mod_api::sunrise_part]
impl MenuPart for ExtractorMenu {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if event.block == Some(BLOCK) && (0..256).contains(&event.id) { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let (uuid, id) = (event.context.player, event.context.id);
        if !(0..256).contains(&id) {
            return;
        }
        let changed = tick_on_fields(&mut event.subject, |host, _, f| extract(host, uuid, id as usize, &mut f.items));
        if changed && let Some(handle) = event.subject.with_view(|view| view.handle()) {
            let _ = handle.sync(event.subject.host());
        }
        if changed && let Some((level, at)) = event.subject.with_view(|view| (view.level(), view.position())) {
            // A sleeping block's tick shows the new settings (`sleep`).
            super::sleep::wake(event.subject.host(), level, at);
        }
    }

    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main {
            return;
        }
        event.may_place = match event.slot {
            S_ITEM => item_ok(event.stack),
            S_BOOKS => is_id(event.stack, BOOK),
            _ => false,
        };
    }
}

// ---- The screen (client) --------------------------------------------------------------------------------------------------

const W: f32 = 198.0;
const H: f32 = 170.0;
const INV_X: f32 = 19.0;
const INV_Y: f32 = 87.0;
const ITEM_AT: [f32; 2] = [18.0, 26.0];
const BOOK_AT: [f32; 2] = [40.0, 26.0];
const RESULT_AT: [f32; 2] = [29.0, 48.0];
/// The enchantment list: 120 wide (rows 114 + a 6-px scroll bar), 4 rows of 14 px with 1-px gaps.
const LIST: [f32; 4] = [70.0, 18.0, 120.0, 60.0];
const ROW_H: f32 = 15.0;
const ROWS: usize = 4;
const THEME_R: [f32; 4] = [182.0, 5.0, 9.0, 9.0];

static SCROLL: Mutex<usize> = Mutex::new(0);

fn inside(r: [f32; 4], at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn slot_of(at: [f32; 2], icon: Option<&str>) -> Option<ScreenSlot> {
    Some(ScreenSlot { position: at, no_item_icon: icon.map(str::to_owned) })
}

fn create(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != MENU {
        return None;
    }
    *SCROLL.lock().unwrap_or_else(|e| e.into_inner()) = 0;
    let layout = MenuScreenLayout {
        width: W,
        height: H,
        slots: vec![slot_of(ITEM_AT, Some("minecraft:container/slot/sword")), slot_of(BOOK_AT, Some("sunnyevolution:container/slot/book")),
                    slot_of(RESULT_AT, None)],
        inventory_x: INV_X,
        inventory_y: INV_Y,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    };
    Some(MenuScreen::new(layout)
        .with_draw(|host, frame, draw| draw_screen(host, draw, frame.origin, frame.at))
        .with_click(|host, frame, _right| click(host, frame.at))
        .with_tooltip(|host, frame, _slot, lines| tooltip(host, frame.at, lines)))
}

/// The enchantments of the item the open menu's item slot shows.
fn shown_list(host: &dyn ClientHost) -> Vec<(String, u32)> {
    host.local_player().and_then(|p| p.container_menu(host)).and_then(|m| m.slot(host, S_ITEM)).flatten()
        .filter(item_ok).map(|s| enchantments_in(&s, ENCHANTMENTS)).unwrap_or_default()
}

fn scroll_of(n: usize) -> usize {
    let mut s = SCROLL.lock().unwrap_or_else(|e| e.into_inner());
    *s = (*s).min(n.saturating_sub(ROWS));
    *s
}

fn name_of(host: &dyn ClientHost, id: &str, level: u32) -> String {
    let (ns, path) = id.split_once(':').unwrap_or(("minecraft", id));
    let name = lang(host, &format!("enchantment.{ns}.{}", path.replace('/', ".")), path);
    if max_level(host, id) <= 1 && level == 1 {
        return name;
    }
    format!("{name} {}", lang(host, &format!("enchantment.level.{level}"), &level.to_string()))
}

fn row_rect(k: usize) -> [f32; 4] {
    [LIST[0], LIST[1] + k as f32 * ROW_H, LIST[2] - 7.0, ROW_H - 1.0]
}

fn bar_rect() -> [f32; 4] {
    [LIST[0] + LIST[2] - 6.0, LIST[1], 6.0, LIST[3]]
}

fn slot_frame(draw: &mut dyn DrawContext, o: [f32; 2], at: [f32; 2]) {
    let light = super::config_ui::theme_dir() == "light";
    draw.fill([o[0] + at[0] - 1.0, o[1] + at[1] - 1.0, 18.0, 18.0], if light { 0xFF37_373F } else { 0xFF0C_0C10 });
    draw.fill([o[0] + at[0], o[1] + at[1], 16.0, 16.0], if light { 0xFF8B_8B95 } else { 0xFF1E_1E26 });
}

pub(crate) fn draw_inventory(draw: &mut dyn DrawContext, o: [f32; 2], x: f32, y: f32) {
    for row in 0..3 {
        for col in 0..9 {
            slot_frame(draw, o, [x + col as f32 * 18.0, y + row as f32 * 18.0]);
        }
    }
    for col in 0..9 {
        slot_frame(draw, o, [x + col as f32 * 18.0, y + 58.0]);
    }
}

fn draw_screen(host: &dyn ClientHost, draw: &mut dyn DrawContext, o: [f32; 2], mouse: [f32; 2]) {
    let theme = super::config_ui::theme_dir();
    let light = theme == "light";
    let text = if light { 0xFF40_4040 } else { 0xFFE0_E0E0 };
    draw.sprite(&format!("sunnyevolution:gui/{theme}/enchant_extractor"), [0.0, 0.0, W, H], [o[0], o[1], W, H], None);
    draw.text(&lang(host, "block.sunnyevolution.enchant_extractor", "Enchant Extractor"), [o[0] + 8.0, o[1] + 6.0], text, !light);
    draw.text(&lang(host, "container.inventory", "Inventory"), [o[0] + INV_X, o[1] + INV_Y - 10.0], text, !light);
    // Theme toggle.
    draw.fill([o[0] + THEME_R[0], o[1] + THEME_R[1], THEME_R[2], THEME_R[3]], if light { 0xFF30_3030 } else { 0xFFD0_D0D0 });
    draw.fill([o[0] + THEME_R[0] + 2.0, o[1] + THEME_R[1] + 2.0, THEME_R[2] - 4.0, THEME_R[3] - 4.0], if light { 0xFFD0_D0D0 } else { 0xFF30_3030 });
    for at in [ITEM_AT, BOOK_AT, RESULT_AT] {
        slot_frame(draw, o, at);
    }
    // An arrow from the two inputs down to the result.
    draw.fill([o[0] + 36.0, o[1] + 43.0, 2.0, 3.0], 0xFF80_8090);
    draw_inventory(draw, o, INV_X, INV_Y);
    // The list.
    draw.fill([o[0] + LIST[0] - 1.0, o[1] + LIST[1] - 1.0, LIST[2] + 2.0, LIST[3] + 2.0], if light { 0xFF55_555F } else { 0xFF0A_0A0C });
    draw.fill([o[0] + LIST[0], o[1] + LIST[1], LIST[2], LIST[3]], if light { 0xFF9C_9CA8 } else { 0xFF20_2028 });
    let list = shown_list(host);
    let top = scroll_of(list.len());
    for k in 0..ROWS {
        let Some((id, level)) = list.get(top + k) else { break };
        let r = row_rect(k);
        let rect = [o[0] + r[0], o[1] + r[1], r[2], r[3]];
        widget_button(draw, rect, "", true, inside(r, mouse));
        let mut label = name_of(host, id, *level);
        while label.chars().count() > 1 && draw.text_width(&label) > r[2] - 6.0 {
            label.pop();
        }
        let colour = if host.enchantments().iter().any(|e| &e.id == id && e.curse) { 0xFFFF_5555 } else { 0xFFFF_FFFF };
        draw.text(&label, [rect[0] + 3.0, rect[1] + 3.0], colour, true);
    }
    // Scroll bar.
    let b = bar_rect();
    draw.fill([o[0] + b[0], o[1] + b[1], b[2], b[3]], if light { 0xFF60_6068 } else { 0xFF10_1014 });
    if list.len() > ROWS {
        let span = (list.len() - ROWS) as f32;
        let h = (b[3] * ROWS as f32 / list.len() as f32).max(8.0);
        let y = b[1] + (b[3] - h) * top as f32 / span;
        draw.fill([o[0] + b[0], o[1] + y, b[2], h], if light { 0xFFD0_D0D8 } else { 0xFF80_8090 });
    }
}

fn click(host: &dyn ClientHost, at: [f32; 2]) -> Option<i32> {
    let sound = || {
        let _ = host.play_local_sound(&SoundPlay::ui("minecraft:ui.button.click").with_volume(0.3), 0);
    };
    if inside(THEME_R, at) {
        super::config_ui::toggle_theme();
        sound();
        return None;
    }
    let list = shown_list(host);
    let b = bar_rect();
    if inside(b, at) && list.len() > ROWS {
        let f = ((at[1] - b[1]) / b[3]).clamp(0.0, 1.0);
        *SCROLL.lock().unwrap_or_else(|e| e.into_inner()) = (f * (list.len() - ROWS) as f32).round() as usize;
        return None;
    }
    let top = scroll_of(list.len());
    let k = (0..ROWS).find(|k| inside(row_rect(*k), at))?;
    let index = top + k;
    (index < list.len()).then(|| {
        sound();
        index as i32
    })
}

fn tooltip(host: &dyn ClientHost, at: [f32; 2], lines: &mut Vec<(Text, u32)>) {
    let list = shown_list(host);
    let top = scroll_of(list.len());
    let Some(k) = (0..ROWS).find(|k| inside(row_rect(*k), at)) else { return };
    let Some((id, level)) = list.get(top + k) else { return };
    let cost = rules::cost(max_level(host, id), *level, config().extractor_cost_multiplier);
    lines.push((Text::literal(name_of(host, id, *level)), 0xFFFF_FFFF));
    lines.push((Text::literal(lang(host, "gui.sunnyevolution.extractor.level", "Level: %1$s").replace("%1$s", &level.to_string())), 0xFFAA_AAAA));
    lines.push((Text::literal(lang(host, "gui.sunnyevolution.extractor.cost", "Cost: %1$s levels").replace("%1$s", &cost.to_string())), 0xFF55_FF55));
}

/// The mouse wheel over the list.
pub(crate) fn mouse_scrolled(screen: &ScreenView<'_>, scroll: f64) -> bool {
    if screen.menu != Some(MENU) || scroll == 0.0 {
        return false;
    }
    let at = [screen.mouse[0] - screen.rect[0], screen.mouse[1] - screen.rect[1]];
    if !inside(LIST, at) {
        return false;
    }
    let mut s = SCROLL.lock().unwrap_or_else(|e| e.into_inner());
    *s = if scroll > 0.0 { s.saturating_sub(1) } else { *s + 1 };
    true
}

// ---- The look (client) ------------------------------------------------------------------------------------------------------

/// The floating item each extractor shows, decoded once per change of its `shown.item` (perf budget: no stack decode
/// per frame).
static SHOWN_ITEMS: Mutex<Option<std::collections::HashMap<[i32; 3], (Compound, Option<ItemStack>)>>> = Mutex::new(None);

fn shown_item(host: &dyn ClientHost, at: [i32; 3], item: &Compound) -> Option<ItemStack> {
    let mut g = SHOWN_ITEMS.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(Default::default);
    if let Some((c, s)) = m.get(&at)
        && c == item
    {
        return s.clone();
    }
    let s = ItemStack::from_nbt(host, item);
    if m.len() > 4096 {
        m.clear();
    }
    m.insert(at, (item.clone(), s.clone()));
    s
}

fn render(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    // Read in place; nothing shown, nothing drawn, and the empty draw is kept: the engine stops calling here until
    // `shown` changes (perf budget).
    let Some(Tag::Compound(shown)) = tag(event.entity.nbt(), "shown") else {
        keep_world(event);
        return;
    };
    let item = match tag(shown, "item") {
        Some(Tag::Compound(c)) if !c.is_empty() => Some(c),
        _ => None,
    };
    let books = get_i(shown, "books", 0);
    if item.is_none() && books <= 0 {
        keep_world(event);
        return;
    }
    // The floating item is a small detail: not drawn beyond `DETAIL_DISTANCE`. With none, the book pile stands still.
    let floating = item.is_some() && !far(&*event.draw, event.pos, DETAIL_DISTANCE);
    let still = item.is_none();
    let stack = item.filter(|_| floating).and_then(|c| shown_item(host, event.pos, c));
    let draw = &mut *event.draw;
    let t = draw.game_time() as f64 + f64::from(draw.partial());
    draw.level_light();
    // The item floats above the centre at 1.15 + 0.1 x sin(t / 40), half size, turning slowly.
    if let Some(stack) = stack {
        draw.push();
        draw.translate([0.5, (1.15 + 0.1 * (t / 40.0).sin()) as f32, 0.5]);
        draw.rotate_about([0.0, 1.0, 0.0], ((t * 1.5) % 360.0) as f32, [0.0, 0.0, 0.0]);
        draw.scale([0.5, 0.5, 0.5]);
        let _ = draw.item(&stack, ItemDisplayContext::Fixed, None, 0);
        draw.pop();
    }
    // The books lie on the top face (height 0.76, half size), up to three in a small pile.
    // The book stack is built once (perf budget: no id lookup or stack per frame).
    static BOOK_STACK: std::sync::OnceLock<ItemStack> = std::sync::OnceLock::new();
    let book = match BOOK_STACK.get() {
        Some(b) => Some(b),
        None => stack_of(host, BOOK, 1).map(|b| BOOK_STACK.get_or_init(|| b)),
    };
    if books > 0
        && let Some(book) = book
    {
        for k in 0..books.min(3) {
            draw.push();
            draw.translate([0.5, 0.76 + k as f32 * 0.03, 0.5]);
            draw.rotate_about([0.0, 1.0, 0.0], 20.0 * k as f32, [0.0, 0.0, 0.0]);
            draw.rotate_about([1.0, 0.0, 0.0], -90.0, [0.0, 0.0, 0.0]);
            draw.scale([0.5, 0.5, 0.5]);
            let _ = draw.item(book, ItemDisplayContext::Fixed, None, k);
            draw.pop();
        }
    }
    // Books alone read no time: kept until `shown` changes.
    if still {
        keep_world(event);
    }
}
