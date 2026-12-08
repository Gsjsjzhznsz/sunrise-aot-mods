//! Blackbirds (SPECS.md): the Eurasian blackbird, a lively songbird of woods, meadows and gardens, of the Sunrise
//! Creatures series.
//!
//! A blackbird is a copy of the wandering trader drawn with its own model (`model_blackbird.rs`, from
//! `sources/models/blackbird.bbmodel`), a black male or a brown female (the library's `colours`, rolled 50/50). It
//! comes out on grass and leaves (the library's spawning of small creatures), hops about, flits between bushes and
//! trees and flees players and monsters (the library's perching, `creature::perch`, and flight), sings at dawn, at dusk
//! and after rain, listens for worms and hunts wild ones (the library's prey, when Worms is installed: it spares a
//! garden's), and roosts in the leaves at night; cats and foxes hunt wild ones. Sweet berries thrown near a wild one may
//! befriend it (the library's `friend`): it follows its friend, or stays. Its behaviours are in `life.rs`; what they
//! can't do themselves, the tick does (`act`).
// The library's settings are built with `..Type::DEFAULT` even when every field is given: a field the library adds
// later then takes its default (docs/CONVENTIONS.md, "Library structs").
#![allow(clippy::needless_update)]
mod life;
mod model_blackbird;

use std::sync::Arc;

use creature::bestiary::{Fact, Species};
use creature::colours::{Colour, Pattern, Scheme, Variety};
use creature::flight::Wings;
use creature::state::EntityMap;
use life::{Action, Around};
use mod_api::{
    BlockEntityDrawContext, EntityInteractEvent, EntityRenderState, EntityRenderer, EntityTickPostEvent, Flow, HitHost,
    Hooks, HostSide, InteractionResult, LivingIncomingDamageEvent, RegisterEntityRenderersEvent, Registrar,
    RegistrationContext, ServerHost,
};

pub const KIND: &str = "blackbirds:blackbird";
const EGG: &str = "blackbirds:blackbird_spawn_egg";
const RAW: &str = "blackbirds:raw_blackbird";
const COOKED: &str = "blackbirds:cooked_blackbird";

/// Its box (blocks, SPECS §2); its model is drawn at its size (16 texels a block).
const SIZE: creature::mob::Size = creature::mob::Size {
    width: 0.4,
    height: 0.5,
    eye_height: 0.4,
};

/// Its sounds (SPECS §2, `sources/sounds.toml`, cut from CC0 freesound recordings): its song (a phrase at a time, in its
/// own voice), its call, its alarm chatter as it takes off, its wing beats; hurt and death are its entity type's.
pub(crate) const SONG: &str = "blackbirds:entity.blackbird.song";
pub(crate) const CALL: &str = "blackbirds:entity.blackbird.call";
const ALARM: &str = "blackbirds:entity.blackbird.alarm";
const FLAP: &str = "blackbirds:entity.blackbird.flap";

/// Its flight (the library's `creature::flight`): short and quick, between the bushes and trees; it takes off with an
/// alarm chatter.
pub(crate) static WINGS: Wings = Wings {
    cruise: 0.32,
    dive: 0.6,
    flap: FLAP,
    takeoff: ALARM,
    pace: |_| 1.0,
    ..Wings::DEFAULT
};

/// Its looks (SPECS §2): the black male and the brown female, each a texture of the one model, rolled 50/50.
const TEXTURES: [&str; 2] = ["blackbirds:entity/blackbird/male", "blackbirds:entity/blackbird/female"];
static PLAIN: [Colour; 1] = [Colour {
    id: "plain",
    rgb: 0xFFFFFF,
}];
static PATTERNS: [Pattern; 2] = [
    Pattern {
        id: "male",
        texture: Some(TEXTURES[0]),
        swatch: Some(0x1C1C22),
    },
    Pattern {
        id: "female",
        texture: Some(TEXTURES[1]),
        swatch: Some(0x5A3F2C),
    },
];
static VARIETIES: [Variety; 1] = [Variety {
    biomes: &[],
    base: &[(0, 1)],
    patterns: &[(0, 1), (1, 1)],
    pattern_colours: &[(0, 1)],
}];
static SCHEME: Scheme = Scheme {
    colours: &PLAIN,
    patterns: &PATTERNS,
    base_texture: TEXTURES[0],
    varieties: &VARIETIES,
};

fn texture_of(id: u32) -> &'static str {
    TEXTURES[creature::colours::look(id).map_or(0, |l| l.pattern).min(1)]
}

/// Where it lives (SPECS §2).
const BIOMES: &[&str] = &[
    "minecraft:forest",
    "minecraft:birch_forest",
    "minecraft:flower_forest",
    "minecraft:plains",
    "minecraft:meadow",
    "minecraft:taiga",
    "minecraft:cherry_grove",
];

