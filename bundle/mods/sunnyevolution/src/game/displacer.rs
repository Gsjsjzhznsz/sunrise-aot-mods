//! Displacers in the game (10, second pass): the basic, advanced, paired and player displacers (use, left-click on
//! entities, cooldowns, the 2-health cost, wear and breaking, fuel, blink), the keys and the sneak + wheel selection,
//! the HUD, the shared teleport (riders move with the entity, the portal sound at both ends), the world-wide record
//! of where each paired displacer was last seen and how a displacer's destination is found. The rules are
//! `logic::displacer`; the blocks (receptacle, portal, pedestal, inhibitor) are `displacer_portal.rs`, the advanced
//! screen `displacer_ui.rs`, the particles `displacer_fx.rs`.

use super::util::*;
use super::{config, tr, tr_args};
use crate::logic::displacer::{
    self as rules, Action, AddAt, AdvancedDisplacer, BlinkHit, Colour, Displacer, Hit, Location, Msg, Outcome, PairedId,
    PairedRecord, Place, Whereabouts, Who,
};
use crate::logic::{Dir, Pos, Rng};
use mod_api::text::TextStyle;
use mod_api::*;
use std::sync::{Arc, Mutex, OnceLock};

pub(crate) const DISPLACER: &str = "sunnyevolution:displacer";
pub(crate) const ADVANCED: &str = "sunnyevolution:advanced_displacer";
pub(crate) const PAIRED: &str = "sunnyevolution:paired_displacer";
pub(crate) const PAIRED_UNBOUND: &str = "sunnyevolution:paired_displacer_unbound";
pub(crate) const PLAYER: &str = "sunnyevolution:player_displacer";
pub(crate) const PLAYER_UNBOUND: &str = "sunnyevolution:player_displacer_unbound";
pub(crate) const MENU: &str = "sunnyevolution:advanced_displacer";
/// Every screen button and displacer key, client to server: `[op, args...]` (`OP_*`), checked on the server.
pub(crate) const ACTION_CHANNEL: &str = "sunnyevolution:displacer_action";
pub(crate) const OP_ADD: u8 = 0;
pub(crate) const OP_DELETE: u8 = 1;
pub(crate) const OP_RENAME: u8 = 2;
pub(crate) const OP_LOCK: u8 = 3;
pub(crate) const OP_SET_HERE: u8 = 4;
pub(crate) const OP_SELECT: u8 = 5;
pub(crate) const OP_MODE: u8 = 6;
pub(crate) const OP_MOVE: u8 = 7;
pub(crate) const OP_TELEPORT_TO: u8 = 8;
pub(crate) const OP_FUEL: u8 = 9;
pub(crate) const OP_KEY_TELEPORT: u8 = 10;
pub(crate) const OP_KEY_BLINK: u8 = 11;
pub(crate) const OP_KEY_SCREEN: u8 = 12;
pub(crate) const OP_KEY_UP: u8 = 13;
pub(crate) const OP_KEY_DOWN: u8 = 14;
pub(crate) const OP_WHEEL_UP: u8 = 15;
pub(crate) const OP_WHEEL_DOWN: u8 = 16;
const KEYS: [(&str, u8); 5] = [("displacer_teleport", OP_KEY_TELEPORT), ("displacer_blink", OP_KEY_BLINK), ("displacer_screen", OP_KEY_SCREEN),
    ("displacer_select_up", OP_KEY_UP), ("displacer_select_down", OP_KEY_DOWN)];

struct Basic;
struct Advanced;
struct PairedPart;
struct PairedUnbound;
struct PlayerPart;
struct PlayerUnbound;
struct ActionIn;

/// The paired record on the Overworld (10: "saved with the world, in the overworld's data").
#[derive(Clone, Default)]
struct SavedRecord(Compound);

static RECORD_KEY: OnceLock<AttachmentKey<SavedRecord>> = OnceLock::new();

fn encode_record(r: &SavedRecord, _context: &CodecContext) -> Result<Option<Compound>, AttachmentError> {
    Ok(Some(r.0.clone()))
}

fn decode_record(c: &Compound, _context: &CodecContext) -> Result<SavedRecord, AttachmentError> {
    Ok(SavedRecord(c.clone()))
}

pub(crate) fn register(r: &mut dyn Registrar) {
    for (id, kind) in [(DISPLACER, 0), (ADVANCED, 1), (PAIRED, 2), (PAIRED_UNBOUND, 3), (PLAYER, 4), (PLAYER_UNBOUND, 5)] {
        let k = r.item_key(id);
        match kind {
            0 => r.item_part(k, Basic),
            1 => r.item_part(k, Advanced),
            2 => r.item_part(k, PairedPart),
            3 => r.item_part(k, PairedUnbound),
            4 => r.item_part(k, PlayerPart),
            _ => r.item_part(k, PlayerUnbound),
        }
    }
    for (name, _) in KEYS {
        r.register_key_mapping(KeyRegistration::new(name, "key.keyboard.unknown").label(&format!("key.sunnyevolution.{name}"))
            .category("key.categories.sunnyevolution").context(KeyConflictContext::InGame));
    }
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    reg.play_to_server(PayloadId(ACTION_CHANNEL.into()), Arc::new(ActionIn));
    if let Ok(k) = r.register_attachment_type(AttachmentDescriptor::new("sunnyevolution:paired_displacers", SavedRecord::default)
        .serialize(AttachmentCodec { encode: encode_record, decode: decode_record }))
    {
        let _ = RECORD_KEY.set(k);
    }
    super::displacer_ui::register(r);
    super::displacer_portal::register(r);
    super::displacer_fx::register(r);
}

/// Any displacer kind a receptacle or pedestal takes.
pub(crate) fn is_displacer(id: &str) -> bool {
    matches!(id, DISPLACER | ADVANCED | PAIRED | PLAYER)
}

/// Any displacer item (bound or not): never despawns, only the void destroys it (10).
pub(crate) fn is_any_displacer(path: &str) -> bool {
    matches!(path, "displacer" | "advanced_displacer" | "paired_displacer" | "paired_displacer_unbound" | "player_displacer" | "player_displacer_unbound")
}

// ---- Saved data on the stacks ----------------------------------------------------------------------------------------

fn loc_nbt(l: &Location) -> Compound {
    let mut c = Compound::new();
    set_f(&mut c, "x", l.x);
    set_f(&mut c, "y", l.y);
    set_f(&mut c, "z", l.z);
    if let Some((yaw, pitch)) = l.facing {
        set_f(&mut c, "yaw", yaw as f64);
        set_f(&mut c, "pitch", pitch as f64);
    }
    set_s(&mut c, "dim", &l.dimension);
    c
}

