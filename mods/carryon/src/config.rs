//! Carry On's options (`CarryConfig.Common`): the numbers and switches are mod settings, the
//! lists (what may be picked up, what may carry a stack, which placement properties are
//! recomputed) are text files in `config/carryon/`, written with the original's defaults when
//! missing. A list line is an id, an id with `*` for any run of characters, or a `#tag`; a line
//! starting with `;` is a comment.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, RwLock};

use mod_api::{Host, MobCategory, Registrar, ServerHost, SettingKey, SettingSpec, SettingValue};

pub const MOD_ID: &str = "carryon";

/// The settings, with the original's defaults, as `CarryConfig.Common.Settings`.
pub struct Settings {
    pub max_distance: f64,
    pub scale_distance: bool,
    pub max_entity_width: f64,
    pub max_entity_height: f64,
    pub relative_player_scale: bool,
    pub block_slowness: f64,
    pub entity_slowness: f64,
    pub max_stack: usize,
    pub heavy_tiles: bool,
    pub pickup_all_blocks: bool,
    pub pickup_block_entities: bool,
    pub pickup_animals: Animals,
    pub pickup_other_mobs: bool,
    pub slowness_in_creative: bool,
    pub pickup_hostile: bool,
    pub heavy_entities: bool,
    pub allow_babies: bool,
    pub whitelist_blocks: bool,
    pub whitelist_entities: bool,
    pub whitelist_stacking: bool,
    pub hit_while_carrying: bool,
    pub drop_when_hit: bool,
    pub stackable_entities: bool,
    pub size_matters_stacking: bool,
    pub pickup_unbreakable: bool,
    pub use_scripts: bool,
}

/// The setting keys, in the order [`SPECS`] lists them.
pub mod key {
    pub const MAX_DISTANCE: &str = "max_distance";
    pub const SCALE_DISTANCE: &str = "scale_distance";
    pub const MAX_ENTITY_WIDTH: &str = "max_entity_width";
    pub const MAX_ENTITY_HEIGHT: &str = "max_entity_height";
    pub const RELATIVE_SCALE: &str = "relative_player_scale";
    pub const BLOCK_SLOWNESS: &str = "block_slowness_multiplier";
    pub const ENTITY_SLOWNESS: &str = "entity_slowness_multiplier";
    pub const MAX_STACK: &str = "max_entity_stack_limit";
    pub const HEAVY_TILES: &str = "heavy_tiles";
    pub const PICKUP_ALL: &str = "pickup_all_blocks";
    pub const PICKUP_BLOCK_ENTITIES: &str = "pickup_block_entities";
    pub const PICKUP_ANIMALS: &str = "pickup_animals";
    pub const PICKUP_OTHER_MOBS: &str = "pickup_other_mobs";
    pub const SLOWNESS_CREATIVE: &str = "slowness_in_creative";
    pub const PICKUP_HOSTILE: &str = "pickup_hostile_mobs";
    pub const HEAVY_ENTITIES: &str = "heavy_entities";
    pub const ALLOW_BABIES: &str = "allow_babies";
    pub const WHITELIST_BLOCKS: &str = "use_whitelist_blocks";
    pub const WHITELIST_ENTITIES: &str = "use_whitelist_entities";
    pub const WHITELIST_STACKING: &str = "use_whitelist_stacking";
    pub const HIT_WHILE_CARRYING: &str = "hit_while_carrying";
    pub const DROP_WHEN_HIT: &str = "drop_carried_when_hit";
    pub const STACKABLE: &str = "stackable_entities";
    pub const SIZE_MATTERS: &str = "entity_size_matters_stacking";
    pub const PICKUP_UNBREAKABLE: &str = "pickup_unbreakable_blocks";
    pub const FACE_PLAYER: &str = "face_player";
    pub const USE_SCRIPTS: &str = "use_scripts";
}

/// One setting's kind and default.
pub enum Kind {
    Toggle(bool),
    /// Options (translation keys) and the default's index.
    Choice(&'static [&'static str], usize),
    /// Minimum, maximum, step, default.
    Range(f64, f64, f64, f64),
}

