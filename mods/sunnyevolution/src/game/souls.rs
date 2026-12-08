//! Soul drops in the game (11 "Reaper enchantment"): a mob a player kills with a direct melee hit or an arrow may drop
//! a `bottled_soul` holding its entity type, by the weapon's reaper level (02) plus its Reaper enchantment level. The
//! rules are `logic::souls`; the enchantment itself is data (`data/sunnyevolution/enchantment/reaper.json`).
//!
//! The bottled soul (11 "Bottled soul"): its custom data holds `entity` (an entity type id; none or an unknown id
//! means a pig) and optionally `entity_data` (a saved mob compound; our drops never write one). Its name is
//! "<mob> Soul"; sneak + use on a block spawns the mob in the block space on the clicked face. The steady spawner
//! reads the same data through `soul_of` / `soul_data_of` / `make_soul`.

use super::util::*;
use super::{config, tr};
use crate::logic::items::reaper_level;
use crate::logic::souls::{self as rules, Blow, Victim};
use crate::logic::Rng;
use mod_api::*;
use std::sync::Mutex;

pub(crate) const BOTTLED_SOUL: &str = "sunnyevolution:bottled_soul";
pub(crate) const REAPER: &str = "sunnyevolution:reaper";
/// Entity types that are bosses besides `c:bosses` (a data tag cannot name a code-declared entity type, S56).
const OUR_BOSSES: [&str; 1] = ["sunnyevolution:eclipse_warden"];

struct SoulItem;

static RNG: Mutex<u64> = Mutex::new(0x50E1_D0C5_0A11_0001);

fn random() -> f64 {
    let mut s = RNG.lock().unwrap_or_else(|e| e.into_inner());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
    let mut r = Rng(*s ^ now.rotate_left(17));
    let v = r.f64();
    *s = r.0;
    v
}

pub(crate) fn register(r: &mut dyn Registrar) {
    let k = r.item_key(BOTTLED_SOUL);
    r.item_part(k, SoulItem);
}

/// The soul's mob when none (or an unknown one) is stored.
pub(crate) const DEFAULT_SOUL: &str = "minecraft:pig";

/// The entity type id a bottled soul's data names, as stored (None when it stores none).
fn stored_id(c: &Compound) -> Option<String> {
    let id = get_s(c, "entity");
    (!id.is_empty()).then_some(id)
}

/// The entity type a bottled soul holds: the stored id, or a pig.
pub(crate) fn soul_of(stack: &ItemStack) -> String {
    stored_id(&custom_data(stack)).unwrap_or_else(|| DEFAULT_SOUL.to_owned())
}

/// The soul's saved mob data, if it has any.
pub(crate) fn soul_data_of(stack: &ItemStack) -> Option<Compound> {
    match custom_data(stack).get(&j("entity_data")) {
        Some(Tag::Compound(c)) if !c.is_empty() => Some(c.clone()),
        _ => None,
    }
}

/// Whether `id` is a registered entity type (an unknown id shows and spawns as a pig).
pub(crate) fn known_entity(host: &dyn Host, id: &str) -> bool {
    host.registry_entry("minecraft:entity_type", id).is_some()
}

/// The entity type a soul really spawns: its id when the game knows it, else a pig.
pub(crate) fn soul_kind(host: &dyn Host, stack: &ItemStack) -> String {
    let id = soul_of(stack);
    if known_entity(host, &id) { id } else { DEFAULT_SOUL.to_owned() }
}

/// A bottled soul of `kind`, with saved mob data when given.
pub(crate) fn make_soul(host: &dyn Host, kind: &str, data: Option<Compound>) -> Option<ItemStack> {
    let mut s = stack_of(host, BOTTLED_SOUL, 1)?;
    let mut c = custom_data(&s);
    set_s(&mut c, "entity", kind);
    if let Some(d) = data {
        set_c(&mut c, "entity_data", d);
    }
    set_custom_data(&mut s, c);
    Some(s)
}

/// The translation key of an entity type's name (`minecraft:zombie` -> `entity.minecraft.zombie`).
fn entity_name_key(kind: &str) -> String {
    match kind.split_once(':') {
        Some((ns, path)) => format!("entity.{ns}.{}", path.replace('/', ".")),
        None => format!("entity.minecraft.{kind}"),
    }
}

/// Sneak + use on a block: the stored mob appears in the block space on the clicked face, facing the player's yaw
/// (pitch 0); spawn-egg set-up without saved data, the saved data with it. One soul is used (none in creative).
fn release(host: &mut dyn ServerHost, event: &UseOnEvent<'_>) -> Option<InteractionResult> {
    let pl = host.player(event.player)?;
    if !sneaking(&*host, pl) {
        return None;
    }
    let level = pl.level(&*host)?;
    let yaw = pl.entity().rotation(&*host).map_or(0.0, |r| r[0]);
    let at = [
        (event.pos[0] + event.face[0]) as f64 + 0.5,
        (event.pos[1] + event.face[1]) as f64 + 0.5,
        (event.pos[2] + event.face[2]) as f64 + 0.5,
    ];
    let kind = soul_kind(&*host, event.stack);
    let spawned = match soul_data_of(event.stack) {
        Some(data) => level.summon(host, &kind, at, data).ok().flatten(),
        None => {
            let mut spawn = EntitySpawn::new(SpawnBody::Living { reason: SpawnReason::SpawnItemUse });
            spawn.rotation = Some([yaw, 0.0]);
            level.spawn_entity(host, &kind, at, &spawn)
        }
    };
    let Some(mob) = spawned else { return Some(InteractionResult::SuccessServer) };
    let _ = mob.set_rotation(host, yaw, 0.0);
    if !pl.is_creative(&*host).unwrap_or(false) {
        let place = ItemPlace::PlayerHand { player: event.player, hand: event.hand };
        let res = ItemResource::of(event.stack);
        let _ = host.transaction(|host, tx| if place.extract(host, tx, &res, 1) == Ok(1) { Ok(()) } else { Err(()) });
    }
    Some(InteractionResult::SuccessServer)
}

