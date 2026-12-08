//! The Teleposer (milestone 3): BlockTeleposer, TileTeleposer and its menu (one focus slot), the teleposition foci
//! (ItemTeleposerFocus, ranges 0, 1 and 2) and the Teleposition Sigil (ItemSigilTeleposition).
//!
//! A focus (or the sigil) used on a Teleposer remembers it (`xCoord`/`yCoord`/`zCoord` and `world`) and is bound to
//! its user if unbound. A Teleposer holding a focus fires on a rising redstone signal (`getDirectSignalTo`): the
//! entities above it and above the linked Teleposer change places, and so do the blocks of the focus's cube above
//! the two ((2r+1)^2 * (2r+1), from one block up), block entities with their saved data. The focus's owner pays
//! half a block of distance in LP for each block and entity moved (1000 across dimensions, at most 1000 each and
//! 10000 a jump), and nothing happens when the network has less than the most it could cost. The sigil takes its
//! user to the linked Teleposer for 1000 LP.
//!
//! As in Java: the entities at the linked end are looked for in the Teleposer's own level, and only players change
//! dimension. Blocks in `bloodmagic:telepose_blacklist` (bedrock, end portal frames, pistons' moving parts, the
//! Alchemy Table, portals, doors and beds) and entities in its entity-type twin stay. As in Java, the swapped blocks'
//! pending scheduled ticks stay behind; the blocks' own placement and neighbour updates schedule what they need.

use crate::orbs::{self, Binding};
use crate::util::*;
use mod_api::*;

pub const TELEPOSER: &str = "bloodmagic:teleposer";
pub const MENU: &str = "bloodmagic:teleposer";
pub const FOCI: [(&str, i32); 3] =
    [("bloodmagic:teleposerfocus", 0), ("bloodmagic:enhancedteleposerfocus", 1), ("bloodmagic:reinforcedteleposerfocus", 2)];
const MAX_UNIT_COST: f64 = 1000.0;
const MAX_TOTAL_COST: i32 = 10000;
const SOUND: &str = "minecraft:entity.enderman.teleport";
const GUI: &str = "bloodmagic:gui/teleposer";

pub fn focus_range(id: &str) -> Option<i32> {
    FOCI.iter().find(|f| f.0 == id).map(|f| f.1)
}

/// The Teleposer a focus or the sigil remembers.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub pos: Pos,
    pub world: String,
}

impl Link {
    /// getStoredPos and getStoredKey: no tag, no link (a tag without `world` names an empty dimension).
    pub fn of(tag: &Compound) -> Option<Link> {
        if tag.is_empty() {
            return None;
        }
        Some(Link { pos: [get_i(tag, "xCoord"), get_i(tag, "yCoord"), get_i(tag, "zCoord")], world: get_s(tag, "world") })
    }

    pub fn write(&self, tag: &mut Compound) {
        set_i(tag, "xCoord", self.pos[0]);
        set_i(tag, "yCoord", self.pos[1]);
        set_i(tag, "zCoord", self.pos[2]);
        set_s(tag, "world", &self.world);
    }
}

/// ItemTeleposerFocus.getEntityRangeOffset: the box above the Teleposer, relative to it.
pub fn entity_box(range: i32) -> ([f64; 3], [f64; 3]) {
    let r = f64::from(range);
    ([-r, 1.0, -r], [r + 1.0, 2.0 * r + 2.0, r + 1.0])
}

/// ItemTeleposerFocus.getBlockListOffset: x, then y (1..=2r+1), then z.
pub fn block_offsets(range: i32) -> Vec<Pos> {
    let mut out = Vec::new();
    for i in -range..=range {
        for j in 1..=2 * range + 1 {
            for k in -range..=range {
                out.push([i, j, k]);
            }
        }
    }
    out
}

/// The LP a moved block or entity costs: 0.5 * the distance, at most 1000; 1000 across dimensions.
pub fn unit_cost(from: Pos, to: Pos, same_level: bool) -> f64 {
    if !same_level {
        return MAX_UNIT_COST;
    }
    let d = |a: i32, b: i32| f64::from(a - b) * f64::from(a - b);
    (0.5 * (d(from[0], to[0]) + d(from[1], to[1]) + d(from[2], to[2])).sqrt()).min(MAX_UNIT_COST)
}

