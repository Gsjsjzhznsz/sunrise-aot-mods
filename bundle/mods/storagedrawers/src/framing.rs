//! The framing table (BlockFramingTable, ItemFramingTable, TileEntityFramingTable, ContainerFramingTable,
//! GuiFraming): a two-block table placed like a bed; its primary half (`part=left`) holds the slots: the framed
//! drawer or trim (0), the side (1), trim (2) and front (3) materials, and the result (4), which is the framed block
//! in those materials (ItemCustomDrawers.makeItemStack); taking it uses one of each.

use crate::util::*;
use crate::with_state;
use mod_api::*;
use std::sync::Arc;

pub(crate) const BLOCK: &str = "storagedrawers:framing_table";
pub(crate) const MENU: &str = "storagedrawers:framing_table";

pub(crate) struct Table;

pub(crate) fn register(r: &mut dyn Registrar) {
    let ty = r.block_entity_type("framing_table").blocks(&[BLOCK]).build();
    r.block_entity_part(&ty, Table).expect("storagedrawers:framing_table is a native block entity type");
    let block = r.block_key(BLOCK);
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
    r.menu_part(MENU, Table);
    let _ = r.register_menu_screen(MENU, Arc::new(create));
}

fn is_framed(id: &str) -> bool {
    id.starts_with("storagedrawers:framed_")
}

/// isItemValidMaterial: a block that is a full opaque cube.
fn is_material(host: &dyn Host, id: &str) -> bool {
    let Some(state) = host.block_state_id(id) else { return false };
    host.block_states().is_solid_render(state).unwrap_or(false)
}

/// rightOffset: where the second half is, by the front (ForgeDirection index).
fn partner_offset(facing: usize) -> [i32; 2] {
    match facing {
        2 => [1, 0],
        3 => [-1, 0],
        4 => [0, -1],
        5 => [0, 1],
        _ => [0, 0],
    }
}

fn facing_of(host: &dyn Host, state: BlockState) -> usize {
    state_property(host, state, "facing").map_or(2, |f| face_index(&f))
}

/// The primary half's position for either half.
pub(crate) fn primary(host: &dyn Host, pos: Pos, state: BlockState) -> Pos {
    if state_property(host, state, "part").as_deref() == Some("left") {
        return pos;
    }
    let o = partner_offset(facing_of(host, state));
    [pos[0] - o[0], pos[1], pos[2] - o[1]]
}

fn partner(host: &dyn Host, pos: Pos, state: BlockState) -> Pos {
    let o = partner_offset(facing_of(host, state));
    if state_property(host, state, "part").as_deref() == Some("left") {
        [pos[0] + o[0], pos[1], pos[2] + o[1]]
    } else {
        [pos[0] - o[0], pos[1], pos[2] - o[1]]
    }
}

fn free(level: &dyn LevelHost, p: Pos) -> bool {
    let air = |q: Pos| level.block_state(q).and_then(|s| level.state_block(s).map(str::to_owned)).is_some_and(|b| b == "minecraft:air" || b == "minecraft:cave_air" || b == "minecraft:void_air");
    air(p) && air([p[0], p[1] + 1, p[2]])
}

/// ItemFramingTable.placeBlockAt: facing from the clicked face (the top: the placer's quadrant), the second half
/// beside it, on the other side when that is taken; refused without room for both (and the cells above them).
pub(crate) fn state_for_placement(level: &dyn LevelHost, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
    let c = event.context;
    let face = dir_index(c.face);
    if face == 0 {
        return Some(None);
    }
    let facing = if face == 1 {
        let yaw = match c.source {
            PlacementSource::Player { yaw, .. } => yaw,
            _ => 0.0,
        };
        match (((yaw * 4.0 / 360.0) + 0.5).floor() as i32) & 3 {
            0 => 2,
            1 => 5,
            2 => 3,
            _ => 4,
        }
    } else {
        face
    };
    let pos = [c.pos.x, c.pos.y, c.pos.z];
    let o = partner_offset(facing);
    let here_free = free(level, pos);
    let (part, other) = if free(level, [pos[0] + o[0], pos[1], pos[2] + o[1]]) {
        ("left", [pos[0] + o[0], pos[1], pos[2] + o[1]])
    } else {
        ("right", [pos[0] - o[0], pos[1], pos[2] - o[1]])
    };
    if !here_free || !free(level, other) {
        return Some(None);
    }
    let s = level.state_with_property(event.state, "facing", FACE_NAMES[facing])?;
    Some(level.state_with_property(s, "part", part))
}

