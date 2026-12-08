//! `SpawnerStats` and `ApothSpawnerTile`'s saved state. The six vanilla stats are the vanilla spawner's own fields
//! (read and written through its block entity data); the ten of Apothic's own, `modified`, the instability countdown
//! and the captured spawn data are an attachment on the spawner's block entity (`apothic_spawners:spawner`), saved
//! with it.
//!
//! One thing differs in where a value lives: Java's spawner answers `isActivated` itself, and vanilla's spawner here
//! only knows `RequiredPlayerRange`. So the player's range is kept in the attachment (`range`) and the vanilla field
//! holds what activation needs: -1 (any distance) for Ignore Players, 0 (never) while Redstone Control has no signal
//! or the spawner is unstable, else the range itself. `sync_range` keeps it so.

use crate::java;
use mod_api::*;

pub(crate) const SPAWNER: &str = "minecraft:spawner";

/// The ten custom stats in `SpawnerStats` order, booleans first after Initial Health.
pub(crate) const FLAGS: [&str; 8] =
    ["ignore_players", "ignore_conditions", "redstone_control", "ignore_light", "no_ai", "silent", "youthful", "burning"];

/// The vanilla stats in `SpawnerStats` order, with their block entity field.
pub(crate) const VANILLA: [(&str, &str); 6] = [
    ("min_delay", "MinSpawnDelay"),
    ("max_delay", "MaxSpawnDelay"),
    ("spawn_count", "SpawnCount"),
    ("max_nearby_entities", "MaxNearbyEntities"),
    ("req_player_range", "RequiredPlayerRange"),
    ("spawn_range", "SpawnRange"),
];

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Stats {
    pub initial_health: f32,
    /// FLAGS' values, in that order.
    pub flags: [bool; 8],
    pub echoing: i32,
    /// `requiredPlayerRange` as Java's spawner holds it (see the module's note).
    pub range: i32,
    /// What `sync_range` last wrote into the vanilla field.
    pub applied: i32,
    pub modified: bool,
    pub unstable: i32,
    pub captured: Option<Compound>,
}

impl Default for Stats {
    fn default() -> Self {
        Stats { initial_health: 1.0, flags: [false; 8], echoing: 0, range: 16, applied: 16, modified: false, unstable: -1, captured: None }
    }
}

impl Stats {
    pub fn flag(&self, name: &str) -> bool {
        FLAGS.iter().position(|f| *f == name).is_some_and(|i| self.flags[i])
    }
    pub fn flag_mut(&mut self, name: &str) -> Option<&mut bool> {
        FLAGS.iter().position(|f| *f == name).map(|i| &mut self.flags[i])
    }

    /// Fresh stats for a spawner whose vanilla range is `range`.
    pub fn for_range(range: i32) -> Stats {
        let range = if range < 0 { 16 } else { range };
        Stats { range, applied: range, ..Stats::default() }
    }

    /// `isActivated` as the vanilla field: -1 any player distance, 0 never, else the range. With `spawner_active`
    /// (`sunrise_next`) the field keeps the real range and [`Stats::active`] answers instead.
    #[cfg(sunrise_next)]
    pub fn activation(&self, _powered: bool) -> i32 {
        self.range
    }

    /// `isActivated` as the vanilla field: -1 any player distance, 0 never, else the range.
    #[cfg(not(sunrise_next))]
    pub fn activation(&self, powered: bool) -> i32 {
        if self.unstable >= 0 || (self.flag("redstone_control") && !powered) {
            0
        } else if self.flag("ignore_players") {
            -1
        } else {
            self.range
        }
    }

    /// `ApothSpawnerLogic.isNearPlayer` (`SpawnerLogicExt`): an unstable spawner, or one under Redstone Control
    /// without a signal, is idle; Ignore Players makes it active with no one near; else vanilla's `near`.
    #[cfg_attr(not(sunrise_next), allow(dead_code))]
    pub fn active(&self, near: bool, powered: bool) -> bool {
        if self.unstable >= 0 || (self.flag("redstone_control") && !powered) {
            false
        } else if self.flag("ignore_players") {
            true
        } else {
            near
        }
    }