/// ItemTeleposerFocus.useOn and ItemSigilTeleposition.useOn: on a Teleposer, remember it and bind the item if it is
/// unbound. The focus answers SUCCESS anywhere, the sigil passes off a Teleposer.
pub fn link_use_on(host: &mut dyn ServerHost, player: u128, hand: Hand, pos: Pos, sigil: bool) -> Option<InteractionResult> {
    let p = host.player(player)?;
    let level = p.level(&*host)?;
    if block_id(&*host, level, pos).as_deref() != Some(TELEPOSER) {
        return if sigil { None } else { Some(InteractionResult::Success) };
    }
    let world = level.dimension().id(&*host).unwrap_or_default().to_owned();
    let stack = orbs::held(host, player, hand)?;
    let bind = Binding::of(&stack).is_none() && !p.is_fake(&*host).unwrap_or(false);
    let name = p.name(&*host).unwrap_or_default().to_owned();
    orbs::edit_held_tag(host, player, hand, |tag| {
        Link { pos, world }.write(tag);
        if bind {
            Binding { owner: player, name }.write_into(tag);
        }
    });
    Some(InteractionResult::Success)
}

/// The tooltip's two lines: the coordinates and the world.
pub fn link_tooltip(stack: &ItemStack, lines: &mut Vec<Text>) {
    let Some(link) = Link::of(&custom_data(stack)) else { return };
    let [x, y, z] = link.pos;
    let num = |v: i32| Text::literal(v.to_string());
    lines.push(crate::sigils::gray(Text::translate("tooltip.bloodmagic.telepositionfocus.coords", vec![num(x), num(y), num(z)])));
    lines.push(crate::sigils::gray(Text::translate(
        "tooltip.bloodmagic.telepositionfocus.world",
        vec![Text::translate(&link.world, Vec::new())],
    )));
}

// ---- The Teleposer.

/// TileTeleposer.tick: fires on a rising direct redstone signal (`redstone` keeps the last one).
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, fields: &mut item::containers::ModBlockEntityFields) {
    let current = level.direct_signal_to(&*host, pos).unwrap_or(0);
    let previous = get_i(&fields.nbt, "redstone");
    if previous == 0 && current != 0 {
        fields.items.resize(1, None);
        if let Some(focus) = fields.items[0].clone() {
            initiate(host, level, pos, &focus);
        }
    }
    set_i(&mut fields.nbt, "redstone", current);
}

/// The block and entity blacklists.
pub struct Blacklists {
    pub blocks: TagKey<BlockKey>,
    pub entities: TagKey<EntityTypeKey>,
}

static BLACKLISTS: std::sync::OnceLock<Blacklists> = std::sync::OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let _ = BLACKLISTS.set(Blacklists {
        blocks: r.tag_key("bloodmagic:telepose_blacklist").typed::<BlockKey>(),
        entities: r.tag_key("bloodmagic:telepose_blacklist").typed::<EntityTypeKey>(),
    });
}

fn entity_blacklisted(host: &dyn Host, e: EntityRef) -> bool {
    let (Some(lists), Some(kind)) = (BLACKLISTS.get(), e.kind(host)) else { return false };
    matches!(host.tags().entity_types(lists.entities), TagMembers::Members(m) if m.contains(&kind))
}

fn block_blacklisted(host: &dyn Host, state: BlockState) -> bool {
    BLACKLISTS.get().is_some_and(|l| state.is_in_tag(host.tags(), l.blocks).unwrap_or(false))
}

fn entities_in(host: &dyn Host, level: LevelRef, at: Pos, range: i32) -> Vec<EntityRef> {
    let (lo, hi) = entity_box(range);
    let min = [lo[0] + f64::from(at[0]), lo[1] + f64::from(at[1]), lo[2] + f64::from(at[2])];
    let max = [hi[0] + f64::from(at[0]), hi[1] + f64::from(at[1]), hi[2] + f64::from(at[2])];
    let mut out = Vec::new();
    let _ = level.visit_entities_in(host, min, max, &mut |e| {
        out.push(e);
        std::ops::ControlFlow::Continue(())
    });
    out
}

/// Moves `e` by `delta`; players go to `to_dimension` when it is another level (Java's `execute in … run teleport`),
/// anything else stays in its own level.
fn move_entity(host: &mut dyn ServerHost, e: EntityRef, delta: Pos, to_dimension: Option<&str>) {
    let Some(at) = e.position(&*host) else { return };
    let to = [at[0] + f64::from(delta[0]), at[1] + f64::from(delta[1]), at[2] + f64::from(delta[2])];
    let is_player = e.uuid(host).and_then(|id| host.player(id)).is_some();
    match to_dimension {
        Some(dim) if is_player => {
            let _ = e.teleport_to_level(host, dim, to, None);
        }
        _ => {
            let _ = e.teleport_to(host, to, None);
        }
    }
}