/// Which animals can be picked up, in the order the setting stores them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Animals {
    All,
    TamedOnly,
    None,
}

const ANIMALS: [Animals; 3] = [Animals::All, Animals::TamedOnly, Animals::None];
const ANIMAL_OPTIONS: [&str; 3] = [
    "carryon.config.pickup_animals.all",
    "carryon.config.pickup_animals.tamed_only",
    "carryon.config.pickup_animals.none",
];

/// Every setting, as `CarryConfig`'s `Settings` and `Client` categories declare them.
pub const SPECS: &[(&str, Kind)] = &[
    (key::PICKUP_BLOCK_ENTITIES, Kind::Toggle(true)),
    (key::PICKUP_ALL, Kind::Toggle(false)),
    (key::PICKUP_ANIMALS, Kind::Choice(&ANIMAL_OPTIONS, 0)),
    (key::PICKUP_HOSTILE, Kind::Toggle(false)),
    (key::PICKUP_OTHER_MOBS, Kind::Toggle(true)),
    (key::MAX_DISTANCE, Kind::Range(0.0, 16.0, 0.1, 2.5)),
    (key::SCALE_DISTANCE, Kind::Toggle(true)),
    (key::MAX_ENTITY_WIDTH, Kind::Range(0.0, 10.0, 0.1, 1.5)),
    (key::MAX_ENTITY_HEIGHT, Kind::Range(0.0, 10.0, 0.1, 2.5)),
    (key::RELATIVE_SCALE, Kind::Toggle(true)),
    (key::BLOCK_SLOWNESS, Kind::Range(0.0, 10.0, 0.1, 1.0)),
    (key::ENTITY_SLOWNESS, Kind::Range(0.0, 10.0, 0.1, 1.0)),
    (key::MAX_STACK, Kind::Range(1.0, 64.0, 1.0, 10.0)),
    (key::HEAVY_TILES, Kind::Toggle(true)),
    (key::SLOWNESS_CREATIVE, Kind::Toggle(true)),
    (key::HEAVY_ENTITIES, Kind::Toggle(true)),
    (key::ALLOW_BABIES, Kind::Toggle(false)),
    (key::WHITELIST_BLOCKS, Kind::Toggle(false)),
    (key::WHITELIST_ENTITIES, Kind::Toggle(false)),
    (key::WHITELIST_STACKING, Kind::Toggle(false)),
    (key::HIT_WHILE_CARRYING, Kind::Toggle(false)),
    (key::DROP_WHEN_HIT, Kind::Toggle(false)),
    (key::STACKABLE, Kind::Toggle(true)),
    (key::SIZE_MATTERS, Kind::Toggle(true)),
    (key::PICKUP_UNBREAKABLE, Kind::Toggle(false)),
    (key::FACE_PLAYER, Kind::Toggle(true)),
    (key::USE_SCRIPTS, Kind::Toggle(false)),
];

/// The keys `register_settings` was issued, by setting name.
static KEYS: RwLock<Option<HashMap<&'static str, SettingKey>>> = RwLock::new(None);

/// The settings on the mod's page under the "What can be picked up" heading.
const PICKUP_CATEGORY: &[&str] = &[
    key::PICKUP_BLOCK_ENTITIES,
    key::PICKUP_ALL,
    key::PICKUP_ANIMALS,
    key::PICKUP_HOSTILE,
    key::PICKUP_OTHER_MOBS,
];

fn spec(name: &str, kind: &Kind) -> SettingSpec {
    let label = format!("carryon.config.{name}");
    match kind {
        Kind::Toggle(default) => SettingSpec::toggle(name, &label, *default),
        Kind::Choice(options, default) => {
            SettingSpec::choice(name, &label, options.iter().copied(), *default)
        }
        Kind::Range(min, max, step, default) => {
            SettingSpec::range(name, &label, *min, *max, *step, *default)
        }
    }
}

