//! `BlockIronChest`, `TileEntityIronChest`, `TileEntityDirtChest` and `ContainerIronChest`, on the server.
//!
//! - The slots are the game's own (`block_container`): saved, dropped when the chest breaks, reached by hoppers.
//! - The lid: the game counts who has the chest open (`mod_container_viewers`); the count goes to clients in the
//!   block entity's `open`, and the chest's open and close sounds play as it opens and shuts.
//! - The crystal chest: on each change of its contents (`contents_changed`), its eight biggest stacks
//!   (`sortTopStacks`) go to clients in `top`.

use crate::tiers::{DIRT, TIERS, tier_of};
use mod_api::*;

pub(crate) type Pos = [i32; 3];

fn java(s: &str) -> JavaString {
    JavaString::from(s)
}

/// Whether the client's copy says someone has the chest open.
pub(crate) fn is_open(nbt: &Compound) -> bool {
    matches!(nbt.get(&java("open")), Some(Tag::Byte(n)) if *n != 0)
}

/// The crystal chest's shown stacks, from the client's copy.
pub(crate) fn top_stacks(host: &dyn Host, nbt: &Compound) -> Vec<Option<ItemStack>> {
    let Some(Tag::List(list)) = nbt.get(&java("top")) else { return Vec::new() };
    list.iter()
        .map(|t| match t {
            Tag::Compound(c) if !c.is_empty() => ItemStack::from_nbt(host, c),
            _ => None,
        })
        .collect()
}

fn level_of(host: &dyn Host, dimension: &str) -> Option<LevelRef> {
    host.level(dimension)
}

fn block_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<String> {
    level.block(host, pos).and_then(|b| b.id(host).map(str::to_owned))
}

pub(crate) fn item_id(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    stack.item().id(host).map(str::to_owned)
}

// ---- Using the chest (`onBlockActivated`)

/// `IronChestAIOcelotSit` and `isOcelotSitting`: a cat sitting on top keeps the chest shut.
fn cat_sitting_on(host: &dyn Host, level: LevelRef, pos: Pos) -> bool {
    if !crate::config::ocelots_block_chests() {
        return false;
    }
    let min = [f64::from(pos[0]), f64::from(pos[1] + 1), f64::from(pos[2])];
    let max = [min[0] + 1.0, min[1] + 1.0, min[2] + 1.0];
    let mut sitting = false;
    let _ = level.visit_entities_in(host, min, max, &mut |e| {
        let cat = e.kind(host).and_then(|k| k.id(host).map(|n| n.to_string())).is_some_and(|id| id == "minecraft:cat" || id == "minecraft:ocelot");
        if cat && e.is_sitting(host).unwrap_or(false) {
            sitting = true;
            return std::ops::ControlFlow::Break(());
        }
        std::ops::ControlFlow::Continue(())
    });
    sitting
}

/// `onBlockActivated` on the server: nothing opens under a solid block (`isSideSolid(DOWN)` above) or under a sitting
/// cat; otherwise the tier's menu opens.
pub(crate) fn use_chest(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let level = level_of(&*host, host.dimension())?;
    let pos = click.pos;
    let above = [pos[0], pos[1] + 1, pos[2]];
    if level.block_face_sturdy(&*host, above, BlockFace::Down, SupportType::Full).unwrap_or(false) {
        return Some(InteractionResult::SuccessServer);
    }
    if cat_sitting_on(&*host, level, pos) {
        return Some(InteractionResult::SuccessServer);
    }
    let player = host.player(click.player)?;
    let entity = host.block_entity(level, pos)?;
    let _ = player.open_menu(host, entity);
    Some(InteractionResult::SuccessServer)
}

// ---- The lid

/// `openInventory` / `closeInventory`: the count clients swing the lid by, and the chest's sounds
/// (`random.chestopen` as it starts opening, `random.chestclosed` as it shuts).
pub(crate) fn viewers_changed(host: &mut dyn ServerHost, event: &ModContainerViewersEvent<'_>) {
    let Some(level) = level_of(&*host, event.dimension) else { return };
    let pos = event.pos;
    if block_at(&*host, level, pos).as_deref().and_then(tier_of).is_none() {
        return;
    }
    let open = event.viewers > 0;
    if open == (event.previous > 0) {
        return;
    }
    let Some(entity) = host.block_entity(level, pos) else { return };
    let mut data = Compound::new();
    data.insert(java("open"), Tag::Byte(i8::from(open)));
    let _ = entity.merge_data_quiet(host, data);
    let _ = entity.sync(host);
    let sound = if open { "minecraft:block.chest.open" } else { "minecraft:block.chest.close" };
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    // `rand.nextFloat() * 0.1F + 0.9F`
    let pitch = 0.9 + 0.1 * (((pos[0] ^ pos[2].rotate_left(7) ^ event.viewers as i32) as u32 % 1000) as f32 / 1000.0);
    let _ = level.play_sound(host, sound, at, SoundSource::Blocks, 0.5, pitch, None);
}

// ---- The crystal chest's shown stacks