fn loc_of(c: &Compound) -> Option<Location> {
    let dim = get_s(c, "dim");
    if dim.is_empty() {
        return None;
    }
    let (x, y, z) = (get_f(c, "x", 0.0), get_f(c, "y", 0.0), get_f(c, "z", 0.0));
    if !(x.is_finite() && y.is_finite() && z.is_finite()) {
        return None;
    }
    let facing = c.contains_key(&j("yaw")).then(|| (get_f(c, "yaw", 0.0) as f32, get_f(c, "pitch", 0.0) as f32));
    Some(Location { x, y, z, facing, dimension: dim })
}

/// The item damage (uses spent): the stack's damage field.
fn damage_of(stack: &ItemStack) -> u32 {
    // Damage is the stack's own field, not an entry of its component patch (setting it there was dropped).
    stack.damage()
}

fn set_glint(stack: &mut ItemStack, on: bool) {
    let mut patch: Compound = stack.components().map(Compound::from).unwrap_or_default();
    patch.insert(j("minecraft:enchantment_glint_override"), Tag::Byte(on as i8));
    let _ = stack.set_components(patch);
}

pub(crate) fn basic_of(stack: &ItemStack) -> Displacer {
    Displacer { target: loc_of(&get_c(&custom_data(stack), "se_target")), damage: damage_of(stack) }
}

fn write_basic(stack: &mut ItemStack, d: &Displacer) {
    stack.set_damage(d.damage.min(rules::MAX_USES));
    // The glint while bound (10).
    set_glint(stack, d.target.is_some());
    let mut c = custom_data(stack);
    match &d.target {
        Some(t) => set_c(&mut c, "se_target", loc_nbt(t)),
        None => remove(&mut c, "se_target"),
    }
    set_custom_data(stack, c);
}

pub(crate) fn advanced_of(stack: &ItemStack) -> AdvancedDisplacer {
    let c = custom_data(stack);
    let mut a = AdvancedDisplacer {
        fuel: get_i(&c, "se_fuel", 0).max(0) as u32,
        places: Vec::new(),
        selected: get_i(&c, "se_selected", 0).max(0) as usize,
        blink: get_b(&c, "se_blink"),
        blink_counter: get_i(&c, "se_blink_counter", 0).max(0) as u32,
    };
    if let Some(Tag::List(list)) = c.get(&j("se_places")) {
        for t in list.iter() {
            let Tag::Compound(e) = t else { continue };
            if let Some(l) = loc_of(e) {
                a.places.push(Place { name: get_s(e, "name"), location: l, locked: get_b(e, "locked") });
            }
        }
    }
    a.normalise();
    a
}

fn write_advanced(stack: &mut ItemStack, a: &AdvancedDisplacer) {
    set_glint(stack, a.glows());
    let mut c = custom_data(stack);
    set_i(&mut c, "se_fuel", a.fuel as i32);
    set_i(&mut c, "se_selected", a.selected as i32);
    set_b(&mut c, "se_blink", a.blink);
    set_i(&mut c, "se_blink_counter", a.blink_counter as i32);
    let list: Vec<Tag> = a.places.iter().map(|p| {
        let mut e = loc_nbt(&p.location);
        set_s(&mut e, "name", &p.name);
        set_b(&mut e, "locked", p.locked);
        Tag::Compound(e)
    }).collect();
    c.insert(j("se_places"), Tag::List(list.into()));
    set_custom_data(stack, c);
}

fn hex(v: u128) -> String {
    format!("{v:032x}")
}

fn unhex(s: &str) -> Option<u128> {
    u128::from_str_radix(s, 16).ok()
}

/// A bound paired displacer's ids.
pub(crate) fn paired_of(stack: &ItemStack) -> Option<PairedId> {
    let c = custom_data(stack);
    Some(PairedId { link: unhex(&get_s(&c, "se_link"))?, own: unhex(&get_s(&c, "se_id"))? })
}

/// A player displacer's bound player (uuid, name).
pub(crate) fn player_of(stack: &ItemStack) -> Option<(u128, String)> {
    let c = custom_data(stack);
    Some((unhex(&get_s(&c, "se_player"))?, get_s(&c, "se_player_name")))
}

/// The stack's custom name as plain text (the pedestal label), if any.
pub(crate) fn custom_name(stack: &ItemStack) -> Option<String> {
    match stack.components()?.as_nbt().get(&j("minecraft:custom_name"))? {
        Tag::String(s) => s.to_string().ok(),
        Tag::Compound(c) => Some(get_s(c, "text")).filter(|s| !s.is_empty()),
        _ => None,
    }
}

// ---- The world as the rules see it ---------------------------------------------------------------------------------

pub(crate) fn here_of(host: &dyn Host, pl: PlayerRef) -> Option<Location> {
    let e = pl.entity();
    let p = e.position(host)?;
    let rot = e.rotation(host).unwrap_or([0.0, 0.0]);
    let dim = pl.dimension(host)?.to_string();
    Some(Location::new(p[0], p[1], p[2], rot[0], rot[1], &dim))
}

pub(crate) fn user_of(host: &dyn Host, pl: PlayerRef, group: &str) -> Option<rules::User> {
    let here = here_of(host, pl)?;
    let health = host.living(pl.entity()).and_then(|l| l.health(host)).unwrap_or(20.0);
    Some(rules::User {
        here,
        health,
        creative: pl.is_creative(host).unwrap_or(false),
        sneaking: sneaking(host, pl),
        on_cooldown: pl.has_item_cooldown(host, group).unwrap_or(false),
    })
}

/// The readable place (10) for messages sent from the server: the dimension's path.
pub(crate) fn place_text(l: &Location) -> String {
    rules::place_text(l, false)
}

fn coloured(t: Text, c: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(c.to_owned());
    t.with_style(style)
}

/// Tell a player a displacer message (colour and channel per `Msg`).
pub(crate) fn say(host: &mut dyn ServerHost, uuid: u128, m: Msg, place: Option<&Location>) {
    let Some(pl) = host.player(uuid) else { return };
    let text = match (m.names_place(), place) {
        (true, Some(l)) => tr_args(m.key(), &[place_text(l).as_str()]),
        _ => tr(m.key()),
    };
    let text = coloured(text, match m.colour() {
        Colour::Green => "green",
        Colour::Red => "red",
        Colour::White => "white",
    });
    let _ = if m.chat() { pl.tell(host, text) } else { pl.action_bar(host, text) };
}

// ---- Teleports -------------------------------------------------------------------------------------------------------

static SOUND_RNG: Mutex<u64> = Mutex::new(0x5EED_D15C_1ACE_0001);

fn pitch() -> f32 {
    let mut s = SOUND_RNG.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = Rng(*s);
    let v = 0.9 + 0.1 * r.f64() as f32;
    *s = r.0;
    v
}