/// Registers every setting of [`SPECS`] and keeps the issued keys for the reads below.
pub fn register_settings(r: &mut dyn Registrar) {
    let mut keys = HashMap::new();
    for (name, kind) in SPECS {
        match r.register_setting(spec(name, kind)) {
            Ok(key) => {
                keys.insert(*name, key);
            }
            Err(e) => eprintln!("[carryon] setting {name} not registered: {e}"),
        }
    }
    for name in PICKUP_CATEGORY {
        if let Err(e) = r.categorize_setting(name, "carryon.category.pickup") {
            eprintln!("[carryon] setting {name} not grouped: {e}");
        }
    }
    *KEYS.write().unwrap_or_else(|e| e.into_inner()) = Some(keys);
}

fn key_of(name: &str) -> Option<SettingKey> {
    KEYS.read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()?
        .get(name)
        .copied()
}

pub fn flag(host: &dyn Host, key: &str, default: bool) -> bool {
    key_of(key)
        .and_then(|k| host.setting_bool(k).ok())
        .unwrap_or(default)
}

/// Every setting as its file under the instance's settings folder holds it now.
pub fn stored(instance_dir: &Path) -> HashMap<&'static str, SettingValue> {
    let dir = instance_dir
        .join("sunrise-mods")
        .join(".sunrise-mod-data")
        .join(MOD_ID);
    SPECS
        .iter()
        .map(|(name, kind)| {
            let text = std::fs::read_to_string(dir.join(name)).ok();
            (*name, spec(name, kind).read(text.as_deref()))
        })
        .collect()
}

/// `/carryon reload`: the settings and lists as the disk has them, from now on.
pub fn reload(host: &mut dyn ServerHost) -> Result<(), String> {
    for (name, value) in stored(&host.instance_dir()) {
        if let Some(key) = key_of(name) {
            host.set_setting(key, value)
                .map_err(|e| format!("{name}: {e:?}"))?;
        }
    }
    Lists::reload(host.config_dir());
    Ok(())
}

impl Settings {
    pub fn read(host: &dyn Host) -> Self {
        Self::from_values(|name| key_of(name).and_then(|k| host.setting(k).ok()))
    }

    /// The settings `value` answers, with [`SPECS`]' default where it does not.
    pub fn from_values(value: impl Fn(&str) -> Option<SettingValue>) -> Self {
        let default = |name: &str| SPECS.iter().find(|(n, _)| *n == name).map(|(_, k)| k);
        let flag = |name: &str| match value(name) {
            Some(SettingValue::Toggle(on)) => on,
            _ => matches!(default(name), Some(Kind::Toggle(true))),
        };
        let number = |name: &str| match (value(name), default(name)) {
            (Some(SettingValue::Range(v)), _) => v,
            (_, Some(Kind::Range(_, _, _, d))) => *d,
            _ => 0.0,
        };
        let choice = |name: &str| match (value(name), default(name)) {
            (Some(SettingValue::Choice(index)), _) => index,
            (_, Some(Kind::Choice(_, d))) => *d,
            _ => 0,
        };
        Self {
            max_distance: number(key::MAX_DISTANCE),
            scale_distance: flag(key::SCALE_DISTANCE),
            max_entity_width: number(key::MAX_ENTITY_WIDTH),
            max_entity_height: number(key::MAX_ENTITY_HEIGHT),
            relative_player_scale: flag(key::RELATIVE_SCALE),
            block_slowness: number(key::BLOCK_SLOWNESS),
            entity_slowness: number(key::ENTITY_SLOWNESS),
            max_stack: number(key::MAX_STACK).max(1.0) as usize,
            heavy_tiles: flag(key::HEAVY_TILES),
            pickup_all_blocks: flag(key::PICKUP_ALL),
            pickup_block_entities: flag(key::PICKUP_BLOCK_ENTITIES),
            pickup_animals: ANIMALS[choice(key::PICKUP_ANIMALS).min(ANIMALS.len() - 1)],
            pickup_other_mobs: flag(key::PICKUP_OTHER_MOBS),
            slowness_in_creative: flag(key::SLOWNESS_CREATIVE),
            pickup_hostile: flag(key::PICKUP_HOSTILE),
            heavy_entities: flag(key::HEAVY_ENTITIES),
            allow_babies: flag(key::ALLOW_BABIES),
            whitelist_blocks: flag(key::WHITELIST_BLOCKS),
            whitelist_entities: flag(key::WHITELIST_ENTITIES),
            whitelist_stacking: flag(key::WHITELIST_STACKING),
            hit_while_carrying: flag(key::HIT_WHILE_CARRYING),
            drop_when_hit: flag(key::DROP_WHEN_HIT),
            stackable_entities: flag(key::STACKABLE),
            size_matters_stacking: flag(key::SIZE_MATTERS),
            pickup_unbreakable: flag(key::PICKUP_UNBREAKABLE),
            use_scripts: flag(key::USE_SCRIPTS),
        }
    }