/// The second half, after the first is placed.
pub(crate) fn placed(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, state: BlockState) {
    let other = partner(&*host, pos, state);
    let part = if state_property(&*host, state, "part").as_deref() == Some("left") { "right" } else { "left" };
    let Some(text) = host.block_state_string(state) else { return };
    let text = text.replace(&format!("part={}", if part == "left" { "right" } else { "left" }), &format!("part={part}"));
    if let Some(s) = host.block_state_id(&text) {
        let _ = level.set_block(host, other, s, BlockUpdateFlags::from_bits_retain(3));
    }
}

/// onNeighborBlockChange: a half without its other half goes.
pub(crate) fn update_shape(level: &dyn LevelHost, event: &UpdateShapeEvent) -> Option<BlockState> {
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let facing = level.state_string(event.state).map(|s| s.contains("facing=")).unwrap_or(false);
    let _ = facing;
    let text = level.state_string(event.state)?;
    let fname = text.split("facing=").nth(1)?.split([',', ']']).next()?.to_owned();
    let left = text.contains("part=left");
    let o = partner_offset(face_index(&fname));
    let other = if left { [pos[0] + o[0], pos[1], pos[2] + o[1]] } else { [pos[0] - o[0], pos[1], pos[2] - o[1]] };
    let n = [event.neighbour_pos.x, event.neighbour_pos.y, event.neighbour_pos.z];
    if n != other {
        return None;
    }
    let there = level.state_block(event.neighbour).unwrap_or("");
    if there == BLOCK {
        return None;
    }
    level.block_state_id("minecraft:air")
}

// ---- The slots

fn slot_stack(host: &dyn Host, e: BlockEntityRef, i: u32) -> Option<ItemStack> {
    e.item_slot(host, i).ok().flatten()
}

/// onCraftMatrixChanged: the result for the inputs.
fn result_for(input: Option<&ItemStack>, side: Option<&ItemStack>, trim: Option<&ItemStack>, front: Option<&ItemStack>) -> Option<ItemStack> {
    let input = input?;
    let id = stack_id(input);
    if !is_framed(&id) {
        return None;
    }
    let side = side?;
    let mut out = with_count(input, 1)?;
    let mut c = custom_data(&out).unwrap_or_default();
    let mat = |s: &ItemStack| with_count(s, 1).and_then(|s| stack_to_nbt(&s));
    if let Some(m) = mat(side) {
        c.insert(java("MatS"), Tag::Compound(m));
    }
    if let Some(m) = trim.and_then(mat) {
        c.insert(java("MatT"), Tag::Compound(m));
    }
    if id != "storagedrawers:framed_trim"
        && let Some(m) = front.and_then(mat)
    {
        c.insert(java("MatF"), Tag::Compound(m));
    }
    set_custom_data(&mut out, Some(c));
    Some(out)
}

/// The slots changed: the taken result uses up one of each input (SlotCraftResult), then the result is made again.
pub(crate) fn contents_changed(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let Some(e) = host.block_entity(level, pos) else { return };
    let ins: Vec<Option<ItemStack>> = (0..4).map(|i| slot_stack(&*host, e, i)).collect();
    let out = slot_stack(&*host, e, 4);
    let key = (level, pos);
    let last = with_state(|s| s.framing.get(&key).cloned());
    let mut ins = ins;
    if out.is_none()
        && let Some((was_in, Some(_))) = &last
        && *was_in == ins
    {
        // The result was taken: one of each input goes.
        for i in 0..4 {
            if let Some(s) = ins[i].take() {
                ins[i] = s.shrink(1);
            }
        }
        let _ = host.transaction(|host, tx| {
            for (i, s) in ins.iter().enumerate() {
                let _ = e.set_item_slot(host, tx, i as u32, s.clone());
            }
            Ok::<(), ()>(())
        });
    }
    let result = result_for(ins[0].as_ref(), ins[1].as_ref(), ins[2].as_ref(), ins[3].as_ref());
    with_state(|s| s.framing.insert(key, (ins.clone(), result.clone())));
    if slot_stack(&*host, e, 4) != result {
        let _ = host.transaction(|host, tx| {
            let _ = e.set_item_slot(host, tx, 4, result.clone());
            Ok::<(), ()>(())
        });
    }
}

