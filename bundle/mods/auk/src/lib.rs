//! Auk (SPECS.md): the great auk, a large flightless seabird of cold shores, of the Sunrise Creatures series.
//!
//! An auk is a copy of the wandering trader drawn with its own model (`model.rs`, from `sources/models/auk.bbmodel`),
//! standing upright. It spawns in groups on stony shores, snowy beaches and frozen coasts, waddles among the rocks,
//! takes to the water, floats (the library's `creature::floating`) and dives for fish, flees players, foxes and wolves,
//! and rests on the shore at night; foxes and wolves hunt wild ones (the library's `prey`). A raw fish thrown near a
//! wild one may befriend it (the library's `friend`): it follows its friend, or stays. Its behaviours are in
//! `shore.rs`; what they can't do themselves, the tick does (`act`).
// The library's settings are built with `..Type::DEFAULT` even when every field is given: a field the library adds
// later then takes its default (docs/CONVENTIONS.md, "Library structs").
#![allow(clippy::needless_update)]
mod model;
mod shore;

use std::sync::Arc;

use creature::bestiary::{Fact, Species};
use creature::state::EntityMap;
use mod_api::{
    BlockEntityDrawContext, EntityInteractEvent, EntityRenderState, EntityRenderer, EntityTickPostEvent, Hooks,
    HostSide, InteractionResult, RegisterEntityRenderersEvent, Registrar, RegistrationContext, ServerHost, SoundSource,
};
use shore::{Action, Around};

pub const KIND: &str = "auk:auk";
const EGG: &str = "auk:auk_spawn_egg";
const RAW: &str = "auk:raw_auk";
const COOKED: &str = "auk:cooked_auk";
const TEXTURE: &str = "auk:entity/auk";

/// Its box (blocks, SPECS §2): upright, half a block wide and a block tall; its model is drawn at its size (16 texels a
/// block).
const SIZE: creature::mob::Size = creature::mob::Size {
    width: 0.5,
    height: 1.0,
    eye_height: 0.85,
};

/// Its sounds (SPECS §2, `sources/sounds.toml`, cut from CC0 freesound recordings of penguins, the great auk being
/// extinct): its croak, its quiet call while it rests, its splash in and out of the water; hurt and death are its
/// entity type's.
pub(crate) const CROAK: &str = "auk:entity.auk.croak";
pub(crate) const CALL: &str = "auk:entity.auk.call";
pub(crate) const SPLASH: &str = "auk:entity.auk.splash";

/// Where it lives (SPECS §2).
const BIOMES: &[&str] = &[
    "minecraft:stony_shore",
    "minecraft:snowy_beach",
    "minecraft:frozen_ocean",
];

const DIVE_FACT: &str = "dive";
const FISH_FACT: &str = "fish";
const FLOAT_FACT: &str = "float";

/// Its page (SPECS §5): the biomes met in, its facts shown as they are learnt.
static BESTIARY: Species = Species {
    id: KIND,
    biomes: BIOMES,
    wild: |id| creature::friend::of(id).is_none(),
    facts: &[
        Fact {
            id: DIVE_FACT,
            item: "minecraft:salmon",
            key: "bestiary.auk.dive",
        },
        Fact {
            id: FISH_FACT,
            item: "minecraft:cod",
            key: "bestiary.auk.fish",
        },
        Fact {
            id: FLOAT_FACT,
            item: "minecraft:kelp",
            key: "bestiary.auk.float",
        },
    ],
    icon: EGG,
    scheme: None,
    rarity: creature::bestiary::Rarity::Uncommon,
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
        key: "bestiary.auk.item.raw_auk.use",
    }],
    ..creature::items::ItemPage::DEFAULT
};
static COOKED_PAGE: creature::items::ItemPage = creature::items::ItemPage {
    item: COOKED,
    dropped_by: &[],
    given_by: &[],
    uses: &[creature::items::Use {
        icon: "minecraft:cooked_chicken",
        key: "bestiary.auk.item.cooked_auk.use",
    }],
    ..creature::items::ItemPage::DEFAULT
};