    /// `ApothSpawnerTile.saveAdditional`'s part: `stats` keyed by stat id (only the custom stats), `modified`,
    /// `unstable_ticks` when unstable, `captured_spawn_data`. Plus this port's `range` and `applied`.
    pub fn to_nbt(&self) -> Compound {
        let mut stats = Compound::new();
        if self.initial_health != 1.0 {
            stats.insert(java("apothic_spawners:initial_health"), Tag::Float(self.initial_health.to_bits()));
        }
        for (i, f) in FLAGS.iter().enumerate() {
            if self.flags[i] {
                stats.insert(java(&format!("apothic_spawners:{f}")), Tag::Byte(1));
            }
        }
        if self.echoing != 0 {
            stats.insert(java("apothic_spawners:echoing"), Tag::Int(self.echoing));
        }
        let mut c = Compound::new();
        c.insert(java("stats"), Tag::Compound(stats));
        c.insert(java("modified"), Tag::Byte(i8::from(self.modified)));
        if self.unstable > -1 {
            c.insert(java("unstable_ticks"), Tag::Int(self.unstable));
        }
        if let Some(d) = &self.captured {
            c.insert(java("captured_spawn_data"), Tag::Compound(d.clone()));
        }
        c.insert(java("hz_range"), Tag::Int(self.range));
        c.insert(java("hz_applied"), Tag::Int(self.applied));
        c
    }

    /// The reverse; `range` falls back to the vanilla field's value (an item from the Java mod has no `hz_range`).
    pub fn from_nbt(c: &Compound, vanilla_range: Option<i32>) -> Stats {
        let mut s = Stats::for_range(vanilla_range.unwrap_or(16));
        if let Some(Tag::Compound(stats)) = c.get(&java("stats")) {
            if let Some(v) = number(stats.get(&java("apothic_spawners:initial_health"))) {
                s.initial_health = (v as f32).clamp(-1.0, 1.0);
            }
            for (i, f) in FLAGS.iter().enumerate() {
                s.flags[i] = number(stats.get(&java(&format!("apothic_spawners:{f}")))).is_some_and(|v| v != 0.0);
            }
            s.echoing = number(stats.get(&java("apothic_spawners:echoing"))).map_or(0, |v| v as i32);
        }
        s.modified = number(c.get(&java("modified"))).is_some_and(|v| v != 0.0);
        s.unstable = number(c.get(&java("unstable_ticks"))).map_or(-1, |v| v as i32);
        if let Some(Tag::Compound(d)) = c.get(&java("captured_spawn_data")) {
            s.captured = Some(d.clone());
        }
        if let Some(r) = number(c.get(&java("hz_range"))) {
            s.range = r as i32;
        }
        s.applied = number(c.get(&java("hz_applied"))).map_or(s.range, |v| v as i32);
        s
    }
}

pub(crate) fn number(t: Option<&Tag>) -> Option<f64> {
    Some(match t? {
        Tag::Byte(v) => f64::from(*v),
        Tag::Short(v) => f64::from(*v),
        Tag::Int(v) => f64::from(*v),
        Tag::Long(v) => *v as f64,
        Tag::Float(v) => f64::from(f32::from_bits(*v)),
        Tag::Double(v) => f64::from_bits(*v),
        _ => return None,
    })
}

/// The spawner's attachment: saved with its block entity, never sent to clients (the server answers what they ask).
pub(crate) static STATS: crate::att::Att<Stats> = crate::att::Att::new(|| {
    AttachmentDescriptor::new("apothic_spawners:spawner", Stats::default)
        .serialize(AttachmentCodec { encode: |s| Ok(s.to_nbt()), decode: |c| Ok(Stats::from_nbt(c, None)) })
});