/// TileTeleposer.initiateTeleport.
fn initiate(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, focus: &ItemStack) {
    let Some(range) = focus_range(&id_of(&*host, focus.item())) else { return };
    let tag = custom_data(focus);
    let Some(owner) = Binding::from_tag(&tag).map(|b| b.owner) else { return };
    let Some(link) = Link::of(&tag) else { return };
    let Some(linked) = host.level(&link.world) else { return };
    if link.pos == pos || block_id(&*host, linked, link.pos).as_deref() != Some(TELEPOSER) {
        return;
    }
    let here_dim = level.dimension().id(&*host).unwrap_or_default().to_owned();
    let same = linked == level;
    let cost = unit_cost(link.pos, pos, same);
    // Both lists from this level, as Java has it.
    let originals = entities_in(&*host, level, pos, range);
    let at_focus = entities_in(&*host, level, link.pos, range);
    let offsets = block_offsets(range);
    let max_uses = offsets.len() + originals.len() + at_focus.len();
    let max_drain = ((cost * max_uses as f64) as i32).min(MAX_TOTAL_COST);
    if crate::network::with_networks(|n| n.essence(owner)) < max_drain {
        return;
    }
    let mut uses = 0;
    let delta = [link.pos[0] - pos[0], link.pos[1] - pos[1], link.pos[2] - pos[2]];
    let back = [-delta[0], -delta[1], -delta[2]];
    for e in originals {
        if entity_blacklisted(&*host, e) {
            continue;
        }
        move_entity(host, e, delta, (!same).then_some(link.world.as_str()));
        uses += 1;
    }
    for e in at_focus {
        if entity_blacklisted(&*host, e) {
            continue;
        }
        move_entity(host, e, back, (!same).then_some(here_dim.as_str()));
        uses += 1;
    }
    for off in offsets {
        if swap(host, level, offset(pos, off), linked, offset(link.pos, off)) {
            uses += 1;
        }
    }
    let corner = |p: Pos| [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])];
    let _ = level.play_sound(host, SOUND, corner(pos), SoundSource::Blocks, 1.0, 1.0, None);
    let _ = linked.play_sound(host, SOUND, corner(link.pos), SoundSource::Blocks, 1.0, 1.0, None);
    let amount = ((uses as f64 * cost) as i32).min(MAX_TOTAL_COST);
    let ticket = crate::network::Ticket::new(format!("block|{here_dim}|{}", crate::altar_block::block_pos_long(pos)), amount);
    crate::network::with_networks(|n| n.get(owner).syphon(ticket));
}

/// Utils.swapLocations without its sound: the two blocks change places, block entities with their saved data.
/// Nothing when both are air or either is blacklisted. The block entities' own removal side effects (a chest's
/// contents dropping) are skipped, as Java removes them before setting the blocks.
pub fn swap(host: &mut dyn ServerHost, a_level: LevelRef, a: Pos, b_level: LevelRef, b: Pos) -> bool {
    let (Some(sa), Some(sb)) = (a_level.block_state(&*host, a), b_level.block_state(&*host, b)) else { return false };
    let air = host.block_state_id("minecraft:air");
    if (Some(sa) == air && Some(sb) == air) || block_blacklisted(&*host, sa) || block_blacklisted(&*host, sb) {
        return false;
    }
    let tag_a = host.block_entity(a_level, a).and_then(|e| e.data(&*host));
    let tag_b = host.block_entity(b_level, b).and_then(|e| e.data(&*host));
    let flags = BlockUpdateFlags::from_bits_retain(3 | 256);
    let _ = b_level.set_block(host, b, sa, flags);
    let _ = a_level.set_block(host, a, sb, flags);
    if let Some(tag) = tag_a
        && let Some(e) = host.block_entity(b_level, b)
    {
        let _ = e.replace_data(host, tag);
    }
    if let Some(tag) = tag_b
        && let Some(e) = host.block_entity(a_level, a)
    {
        let _ = e.replace_data(host, tag);
    }
    true
}