/// Foxes and wolves hunt wild auks (SPECS §2): one within these many blocks goes for it (the library's `prey`).
static PREY: creature::prey::Prey = creature::prey::Prey {
    kind: KIND,
    hunters: &[
        creature::prey::Hunter {
            kind: "minecraft:fox",
            range: 12.0,
            speed: 1.2,
            ..creature::prey::Hunter::DEFAULT
        },
        creature::prey::Hunter {
            kind: "minecraft:wolf",
            range: 16.0,
            speed: 1.2,
            ..creature::prey::Hunter::DEFAULT
        },
    ],
    fact: None,
    ..creature::prey::Prey::DEFAULT
};
const HUNTERS: &[&str] = &["minecraft:fox", "minecraft:wolf"];

/// One fish in this many befriends it (SPECS §3).
const FRIEND_CHANCE: u64 = 4;
/// How far it looks for a fish on the ground and a hunter (blocks), and how often it looks (ticks).
const FOOD_RANGE: f64 = 10.0;
const HUNTER_RANGE: f64 = 10.0;
const LOOK_EVERY: i32 = 10;

/// How each auk holds itself, from its server tick, for the drawing (single player).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Stance {
    #[default]
    Standing,
    Resting,
    Floating,
    Diving,
}

static STANCE: EntityMap<Stance> = EntityMap::new();

/// From `entity_tick_post`, for each auk: its friend's save, its hunters (a wild one), its behaviours, what they
/// queued, its sounds, what it finds around it, despawning far from players (a wild one).
fn tick(host: &mut dyn ServerHost, dimension: &str, id: u32) {
    creature::friend::tick(host, id);
    let wild = creature::friend::of(id).is_none();
    if wild && creature::prey::tick(host, dimension, id, KIND) {
        return;
    }
    creature::body::tick(host, id, shore::behaviours);
    for action in shore::actions() {
        act(host, dimension, action);
    }
    creature::sounds::play_queued(host, id, SoundSource::Neutral);
    let Some(e) = host.entity(id) else {
        return;
    };
    let in_water = e.is_in_water(&*host).unwrap_or(false);
    let stance = if shore::diving(id) {
        Stance::Diving
    } else if in_water {
        Stance::Floating
    } else if shore::resting(id) {
        Stance::Resting
    } else {
        Stance::Standing
    };
    STANCE.locked().insert(id, stance);
    if (e.tick_count(&*host).unwrap_or(0) + id as i32) % LOOK_EVERY == 0 {
        look_around(host, dimension, id, wild, stance == Stance::Floating);
    }
    creature::mob::despawn_far(host, dimension, id, !wild);
}

/// What auk `id` finds around it (`shore::Around`); the players near a wild one floating learn that it floats.
fn look_around(host: &mut dyn ServerHost, dimension: &str, id: u32, wild: bool, floating: bool) {
    let Some(e) = host.entity(id) else {
        return;
    };
    let (Some(at), Some(level)) = (e.position(&*host), e.level(&*host)) else {
        return;
    };
    let mut around = Around {
        food: creature::food::nearest(&*host, level, at, FOOD_RANGE, |item| shore::FISH.contains(&item)),
        ..Around::default()
    };
    if wild {
        around.hunter = creature::mob::nearest(&*host, level, at, HUNTER_RANGE, |h| {
            h.kind(&*host).is_some_and(|k| HUNTERS.contains(&k.id(&*host).as_str()))
        });
        if floating {
            for player in creature::bestiary::players_near(&*host, dimension, at) {
                creature::bestiary::learn(host, player, KIND, FLOAT_FACT);
            }
        }
    }
    shore::set_around(id, around);
}

/// How far over its feet its signs and particles go (blocks, `creature::mob::place`).
const SIGN_LIFT: f64 = 0.9;