/// `sortTopStacks`: the contents merged by item (`isItemEqual`), biggest first, the first eight.
pub(crate) fn sort_top(stacks: &[ItemStack]) -> Vec<ItemStack> {
    let mut merged: Vec<ItemStack> = Vec::new();
    for s in stacks {
        if let Some(m) = merged.iter_mut().find(|m| m.same_item(s) && m.same_components(s)) {
            let _ = m.grow(s.count());
        } else {
            merged.push(s.clone());
        }
    }
    // Arrays.sort is stable: equal counts keep their slot order.
    merged.sort_by(|a, b| b.count().cmp(&a.count()));
    merged.truncate(8);
    merged
}

/// The crystal chest's contents changed: the stacks its renderer shows, sent when they differ.
pub(crate) fn contents_changed(host: &mut dyn ServerHost, event: &ContentsChangedEvent) {
    if event.observer.is_some() {
        return;
    }
    let level = event.level;
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let Some(tier) = block_at(&*host, level, pos).as_deref().and_then(tier_of) else { return };
    if !TIERS[tier].transparent() {
        return;
    }
    let Some(entity) = host.block_entity(level, pos) else { return };
    let stacks: Vec<ItemStack> = (0..TIERS[tier].size as u32).filter_map(|i| entity.item_slot(&*host, i).ok().flatten()).collect();
    let top = sort_top(&stacks);
    let mut list: Vec<Tag> = top.iter().filter_map(|s| s.to_nbt(&*host).map(Tag::Compound)).collect();
    list.resize(8, Tag::Compound(Compound::new()));
    let tag = Tag::List(list);
    if entity.data(&*host).is_some_and(|d| d.get(&java("top")) == Some(&tag)) {
        return;
    }
    let mut data = Compound::new();
    data.insert(java("top"), tag);
    let _ = entity.merge_data_quiet(host, data);
    let _ = entity.sync(host);
}

// ---- The DirtChest 9000's guide book

/// `TileEntityDirtChest.dirtChest9000GuideBook`: cpw's written book (its text from the server's English lang, as
/// `StatCollector.translateToLocal` read it there).
pub(crate) fn guide_book(host: &dyn Host) -> Option<ItemStack> {
    let key = host.item_keys().into_iter().find(|k| k.id(host) == Some("minecraft:written_book"))?;
    let mut stack = ItemStack::of(key);
    let filterable = |text: &str| {
        let mut c = Compound::new();
        c.insert(java("raw"), Tag::String(java(text)));
        Tag::Compound(c)
    };
    let mut book = Compound::new();
    book.insert(java("title"), filterable(crate::config::BOOK_TITLE));
    book.insert(java("author"), Tag::String(java("cpw")));
    book.insert(java("pages"), Tag::List(crate::config::BOOK_PAGES.iter().map(|p| filterable(p)).collect()));
    let mut patch = Compound::new();
    patch.insert(java("minecraft:written_book_content"), Tag::Compound(book));
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

fn component<'a>(stack: &'a ItemStack, id: &str) -> Option<&'a Tag> {
    stack.components()?.as_nbt().get(&java(id))
}

/// Whether `stack` is the DirtChest's own guide book (`isItemEqual(dirtChest9000GuideBook)`): cpw's book of that
/// title.
pub(crate) fn is_guide_book(stack: &ItemStack) -> bool {
    let Some(Tag::Compound(book)) = component(stack, "minecraft:written_book_content") else { return false };
    let title = match book.get(&java("title")) {
        Some(Tag::Compound(t)) => t.get(&java("raw")),
        other => other,
    };
    matches!(book.get(&java("author")), Some(Tag::String(a)) if a.to_string_lossy() == "cpw")
        && matches!(title, Some(Tag::String(t)) if t.to_string_lossy() == crate::config::BOOK_TITLE)
}

/// `TileEntityDirtChest.wasPlaced`: a DirtChest placed from an item that wasn't one dug up gets the guide book.
pub(crate) fn placed(host: &mut dyn ServerHost, event: &SetPlacedByEvent<'_>) {
    let level = event.level;
    if block_at(&*host, level, event.pos).as_deref().and_then(tier_of) != Some(DIRT) {
        return;
    }
    let dug = event.stack.is_some_and(|s| {
        matches!(component(s, "minecraft:custom_data"), Some(Tag::Compound(d)) if matches!(d.get(&java("dirtchest")), Some(Tag::Byte(n)) if *n != 0) || matches!(d.get(&java("dirtchest")), Some(Tag::Int(n)) if *n != 0))
    });
    if dug {
        return;
    }
    let Some(book) = guide_book(&*host) else { return };
    let Some(entity) = host.block_entity(level, event.pos) else { return };
    let _ = host.transaction(|host, tx| entity.set_item_slot(host, tx, 0, Some(book)).map(|_| ()).map_err(|_| ()));
}

/// `removeAdornments`: the guide book doesn't drop with a broken DirtChest.
pub(crate) fn before_removal(event: &mut PreRemoveSideEffectsEvent<'_>) {
    let Some(stack) = event.entity.copy_item_slot(0) else { return };
    if !is_guide_book(&stack) {
        return;
    }
    // Every slot but the book scatters as the game's own drop would.
    event.effects.set_keep_contents(true);
    for slot in 1..event.entity.item_slots() as u32 {
        let _ = event.effects.drop_slot(event.entity.copy_item_slot(slot));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_reads_the_count() {
        let mut nbt = Compound::new();
        assert!(!is_open(&nbt));
        nbt.insert(java("open"), Tag::Byte(1));
        assert!(is_open(&nbt));
    }
}