    /// Whether the block category is on: block entities and plain blocks switch separately.
    pub fn picks_up_block(&self, has_block_entity: bool) -> bool {
        if has_block_entity {
            self.pickup_block_entities
        } else {
            self.pickup_all_blocks
        }
    }

    /// The whitelist and the switches. A listener's allow skips both, a script only the switches.
    pub fn permits_block(
        &self,
        block: &BlockCase,
        lists: &Lists,
        in_tag: &dyn Fn(&str) -> bool,
    ) -> bool {
        // With the whitelist off, `permitted` is the deny list, so a forced block still answers to it.
        permitted(
            block.name,
            self.whitelist_blocks && !block.forced,
            &lists.allowed_blocks,
            &lists.forbidden_tiles,
            in_tag,
        ) && (block.forced || block.scripted || self.picks_up_block(block.has_block_entity))
    }

    /// Whether an entity may be picked up. `forced` is a listener's or script's allow.
    pub fn picks_up_entity(&self, entity: &EntityCase) -> bool {
        if entity.denied {
            return false;
        }
        if entity.forced || entity.allow_listed {
            return true;
        }
        (!self.whitelist_entities || (self.allow_babies && entity.baby))
            && match entity.category {
                Category::Animal => match self.pickup_animals {
                    Animals::All => true,
                    Animals::TamedOnly => entity.tamed,
                    Animals::None => false,
                },
                // Creative players carry hostile mobs whatever the switch says, as in the original.
                Category::Hostile => self.pickup_hostile || entity.creative,
                Category::Other => self.pickup_other_mobs,
            }
    }
}

/// The category switch an entity answers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Animal,
    Hostile,
    Other,
}

impl Category {
    pub fn of(kind: &str, spawn: Option<MobCategory>) -> Self {
        match spawn {
            Some(MobCategory::Monster) => Self::Hostile,
            // A trader spawns as a creature but is no animal.
            _ if kind == "minecraft:wandering_trader" => Self::Other,
            Some(MobCategory::Misc) | None => Self::Other,
            Some(_) => Self::Animal,
        }
    }
}

/// What is known about the entity a player wants to pick up.
#[derive(Clone, Copy, Debug)]
pub struct EntityCase {
    pub category: Category,
    /// Named by `forbidden_entities.txt`.
    pub denied: bool,
    /// Named by `allowed_entities.txt`.
    pub allow_listed: bool,
    pub forced: bool,
    pub baby: bool,
    /// Owned the vanilla way: it has an `Owner`, or is a `Tame` mount.
    pub tamed: bool,
    pub creative: bool,
}

/// What is known about the block a player wants to pick up.
#[derive(Clone, Copy, Debug)]
pub struct BlockCase<'a> {
    pub name: &'a str,
    pub has_block_entity: bool,
    /// A listener's allow.
    pub forced: bool,
    /// A pickup script that skips checks.
    pub scripted: bool,
}

/// The lists, as the config files held them when last read.
pub struct Lists {
    pub forbidden_tiles: Vec<String>,
    pub forbidden_entities: Vec<String>,
    pub forbidden_stacking: Vec<String>,
    pub allowed_blocks: Vec<String>,
    pub allowed_entities: Vec<String>,
    pub allowed_stacking: Vec<String>,
    /// `modid:block` and the properties of it a placement recomputes.
    pub placement_exceptions: Vec<(String, Vec<String>)>,
}