/// The shared departure / arrival sound (players, volume 0.1, pitch 0.9-1.0).
pub(crate) fn portal_sound(host: &mut dyn ServerHost, dim: &str, at: [f64; 3]) {
    if let Some(level) = host.level(dim) {
        let _ = level.play_sound(host, "sunnyevolution:portal", at, SoundSource::Players, 0.1, pitch(), None);
    }
}

/// Send an entity to a place (same level or another): its riders and mounts go along as one stack (the bottom
/// vehicle moves and takes its passengers), it takes the place's facing if there is one, and the portal sound plays
/// where it leaves and, one tick later, where it arrives. True when it moved.
pub(crate) fn teleport_entity(host: &mut dyn ServerHost, e: EntityRef, from_dim: &str, to: &Location) -> bool {
    let root = e.root_vehicle(&*host).unwrap_or(e);
    let from = root.position(&*host).unwrap_or([to.x, to.y, to.z]);
    let dest = [to.x, to.y, to.z];
    portal_sound(host, from_dim, from);
    let facing = to.facing.map(|(yaw, pitch)| [yaw, pitch]);
    let ok = if to.dimension == from_dim {
        root.teleport_to(host, dest, facing)
    } else {
        root.teleport_to_level(host, &to.dimension, dest, facing)
    };
    if ok {
        let dim = to.dimension.clone();
        let _ = host.schedule_task(1, Box::new(move |host: &mut dyn ServerHost| portal_sound(host, &dim, dest)));
    }
    ok
}

fn face_of(f: BlockFace) -> Dir {
    match f {
        BlockFace::Down => Dir::Down,
        BlockFace::Up => Dir::Up,
        BlockFace::North => Dir::North,
        BlockFace::South => Dir::South,
        BlockFace::West => Dir::West,
        _ => Dir::East,
    }
}

/// One blink (10 "Blink"): a ray against collision shapes (fluids ignored), the landing rule, the blink sound at
/// both ends, the trail for players nearby; while gliding a relative move keeps the motion.
fn blink(host: &mut dyn ServerHost, pl: PlayerRef) {
    let e = pl.entity();
    let (Some(eye), Some(look), Some(feet), Some(level)) = (e.eye_position(&*host), e.view_vector(&*host), e.position(&*host), pl.level(&*host)) else {
        return;
    };
    let range = config().displacer.blink_range;
    let end = [eye[0] + look[0] * range, eye[1] + look[1] * range, eye[2] + look[2] * range];
    let hit = clip_hit(level, &*host, eye, end, ClipBlock::Collider, ClipFluid::None)
        .map(|h| BlinkHit { block: pos(h.block), face: face_of(h.face) });
    let below_open = hit.is_some_and(|h| {
        let below = rules::blink_cell(h).offset(Dir::Down);
        level.block_state(&*host, arr(below)).is_some_and(|s| host.block_states().is_air(s).unwrap_or(false))
    });
    let to = rules::blink_destination(eye, look, range, hit, below_open);
    let _ = level.play_sound(host, "sunnyevolution:blink", eye, SoundSource::Players, 1.0, 1.0, None);
    let gliding = host.living(e).and_then(|l| l.is_gliding(&*host)).unwrap_or(false);
    let moved = if gliding && hit.is_none() {
        e.move_by(host, [to[0] - feet[0], to[1] - feet[1], to[2] - feet[2]], MoveCause::SelfMovement).is_ok()
    } else {
        e.teleport_to(host, to, None)
    };
    if moved {
        let _ = level.play_sound(host, "sunnyevolution:blink", [to[0], to[1] + (eye[1] - feet[1]), to[2]], SoundSource::Players, 1.0, 1.0, None);
    }
    super::displacer_fx::send_trail(host, level, eye, look);
}

/// Act on what the rules said: message, health, teleport, cooldown, breaking, blink, screen.
fn carry_out(host: &mut dyn ServerHost, uuid: u128, place: &ItemPlace, group: &str, o: &Outcome, target: Option<EntityRef>) {
    let Some(pl) = host.player(uuid) else { return };
    let dim = pl.dimension(&*host).map(|d| d.to_string()).unwrap_or_default();
    if let Some(m) = o.message {
        say(host, uuid, m, o.place.as_ref());
    }
    if o.health_cost > 0.0
        && let Some(l) = host.living(pl.entity())
    {
        // Lowered directly: no hurt animation, armour does not matter.
        let h = l.health(&*host).unwrap_or(0.0);
        let _ = l.set_health(host, (h - o.health_cost).max(1.0));
    }
    if let Some((who, to)) = &o.teleport {
        let e = match who {
            Who::User => Some(pl.entity()),
            Who::Target => target,
        };
        if let Some(e) = e {
            teleport_entity(host, e, &dim, to);
        }
    }
    if o.blink {
        blink(host, pl);
    }
    if o.cooldown > 0 {
        let _ = pl.set_item_cooldown(host, group, o.cooldown as i32);
    }
    if o.broken {
        if let Some(s) = place.owned(host) {
            let res = ItemResource::of(&s);
            let _ = host.transaction(|host, tx| if place.extract(host, tx, &res, 1) == Ok(1) { Ok(()) } else { Err(()) });
        }
        if let Some(at) = pl.entity().position(&*host)
            && let Some(level) = pl.level(&*host)
        {
            let _ = level.play_sound(host, "minecraft:entity.item.break", at, SoundSource::Players, 0.8, 1.0, None);
        }
    }
    if o.open_screen {
        open_screen(host, uuid);
    }
}

pub(crate) fn open_screen(host: &mut dyn ServerHost, uuid: u128) {
    let Some(pl) = host.player(uuid) else { return };
    let Some(key) = host.menu_keys().into_iter().find(|k| k.id(&*host).is_some_and(|n| n.to_string() == MENU)) else { return };
    let open = ModMenuOpen::new(key, tr("item.sunnyevolution.advanced_displacer"));
    let _ = pl.open_mod_menu(host, open);
}

/// The places searched for "the" advanced displacer (10): main hand, offhand, equipment, then the main inventory.
fn search_places(host: &dyn Host, uuid: u128) -> Vec<ItemPlace> {
    let mut out = vec![ItemPlace::PlayerHand { player: uuid, hand: Hand::Main }, ItemPlace::PlayerHand { player: uuid, hand: Hand::Off }];
    out.extend((100..=103).rev().map(|slot| ItemPlace::PlayerSlot { player: uuid, slot }));
    let selected = host.player(uuid).and_then(|p| p.selected_slot(host)).map(|s| s as i32);
    out.extend((0..36).filter(|s| Some(*s) != selected).map(|slot| ItemPlace::PlayerSlot { player: uuid, slot }));
    out
}

