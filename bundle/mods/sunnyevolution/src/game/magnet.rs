//! Item magnets in the game (11 "Item magnets", Q24): sneak + use (or the unbound toggle key, 13) turns a magnet on
//! or off (it glows while on); while on, from any inventory slot and while its carrier is not sneaking, it teleports
//! dropped items to the player's feet (the full range every 10th tick of the player's age, a 5-block cube on the
//! others) and absorbs XP orbs within 4 blocks. The rules are `logic::magnet`.

use super::util::*;
use super::{config, tr, tr_args};
use crate::logic::magnet as rules;
use crate::logic::Rng;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

pub(crate) const MAGNET: &str = "sunnyevolution:item_magnet";
pub(crate) const ADVANCED: &str = "sunnyevolution:advanced_item_magnet";
const TOGGLE_CHANNEL: &str = "sunnyevolution:magnet_toggle";
const TOGGLE_KEY: &str = "toggle_magnet";
/// Other mods' marker for items a magnet must not move (NeoForge `PreventRemoteMovement` in the persistent data).
const NO_REMOTE_MOVEMENT: &str = "PreventRemoteMovement";
/// How long a found / not found inhibitor or marker answer is kept, in ticks.
const CACHE_TICKS: i64 = 20;

struct Magnet {
    advanced: bool,
}
struct ToggleIn;

static INHIBITOR: OnceLock<BlockKey> = OnceLock::new();

/// Recent answers: is an inhibitor within 5 blocks of this block (per level), and does this item carry the marker.
#[derive(Default)]
struct Caches {
    inhibited: HashMap<(LevelRef, [i32; 3]), (bool, i64)>,
    marked: HashMap<EntityRef, (bool, i64)>,
}

static CACHES: Mutex<Option<Caches>> = Mutex::new(None);
static RNG: Mutex<u64> = Mutex::new(0x3A6E_E7A1_0C0F_FEE1);

fn random() -> f64 {
    let mut s = RNG.lock().unwrap_or_else(|e| e.into_inner());
    let mut r = Rng(*s);
    let v = r.f64();
    *s = r.0;
    v
}

pub(crate) fn register(r: &mut dyn Registrar) {
    for (id, advanced) in [(MAGNET, false), (ADVANCED, true)] {
        let k = r.item_key(id);
        r.item_part(k, Magnet { advanced });
    }
    let _ = INHIBITOR.set(r.block_key(super::displacer_portal::INHIBITOR));
    r.register_key_mapping(KeyRegistration::new(TOGGLE_KEY, "key.keyboard.unknown").label("key.sunnyevolution.toggle_magnet")
        .category("key.categories.sunnyevolution").context(KeyConflictContext::InGame));
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar("1");
    reg.play_to_server(PayloadId(TOGGLE_CHANNEL.into()), Arc::new(ToggleIn));
}

fn is_magnet(id: &str) -> bool {
    id == MAGNET || id == ADVANCED
}

// ---- State on the stack ------------------------------------------------------------------------------------------

pub(crate) fn is_on(stack: &ItemStack) -> bool {
    get_b(&custom_data(stack), "se_on")
}

fn write_on(stack: &mut ItemStack, on: bool) {
    let mut c = custom_data(stack);
    if on {
        set_b(&mut c, "se_on", true);
    } else {
        remove(&mut c, "se_on");
    }
    set_custom_data(stack, c);
    // The glow while on (11).
    let mut patch: Compound = stack.components().map(Compound::from).unwrap_or_default();
    if on {
        patch.insert(j("minecraft:enchantment_glint_override"), Tag::Byte(1));
    } else {
        patch.remove(&j("minecraft:enchantment_glint_override"));
    }
    let _ = stack.set_components(patch);
}

/// Turn the magnet at `place` to `t.on` and play the toggle sound at the player (XP-orb pickup, volume 0.1).
fn apply_toggle(host: &mut dyn ServerHost, uuid: u128, place: &ItemPlace, t: rules::Toggle) {
    super::items::edit_at(host, place, |s| write_on(s, t.on));
    let Some(pl) = host.player(uuid) else { return };
    let (Some(level), Some(at)) = (pl.level(&*host), pl.entity().position(&*host)) else { return };
    let _ = level.play_sound(host, "minecraft:entity.experience_orb.pickup", at, SoundSource::Players, rules::VOLUME, t.pitch, None);
}

// ---- The pull --------------------------------------------------------------------------------------------------------

fn with_caches<T>(f: impl FnOnce(&mut Caches) -> T) -> T {
    let mut g = CACHES.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Caches::default))
}