/// The original's default `placementStateExceptions`.
const DEFAULT_EXCEPTIONS: &[&str] = &[
    "minecraft:chest[type]",
    "minecraft:stone_button[face]",
    "minecraft:vine[north,east,south,west,up]",
    "minecraft:creeper_head[rotation]",
    "minecraft:glow_lichen[north,east,south,west,up,down]",
    "minecraft:oak_sign[rotation]",
    "minecraft:oak_trapdoor[half]",
];

/// The lines of a list file: trimmed, with blanks and `;` comments left out.
pub fn parse_list(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(';'))
        .map(str::to_owned)
        .collect()
}

/// `modid:block[a,b]` as the block and its properties.
pub fn parse_exception(line: &str) -> Option<(String, Vec<String>)> {
    let (name, rest) = line.split_once('[')?;
    let props = rest.split_once(']')?.0;
    Some((
        name.to_owned(),
        props
            .split(',')
            .map(|p| p.trim().to_owned())
            .filter(|p| !p.is_empty())
            .collect(),
    ))
}

/// Reads `config/carryon/<file>`; a missing file is written with `defaults` first.
fn load(config_dir: &Path, file: &str, defaults: &[&str], help: &str) -> Vec<String> {
    let path = config_dir.join(MOD_ID).join(file);
    match std::fs::read(&path) {
        Ok(bytes) => parse_list(&String::from_utf8_lossy(&bytes)),
        Err(_) => {
            let mut text = format!(
                "; {help}\n; One entry per line: an id, an id with * for any run of characters, or a #tag.\n"
            );
            for d in defaults {
                text.push_str(d);
                text.push('\n');
            }
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&path, text.as_bytes());
            defaults.iter().map(|s| (*s).to_owned()).collect()
        }
    }
}

static LISTS: RwLock<Option<Arc<Lists>>> = RwLock::new(None);

impl Lists {
    /// The lists, read on first use and again by `/carryon reload`.
    pub fn get(host: &dyn Host) -> Arc<Lists> {
        let held = LISTS.read().unwrap_or_else(|e| e.into_inner()).clone();
        held.unwrap_or_else(|| Self::reload(host.config_dir()))
    }

    pub fn reload(config_dir: &Path) -> Arc<Lists> {
        let fresh = Arc::new(Self::read(config_dir));
        *LISTS.write().unwrap_or_else(|e| e.into_inner()) = Some(fresh.clone());
        fresh
    }

    fn read(dir: &Path) -> Lists {
        let exceptions = load(
            dir,
            "placement_state_exceptions.txt",
            DEFAULT_EXCEPTIONS,
            "Properties a placed block recomputes instead of keeping, as modid:block[property,property].",
        );
        Lists {
            forbidden_tiles: load(
                dir,
                "forbidden_blocks.txt",
                crate::FORBIDDEN_TILES,
                "Blocks that can't be picked up.",
            ),
            forbidden_entities: load(
                dir,
                "forbidden_entities.txt",
                crate::FORBIDDEN_ENTITIES,
                "Entities that can never be picked up, whatever else allows them.",
            ),
            forbidden_stacking: load(
                dir,
                "forbidden_stacking.txt",
                crate::FORBIDDEN_STACKING,
                "Entities that can't have others stacked on them.",
            ),
            allowed_blocks: load(
                dir,
                "allowed_blocks.txt",
                &[],
                "Blocks that can be picked up (use_whitelist_blocks must be on).",
            ),
            allowed_entities: load(
                dir,
                "allowed_entities.txt",
                &[],
                "Entities that can be picked up even when their category is off (the only ones, with use_whitelist_entities).",
            ),
            allowed_stacking: load(
                dir,
                "allowed_stacking.txt",
                &[],
                "Entities that can have others stacked on them (use_whitelist_stacking must be on).",
            ),
            placement_exceptions: exceptions
                .iter()
                .filter_map(|l| parse_exception(l))
                .collect(),
        }
    }