/// The first advanced displacer on the player, in the search order.
pub(crate) fn find_advanced(host: &mut dyn ServerHost, uuid: u128) -> Option<(ItemPlace, ItemStack)> {
    for place in search_places(&*host, uuid) {
        if let Some(s) = place.owned(host)
            && id_of(&*host, &s) == ADVANCED
        {
            return Some((place, s));
        }
    }
    None
}

/// Run a rule on the player's advanced displacer (search order), write it back and carry out the outcome.
pub(crate) fn with_advanced(host: &mut dyn ServerHost, uuid: u128, f: impl FnOnce(&mut AdvancedDisplacer, &rules::User) -> Outcome) -> Option<Outcome> {
    let (place, stack) = find_advanced(host, uuid)?;
    let pl = host.player(uuid)?;
    let u = user_of(&*host, pl, ADVANCED)?;
    let mut a = advanced_of(&stack);
    let before = a.clone();
    let o = f(&mut a, &u);
    if a != before {
        super::items::edit_at(host, &place, |s| write_advanced(s, &a));
    }
    carry_out(host, uuid, &place, ADVANCED, &o, None);
    Some(o)
}

// ---- Destinations ------------------------------------------------------------------------------------------------

/// The online player's exact position and facing, in their dimension.
fn player_place(host: &dyn Host, uuid: u128) -> Option<Location> {
    here_of(host, host.player(uuid)?)
}

/// Whether a stack in a player's main inventory (36 slots) is a paired displacer other than `own`.
fn carries_other_paired(host: &mut dyn ServerHost, player: u128, own: u128) -> bool {
    (0..36).any(|slot| {
        let place = ItemPlace::PlayerSlot { player, slot };
        place.owned(host).is_some_and(|s| id_of(&*host, &s) == PAIRED && paired_of(&s).is_some_and(|p| p.own != own))
    })
}

fn holds_link(host: &dyn Host, s: &ItemStack, link: u128) -> bool {
    id_of(host, s) == PAIRED && paired_of(s).is_some_and(|p| p.link == link)
}

/// Where a paired displacer's partner is now (10 "Finding the partner").
fn paired_destination(host: &mut dyn ServerHost, id: PairedId) -> Option<Location> {
    let w = record(|r| r.partner(id.link, id.own).cloned())?;
    match w {
        Whereabouts::Carried { player } => {
            host.player(player)?;
            if !carries_other_paired(host, player, id.own) {
                return None;
            }
            player_place(&*host, player)
        }
        Whereabouts::Ground { entity, dimension, pos: at } => {
            let level = host.level(&dimension)?;
            let by_id = host.entity(entity as u32).filter(|e| {
                host.item_entity(*e).and_then(|i| i.with_stack(&*host, |s| s.project()).flatten()).is_some_and(|s| holds_link(&*host, &s, id.link))
            });
            let found = by_id.or_else(|| {
                let mut hit = None;
                let min = [at.x as f64, at.y as f64, at.z as f64];
                let _ = level.visit_entities_in(&*host, min, [min[0] + 1.0, min[1] + 1.0, min[2] + 1.0], &mut |e| {
                    let ok = host.item_entity(e).and_then(|i| i.with_stack(&*host, |s| s.project()).flatten()).is_some_and(|s| holds_link(&*host, &s, id.link));
                    if ok {
                        hit = Some(e);
                        return std::ops::ControlFlow::Break(());
                    }
                    std::ops::ControlFlow::Continue(())
                });
                hit
            })?;
            let p = found.position(&*host)?;
            Some(Location::at(p[0], p[1], p[2], &dimension))
        }
        Whereabouts::Pedestal { dimension, pos: at } => {
            let level = host.level(&dimension)?;
            let inside = host.block_entity(level, arr(at))?.item_slot(&*host, 0).ok().flatten()?;
            holds_link(&*host, &inside, id.link).then(|| Location::block(at, &dimension))
        }
        Whereabouts::Receptacle { dimension, pos: at } => {
            let a = super::displacer_portal::arrival_of(&*host, &dimension, at)?;
            Some(Location::block(a, &dimension))
        }
    }
}

/// A displacer's destination right now (any kind): `Err(Some(msg))` when it has none and says why.
pub(crate) fn destination(host: &mut dyn ServerHost, stack: &ItemStack) -> Result<Location, Option<Msg>> {
    match id_of(&*host, stack).as_str() {
        DISPLACER => basic_of(stack).target.ok_or(None),
        ADVANCED => advanced_of(stack).selected_place().map(|p| p.location.clone()).ok_or(None),
        PAIRED => paired_of(stack).and_then(|id| paired_destination(host, id)).ok_or(Some(Msg::PartnerLost)),
        PLAYER => player_of(stack).and_then(|(u, _)| player_place(&*host, u)).ok_or(Some(Msg::PlayerOffline)),
        _ => Err(None),
    }
}

// ---- The paired record ---------------------------------------------------------------------------------------------

#[derive(Default)]
struct RecordState {
    record: PairedRecord,
    loaded: bool,
    dirty: bool,
}

static RECORD: Mutex<Option<RecordState>> = Mutex::new(None);

fn with_record<T>(f: impl FnOnce(&mut RecordState) -> T) -> T {
    let mut g = RECORD.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(RecordState::default))
}

fn record<T>(f: impl FnOnce(&PairedRecord) -> T) -> T {
    with_record(|s| f(&s.record))
}

/// The partner's last whereabouts.
pub(crate) fn paired_partner(id: PairedId) -> Option<Whereabouts> {
    record(|r| r.partner(id.link, id.own).cloned())
}

/// Note where a paired displacer is now.
pub(crate) fn note_paired(stack: &ItemStack, at: Whereabouts) {
    if let Some(id) = paired_of(stack) {
        with_record(|s| {
            if s.record.note(id.own, id.link, at) {
                s.dirty = true;
            }
        });
    }
}

fn record_to_nbt(r: &PairedRecord) -> Compound {
    let list: Vec<Tag> = r.entries.iter().map(|(own, (link, w))| {
        let mut e = Compound::new();
        set_s(&mut e, "o", &hex(*own));
        set_s(&mut e, "l", &hex(*link));
        let (k, dim, p, who) = match w {
            Whereabouts::Carried { player } => (0, String::new(), Pos::default(), *player),
            Whereabouts::Ground { entity, dimension, pos } => (1, dimension.clone(), *pos, *entity),
            Whereabouts::Pedestal { dimension, pos } => (2, dimension.clone(), *pos, 0),
            Whereabouts::Receptacle { dimension, pos } => (3, dimension.clone(), *pos, 0),
        };
        set_i(&mut e, "k", k);
        set_s(&mut e, "d", &dim);
        set_pos(&mut e, "p", Some(p));
        set_s(&mut e, "w", &hex(who));
        Tag::Compound(e)
    }).collect();
    let mut c = Compound::new();
    c.insert(j("entries"), Tag::List(list.into()));
    c
}