pub(crate) fn slot_rules(host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
    if event.container != MenuContainer::Main || event.menu != MENU {
        return;
    }
    let id = stack_id(event.stack);
    match event.slot {
        0 => event.may_place = is_framed(&id),
        1..=3 => event.may_place = is_material(host, &id),
        _ => event.may_place = false,
    }
}

// ---- The screen (GuiFraming)

fn create(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let title = open.title.cloned();
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 166.0,
        slots: vec![
            Some(slot_at([23.0, 35.0])),
            Some(slot_at([50.0, 17.0])),
            Some(slot_at([102.0, 17.0])),
            Some(slot_at([50.0, 53.0])),
            Some(slot_at([133.0, 35.0])),
        ],
        inventory_x: 8.0,
        inventory_y: 84.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    };
    Some(MenuScreen::new(layout).with_draw(move |host, frame, ctx| {
        let o = frame.origin;
        ctx.sprite("storagedrawers:gui/framing", [0.0, 0.0, 176.0, 166.0], [o[0], o[1], 176.0, 166.0], None);
        let name = title.as_ref().map(|t| host.text_string(t)).unwrap_or_else(|| lang(host, "storageDrawers.container.framingTable", "Framing Table"));
        ctx.text(&name, [o[0] + 8.0, o[1] + 6.0], 0xFF40_4040, false);
        ctx.text(&lang(host, "container.inventory", "Inventory"), [o[0] + 8.0, o[1] + 72.0], 0xFF40_4040, false);
    }))
}

#[mod_api::sunrise_part]
impl BlockPart for Table {
    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        open(side, event.click, event.state)
    }
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        open(side, event.click, event.state)
    }
    fn state_for_placement(&self, level: LevelSide, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        state_for_placement(level, event)
    }
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        placed(host, event.level, event.pos, event.state);
    }
    fn update_shape(&self, level: &mut dyn LevelTicksHost, event: &mut UpdateShapeEvent) -> Option<BlockState> {
        update_shape(&*level, event)
    }
    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        contents_changed(host, event.level, [event.pos.x, event.pos.y, event.pos.z]);
    }
}

fn open(side: HostSide<'_>, click: &BlockClick<'_>, state: BlockState) -> Option<InteractionResult> {
    let host = match side {
        HostSide::Server(h) => h,
        HostSide::Client(_) => return Some(InteractionResult::Success),
    };
    let player = host.player(click.player)?;
    let level = player.level(&*host)?;
    let p = primary(&*host, click.pos, state);
    if block_name(&*host, level, p) != BLOCK {
        return Some(InteractionResult::Pass);
    }
    let e = host.block_entity(level, p)?;
    let _ = player.open_menu(host, e);
    Some(InteractionResult::Success)
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Table {
    fn block_entity(&self, _level: LevelSide, _event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        Some(Compound::new())
    }

    /// breakBlock: only the primary half spills its slots (not the made result, which isn't real yet).
    fn pre_remove_side_effects(&self, level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        let left = level.state_string(event.state).is_some_and(|s| s.contains("part=left"));
        event.effects.set_keep_contents(true);
        if !left {
            return;
        }
        for i in 0..4u32 {
            if let Some(s) = event.entity.copy_item_slot(i) {
                let _ = event.effects.drop_slot(Some(s));
            }
        }
    }
}

#[mod_api::sunrise_part]
impl MenuPart for Table {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        slot_rules(host, event);
    }
}