    /// Whether a placed `block` recomputes its `property`.
    pub fn recomputes(&self, block: &str, property: &str) -> bool {
        self.placement_exceptions
            .iter()
            .any(|(name, props)| name == block && props.iter().any(|p| p == property))
    }
}

/// `StringHelper.matchesWildcards`: `*` stands for any run of characters.
pub fn wildcard(name: &str, pattern: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return name == pattern;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !name.starts_with(first)
        || !name[first.len()..].ends_with(last)
        || name.len() < first.len() + last.len()
    {
        return false;
    }
    let mut rest = &name[first.len()..name.len() - last.len()];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(mid) {
            Some(i) => rest = &rest[i + mid.len()..],
            None => return false,
        }
    }
    true
}

/// Whether `name` matches an entry: an id pattern, or a `#tag` that `in_tag` answers.
pub fn listed(name: &str, list: &[String], in_tag: &dyn Fn(&str) -> bool) -> bool {
    list.iter().any(|p| match p.strip_prefix('#') {
        Some(tag) => in_tag(tag),
        None => wildcard(name, p),
    })
}

/// `ListHandler.isPermitted`: with the whitelist on, only what the allowed list names; with it
/// off, whatever the forbidden list does not.
pub fn permitted(
    name: &str,
    whitelist: bool,
    allowed: &[String],
    forbidden: &[String],
    in_tag: &dyn Fn(&str) -> bool,
) -> bool {
    if whitelist {
        listed(name, allowed, in_tag)
    } else {
        !listed(name, forbidden, in_tag)
    }
}

/// `CarryOnCommon.potionLevel` for a carried block of `data_len` characters of data, or a mob
/// of `area` (width times height, relative to the player's scale): the Slowness amplifier, up to
/// IV; with the heavy options off it is 1 before the multiplier.
pub fn slowness_level(block: bool, data_len: usize, area: f64, s: &Settings) -> i32 {
    let (base, multiplier) = if block {
        (
            if s.heavy_tiles {
                (data_len / 500) as i32
            } else {
                1
            },
            s.block_slowness,
        )
    } else {
        (
            if s.heavy_entities { area as i32 } else { 1 },
            s.entity_slowness,
        )
    };
    ((f64::from(base) * multiplier) as i32).min(4)
}