pub(crate) fn holder(pos: [i32; 3]) -> Holder {
    Holder::BlockEntity(pos)
}

/// The spawner's stats in the level in place, if it has any.
pub(crate) fn get(host: &mut dyn ServerHost, pos: [i32; 3]) -> Option<Stats> {
    STATS.get_existing(host, holder(pos))
}

pub(crate) fn set(host: &mut dyn ServerHost, dim: &str, pos: [i32; 3], stats: Option<Stats>) {
    mirror(|m| match &stats {
        Some(s) => {
            m.insert((dim.to_owned(), pos), s.clone());
        }
        None => {
            m.remove(&(dim.to_owned(), pos));
        }
    });
    match stats {
        Some(s) => {
            STATS.set(host, holder(pos), s);
        }
        None => STATS.remove(host, holder(pos)),
    }
}

/// A copy of every loaded spawner's stats by dimension and position. The spawn hooks run inside the spawner's own
/// tick, while its block entity (and so its attachment) is out of the level; they read this copy. It follows every
/// write here and is rebuilt from the attachments by the level tick (`refresh`).
fn mirror<T>(f: impl FnOnce(&mut std::collections::HashMap<(String, [i32; 3]), Stats>) -> T) -> T {
    static MIRROR: std::sync::Mutex<Option<std::collections::HashMap<(String, [i32; 3]), Stats>>> = std::sync::Mutex::new(None);
    let mut g = MIRROR.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Default::default))
}

/// One spawner's stats as the spawn hooks see them.
pub(crate) fn read(dim: &str, pos: [i32; 3]) -> Option<Stats> {
    mirror(|m| m.get(&(dim.to_owned(), pos)).cloned())
}

/// The spawner with stats in `dim` nearest to `at` whose spawn box can hold it: within 32 blocks across and one
/// block up or down (`BaseSpawner.serverTick` picks `y + random(3) - 1`, x and z within the spawn range).
pub(crate) fn near(dim: &str, at: [i32; 3]) -> Option<Stats> {
    mirror(|m| {
        m.iter()
            .filter(|((d, p), _)| d == dim && (p[1] - at[1]).abs() <= 1 && (p[0] - at[0]).abs() <= 32 && (p[2] - at[2]).abs() <= 32)
            .min_by_key(|((_, p), _)| (p[0] - at[0]).pow(2) + (p[2] - at[2]).pow(2))
            .map(|(_, s)| s.clone())
    })
}

/// The level tick: the copy of this level's spawners, from their attachments (an attachment query: only spawners
/// with stats). Rows are cloned only when new or changed.
pub(crate) fn refresh(host: &dyn Host, dim: &str) {
    let mut seen = Vec::new();
    for_each(host, |be, value| {
        let Some(pos) = be.position(host) else { return };
        seen.push(pos);
        mirror(|m| {
            let key = (dim.to_owned(), pos);
            if m.get(&key) != Some(value) {
                m.insert(key, value.clone());
            }
        });
    });
    mirror(|m| m.retain(|(d, p), _| d != dim || seen.contains(p)));
}

/// Each block entity of this level with stats (an attachment query), with its stats lent for the call. A row that
/// fails to read is skipped; a refusal of the whole cursor ends the walk.
pub(crate) fn for_each(host: &dyn Host, mut f: impl FnMut(BlockEntityRef, &Stats)) {
    let Some(key) = STATS.key() else { return };
    let Ok(query) = host.query(key) else { return };
    let Ok(scope) = host.attachment_read_scope() else { return };
    let mut rows = query.iter();
    loop {
        let row = match rows.try_next() {
            Ok(Some(row)) => row,
            Ok(None) => break,
            Err(AttachmentRowError::Value(_)) => continue,
            Err(_) => break,
        };
        let AttachmentHolder::BlockEntity(be) = row.holder else { continue };
        let _ = row.with_value(scope, |value| f(be, value));
    }
}

