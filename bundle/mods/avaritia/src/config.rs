//! `Config.configurate`: the Java mod's options that matter on Sunrise, in `config/avaritia.toml` (the Java
//! `Avaritia.cfg` keys, in camelCase). Read once; a missing file is written with the defaults. The compat
//! switches that only control absent integrations are omitted.
//!
//! alpha.1 reads the recipe options (`endStone`, and the material switches the compressor recipes and the
//! Infinity Catalyst follow); alpha.2 the compressor's cost balance (`costModifier`, `costMultiplier`); the others
//! are kept for the alphas that use them.

use std::path::Path;
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Config {
    /// `craftingOnly`: only the crafting tables and their recipes. The port registers everything (registries
    /// can't depend on a config file); with this on, the other recipes are not loaded.
    pub crafting_only: bool,
    /// `endStone`: end stone in the Endest Pearl recipe.
    pub end_stone: bool,
    pub bedrock_breaker: bool,
    pub boring_food: bool,
    pub endest_griefing: bool,
    pub endest_tile_griefing: bool,
    /// `Fractured Ores` (off by default, as in Java).
    pub fractured: bool,
    pub fast: bool,
    pub step_up: bool,
    pub flashy_animations: bool,
    skeleton_types: Vec<String>,
    /// `Cost Modifier` (`balance!`): added to every compressor recipe's count before the multiplier.
    pub cost_modifier: i32,
    /// `Cost Multiplier` (`balance!`): added to the compressor's cost multiplier.
    pub cost_multiplier: i32,
    /// The materials' singularities (`copper` ... `enderium`).
    pub copper: bool,
    pub tin: bool,
    pub silver: bool,
    pub lead: bool,
    pub steel: bool,
    pub nickel: bool,
    pub enderium: bool,
    pub metallurgy: bool,
    pub numanuma: bool,
    pub darksteel: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            crafting_only: false,
            end_stone: true,
            bedrock_breaker: true,
            boring_food: false,
            endest_griefing: true,
            endest_tile_griefing: true,
            fractured: false,
            fast: true,
            step_up: true,
            flashy_animations: true,
            skeleton_types: vec!["minecraft:skeleton".to_owned(), "minecraft:wither_skeleton".to_owned()],
            cost_modifier: 0,
            cost_multiplier: 0,
            copper: true,
            tin: true,
            silver: true,
            lead: true,
            steel: true,
            nickel: true,
            enderium: true,
            metallurgy: true,
            numanuma: true,
            darksteel: true,
        }
    }
}

const FILE: &str = "avaritia.toml";

pub(crate) const DEFAULT: &str = include_str!("../config/avaritia.toml");

static CONFIG: OnceLock<Config> = OnceLock::new();
static DEFAULT_CONFIG: OnceLock<Config> = OnceLock::new();

/// The options from `dir/config/avaritia.toml`, read once (load conditions run before any host exists). A missing
/// file is written with the defaults.
pub(crate) fn load_at(dir: &Path) -> &'static Config {
    CONFIG.get_or_init(|| {
        let path = dir.join("config").join(FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => parse(&text),
            Err(_) => {
                let _ = std::fs::create_dir_all(dir.join("config"));
                let _ = std::fs::write(&path, DEFAULT);
                Config::default()
            }
        }
    })
}

/// The options once read, else the defaults.
pub(crate) fn current() -> &'static Config {
    CONFIG.get().unwrap_or_else(|| DEFAULT_CONFIG.get_or_init(Config::default))
}

/// Grinder adds a material's singularity (or block) to the Infinity Catalyst only with its switch on
/// (`Config.copper && !getOres("blockCopper").isEmpty()`): the switch for a `c:storage_blocks/<material>` tag.
pub(crate) fn material_enabled(cfg: &Config, tag: &str) -> bool {
    match tag {
        "c:ingots/tartarite" => cfg.metallurgy,
        "c:storage_blocks/compressed_iron" => cfg.numanuma,
        "c:storage_blocks/dark_steel" => cfg.darksteel,
        _ => tag.strip_prefix("c:storage_blocks/").and_then(|m| cfg.option(m)).unwrap_or(true),
    }
}