/// `SizeHelper.getPlayerScaleFactor`: sizes are measured against the player's own scale.
pub fn scale_factor(relative: bool, player_scale: f64) -> f64 {
    if relative {
        1.0 / player_scale.max(0.001)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_list_file_skips_blanks_and_comments() {
        assert_eq!(
            parse_list("; note\n\n minecraft:chest \n#c:x\n"),
            v(&["minecraft:chest", "#c:x"])
        );
    }

    #[test]
    fn an_exception_names_its_properties() {
        assert_eq!(
            parse_exception("minecraft:vine[north,east]"),
            Some(("minecraft:vine".to_owned(), v(&["north", "east"])))
        );
        assert_eq!(parse_exception("minecraft:vine"), None);
    }

    #[test]
    fn the_whitelist_flips_the_meaning_of_the_lists() {
        let no_tag = |_: &str| false;
        let allowed = v(&["mymod:*"]);
        let forbidden = v(&["minecraft:bedrock"]);
        assert!(permitted("mymod:box", true, &allowed, &forbidden, &no_tag));
        assert!(!permitted(
            "minecraft:chest",
            true,
            &allowed,
            &forbidden,
            &no_tag
        ));
        assert!(permitted(
            "minecraft:chest",
            false,
            &allowed,
            &forbidden,
            &no_tag
        ));
        assert!(!permitted(
            "minecraft:bedrock",
            false,
            &allowed,
            &forbidden,
            &no_tag
        ));
        assert!(!permitted("x:y", false, &allowed, &v(&["#c:no"]), &|t| t == "c:no"));
    }

    #[test]
    fn wildcards() {
        assert!(wildcard("create:belt", "create:*"));
        assert!(wildcard("a:bcd", "a:*d"));
        assert!(!wildcard("a:bcd", "b:*"));
        assert!(wildcard("x:y", "x:y"));
    }

    fn defaults() -> Settings {
        Settings::from_values(|_| None)
    }

    /// Every category off except `on`.
    fn only(on: &str) -> Settings {
        Settings::from_values(|name| match name {
            key::PICKUP_ANIMALS => Some(SettingValue::Choice(if name == on { 0 } else { 2 })),
            _ => PICKUP_CATEGORY
                .contains(&name)
                .then_some(SettingValue::Toggle(name == on)),
        })
    }

    fn animals(mode: Animals) -> Settings {
        let index = ANIMALS.iter().position(|a| *a == mode).unwrap();
        Settings::from_values(|name| {
            (name == key::PICKUP_ANIMALS).then_some(SettingValue::Choice(index))
        })
    }

    fn entity(category: Category) -> EntityCase {
        EntityCase {
            category,
            denied: false,
            allow_listed: false,
            forced: false,
            baby: false,
            tamed: false,
            creative: false,
        }
    }

    const CATEGORIES: [Category; 3] = [Category::Animal, Category::Hostile, Category::Other];

    #[test]
    fn the_defaults_pick_up_what_they_did_before() {
        let s = defaults();
        assert!(s.picks_up_block(true));
        assert!(!s.picks_up_block(false));
        assert!(s.picks_up_entity(&entity(Category::Animal)));
        assert!(s.picks_up_entity(&entity(Category::Other)));
        assert!(!s.picks_up_entity(&entity(Category::Hostile)));
        assert!(s.picks_up_entity(&EntityCase {
            creative: true,
            ..entity(Category::Hostile)
        }));
    }

    #[test]
    fn the_block_entity_switch_governs_only_block_entities() {
        let s = only(key::PICKUP_BLOCK_ENTITIES);
        assert!(s.picks_up_block(true));
        assert!(!s.picks_up_block(false));
        assert!(!only("").picks_up_block(true));
    }

    #[test]
    fn the_plain_block_switch_governs_only_plain_blocks() {
        let s = only(key::PICKUP_ALL);
        assert!(s.picks_up_block(false));
        assert!(!s.picks_up_block(true));
        assert!(!only("").picks_up_block(false));
    }

    #[test]
    fn each_mob_switch_governs_its_own_category() {
        for (name, category) in [
            (key::PICKUP_ANIMALS, Category::Animal),
            (key::PICKUP_HOSTILE, Category::Hostile),
            (key::PICKUP_OTHER_MOBS, Category::Other),
        ] {
            let s = only(name);
            for other in CATEGORIES {
                assert_eq!(s.picks_up_entity(&entity(other)), other == category);
            }
        }
    }

    #[test]
    fn each_animal_mode_picks_its_animals() {
        let wild = entity(Category::Animal);
        let tamed = EntityCase {
            tamed: true,
            ..wild
        };
        for (mode, wild_ok, tamed_ok) in [
            (Animals::All, true, true),
            (Animals::TamedOnly, false, true),
            (Animals::None, false, false),
        ] {
            let s = animals(mode);
            assert_eq!(s.picks_up_entity(&wild), wild_ok, "{mode:?}");
            assert_eq!(s.picks_up_entity(&tamed), tamed_ok, "{mode:?}");
            assert!(s.picks_up_entity(&EntityCase {
                forced: true,
                ..wild
            }));
        }
        assert_eq!(defaults().pickup_animals, Animals::All);
    }

    #[test]
    fn creative_skips_only_the_hostile_switch() {
        let s = only("");
        for category in CATEGORIES {
            let creative = EntityCase {
                creative: true,
                ..entity(category)
            };
            assert_eq!(s.picks_up_entity(&creative), category == Category::Hostile);
        }
    }

    #[test]
    fn a_listener_or_the_allow_list_overrides_an_off_category() {
        let s = only("");
        for category in CATEGORIES {
            assert!(!s.picks_up_entity(&entity(category)));
            assert!(s.picks_up_entity(&EntityCase {
                forced: true,
                ..entity(category)
            }));
            assert!(s.picks_up_entity(&EntityCase {
                allow_listed: true,
                ..entity(category)
            }));
        }
    }

    #[test]
    fn the_deny_list_beats_everything() {
        let s = Settings::from_values(|name| {
            (name != key::PICKUP_ANIMALS).then_some(SettingValue::Toggle(true))
        });
        for category in CATEGORIES {
            assert!(!s.picks_up_entity(&EntityCase {
                denied: true,
                allow_listed: true,
                forced: true,
                baby: true,
                tamed: true,
                creative: true,
                category,
            }));
        }
    }

    #[test]
    fn the_whitelist_admits_babies_when_allowed() {
        let with = |babies| {
            Settings::from_values(|name| match name {
                key::WHITELIST_ENTITIES => Some(SettingValue::Toggle(true)),
                key::ALLOW_BABIES => Some(SettingValue::Toggle(babies)),
                _ => None,
            })
        };
        let baby = EntityCase {
            baby: true,
            ..entity(Category::Animal)
        };
        assert!(!with(false).picks_up_entity(&baby));
        assert!(with(true).picks_up_entity(&baby));
        assert!(!with(true).picks_up_entity(&entity(Category::Animal)));
    }

    #[test]
    fn spawn_categories_map_to_switches() {
        let of = |kind, spawn| Category::of(kind, Some(spawn));
        assert_eq!(of("minecraft:cow", MobCategory::Creature), Category::Animal);
        assert_eq!(
            of("minecraft:cod", MobCategory::WaterAmbient),
            Category::Animal
        );
        assert_eq!(
            of("minecraft:zombie", MobCategory::Monster),
            Category::Hostile
        );
        assert_eq!(of("minecraft:villager", MobCategory::Misc), Category::Other);
        let trader = of("minecraft:wandering_trader", MobCategory::Creature);
        assert_eq!(trader, Category::Other);
        assert_eq!(Category::of("x:y", None), Category::Other);
    }

    /// A scratch instance folder, removed when dropped.
    struct Instance(std::path::PathBuf);

    impl Instance {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("carryon-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, file: &str, text: &str) {
            let path = self.0.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    impl Drop for Instance {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_setting_file_edited_on_disk_is_read_again() {
        let instance = Instance::new("settings");
        let read = || {
            let values = stored(&instance.0);
            Settings::from_values(|name| values.get(name).copied())
        };
        let animal = entity(Category::Animal);
        assert!(read().picks_up_entity(&animal));
        let file = "sunrise-mods/.sunrise-mod-data/carryon/pickup_animals";
        instance.write(file, "2");
        assert!(!read().picks_up_entity(&animal));
        instance.write(file, "0");
        assert!(read().picks_up_entity(&animal));
    }

    #[test]
    fn edited_lists_apply_on_reload() {
        let instance = Instance::new("lists");
        let config = instance.0.join("config");
        let first = Lists::reload(&config);
        assert!(first.allowed_entities.is_empty());
        assert!(!first.forbidden_entities.is_empty());
        instance.write("config/carryon/allowed_entities.txt", "minecraft:zombie\n");
        instance.write("config/carryon/forbidden_entities.txt", "minecraft:cow\n");
        let second = Lists::reload(&config);
        assert_eq!(second.allowed_entities, v(&["minecraft:zombie"]));
        assert_eq!(second.forbidden_entities, v(&["minecraft:cow"]));
    }

    #[test]
    fn heavier_things_slow_more_and_the_options_scale_it() {
        let mut s = defaults();
        assert_eq!(slowness_level(true, 1200, 0.0, &s), 2);
        assert_eq!(slowness_level(true, 90000, 0.0, &s), 4);
        assert_eq!(slowness_level(false, 0, 2.0, &s), 2);
        s.heavy_tiles = false;
        assert_eq!(slowness_level(true, 1200, 0.0, &s), 1);
        s.entity_slowness = 0.5;
        assert_eq!(slowness_level(false, 0, 4.0, &s), 2);
    }

    #[test]
    fn a_small_player_sees_things_bigger() {
        assert_eq!(scale_factor(true, 0.5), 2.0);
        assert_eq!(scale_factor(false, 0.5), 1.0);
        assert_eq!(scale_factor(true, 0.0), 1000.0);
    }
}