/// When it comes out (the library's spawning takes a small flier's hours; it flies its own way): by day.
static HOURS: creature::flutter::Kind = creature::flutter::Kind {
    hours: creature::flutter::Hours::Day,
    ..creature::flutter::Kind::DEFAULT
};

/// On grass or leaves in its biomes (SPECS §2), common: alone or in pairs, up to 3 within 48 blocks of a player.
static SPAWNING: creature::flutter::Spawning = creature::flutter::Spawning {
    kind: KIND,
    flight: &HOURS,
    biomes: BIOMES,
    group: (1, 2),
    cap: 3,
    chance: 3,
    ..creature::flutter::Spawning::DEFAULT
};

/// Where it comes out (`creature::flutter::spawns_on`): on grass or leaves with an open block over them.
fn on_grass_or_leaves(ground: creature::territory::Ground<'_>, p: [i32; 3]) -> bool {
    let block = ground.block(p);
    let open = matches!(
        ground.block([p[0], p[1] + 1, p[2]]).as_str(),
        "minecraft:air" | "minecraft:cave_air"
    );
    open && (block == "minecraft:grass_block" || block.ends_with("leaves"))
}

const SONG_FACT: &str = "song";
const WORM_FACT: &str = "worm";
const BEFRIEND_FACT: &str = "befriend";

/// Its page (SPECS §5): the biomes met in, its two looks, its facts.
static BESTIARY: Species = Species {
    id: KIND,
    biomes: BIOMES,
    wild: |id| creature::friend::of(id).is_none(),
    facts: &[
        Fact {
            id: SONG_FACT,
            item: "minecraft:note_block",
            key: "bestiary.blackbirds.song",
        },
        Fact {
            id: WORM_FACT,
            item: "minecraft:dirt",
            key: "bestiary.blackbirds.worm",
        },
        Fact {
            id: BEFRIEND_FACT,
            item: life::FOOD,
            key: "bestiary.blackbirds.befriend",
        },
    ],
    icon: EGG,
    scheme: Some(&SCHEME),
    rarity: creature::bestiary::Rarity::Common,
    // Never in a glass jar (SPECS §6).
    draw: |_, _| {},
    draw_scale: 1.0,
    draw_lift: 0.0,
    ..Species::DEFAULT
};

static RAW_PAGE: creature::items::ItemPage = creature::items::ItemPage {
    item: RAW,
    dropped_by: &[KIND],
    given_by: &[],
    uses: &[creature::items::Use {
        icon: "minecraft:chicken",
        key: "bestiary.blackbirds.item.raw_blackbird.use",
    }],
    ..creature::items::ItemPage::DEFAULT
};
static COOKED_PAGE: creature::items::ItemPage = creature::items::ItemPage {
    item: COOKED,
    dropped_by: &[],
    given_by: &[],
    uses: &[creature::items::Use {
        icon: "minecraft:cooked_chicken",
        key: "bestiary.blackbirds.item.cooked_blackbird.use",
    }],
    ..creature::items::ItemPage::DEFAULT
};

/// Cats and foxes hunt wild blackbirds (SPECS §2, the library's `prey`).
static PREY: creature::prey::Prey = creature::prey::Prey {
    kind: KIND,
    hunters: &[
        creature::prey::Hunter {
            kind: "minecraft:cat",
            range: 10.0,
            speed: 1.2,
            ..creature::prey::Hunter::DEFAULT
        },
        creature::prey::Hunter {
            kind: "minecraft:fox",
            range: 12.0,
            speed: 1.2,
            ..creature::prey::Hunter::DEFAULT
        },
    ],
    fact: None,
    ..creature::prey::Prey::DEFAULT
};

/// It hunts wild earthworms within 8 blocks (SPECS §2), when Worms is installed, sparing a garden's (`wild_only`).
static WORM_HUNTER: creature::prey::Hunter = creature::prey::Hunter {
    kind: KIND,
    range: 8.0,
    speed: 1.0,
    wild_only: true,
    ..creature::prey::Hunter::DEFAULT
};

/// One handful of berries in this many befriends it (SPECS §3).
const FRIEND_CHANCE: u64 = 4;
/// How far it looks for berries and a monster (blocks), and how often it looks (ticks).
const FOOD_RANGE: f64 = 10.0;
const MONSTER_RANGE: f64 = 8.0;
const LOOK_EVERY: i32 = 10;

/// Whether each blackbird is in the air, from its server tick, for the drawing (single player).
static FLYING: EntityMap<bool> = EntityMap::new();