fn record_of(c: &Compound) -> PairedRecord {
    let mut r = PairedRecord::default();
    if let Some(Tag::List(list)) = c.get(&j("entries")) {
        for t in list.iter() {
            let Tag::Compound(e) = t else { continue };
            let (Some(own), Some(link)) = (unhex(&get_s(e, "o")), unhex(&get_s(e, "l"))) else { continue };
            let (dimension, p, who) = (get_s(e, "d"), get_pos(e, "p").unwrap_or_default(), unhex(&get_s(e, "w")).unwrap_or(0));
            let w = match get_i(e, "k", -1) {
                0 => Whereabouts::Carried { player: who },
                1 => Whereabouts::Ground { entity: who, dimension, pos: p },
                2 => Whereabouts::Pedestal { dimension, pos: p },
                3 => Whereabouts::Receptacle { dimension, pos: p },
                _ => continue,
            };
            r.entries.insert(own, (link, w));
        }
    }
    r
}

/// Server tick: load the record once, save it when it changed (every 20 ticks).
pub(crate) fn server_tick(host: &mut dyn ServerHost) {
    let Some(key) = RECORD_KEY.get() else { return };
    if host.dimension() != "minecraft:overworld" {
        return;
    }
    if !with_record(|s| s.loaded) {
        let saved = key.get_existing(host, Holder::Level, |v| v.map(|r| r.0.clone())).ok().flatten();
        with_record(|s| {
            if let Some(c) = saved {
                let mut loaded = record_of(&c);
                // Sightings made before the load win.
                for (k, v) in std::mem::take(&mut s.record.entries) {
                    loaded.entries.insert(k, v);
                }
                s.record = loaded;
            }
            s.loaded = true;
        });
    }
    // Nothing to save: no level lookup (perf budget).
    if !with_record(|s| s.dirty) {
        return;
    }
    let t = host.level("minecraft:overworld").and_then(|l| l.game_time(&*host)).unwrap_or(0);
    if t % rules::PAIRED_REFRESH_TICKS == 0 {
        let save = with_record(|s| std::mem::take(&mut s.dirty).then(|| record_to_nbt(&s.record)));
        if let Some(c) = save {
            let _ = key.set(host, Holder::Level, SavedRecord(c));
        }
    }
}

/// The world is closing: save the record if it changed, then forget it (the next world loads its own).
pub(crate) fn stopping(host: &mut dyn ServerHost) {
    if let Some(key) = RECORD_KEY.get()
        && host.dimension() == "minecraft:overworld"
    {
        let save = with_record(|s| std::mem::take(&mut s.dirty).then(|| record_to_nbt(&s.record)));
        if let Some(c) = save {
            let _ = key.set(host, Holder::Level, SavedRecord(c));
        }
    }
    *RECORD.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

// ---- Item parts ------------------------------------------------------------------------------------------------------

/// A displacer used on a receptacle or pedestal while sneaking (the block's own use is skipped then).
fn used_on(host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
    match host {
        HostSide::Server(h) => super::displacer_portal::item_used_on(h, event.player, event.hand, event.pos),
        HostSide::Client(h) => {
            let id = h.level(h.dimension()).and_then(|l| l.block(&*h, event.pos)).and_then(|k| k.id(&*h));
            matches!(id, Some(super::displacer_portal::PEDESTAL | super::displacer_portal::RECEPTACLE)).then_some(InteractionResult::Success)
        }
    }
}

fn white_lines(event: &mut TooltipEvent<'_, '_>, keys: &[&str], colour: u32) {
    for k in keys {
        let _ = event.lines.push((tr(k), colour));
    }
}

#[mod_api::sunrise_part]
impl ItemPart for Basic {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        used_on(host, event)
    }

    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let pl = host.player(event.player)?;
        let u = user_of(&*host, pl, DISPLACER)?;
        let mut d = basic_of(event.stack);
        let before = d.clone();
        let o = d.use_item(&u);
        let place = ItemPlace::PlayerHand { player: event.player, hand: event.hand };
        if d != before && !o.broken {
            super::items::edit_at(host, &place, |s| write_basic(s, &d));
        }
        carry_out(host, event.player, &place, DISPLACER, &o, None);
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let d = basic_of(event.stack);
        match &d.target {
            Some(t) => {
                let _ = event.lines.push((tr("tooltip.sunnyevolution.displacer.bound_to"), 0x55FF55));
                let _ = event.lines.push((Text::literal(rules::place_text(t, event.context.advanced)), 0xFFFFFF));
                let left = d.uses_left().to_string();
                let _ = event.lines.push((tr_args("tooltip.sunnyevolution.displacer.uses", &[left.as_str()]), 0x5555FF));
            }
            None => {
                let _ = event.lines.push((tr("tooltip.sunnyevolution.displacer.unbound"), 0xFF5555));
                white_lines(event, &["tooltip.sunnyevolution.displacer.unbound_1", "tooltip.sunnyevolution.displacer.unbound_2",
                    "tooltip.sunnyevolution.displacer.unbound_3", "tooltip.sunnyevolution.displacer.unbound_4"], 0xFFFFFF);
            }
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for Advanced {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        used_on(host, event)
    }

    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let cfg = config().displacer.clone();
        let (uuid, hand) = (event.player, event.hand);
        let pl = host.player(uuid)?;
        let u = user_of(&*host, pl, ADVANCED)?;
        let mut a = advanced_of(event.stack);
        let before = a.clone();
        let o = a.use_item(&u, &cfg);
        let place = ItemPlace::PlayerHand { player: uuid, hand };
        if a != before {
            super::items::edit_at(host, &place, |s| write_advanced(s, &a));
        }
        carry_out(host, uuid, &place, ADVANCED, &o, None);
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let a = advanced_of(event.stack);
        if let Some(p) = a.selected_place() {
            let _ = event.lines.push((Text::literal(p.name.clone()), 0xFFAA00));
        }
        let _ = event.lines.push((fuel_text(&a), 0xFFFFFF));
        let mut style = TextStyle::default();
        style.italic = Some(true);
        let _ = event.lines.push((tr("tooltip.sunnyevolution.displacer.open_screen").with_style(style), 0xAA00AA));
    }
}

/// "Fuel: n" or "Fuel: n (+c blinks)".
pub(crate) fn fuel_text(a: &AdvancedDisplacer) -> Text {
    match a.fuel_numbers() {
        (f, Some(c)) => tr_args("gui.sunnyevolution.displacer.fuel_blinks", &[f.to_string().as_str(), c.to_string().as_str()]),
        (f, None) => tr_args("gui.sunnyevolution.displacer.fuel", &[f.to_string().as_str()]),
    }
}