/// What a behaviour queued (`shore::Action`).
fn act(host: &mut dyn ServerHost, dimension: &str, action: Action) {
    match action {
        Action::Eat { auk, item, befriends } => {
            if !creature::food::take_one(host, item) {
                return;
            }
            creature::sounds::queue(auk, "minecraft:entity.generic.eat", 1.0, 1.0);
            if let Some(player) = befriends {
                let sign_at = creature::mob::place(&*host, auk, SIGN_LIFT);
                creature::friend::try_befriend(
                    host,
                    auk,
                    player,
                    FRIEND_CHANCE,
                    auk ^ item,
                    (KIND, FISH_FACT),
                    sign_at,
                );
            }
        }
        Action::Caught { auk } => {
            creature::sounds::queue(auk, "minecraft:entity.generic.eat", 0.8, 1.0);
            let Some((level, at)) = creature::mob::place(&*host, auk, SIGN_LIFT) else {
                return;
            };
            creature::particles::puff(host, level, "minecraft:splash", at, 0.3, 8);
            for player in creature::bestiary::players_near(&*host, dimension, at) {
                creature::bestiary::learn(host, player, KIND, DIVE_FACT);
            }
        }
    }
}

/// Floating, it lies forward on the water (degrees) and sits this deep (blocks); diving, it points down.
const FLOAT_TIP: f32 = 40.0;
const FLOAT_DROP: f32 = 0.3;
const DIVE_TIP: f32 = 75.0;
/// Resting, it settles onto its feet (blocks).
const REST_DROP: f32 = 2.5 / 16.0;
/// Its sitting pose (common/SPECS.md §3.19), eased over 8 ticks: down on its belly, its legs folded forward under it
/// (degrees), leaning in a little; how far it comes down (blocks: its legs' height, nearly).
static SIT: creature::model::Ease = creature::model::Ease::new(8.0);
const SIT_LEGS: f32 = -75.0;
const SIT_LEAN: f32 = 8.0;
const SIT_DROP: f32 = 3.6 / 16.0;
/// The point it tips about (blocks over its feet): the middle of its body.
const TIP_PIVOT: [f32; 3] = [0.0, 0.45, 0.0];

/// What a frame of an auk shows, for `pose`.
struct Frame {
    age: f32,
    head_yaw: f32,
    pitch: f32,
    walk_position: f32,
    walk_speed: f32,
    stance: Stance,
    /// How far into its sitting pose it is (0 to 1, `SIT`).
    sit: f32,
}

/// How it holds itself this frame (SPECS §2): upright on land, waddling as it walks (its legs stepping, its small wings
/// held out a little); floating, its head raised level from its tipped body, its feet paddling behind; diving, its
/// wings beating under the water and its feet trailing.
fn pose(name: &str, frame: &Frame) -> [f32; 3] {
    let step = (frame.walk_position * 0.6662).cos() * frame.walk_speed.min(1.0);
    match frame.stance {
        Stance::Standing | Stance::Resting => {
            let (sit, up) = (frame.sit, 1.0 - frame.sit);
            match name {
                "auk" => [SIT_LEAN * sit, 0.0, step * 6.0 * up],
                "head" => [
                    frame.pitch.clamp(-30.0, 30.0) - SIT_LEAN * sit,
                    -frame.head_yaw.clamp(-60.0, 60.0),
                    0.0,
                ],
                "wing_left" => [0.0, 0.0, 8.0 * frame.walk_speed.min(1.0) * up],
                "wing_right" => [0.0, 0.0, -8.0 * frame.walk_speed.min(1.0) * up],
                "leg_left" => [step * 30.0 * up + SIT_LEGS * sit, 0.0, 0.0],
                "leg_right" => [-step * 30.0 * up + SIT_LEGS * sit, 0.0, 0.0],
                _ => [0.0; 3],
            }
        }
        Stance::Floating => {
            let kick = (frame.age * 0.2).sin() * 15.0;
            match name {
                "head" => [-FLOAT_TIP, -frame.head_yaw.clamp(-60.0, 60.0), 0.0],
                "neck" => [-FLOAT_TIP * 0.5, 0.0, 0.0],
                "leg_left" => [50.0 + kick, 0.0, 0.0],
                "leg_right" => [50.0 - kick, 0.0, 0.0],
                _ => [0.0; 3],
            }
        }
        Stance::Diving => {
            let beat = (frame.age * 0.5).sin() * 35.0;
            match name {
                "wing_left" => [0.0, 0.0, 30.0 + beat],
                "wing_right" => [0.0, 0.0, -30.0 - beat],
                "leg_left" | "leg_right" => [70.0, 0.0, 0.0],
                _ => [0.0; 3],
            }
        }
    }
}