/// From `entity_tick_post`, for each blackbird: its friend's save, its look, its hunters (a wild one), its behaviours
/// (the library's tick of small creatures: despawning far from players unless befriended), what they queued, what it
/// finds around it.
fn tick(host: &mut dyn ServerHost, dimension: &str, id: u32) {
    creature::friend::tick(host, id);
    creature::colours::tick(host, id, &SCHEME);
    if creature::friend::of(id).is_none() && creature::prey::tick(host, dimension, id, KIND) {
        return;
    }
    creature::flutter::tick_post(host, dimension, KIND, id, life::behaviours);
    for action in life::actions() {
        act(host, dimension, action);
    }
    let Some(e) = host.entity(id) else {
        return;
    };
    let flying = !e.on_ground(&*host).unwrap_or(true) && !e.is_in_water(&*host).unwrap_or(false);
    FLYING.locked().insert(id, flying);
    if (e.tick_count(&*host).unwrap_or(0) + id as i32) % LOOK_EVERY == 0 {
        look_around(host, id);
    }
}

/// What blackbird `id` finds around it (`life::Around`): the nearest sweet berries on the ground and monster.
fn look_around(host: &mut dyn ServerHost, id: u32) {
    let Some(e) = host.entity(id) else {
        return;
    };
    let (Some(at), Some(level)) = (e.position(&*host), e.level(&*host)) else {
        return;
    };
    let food = creature::food::nearest(&*host, level, at, FOOD_RANGE, |item| item == life::FOOD);
    let monster = creature::mob::nearest_monster(&*host, level, at, MONSTER_RANGE);
    life::set_around(id, Around { food, monster });
}

/// How far over its feet its signs and particles go (blocks, `creature::mob::place`).
const SIGN_LIFT: f64 = 0.6;

/// What a behaviour queued (`life::Action`).
fn act(host: &mut dyn ServerHost, dimension: &str, action: Action) {
    match action {
        Action::Eat { bird, item, thrower } => {
            if !creature::food::take_one(host, item) {
                return;
            }
            creature::sounds::queue(bird, "minecraft:entity.parrot.eat", 0.8, 1.3);
            // Berries thrown by a player, to a wild one: one in `FRIEND_CHANCE` befriends it (SPECS §3).
            let Some(player) = thrower.and_then(|t| creature::mob::player_of(&*host, t)) else {
                return;
            };
            let sign_at = creature::mob::place(&*host, bird, SIGN_LIFT);
            creature::friend::try_befriend(
                host,
                bird,
                player,
                FRIEND_CHANCE,
                bird ^ item,
                (KIND, BEFRIEND_FACT),
                sign_at,
            );
        }
        Action::Note { bird } => {
            let Some((level, at)) = creature::mob::place(&*host, bird, SIGN_LIFT) else {
                return;
            };
            creature::particles::puff(host, level, "minecraft:note", [at[0], at[1] + 0.2, at[2]], 0.1, 1);
            for player in creature::bestiary::players_near(&*host, dimension, at) {
                creature::bestiary::learn(host, player, KIND, SONG_FACT);
            }
        }
        Action::Caught { bird } => {
            let Some((_, at)) = creature::mob::place(&*host, bird, SIGN_LIFT) else {
                return;
            };
            for player in creature::bestiary::players_near(&*host, dimension, at) {
                creature::bestiary::learn(host, player, KIND, WORM_FACT);
            }
        }
    }
}

/// What a frame of a blackbird shows, for `pose`.
#[derive(Clone, Copy, Debug, Default)]
struct Frame {
    age: f32,
    pitch: f32,
    head_yaw: f32,
    flying: bool,
    flapping: bool,
    sitting: bool,
    singing: bool,
    listening: bool,
}

/// Sat (told to stay), it settles onto its feet (blocks).
const SIT_DROP: f32 = 2.0 / 16.0;
/// How often it flicks its tail (seconds of its age, as ticks), and for how long.
const FLICK_EVERY: f32 = 70.0;
const FLICK_FOR: f32 = 6.0;