/// Whether a displacement inhibitor stands within 5 blocks (a cube) of the block `at`.
fn inhibited(host: &dyn Host, level: LevelRef, at: [i32; 3], now: i64) -> bool {
    let Some(&key) = INHIBITOR.get() else { return false };
    if let Some(hit) = with_caches(|c| c.inhibited.get(&(level, at)).filter(|(_, t)| now - t < CACHE_TICKS && *t <= now).map(|(b, _)| *b)) {
        return hit;
    }
    let r = rules::INHIBITOR_RADIUS;
    let mut found = false;
    'outer: for dx in -r..=r {
        for dy in -r..=r {
            for dz in -r..=r {
                if level.block(host, [at[0] + dx, at[1] + dy, at[2] + dz]) == Some(key) {
                    found = true;
                    break 'outer;
                }
            }
        }
    }
    with_caches(|c| {
        if c.inhibited.len() > 8192 {
            c.inhibited.retain(|_, (_, t)| now - *t < CACHE_TICKS && *t <= now);
        }
        c.inhibited.insert((level, at), (found, now));
    });
    found
}

/// Whether the item carries other mods' "prevent remote movement" marker: the NeoForge persistent data key, or the
/// same name as an entity tag.
fn marked(host: &mut dyn ServerHost, e: EntityRef, now: i64) -> bool {
    if let Some(hit) = with_caches(|c| c.marked.get(&e).filter(|(_, t)| now - t < CACHE_TICKS && *t <= now).map(|(b, _)| *b)) {
        return hit;
    }
    let tagged = e.tags(&*host).is_some_and(|t| t.contains(NO_REMOTE_MOVEMENT));
    let found = tagged
        || e.nbt(host).is_some_and(|n| matches!(n.get(&j("NeoForgeData")), Some(Tag::Compound(d)) if d.contains_key(&j(NO_REMOTE_MOVEMENT))));
    with_caches(|c| {
        if c.marked.len() > 8192 {
            c.marked.retain(|_, (_, t)| now - *t < CACHE_TICKS && *t <= now);
        }
        c.marked.insert(e, (found, now));
    });
    found
}

/// One magnet's tick for the player carrying it.
fn pull(host: &mut dyn ServerHost, uuid: u128, advanced: bool) {
    let Some(pl) = host.player(uuid) else { return };
    let me = pl.entity();
    if sneaking(&*host, pl) || me.spectator(&*host).unwrap_or(false) || !me.is_alive(&*host).unwrap_or(false) {
        return;
    }
    let (Some(level), Some(feet), Some(eye), Some([bmin, bmax])) =
        (pl.level(&*host), me.position(&*host), me.eye_position(&*host), me.bounding_box(&*host))
    else {
        return;
    };
    let now = level.game_time(&*host).unwrap_or(0);
    let age = me.tick_count(&*host).unwrap_or(0);
    let half = rules::scan_half(age, rules::range(advanced));
    let grow = |h: f64| ([bmin[0] - h, bmin[1] - h, bmin[2] - h], [bmax[0] + h, bmax[1] + h, bmax[2] + h]);

    // Items in the cube, and the level's players (not spectators) for the "someone else is nearer" rule.
    let (lo, hi) = grow(half);
    let mut items: Vec<(EntityRef, ItemEntityRef)> = Vec::new();
    let _ = level.visit_entities_in(&*host, lo, hi, &mut |e| {
        if e != me
            && let Some(ie) = host.item_entity(e)
        {
            items.push((e, ie));
        }
        std::ops::ControlFlow::Continue(())
    });
    let mut moved: Vec<f64> = Vec::new();
    if !items.is_empty() {
        let mut players: Vec<(u128, [f64; 3])> = Vec::new();
        let mut mine = u128::MAX;
        let _ = level.visit_online_players(&*host, &mut |p| {
            if !p.entity().spectator(&*host).unwrap_or(false)
                && let Some(at) = p.entity().position(&*host)
            {
                if p == pl {
                    mine = players.len() as u128;
                }
                players.push((players.len() as u128, at));
            }
            std::ops::ControlFlow::Continue(())
        });
        for (e, ie) in items {
            let Some(at) = e.position(&*host) else { continue };
            let item_block = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
            let mut v = rules::ItemView {
                alive: e.is_alive(&*host).unwrap_or(false),
                owned_by_player: ie.owner(&*host) == Some(me),
                pickup_delay: ie.pickup_delay(&*host).unwrap_or(0),
                other_player_nearer: rules::nearest_player(at, &players, rules::OTHER_PLAYER_RADIUS).is_some_and(|n| n != mine),
                ..Default::default()
            };
            if !rules::may_pull(&v) {
                continue;
            }
            // The dearer checks last.
            v.inhibited = inhibited(&*host, level, item_block, now);
            if !rules::may_pull(&v) {
                continue;
            }
            v.no_remote_movement = marked(host, e, now);
            if !rules::may_pull(&v) {
                continue;
            }
            let to = rules::landing(feet, eye[1], random(), random());
            if e.teleport_to(host, to, None) {
                let _ = e.set_delta_movement(host, [0.0; 3]);
                let _ = e.reset_fall_distance(host);
                let _ = ie.set_no_pickup_delay(host);
                moved.push((0..3).map(|i| (at[i] - feet[i]) * (at[i] - feet[i])).sum::<f64>().sqrt());
            }
        }
    }
    let sound = config().magnet_sound;
    if sound && rules::pull_sound(&moved) {
        let _ = level.play_sound(host, "minecraft:entity.experience_orb.pickup", feet, SoundSource::Players, rules::VOLUME,
            rules::pull_pitch(random()), None);
    }

    // XP orbs within 4 blocks, every tick, absorbed at once (Mending first, as an orb's pickup does).
    let (lo, hi) = grow(rules::XP_HALF);
    let mut orbs: Vec<ExperienceOrbRef> = Vec::new();
    let _ = level.visit_experience_orbs(&*host, lo, hi, &mut |o| {
        orbs.push(o);
        std::ops::ControlFlow::Continue(())
    });
    for o in orbs {
        let (Ok(value), Ok(count)) = (o.value(&*host), o.count(&*host)) else { continue };
        let xp = rules::orb_xp(value, count);
        if !o.entity().discard(host) {
            continue;
        }
        let left = if xp > 0 { pl.repair_items_with_xp(host, xp).unwrap_or(xp) } else { 0 };
        if left > 0 {
            let _ = pl.give_experience_points(host, left);
        }
        if sound {
            let _ = level.play_sound(host, "minecraft:entity.experience_orb.pickup", feet, SoundSource::Players, rules::VOLUME,
                rules::orb_pitch(random()), None);
        }
    }
}