/// Give a player a stack, dropped at their feet when it does not fit.
fn give(host: &mut dyn ServerHost, uuid: u128, stack: ItemStack) {
    let Some(pl) = host.player(uuid) else { return };
    if let Ok(Some(rest)) = pl.give_stack(host, stack)
        && let (Some(at), Some(level)) = (pl.entity().position(&*host), pl.level(&*host))
    {
        let _ = level.spawn_item(host, at[0], at[1], at[2], rest, 0);
    }
}

static ID_RNG: Mutex<u64> = Mutex::new(0);

fn fresh_rng(host: &dyn Host) -> Rng {
    let mut g = ID_RNG.lock().unwrap_or_else(|e| e.into_inner());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let t = host.level("minecraft:overworld").and_then(|l| l.game_time(host)).unwrap_or(0) as u64;
    *g = g.wrapping_add(0x9E37_79B9_7F4A_7C15) ^ now ^ t.rotate_left(32);
    Rng(*g | 1)
}

/// Take the used unbound item out of the hand.
fn take_one(host: &mut dyn ServerHost, uuid: u128, hand: Hand, stack: &ItemStack) -> bool {
    let place = ItemPlace::PlayerHand { player: uuid, hand };
    let res = ItemResource::of(stack);
    host.transaction(|host, tx| if place.extract(host, tx, &res, 1) == Ok(1) { Ok(()) } else { Err(()) }).is_ok()
}

#[mod_api::sunrise_part]
impl ItemPart for PairedUnbound {
    /// Right-click: two paired displacers sharing a new link id, each with its own id.
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        let (uuid, hand) = (event.player, event.hand);
        let mut rng = fresh_rng(&*host);
        let (a, b) = rules::new_pair(&mut rng);
        let stacks: Vec<ItemStack> = [a, b].iter().filter_map(|id| {
            let mut s = stack_of(&*host, PAIRED, 1)?;
            let mut c = custom_data(&s);
            set_s(&mut c, "se_link", &hex(id.link));
            set_s(&mut c, "se_id", &hex(id.own));
            set_custom_data(&mut s, c);
            Some(s)
        }).collect();
        if stacks.len() != 2 || !take_one(host, uuid, hand, event.stack) {
            return Some(InteractionResult::Fail);
        }
        for s in stacks {
            note_paired(&s, Whereabouts::Carried { player: uuid });
            give(host, uuid, s);
        }
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let _ = event.lines.push((tr("tooltip.sunnyevolution.displacer.paired_unbound"), 0xAAAAAA));
    }
}

#[mod_api::sunrise_part]
impl ItemPart for PlayerUnbound {
    /// Right-click: one player displacer bound to the clicking player (their id and current name).
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        let (uuid, hand) = (event.player, event.hand);
        let name = host.player(uuid).and_then(|p| p.name(&*host).map(str::to_owned)).unwrap_or_default();
        let mut s = stack_of(&*host, PLAYER, 1)?;
        let mut c = custom_data(&s);
        set_s(&mut c, "se_player", &hex(uuid));
        set_s(&mut c, "se_player_name", &name);
        set_custom_data(&mut s, c);
        if !take_one(host, uuid, hand, event.stack) {
            return Some(InteractionResult::Fail);
        }
        give(host, uuid, s);
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let _ = event.lines.push((tr("tooltip.sunnyevolution.displacer.player_unbound"), 0xAAAAAA));
    }
}

/// Right-click with a paired or player displacer: to its destination, free (10 "Use").
fn bound_use(host: &mut dyn ServerHost, uuid: u128, stack: &ItemStack) {
    match destination(host, stack) {
        Ok(to) => {
            let Some(pl) = host.player(uuid) else { return };
            let dim = pl.dimension(&*host).map(|d| d.to_string()).unwrap_or_default();
            let arrives_at_portal = super::displacer_portal::is_receptacle_arrival(&*host, &to);
            if teleport_entity(host, pl.entity(), &dim, &to) && arrives_at_portal {
                super::displacer_portal::arrived_by_portal(host, pl.entity(), Some(uuid));
            }
        }
        Err(Some(m)) => say(host, uuid, m, None),
        Err(None) => {}
    }
}

#[mod_api::sunrise_part]
impl ItemPart for PairedPart {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        used_on(host, event)
    }

    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        bound_use(host, event.player, event.stack);
        Some(InteractionResult::SuccessServer)
    }

    /// Carried by a player (any slot): refreshed every 20 ticks.
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let player = match event.place {
            ItemPlace::PlayerSlot { player, .. } | ItemPlace::PlayerHand { player, .. } => *player,
            _ => return,
        };
        let t = host.player(player).and_then(|p| p.level(&*host)).and_then(|l| l.game_time(&*host)).unwrap_or(0);
        if t % rules::PAIRED_REFRESH_TICKS != 0 {
            return;
        }
        if let Some(s) = event.place.owned(host) {
            note_paired(&s, Whereabouts::Carried { player });
        }
    }

    /// On the ground as a dropped item: refreshed every 20 ticks.
    fn on_entity_item_update(&self, event: &mut OnEntityItemUpdateEvent<'_>) -> Flow {
        let seen = event.subject.with_view(|v| (v.entity(), v.block_position(), v.age(), v.with_stack(|s| s.project()).flatten()));
        let Some((e, at, age, Some(stack))) = seen else { return Flow::Continue };
        if age as i64 % rules::PAIRED_REFRESH_TICKS != 0 {
            return Flow::Continue;
        }
        let host = event.subject.host();
        let dimension = host.dimension().to_owned();
        note_paired(&stack, Whereabouts::Ground { entity: e.id() as u128, dimension, pos: pos(at) });
        Flow::Continue
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        if let Some(id) = paired_of(event.stack) {
            let short = format!("{:08x}", (id.link >> 96) as u32);
            let _ = event.lines.push((tr_args("tooltip.sunnyevolution.displacer.link_id", &[short.as_str()]), 0xAAAAAA));
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for PlayerPart {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        used_on(host, event)
    }

    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return Some(InteractionResult::Success) };
        bound_use(host, event.player, event.stack);
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        if let Some((_, name)) = player_of(event.stack) {
            let _ = event.lines.push((tr_args("tooltip.sunnyevolution.displacer.bound_player", &[name.as_str()]), 0x5555FF));
        }
    }
}