/// How it holds itself this frame (SPECS §2): perched, its wings folded, its head turned to what it looks at (cocked
/// to one side while it listens), its tail flicked up now and then, its beak opening with its song's notes; in the
/// air, its body takes the flight's pitch, its wings beat (or hold out in a glide), its legs tucked back.
fn pose(name: &str, frame: &Frame) -> [f32; 3] {
    if !frame.flying {
        let flick = if !frame.sitting && frame.age % FLICK_EVERY < FLICK_FOR {
            25.0
        } else {
            0.0
        };
        return match name {
            "head" => [
                frame.pitch.clamp(-30.0, 30.0),
                -frame.head_yaw.clamp(-75.0, 75.0),
                if frame.listening { 25.0 } else { 0.0 },
            ],
            "beak_lower" if frame.singing => [(frame.age * 1.3).sin().abs() * 25.0, 0.0, 0.0],
            "tail" => [flick, 0.0, 0.0],
            "leg_left" | "leg_right" if frame.sitting => [-30.0, 0.0, 0.0],
            _ => [0.0; 3],
        };
    }
    let open = if frame.flapping {
        40.0 + (frame.age * 1.4).sin() * 40.0
    } else {
        35.0
    };
    match name {
        "blackbird" => [frame.pitch * 0.6, 0.0, 0.0],
        "wing_left" => [0.0, 0.0, open],
        "wing_right" => [0.0, 0.0, -open],
        "wing_left_tip" => [0.0, 0.0, open * 0.3],
        "wing_right_tip" => [0.0, 0.0, -open * 0.3],
        "leg_left" | "leg_right" => [60.0, 0.0, 0.0],
        "tail" => [-10.0, 0.0, 0.0],
        _ => [0.0; 3],
    }
}

/// Its own model, posed by `pose` every frame.
struct Draw;

impl EntityRenderer for Draw {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let mob = entity.living.as_ref();
        let id = entity.id;
        let frame = Frame {
            age: entity.age,
            pitch: mob.map_or(0.0, |m| m.x_rot),
            head_yaw: mob.map_or(0.0, |m| m.y_rot),
            flying: FLYING.locked().get(&id).copied().unwrap_or(false),
            flapping: creature::flight::flapping(id),
            sitting: creature::friend::of(id).is_some_and(|f| f.sitting()),
            singing: life::singing(id),
            listening: life::listening(id),
        };
        draw.push();
        creature::model::living_pose(draw, entity);
        if frame.sitting && !frame.flying {
            draw.translate([0.0, -SIT_DROP, 0.0]);
        }
        let pose = |part: &str| pose(part, &frame);
        let all = |_: &str| true;
        creature::model::draw_shown(
            draw,
            &model_blackbird::BLACKBIRD,
            texture_of(id),
            &pose,
            &all,
            creature::model::tint(mob),
        );
        draw.pop();
        Ok(())
    }
}

#[derive(Default)]
struct Blackbirds;

#[mod_api::sunrise_mod]
impl Hooks for Blackbirds {
    fn register(&self, _: &mut dyn Registrar, _: &RegistrationContext) {
        creature::flutter::register(KIND, SIZE);
        creature::flutter::spawns_on(&SPAWNING, on_grass_or_leaves);
        creature::prey::register(&PREY);
        creature::prey::add_hunter("worms:worm", &WORM_HUNTER);
        creature::bestiary::register(&BESTIARY);
        creature::bestiary::register_item(&RAW_PAGE);
        creature::bestiary::register_item(&COOKED_PAGE);
        creature::whistle::answers(KIND, &creature::whistle::Whistle::DEFAULT);
    }

    fn register_entity_renderers(&self, _: &RegistrationContext, event: &mut RegisterEntityRenderersEvent<'_>) {
        event.renderers.register(KIND.into(), Arc::new(Draw));
    }

    /// Right-click by its friend: it sits, or follows again (the library's `friend::right_click`).
    fn entity_interact(&self, host: HostSide, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
        creature::friend::right_click(host, event, KIND, 0.6)
    }

    fn entity_tick_post(&self, host: HostSide, event: &mut EntityTickPostEvent<'_>) {
        creature::mob::each_ticked(host, event, |host, event| {
            if event.kind == KIND {
                tick(host, event.dimension, event.entity);
            }
        });
    }

    /// It hops into sweet berry bushes without their thorns hurting it (SPECS §2).
    fn living_incoming_damage(&self, _: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
        if event.kind == KIND && event.source.damage_type == "minecraft:sweet_berry_bush" {
            return Flow::Cancel;
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame() -> Frame {
        Frame::default()
    }

    #[test]
    fn it_cocks_its_head_to_listen_and_opens_its_beak_to_sing() {
        let listening = Frame {
            listening: true,
            ..frame()
        };
        assert_eq!(pose("head", &listening)[2], 25.0);
        let singing = Frame {
            singing: true,
            age: 1.0,
            ..frame()
        };
        assert!(pose("beak_lower", &singing)[0] > 0.0);
        assert_eq!(pose("beak_lower", &frame()), [0.0; 3]);
        let flying = Frame {
            flying: true,
            ..frame()
        };
        assert_eq!(pose("leg_left", &flying), [60.0, 0.0, 0.0]);
    }

    #[test]
    fn each_look_has_its_texture() {
        assert_eq!(SCHEME.patterns.len(), TEXTURES.len());
        assert!(PATTERNS.iter().zip(TEXTURES).all(|(p, t)| p.texture == Some(t)));
    }
}