/// Its own model, posed by `pose` every frame.
struct Draw;

impl EntityRenderer for Draw {
    fn submit(&self, entity: &EntityRenderState, draw: &mut dyn BlockEntityDrawContext) -> Result<(), String> {
        let mob = entity.living.as_ref();
        let frame = Frame {
            age: entity.age,
            head_yaw: mob.map_or(0.0, |m| m.y_rot),
            pitch: mob.map_or(0.0, |m| m.x_rot),
            walk_position: mob.map_or(0.0, |m| m.walk_animation_pos),
            walk_speed: mob.map_or(0.0, |m| m.walk_animation_speed),
            stance: STANCE.locked().get(&entity.id).copied().unwrap_or_default(),
            sit: SIT.sit(entity.id, entity.age),
        };
        // Sitting on the water, it floats as ever: it sits on land only.
        let frame = Frame {
            sit: if matches!(frame.stance, Stance::Standing | Stance::Resting) {
                frame.sit
            } else {
                0.0
            },
            ..frame
        };
        draw.push();
        creature::model::living_pose(draw, entity);
        match frame.stance {
            Stance::Standing => draw.translate([0.0, -SIT_DROP * frame.sit, 0.0]),
            Stance::Resting => draw.translate([0.0, -REST_DROP.max(SIT_DROP * frame.sit), 0.0]),
            Stance::Floating => {
                draw.translate([0.0, -FLOAT_DROP, 0.0]);
                draw.rotate_about([1.0, 0.0, 0.0], FLOAT_TIP, TIP_PIVOT);
            }
            Stance::Diving => draw.rotate_about([1.0, 0.0, 0.0], DIVE_TIP, TIP_PIVOT),
        }
        let pose = |part: &str| pose(part, &frame);
        let all = |_: &str| true;
        creature::model::draw_shown(draw, &model::AUK, TEXTURE, &pose, &all, creature::model::tint(mob));
        draw.pop();
        Ok(())
    }
}

#[derive(Default)]
struct Auk;

#[mod_api::sunrise_mod]
impl Hooks for Auk {
    fn register(&self, _: &mut dyn Registrar, _: &RegistrationContext) {
        creature::mob::ours(KIND, SIZE);
        creature::prey::register(&PREY);
        creature::bestiary::register(&BESTIARY);
        creature::bestiary::register_item(&RAW_PAGE);
        creature::bestiary::register_item(&COOKED_PAGE);
        creature::whistle::answers(KIND, &creature::whistle::Whistle::DEFAULT);
    }

    fn register_entity_renderers(&self, _: &RegistrationContext, event: &mut RegisterEntityRenderersEvent<'_>) {
        event.renderers.register(KIND.into(), Arc::new(Draw));
    }

    /// Right-click by its friend: it stays, or follows again (the library's `friend::right_click`).
    fn entity_interact(&self, host: HostSide, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
        creature::friend::right_click(host, event, KIND, 0.9)
    }

    fn entity_tick_post(&self, host: HostSide, event: &mut EntityTickPostEvent<'_>) {
        creature::mob::each_ticked(host, event, |host, event| {
            if event.kind == KIND {
                tick(host, event.dimension, event.entity);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(stance: Stance) -> Frame {
        Frame {
            age: 0.0,
            head_yaw: 0.0,
            pitch: 0.0,
            walk_position: 0.0,
            walk_speed: 0.0,
            stance,
            sit: 0.0,
        }
    }

    #[test]
    fn sitting_on_land_it_folds_its_legs_under_it() {
        let sat = Frame {
            sit: 1.0,
            ..frame(Stance::Resting)
        };
        assert_eq!(pose("leg_left", &sat)[0], SIT_LEGS);
        assert_eq!(pose("auk", &sat)[0], SIT_LEAN);
    }

    #[test]
    fn floating_it_raises_its_head_level_and_diving_its_feet_trail() {
        assert_eq!(pose("head", &frame(Stance::Floating))[0], -FLOAT_TIP);
        assert_eq!(pose("leg_left", &frame(Stance::Diving)), [70.0, 0.0, 0.0]);
        assert_eq!(pose("leg_left", &frame(Stance::Standing)), [0.0; 3]);
    }
}