#[mod_api::sunrise_part]
impl ItemPart for Magnet {
    /// Sneak + use toggles; a plain use does nothing.
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let pl = host.player(event.player)?;
        let t = rules::toggle(is_on(event.stack), sneaking(&*host, pl))?;
        let place = ItemPlace::PlayerHand { player: event.player, hand: event.hand };
        apply_toggle(host, event.player, &place, t);
        Some(InteractionResult::SuccessServer)
    }

    /// From any slot, every tick, while on.
    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let player = match event.place {
            ItemPlace::PlayerSlot { player, .. } | ItemPlace::PlayerHand { player, .. } => *player,
            _ => return,
        };
        let on = event.place.owned(host).is_some_and(|s| is_on(&s));
        if on {
            pull(host, player, self.advanced);
        }
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let on = is_on(event.stack);
        let state = if on { tr("tooltip.sunnyevolution.magnet.on") } else { tr("tooltip.sunnyevolution.magnet.off") };
        let _ = event.lines.push((state, if on { 0x55FF55 } else { 0xFF5555 }));
        let range = format!("{}", rules::range(self.advanced) as i32);
        let _ = event.lines.push((tr_args("tooltip.sunnyevolution.magnet.range", &[range.as_str()]), 0xAAAAAA));
        let _ = event.lines.push((tr("tooltip.sunnyevolution.magnet.toggle"), 0xAAAAAA));
        let _ = event.lines.push((tr("tooltip.sunnyevolution.magnet.sneak"), 0xAAAAAA));
    }
}

// ---- The toggle key ------------------------------------------------------------------------------------------------

/// The first magnet the player carries: main hand, off hand, then the inventory in slot order.
fn first_magnet(host: &mut dyn ServerHost, uuid: u128) -> Option<(ItemPlace, ItemStack)> {
    let places = [ItemPlace::PlayerHand { player: uuid, hand: Hand::Main }, ItemPlace::PlayerHand { player: uuid, hand: Hand::Off }]
        .into_iter()
        .chain((0..36).map(|slot| ItemPlace::PlayerSlot { player: uuid, slot }));
    for place in places {
        if let Some(s) = place.owned(host)
            && is_magnet(&id_of(&*host, &s))
        {
            return Some((place, s));
        }
    }
    None
}

impl IPayloadHandler for ToggleIn {
    fn handle(&self, _payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let uuid = player.uuid();
        let Ok(host) = cx.server_host() else { return Ok(()) };
        if let Some((place, stack)) = first_magnet(host, uuid) {
            apply_toggle(host, uuid, &place, rules::key_toggle(is_on(&stack)));
        }
        Ok(())
    }
}

/// Client tick: the toggle key (unbound by default).
pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    // The key handle is kept after the first resolve (perf budget).
    static HANDLE: KeyHandle = KeyHandle::new(None);
    let pressed = key_clicked(&HANDLE, host, TOGGLE_KEY);
    if pressed {
        let _ = host.send_payload_to_server(&PayloadId(TOGGLE_CHANNEL.into()), PayloadBytes(Vec::new()));
    }
}