/// A player left-clicks an entity with a displacer in the main hand: the attack is always cancelled (a displacer
/// never damages, 10), and the displacer's rule runs. True = cancel the attack.
pub(crate) fn attack(host: &mut dyn ServerHost, entity: i32, kind: &str) -> bool {
    let Some(p) = host.players().acting_player() else { return false };
    let Some(uuid) = p.entity().uuid(host) else { return false };
    let Some(pl) = host.player(uuid) else { return false };
    let Some(stack) = main_hand(&*host, pl) else { return false };
    let id = id_of(&*host, &stack);
    if !matches!(id.as_str(), DISPLACER | ADVANCED | PAIRED | PLAYER) {
        return false;
    }
    let Some(target) = host.entity(entity as u32) else { return true };
    let Some(u) = user_of(&*host, pl, &id) else { return true };
    let dimension = u.here.dimension.clone();
    let hit = if kind == "minecraft:player" {
        let them = target.uuid(host).and_then(|t| host.player(t));
        Hit::Player { dimension, sneaking: them.is_some_and(|t| sneaking(&*host, t)) }
    } else if let Some(l) = host.living(target) {
        Hit::Living { dimension, can_change_dimension: l.can_use_portal(&*host).unwrap_or(true) }
    } else {
        Hit::Other
    };
    let place = ItemPlace::PlayerHand { player: uuid, hand: Hand::Main };
    let o = match id.as_str() {
        DISPLACER => {
            let mut d = basic_of(&stack);
            let before = d.clone();
            let o = d.hit_entity(&u, &hit);
            if d != before && !o.broken {
                super::items::edit_at(host, &place, |s| write_basic(s, &d));
            }
            o
        }
        ADVANCED => {
            let mut a = advanced_of(&stack);
            let before = a.clone();
            let o = a.hit_entity(&u, &hit);
            if a != before {
                super::items::edit_at(host, &place, |s| write_advanced(s, &a));
            }
            o
        }
        _ => {
            // Paired / player: living entities only, no cost; the "could not find" messages when there is no
            // destination, nothing on success.
            if !matches!(hit, Hit::Living { .. }) {
                return true;
            }
            match destination(host, &stack) {
                Ok(to) => {
                    let ok = match &hit {
                        Hit::Living { can_change_dimension, dimension } => *can_change_dimension || *dimension == to.dimension,
                        _ => false,
                    };
                    if ok {
                        let arrives = super::displacer_portal::is_receptacle_arrival(&*host, &to);
                        if teleport_entity(host, target, &u.here.dimension, &to) && arrives {
                            super::displacer_portal::arrived_by_portal(host, target, None);
                        }
                    }
                }
                Err(Some(m)) => say(host, uuid, m, None),
                Err(None) => {}
            }
            return true;
        }
    };
    carry_out(host, uuid, &place, &id, &o, Some(target));
    true
}

// ---- Screen and key actions --------------------------------------------------------------------------------------

/// Read one action message: `[op, u16 a, u16 b, utf8 name]` (unused fields zero).
fn parse(b: &[u8]) -> Option<(u8, usize, usize, String)> {
    if b.len() < 5 || b.len() > 5 + 4 * 1024 {
        return None;
    }
    let a = u16::from_le_bytes([b[1], b[2]]) as usize;
    let c = u16::from_le_bytes([b[3], b[4]]) as usize;
    let name = std::str::from_utf8(&b[5..]).ok()?.to_owned();
    Some((b[0], a, c, name))
}

/// Build one action message.
pub(crate) fn action_bytes(op: u8, a: usize, b: usize, name: &str) -> Vec<u8> {
    let mut v = vec![op];
    v.extend_from_slice(&(a.min(u16::MAX as usize) as u16).to_le_bytes());
    v.extend_from_slice(&(b.min(u16::MAX as usize) as u16).to_le_bytes());
    v.extend_from_slice(name.as_bytes());
    v
}

fn fuel_line(host: &mut dyn ServerHost, uuid: u128) {
    let Some((_, s)) = find_advanced(host, uuid) else { return };
    let a = advanced_of(&s);
    if let Some(pl) = host.player(uuid) {
        let _ = pl.action_bar(host, tr_args("msg.sunnyevolution.displacer.teleport_fuel", &[a.fuel.to_string().as_str()]));
    }
}

/// The selection readout (10): the chat lines cannot be replaced in place (no API), so the middle line goes to the
/// action bar (the spec's fallback): ">" name "<", arrows green, name gold.
fn readout(host: &mut dyn ServerHost, uuid: u128) {
    let Some((_, s)) = find_advanced(host, uuid) else { return };
    let Some((_, me, _)) = advanced_of(&s).readout() else { return };
    let line = coloured(Text::literal(">"), "green").append(coloured(Text::literal(me), "gold")).append(coloured(Text::literal("<"), "green"));
    if let Some(pl) = host.player(uuid) {
        let _ = pl.action_bar(host, line);
    }
}

/// Take ender pearls (`c:ender_pearls`) from the sender's own inventory, slot order main, armour, offhand.
fn add_fuel(host: &mut dyn ServerHost, uuid: u128, button: u32) {
    let cfg = config().displacer.clone();
    let Some((_, stack)) = find_advanced(host, uuid) else { return };
    let want = advanced_of(&stack).fuel_wanted(button, &cfg);
    if want == 0 {
        return;
    }
    let tag = Identifier::parse("c:ender_pearls").ok().and_then(|id| host.tags().key(&id));
    let mut took = 0u32;
    for slot in (0..36).chain(100..=103).chain([-106]) {
        if took >= want {
            break;
        }
        let place = ItemPlace::PlayerSlot { player: uuid, slot };
        let Some(s) = place.owned(host) else { continue };
        let pearl = match tag {
            Some(k) => host.tags().is_in_tag(s.item(), k.typed::<ItemKey>()).unwrap_or(false),
            None => id_of(&*host, &s) == "minecraft:ender_pearl",
        };
        if !pearl {
            continue;
        }
        let n = s.count().min(want - took);
        let res = ItemResource::of(&s);
        if host.transaction(|host, tx| if place.extract(host, tx, &res, n) == Ok(n) { Ok(()) } else { Err(()) }).is_ok() {
            took += n;
        }
    }
    if took > 0 {
        with_advanced(host, uuid, |a, _| {
            a.add_fuel(took, &cfg);
            Outcome::default()
        });
    }
}