/// BlockTeleposer.use: the Teleposer's menu.
pub fn open(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> InteractionResult {
    let Some(p) = host.player(click.player) else { return InteractionResult::Fail };
    let Some(level) = p.level(&*host) else { return InteractionResult::Fail };
    match host.block_entity(level, click.pos) {
        Some(entity) => {
            let _ = p.open_menu(host, entity);
            InteractionResult::Success
        }
        None => InteractionResult::Fail,
    }
}

/// ContainerTeleposer's SlotFocus: foci only.
pub fn may_place(host: &dyn Host, stack: &ItemStack) -> bool {
    focus_range(&id_of(host, stack.item())).is_some()
}

/// ItemSigilTeleposition.use: the user goes on top of the linked Teleposer (to its dimension), paying 1000 LP unless in
/// creative; a network that can't pay leaves the sigil unusable.
pub fn sigil_use(host: &mut dyn ServerHost, player: u128, hand: Hand, cost: i32) -> Option<InteractionResult> {
    let p = host.player(player)?;
    if p.is_fake(&*host).unwrap_or(false) {
        return Some(InteractionResult::Fail);
    }
    let stack = orbs::held(host, player, hand)?;
    let tag = custom_data(&stack);
    if get_b(&tag, "unusable") {
        return Some(InteractionResult::Consume);
    }
    let link = Link::of(&tag)?;
    let linked = host.level(&link.world)?;
    if block_id(&*host, linked, link.pos).as_deref() != Some(TELEPOSER) {
        return None;
    }
    let from_level = p.level(&*host)?;
    let from = p.entity().position(&*host)?;
    let [x, y, z] = link.pos;
    let _ = p.entity().teleport_to_level(host, &link.world, [f64::from(x) + 0.5, f64::from(y) + 1.0, f64::from(z) + 0.5], None);
    if !p.has_infinite_materials(&*host).unwrap_or(false)
        && let Some(owner) = Binding::of(&stack).map(|b| b.owner)
    {
        let ticket = orbs::item_ticket(&*host, stack.item(), player, cost);
        let (paid, hits) = crate::network::with_networks(|n| n.get(owner).syphon_and_damage(ticket));
        orbs::hurt_player(host, p, hits);
        orbs::edit_held_tag(host, player, hand, |tag| set_b(tag, "unusable", !paid));
    }
    let _ = linked.play_sound(host, SOUND, [f64::from(x), f64::from(y), f64::from(z)], SoundSource::Blocks, 1.0, 1.0, None);
    let _ = from_level.play_sound(host, SOUND, from, SoundSource::Blocks, 1.0, 1.0, None);
    None
}

/// ScreenTeleposer: 176 x 121, the focus slot at (80, 15), the inventory from (8, 39).
pub fn screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.block != Some(TELEPOSER) {
        return None;
    }
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 121.0,
        slots: vec![Some(ScreenSlot { position: [80.0, 15.0], no_item_icon: None })],
        inventory_x: 8.0,
        inventory_y: 39.0,
        title_label: Some([8.0, 5.0]),
        inventory_label: Some([8.0, 27.0]),
        own_background: true,
        ..MenuScreenLayout::default()
    };
    Some(MenuScreen::new(layout).with_draw(|_host, frame, draw| {
        let o = frame.origin;
        draw.sprite(GUI, [0.0, 0.0, 176.0, 121.0], [o[0], o[1], 176.0, 121.0], None);
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_reach() {
        assert_eq!(block_offsets(0), vec![[0, 1, 0]]);
        assert_eq!(block_offsets(1).len(), 27);
        assert_eq!(block_offsets(2).len(), 125);
        assert_eq!(block_offsets(1)[0], [-1, 1, -1]);
        assert_eq!(entity_box(1), ([-1.0, 1.0, -1.0], [2.0, 4.0, 2.0]));
    }

    #[test]
    fn costs() {
        assert_eq!(unit_cost([0, 0, 0], [6, 8, 0], true), 5.0);
        assert_eq!(unit_cost([0, 0, 0], [6, 8, 0], false), 1000.0);
        assert_eq!(unit_cost([0, 0, 0], [5000, 0, 0], true), 1000.0);
    }

    #[test]
    fn links_under_javas_keys() {
        let link = Link { pos: [1, -2, 3], world: "minecraft:the_nether".into() };
        let mut tag = Compound::new();
        link.write(&mut tag);
        assert_eq!(get_i(&tag, "yCoord"), -2);
        assert_eq!(Link::of(&tag), Some(link));
        assert_eq!(Link::of(&Compound::new()), None);
    }
}