/// Read the existing scalar options and the TOML array of skeleton entity IDs.
pub(crate) fn parse(text: &str) -> Config {
    let mut c = Config::default();
    if let Some(types) = string_array(text, "general", "skeletonTypes") {
        c.skeleton_types = types;
    }
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once('=') else { continue };
        if let Some(field) = c.number_mut(k.trim()) {
            if let Ok(n) = v.trim().parse() {
                *field = n;
            }
            continue;
        }
        let v = match v.trim() {
            "true" => true,
            "false" => false,
            _ => continue,
        };
        if let Some(field) = c.option_mut(k.trim()) {
            *field = v;
        }
    }
    c
}

/// A TOML array of strings at `[section] key = [...]`: basic or literal strings, spread over lines, with comments and
/// a trailing comma. `None` when the key is absent or the value is not an array of strings only. (A hand parser: a
/// crates.io dependency would move the build off the route that links the SDK's built-in JEI.)
fn string_array(text: &str, section: &str, key: &str) -> Option<Vec<String>> {
    let mut current = "";
    let mut rest = None;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("[[") {
            // An array of tables: not a section this parser reads keys from.
            current = "";
            continue;
        }
        if let Some((name, _)) = t.strip_prefix('[').and_then(|t| t.split_once(']')) {
            current = name.trim();
            continue;
        }
        if current != section {
            continue;
        }
        if let Some((k, _)) = t.split_once('=')
            && k.trim() == key
        {
            // `line` is a slice of `text`: its offset there, plus the `=`, starts the value.
            let start = line.as_ptr() as usize - text.as_ptr() as usize + line.find('=')? + 1;
            rest = Some(&text[start..]);
            break;
        }
    }
    let mut chars = rest?.chars().peekable();
    let skip_blank = |chars: &mut std::iter::Peekable<std::str::Chars<'_>>| {
        while let Some(&c) = chars.peek() {
            if c == '#' {
                while chars.next().is_some_and(|c| c != '\n') {}
            } else if c.is_whitespace() {
                chars.next();
            } else {
                break;
            }
        }
    };
    skip_blank(&mut chars);
    if chars.next()? != '[' {
        return None;
    }
    let mut out = Vec::new();
    loop {
        skip_blank(&mut chars);
        match chars.next()? {
            ']' => return Some(out),
            q @ ('"' | '\'') => {
                let mut s = String::new();
                loop {
                    match chars.next()? {
                        c if c == q => break,
                        '\\' if q == '"' => s.push(chars.next()?),
                        '\n' => return None,
                        c => s.push(c),
                    }
                }
                out.push(s);
                skip_blank(&mut chars);
                match chars.next()? {
                    ',' => {}
                    ']' => return Some(out),
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
}

impl Config {
    /// Config.java:130-136, 240-253 and LudicrousEvents.java:257-258.
    pub(crate) fn is_skeleton(&self, kind: &str) -> bool {
        self.skeleton_types.iter().any(|id| {
            id == kind || id == "net.minecraft.entity.monster.EntitySkeleton"
                && matches!(kind, "minecraft:skeleton" | "minecraft:wither_skeleton")
        })
    }

    fn number_mut(&mut self, name: &str) -> Option<&mut i32> {
        Some(match name {
            "costModifier" => &mut self.cost_modifier,
            "costMultiplier" => &mut self.cost_multiplier,
            _ => return None,
        })
    }

    /// `Gregorizer.balanceCost`: `(cost + modifier) * multiplier`, with `Gregorizer.balance`'s
    /// `max(modifier + Config.modifier, 0)` and `max(multiplier + Config.multiplier, 0)`. The multiplier starts at
    /// SpitefulFox's 1, not GTNH's 0: GTNH zeroed it because its pack never uses these recipes (`isDreamCraftLoaded`
    /// drops them), and a 0 would make every singularity free. A cost below 1 counts as 1 for the same reason.
    pub(crate) fn compressor_cost(&self, cost: i32) -> i32 {
        let modifier = self.cost_modifier.max(0);
        let multiplier = self.cost_multiplier.saturating_add(1).max(0);
        cost.saturating_add(modifier).saturating_mul(multiplier).max(1)
    }

    /// An option by its Java name.
    pub(crate) fn option(&self, name: &str) -> Option<bool> {
        let mut c = self.clone();
        c.option_mut(name).map(|v| *v)
    }

    pub(crate) fn option_mut(&mut self, name: &str) -> Option<&mut bool> {
        Some(match name {
            "craftingOnly" => &mut self.crafting_only,
            "endStone" => &mut self.end_stone,
            "bedrockBreaker" => &mut self.bedrock_breaker,
            "boringFood" => &mut self.boring_food,
            "endestGriefing" => &mut self.endest_griefing,
            "endestTileGriefing" => &mut self.endest_tile_griefing,
            "fractured" => &mut self.fractured,
            "fast" => &mut self.fast,
            "stepUp" => &mut self.step_up,
            "flashyAnimations" => &mut self.flashy_animations,
            "copper" => &mut self.copper,
            "tin" => &mut self.tin,
            "silver" => &mut self.silver,
            "lead" => &mut self.lead,
            "steel" => &mut self.steel,
            "nickel" => &mut self.nickel,
            "enderium" => &mut self.enderium,
            "metallurgy" => &mut self.metallurgy,
            "numanuma" => &mut self.numanuma,
            "darksteel" => &mut self.darksteel,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_file_reads_as_the_defaults() {
        assert_eq!(parse(DEFAULT), Config::default());
    }

    #[test]
    fn reads_overrides_and_ignores_the_rest() {
        let c = parse("[general]\nendStone = false # no end stone\nfractured = true\nnope = false\ncopper=false\nfast = maybe\n");
        assert!(!c.end_stone);
        assert!(c.fractured);
        assert!(!Config::default().fractured);
        assert_eq!(c.option("fractured"), Some(true));
        assert!(!c.copper);
        assert!(c.fast);
        assert_eq!(c.option("endStone"), Some(false));
        assert_eq!(c.option("nope"), None);
        assert!(!material_enabled(&c, "c:storage_blocks/copper"));
        assert!(material_enabled(&c, "c:storage_blocks/tin"));
        assert!(material_enabled(&c, "c:ingots/tartarite"));
    }

    #[test]
    fn skeleton_types_are_exact_ids_with_a_legacy_skeleton_alias() {
        let defaults = Config::default();
        assert!(defaults.is_skeleton("minecraft:skeleton"));
        assert!(defaults.is_skeleton("minecraft:wither_skeleton"));
        assert!(!defaults.is_skeleton("minecraft:stray"));
        let cfg = parse("[general]\nskeletonTypes = [\n  'minecraft:stray', # 26.3 registry ID\n  \"example:ice_skeleton\",\n]\n");
        assert!(cfg.is_skeleton("minecraft:stray"));
        assert!(cfg.is_skeleton("example:ice_skeleton"));
        assert!(!cfg.is_skeleton("minecraft:wither_skeleton"));
        let empty = parse("[general]\nskeletonTypes = []\n");
        assert!(!empty.is_skeleton("minecraft:skeleton"));
        let legacy = parse("[general]\nskeletonTypes = ['net.minecraft.entity.monster.EntitySkeleton']\n");
        assert_eq!(legacy.is_skeleton("minecraft:wither_skeleton"), defaults.is_skeleton("minecraft:wither_skeleton"));
        assert_eq!(parse("[general]\nskeletonTypes = [true]\n"), defaults);
        // An array of tables ends [general]; its keys are not general's.
        assert_eq!(parse("[general]\n[[foo]]\nskeletonTypes = ['minecraft:stray']\n"), defaults);
        // A header with no closing bracket is not a header.
        assert!(parse("[general]\n[oops\nskeletonTypes = ['minecraft:stray']\n").is_skeleton("minecraft:stray"));
        // Unterminated strings and CRLF do not panic.
        assert_eq!(parse("[general]\r\nskeletonTypes = ['minecraft:stray\r\n"), defaults);
    }

    #[test]
    fn compatibility_switches_filter_the_optional_catalyst_ingredients() {
        let cfg = parse("[compatibility]\nmetallurgy = false\nnumanuma = false\ndarksteel = false\n");
        for tag in ["c:ingots/tartarite", "c:storage_blocks/compressed_iron", "c:storage_blocks/dark_steel"] {
            assert!(material_enabled(&Config::default(), tag));
            assert!(!material_enabled(&cfg, tag));
        }
        assert!(material_enabled(&cfg, "c:storage_blocks/steel"));
    }

    #[test]
    fn compressor_costs_follow_the_balance_options() {
        let c = Config::default();
        assert_eq!(c.compressor_cost(400), 400);
        let c = parse("costModifier = 4\ncostMultiplier = 1\n");
        assert_eq!((c.cost_modifier, c.cost_multiplier), (4, 1));
        assert_eq!(c.compressor_cost(608), (608 + 4) * 2);
        // Negative modifiers are floored at 0, a zero multiplier still costs 1.
        let c = parse("costModifier = -50\ncostMultiplier = -1\n");
        assert_eq!(c.compressor_cost(608), 1);
        let c = parse("costMultiplier = -5\n");
        assert_eq!(c.compressor_cost(200), 1);
        assert_eq!(c.compressor_cost(0), 1);
        // Huge settings saturate instead of overflowing.
        let c = parse("costModifier = 2147483647\ncostMultiplier = 2147483647\n");
        assert_eq!(c.compressor_cost(400), i32::MAX);
    }

    /// The shipped recipe counts are standalone Avaritia's (Grinder.java at SpitefulFox bed50cc, L227-231 and
    /// L295-313), and the scales `config/avaritia.toml` documents give what it says.
    #[test]
    fn shipped_compressor_counts_are_standalone_avaritias_and_the_documented_scales_hold() {
        let shipped = [
            ("iron", include_str!("../data/avaritia/recipe/compressor/iron_singularity.json"), 400),
            ("gold", include_str!("../data/avaritia/recipe/compressor/gold_singularity.json"), 200),
            ("lapis", include_str!("../data/avaritia/recipe/compressor/lapis_singularity.json"), 400),
            ("redstone", include_str!("../data/avaritia/recipe/compressor/redstone_singularity.json"), 500),
            ("quartz", include_str!("../data/avaritia/recipe/compressor/quartz_singularity.json"), 300),
            ("copper", include_str!("../data/avaritia/recipe/compressor/copper_singularity.json"), 400),
            ("tin", include_str!("../data/avaritia/recipe/compressor/tin_singularity.json"), 400),
            ("lead", include_str!("../data/avaritia/recipe/compressor/lead_singularity.json"), 300),
            ("silver", include_str!("../data/avaritia/recipe/compressor/silver_singularity.json"), 300),
            ("nickel", include_str!("../data/avaritia/recipe/compressor/nickel_singularity.json"), 400),
            ("enderium", include_str!("../data/avaritia/recipe/compressor/enderium_singularity.json"), 608),
        ];
        for (name, json, count) in shipped {
            let v: mod_api::serde_json::Value = mod_api::serde_json::from_str(json).unwrap();
            assert_eq!(v["cost"].as_i64(), Some(count), "{name}");
            assert!(DEFAULT.contains(&format!("{name} {count}")), "config/avaritia.toml documents {name} {count}");
        }
        // The default file's examples.
        assert_eq!(Config::default().compressor_cost(400), 400);
        assert_eq!(parse("[balance]\ncostMultiplier = 2\n").compressor_cost(400), 1200);
        let grind = parse("[balance]\ncostMultiplier = 17\n");
        assert_eq!((grind.compressor_cost(400), grind.compressor_cost(500)), (7200, 9000));
        assert_eq!(parse("[balance]\ncostMultiplier = -1\n").compressor_cost(500), 1);
    }
}