/// One action from the client (10 "Network and server validation"): at most 20 a second; the advanced displacer
/// is the sender's own, found in the search order; every index and lock is checked by the rules.
pub(crate) fn handle_action(host: &mut dyn ServerHost, uuid: u128, op: u8, a: usize, b: usize, name: &str) {
    let cfg = config().displacer.clone();
    let action = match op {
        OP_ADD => Some(Action::Add(match a {
            0 => AddAt::Top,
            1 => AddAt::Bottom,
            _ => AddAt::BelowSelected,
        })),
        OP_DELETE => Some(Action::Delete(a)),
        OP_RENAME => Some(Action::Rename(a, name.to_owned())),
        OP_LOCK => Some(Action::ToggleLock(a)),
        OP_SET_HERE => Some(Action::SetHere(a)),
        OP_SELECT => Some(Action::Select(a)),
        OP_MODE => Some(Action::SetBlink(a != 0)),
        OP_MOVE => Some(Action::Move { from: a, gap: b }),
        OP_TELEPORT_TO => Some(Action::TeleportTo(a)),
        _ => None,
    };
    if let Some(action) = action {
        let mut full = false;
        let teleport = matches!(action, Action::TeleportTo(_));
        let o = with_advanced(host, uuid, |d, u| match d.apply(&action, u, &cfg) {
            Ok(o) => o,
            Err(rules::ActionError::Full) => {
                full = true;
                Outcome::default()
            }
            Err(rules::ActionError::Ignored) => Outcome::default(),
        });
        if full {
            say(host, uuid, Msg::ListFull, None);
        }
        // A teleport from the screen closes it.
        if teleport
            && o.is_some_and(|o| o.teleport.is_some())
            && let Some(m) = host.player(uuid).and_then(|p| p.container_menu(&*host))
        {
            let _ = m.close_container(host);
        }
        return;
    }
    match op {
        OP_FUEL => add_fuel(host, uuid, a as u32),
        OP_KEY_TELEPORT => {
            if with_advanced(host, uuid, |d, u| d.teleport_now(u)).is_some() {
                fuel_line(host, uuid);
            }
        }
        OP_KEY_BLINK => {
            if with_advanced(host, uuid, |d, u| d.blink_now(u, &cfg)).is_some() {
                fuel_line(host, uuid);
            }
        }
        OP_KEY_SCREEN => {
            if find_advanced(host, uuid).is_some() {
                open_screen(host, uuid);
            }
        }
        OP_KEY_UP | OP_KEY_DOWN => {
            if with_advanced(host, uuid, |d, _| {
                d.step_wrapping(op == OP_KEY_DOWN);
                Outcome::default()
            }).is_some()
            {
                readout(host, uuid);
            }
        }
        OP_WHEEL_UP | OP_WHEEL_DOWN => {
            // The held one only (main hand).
            let place = ItemPlace::PlayerHand { player: uuid, hand: Hand::Main };
            if let Some(s) = place.owned(host)
                && id_of(&*host, &s) == ADVANCED
            {
                let mut d = advanced_of(&s);
                d.step_clamped(op == OP_WHEEL_DOWN);
                super::items::edit_at(host, &place, |s| write_advanced(s, &d));
            }
        }
        _ => {}
    }
}

impl IPayloadHandler for ActionIn {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let uuid = player.uuid();
        let Ok(host) = cx.server_host() else { return Ok(()) };
        let Some((op, a, b, name)) = parse(&payload.0) else { return Ok(()) };
        if !super::displacer_ui::admit(&*host, uuid) {
            return Ok(());
        }
        handle_action(host, uuid, op, a, b, &name);
        Ok(())
    }
}

/// Send one action to the server.
pub(crate) fn send_action(host: &mut dyn ClientHost, op: u8, a: usize, b: usize, name: &str) {
    let _ = host.send_payload_to_server(&PayloadId(ACTION_CHANNEL.into()), PayloadBytes(action_bytes(op, a, b, name)));
}

/// Client tick: the five displacer keys (unbound by default).
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    // The key handles are kept after the first resolve (perf budget).
    static HANDLES: [KeyHandle; 5] = [const { KeyHandle::new(None) }; 5];
    for ((name, op), slot) in KEYS.into_iter().zip(&HANDLES) {
        let pressed = key_clicked(slot, host, name);
        if pressed {
            send_action(host, op, 0, 0, "");
        }
    }
}

/// Sneak + mouse wheel with an advanced displacer in the main hand (no screen open): the selection moves and the
/// hotbar stays. True = the scroll is used.
pub(crate) fn mouse_scrolling(host: &mut dyn ClientHost, scroll: f64) -> bool {
    if scroll == 0.0 || host.observed_screen_id().is_some() {
        return false;
    }
    let Some(p) = host.local_player() else { return false };
    if !sneaking(&*host, p) {
        return false;
    }
    let Some(stack) = main_hand(&*host, p) else { return false };
    if id_of(&*host, &stack) != ADVANCED {
        return false;
    }
    send_action(host, if scroll > 0.0 { OP_WHEEL_UP } else { OP_WHEEL_DOWN }, 0, 0, "");
    true
}

/// The HUD while a displacer is held (10 "HUD when held"), bottom-right.
pub(crate) fn hud(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    // Perf budget: the held stack is read and the lines built once per client tick, not per frame.
    static LINES: Mutex<Option<(u64, Option<Arc<(String, String)>>)>> = Mutex::new(None);
    let tick = client_ticks();
    let lines = {
        let mut g = LINES.lock().unwrap_or_else(|e| e.into_inner());
        match &*g {
            Some((t, l)) if *t == tick => l.clone(),
            _ => {
                let l = hud_lines(host).map(Arc::new);
                *g = Some((tick, l.clone()));
                l
            }
        }
    };
    let Some(lines) = lines else { return };
    let (first, second) = (&lines.0, &lines.1);
    let (Some(w), Some(scale)) = (host.window_size(), host.gui_scale()) else { return };
    let scale = scale.max(1);
    let (gw, gh) = (w[0].div_ceil(scale) as f32, w[1].div_ceil(scale) as f32);
    if !first.is_empty() {
        let x = gw - 4.0 - draw.text_width(first);
        draw.text(first, [x, gh - 24.0], 0xFFFF_AA00, true);
    }
    let x = gw - 4.0 - draw.text_width(second);
    draw.text(second, [x, gh - 14.0], 0xFFE0_E0E0, true);
}

/// The held displacer's two HUD lines, or None when none is held.
fn hud_lines(host: &dyn ClientHost) -> Option<(String, String)> {
    let p = host.local_player()?;
    let stack = main_hand(host, p)?;
    let id = id_of(host, &stack);
    let lines = if id == DISPLACER {
        let d = basic_of(&stack);
        let place = d.target.as_ref().map(|t| rules::place_text(t, false)).unwrap_or_else(|| lang(host, "tooltip.sunnyevolution.displacer.unbound", "Unbound"));
        (lang(host, "item.sunnyevolution.displacer", "Displacer"), place)
    } else if id == ADVANCED {
        let a = advanced_of(&stack);
        let fuel = match a.fuel_numbers() {
            (f, Some(c)) => lang(host, "gui.sunnyevolution.displacer.fuel_blinks", "Fuel: %1$s (+%2$s blinks)").replace("%1$s", &f.to_string()).replace("%2$s", &c.to_string()),
            (f, None) => lang(host, "gui.sunnyevolution.displacer.fuel", "Fuel: %1$s").replace("%1$s", &f.to_string()),
        };
        (a.selected_place().map(|p| p.name.clone()).unwrap_or_default(), fuel)
    } else {
        return None;
    };
    Some(lines)
}