/// Forget everything (a world closes).
pub(crate) fn clear() {
    mirror(|m| m.clear());
}

// ---- The vanilla spawner's fields.

pub(crate) fn spawner_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<BlockEntityRef> {
    // (The block entity type is `minecraft:mob_spawner`; the block names it.)
    if level.block(host, pos)?.id(host) != Some(SPAWNER) {
        return None;
    }
    host.block_entity(level, pos)
}

pub(crate) fn field(data: &Compound, key: &str) -> Option<i32> {
    number(data.get(&java(key))).map(|v| v as i32)
}

/// Writes the vanilla fields (shorts, as `BaseSpawner.save` writes them).
pub(crate) fn write_fields(host: &mut dyn ServerHost, be: BlockEntityRef, fields: &[(&str, i32)]) {
    let mut c = Compound::new();
    for (k, v) in fields {
        c.insert(java(k), Tag::Short((*v).clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16));
    }
    let _ = be.merge_data(host, c);
}

/// Puts the activation the stats call for into the vanilla `RequiredPlayerRange`, when it isn't there already.
/// True when it wrote (the stats' `applied` changed: save them).
pub(crate) fn sync_range(host: &mut dyn ServerHost, level: LevelRef, be: BlockEntityRef, pos: [i32; 3], stats: &mut Stats) -> bool {
    let powered = level.has_neighbor_signal(host, pos);
    let want = stats.activation(powered);
    if want == stats.applied {
        return false;
    }
    write_fields(host, be, &[("RequiredPlayerRange", want)]);
    stats.applied = want;
    true
}

/// The entity id the spawner spawns next (`SpawnData.entity.id`).
pub(crate) fn next_kind(data: &Compound) -> Option<String> {
    let Some(Tag::Compound(sd)) = data.get(&java("SpawnData")) else { return None };
    let Some(Tag::Compound(e)) = sd.get(&java("entity")) else { return None };
    match e.get(&java("id")) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stats_round_trip_through_nbt() {
        let mut s = Stats::default();
        s.flags[1] = true;
        s.flags[4] = true;
        s.echoing = 2;
        s.initial_health = 0.5;
        s.range = 32;
        s.modified = true;
        let back = Stats::from_nbt(&s.to_nbt(), None);
        assert_eq!((back.flags, back.echoing, back.initial_health, back.modified), (s.flags, s.echoing, s.initial_health, s.modified));
    }

    #[test]
    fn activation_follows_the_flags() {
        let mut s = Stats::default();
        assert!(s.active(true, false) && !s.active(false, false), "vanilla's answer without flags");
        *s.flag_mut("ignore_players").unwrap() = true;
        assert!(s.active(false, false), "Ignore Players is active with no one near");
        *s.flag_mut("redstone_control").unwrap() = true;
        assert!(!s.active(true, false) && s.active(false, true), "Redstone Control idles without a signal");
        s.unstable = 5;
        assert!(!s.active(true, true), "an unstable spawner is idle");
    }

    #[test]
    fn placement_finds_the_nearest_spawner_whose_box_holds_the_spot() {
        clear();
        let mut a = Stats::default();
        a.flags[1] = true;
        let b = Stats::default();
        mirror(|m| {
            m.insert(("test:dim".into(), [0, 64, 0]), a.clone());
            m.insert(("test:dim".into(), [40, 64, 0]), b.clone());
        });
        assert_eq!(near("test:dim", [3, 65, 2]).map(|s| s.flag("ignore_conditions")), Some(true));
        assert_eq!(near("test:dim", [37, 63, 0]).map(|s| s.flag("ignore_conditions")), Some(false));
        assert!(near("test:dim", [3, 67, 2]).is_none(), "two blocks up is outside every spawn box");
        assert!(near("other:dim", [3, 65, 2]).is_none());
        clear();
    }
}