/// The level of enchantment `id` on a stack (`minecraft:enchantments`, with or without the `levels` wrapper).
pub(crate) fn enchantment_level(stack: &ItemStack, id: &str) -> u32 {
    let Some(c) = stack.components() else { return 0 };
    let level = |t: Option<&Tag>| match t {
        Some(Tag::Int(v)) => (*v).max(0) as u32,
        Some(Tag::Short(v)) => (*v).max(0) as u32,
        Some(Tag::Byte(v)) => (*v).max(0) as u32,
        _ => 0,
    };
    match c.as_nbt().get(&j("minecraft:enchantments")) {
        Some(Tag::Compound(e)) => match e.get(&j("levels")) {
            Some(Tag::Compound(l)) => level(l.get(&j(id))),
            _ => level(e.get(&j(id))),
        },
        _ => 0,
    }
}

/// The reaper level of a held stack (sword, axe, bow = tier; staff = tier + 1; anything else 0).
fn item_reaper(host: &dyn Host, stack: &ItemStack) -> u8 {
    our_path(host, stack).and_then(|p| super::items::host_of(&p)).map_or(0, |(h, t)| reaper_level(h, t))
}

/// The killing blow: the player's own melee hit or an arrow they shot.
fn blow_of(source: &HurtSource<'_>, killer: i32) -> Blow {
    if source.causing != killer {
        return Blow::Other;
    }
    if matches!(source.direct_type, Some("minecraft:arrow" | "minecraft:spectral_arrow")) {
        return Blow::Arrow;
    }
    if source.damage_type == "minecraft:player_attack" && (source.direct == killer || source.direct == 0) {
        return Blow::Melee;
    }
    Blow::Other
}

/// Land and water animals, by their type's spawn category.
fn is_animal(c: Option<MobCategory>) -> bool {
    matches!(c, Some(MobCategory::Creature | MobCategory::Axolotls | MobCategory::UndergroundWaterCreature
        | MobCategory::WaterCreature | MobCategory::WaterAmbient))
}

fn is_boss(host: &dyn Host, entity: Option<EntityRef>, kind: &str) -> bool {
    if OUR_BOSSES.contains(&kind) {
        return true;
    }
    let Some(k) = entity.and_then(|e| e.kind(host)) else { return false };
    matches!(host.tags().entity_types(mod_api::tags::c::entity_types::BOSSES), TagMembers::Members(m) if m.contains(&k))
}

/// `living_drops`: maybe add a soul to the dying mob's drops (before the killer's junk filter sees them).
pub(crate) fn living_drops(host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) {
    let Some(uuid) = event.player else { return };
    let Some(pl) = host.player(uuid) else { return };
    let killer = pl.entity().id() as i32;
    let blow = blow_of(event.source, killer);
    if blow == Blow::Other {
        return;
    }
    let cfg = &config().souls;
    let entity = host.entity(event.entity);
    let victim = Victim { kind: event.kind, is_player: event.kind == "minecraft:player", is_boss: is_boss(&*host, entity, event.kind) };
    if !rules::may_drop(&victim, cfg) {
        return;
    }
    let weapon = main_hand(&*host, pl);
    let m = weapon.as_ref().map_or(0, |w| rules::modifier(item_reaper(&*host, w), enchantment_level(w, REAPER)));
    let animal = is_animal(entity.and_then(|e| e.classification(&*host)));
    if !rules::drops_soul(blow, &victim, animal, m, random(), cfg) {
        return;
    }
    let Some(soul) = make_soul(&*host, event.kind, None) else { return };
    let at = entity.and_then(|e| e.position(&*host)).or_else(|| event.drops.first().map(|d| d.position)).or(event.source.position);
    let Some(at) = at else { return };
    let velocity = [random() * 0.2 - 0.1, 0.2, random() * 0.2 - 0.1];
    event.drops.push(ItemDrop::new(soul, [at[0], at[1] + 0.5, at[2]], velocity, 10));
}

#[mod_api::sunrise_part]
impl ItemPart for SoulItem {
    /// "<mob> Soul" (11), from the stored id (a pig when none is stored).
    fn item_name(&self, _context: &dyn LoopContext, event: &mut ItemNameEvent<'_>) {
        let id = match event.stack.get(&RawComponent("minecraft:custom_data".into())) {
            Some(Tag::Compound(c)) => stored_id(&c),
            _ => None,
        }
        .unwrap_or_else(|| DEFAULT_SOUL.to_owned());
        *event.name = Some(Text::translate("item.sunnyevolution.bottled_soul.named", vec![Text::translate(&entity_name_key(&id), Vec::new())]));
    }

    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(h) => release(h, event),
            HostSide::Client(h) => h.local_player().filter(|p| sneaking(&*h, *p)).map(|_| InteractionResult::Success),
        }
    }

    /// How to release it; the stored id with advanced tooltips (an unknown id says it shows as a pig).
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let _ = event.lines.push((tr("tooltip.sunnyevolution.bottled_soul.release"), 0xAAAAAA));
        let id = soul_of(event.stack);
        if !known_entity(host, &id) {
            let _ = event.lines.push((tr("tooltip.sunnyevolution.bottled_soul.unknown"), 0xFF5555));
        }
        if event.context.advanced {
            let _ = event.lines.push((Text::literal(id), 0x555555));
        }
    }
}
