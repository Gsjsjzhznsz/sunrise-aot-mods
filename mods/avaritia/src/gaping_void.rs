use crate::config;
use mod_api::*;
use std::cell::Cell;
use std::f64::consts::{PI, TAU};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

pub(crate) const PEARL: &str = "avaritia:endest_pearl";
pub(crate) const VOID: &str = "avaritia:gaping_void";
pub(crate) const CORE_PIPELINE_ID: &str = "avaritia:gaping_void_core";
pub(crate) const HALO_PIPELINE_ID: &str = "avaritia:gaping_void_halo";
const CORE_SHADER_ID: &str = "avaritia:core/void_core";
const HALO_SHADER_ID: &str = "avaritia:core/void_halo";
const HALO_TEXTURE_ID: &str = "avaritia:entity/voidhalo";
const SPHERE_STACKS: usize = 16;
const SPHERE_SLICES: usize = 24;
const LIFETIME: i32 = 186;
const COLLAPSE: f64 = 0.95;
const PULL_RANGE: f64 = 20.0;
const BLAST_RADIUS: f32 = 6.0;
/// `EntityGapingVoid.onUpdate`'s portal particles a tick.
const ORBIT_PARTICLES: usize = 50;
/// How far from the player the client draws a void's particles: the 32 blocks the server's particle packets reached.
const PARTICLE_RANGE: f64 = 32.0;

/// The age attachment and the portal particle, for the client's own particles.
static CLIENT: OnceLock<(AttachmentKey<i32>, ParticleOptions)> = OnceLock::new();

/// Nearby Gaping Voids sampled on the client tick, used per frame to drive the fullscreen fade overlay
/// and real world geometry rendering.
#[derive(Clone, Copy)]
struct VoidSnapshot {
    pos: [f64; 3],
    age: i32,
}

static NEARBY_VOIDS: Mutex<Vec<VoidSnapshot>> = Mutex::new(Vec::new());

/// The ids of the Gaping Voids the client has drawn, each with `(id, resolved_once, last_known_age)`.
/// A client level query (`visit_entities_in`) never returns this mod-declared entity and the client is not told of
/// its construction, so a void is found when its renderer first draws it, and from then on by id each tick and frame,
/// wherever the camera looks.
static CLIENT_VOIDS: Mutex<Vec<(u32, bool, i32)>> = Mutex::new(Vec::new());

/// The renderer saw Gaping Void `id` at `age`: remember it so `submit_custom_geometry` and `client_tick` track it.
fn note_drawn(id: u32, age: i32) {
    let mut ids = CLIENT_VOIDS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(entry) = ids.iter_mut().find(|(known, _, _)| *known == id) {
        entry.2 = age;
    } else {
        ids.push((id, false, age));
    }
}
/// Current frame's fullscreen fade ARGB (`0` when outside every void's fade range).
static VOID_FADE_ARGB: AtomicU32 = AtomicU32::new(0);
pub(crate) const FADE_LAYER_ID: &str = "avaritia:gaping_void_fade";

pub(crate) fn register(r: &mut dyn Registrar) -> AttachmentKey<i32> {
    r.declare_general_entity(
        "gaping_void",
        GeneralEntityCategory::Misc,
        0.1,
        0.1,
        None,
        GeneralSavePolicy::Save,
        false,
        false,
        true,
        Some(PushReaction::IgnoreEntity),
        8,
        1,
        1,
        &[],
    )
    .expect("register Gaping Void");

    let age = r
        .register_attachment_type(
            AttachmentDescriptor::new("avaritia:gaping_void_age", || 0)
                .serialize(AttachmentCodec::new(encode_age, decode_age))
                .sync(AttachmentSyncCodec::new(
                    |age, cx, _| encode_age(age, cx),
                    decode_age,
                )),
        )
        .expect("register Gaping Void age");
    let portal = ParticleOptions::simple(r.particle_key("minecraft:portal"));
    let _ = CLIENT.set((age.clone(), portal));
    r.entity_part(
        VOID,
        GapingVoid { age: age.clone() },
    );
    age
}

fn encode_age(age: &i32, _: &CodecContext) -> Result<Option<Compound>, AttachmentError> {
    Ok(Some(Compound::from([("age".into(), Tag::Int(*age))])))
}

fn decode_age(tag: &Compound, _: &CodecContext) -> Result<i32, AttachmentError> {
    Ok(match tag.get(&"age".into()) {
        Some(Tag::Int(age)) => (*age).clamp(0, LIFETIME),
        _ => 0,
    })
}

pub(crate) fn impact(
    host: &mut dyn ServerHost,
    event: &mut ProjectileImpactEvent<'_>,
    portal: &ParticleOptions,
) {
    let (Some(level), Some(pearl)) = (host.level(event.dimension), host.entity(event.projectile))
    else {
        return;
    };
    // Offset block contacts toward the struck face, as in EntityEndestPearl.
    let center = if event.entity.is_some() {
        event.at
    } else {
        std::array::from_fn(|axis| event.at[axis] + f64::from(event.face[axis]) * 0.25)
    };
    let mut spawn = EntitySpawn::new(SpawnBody::General);
    spawn.owner = host
        .entity(event.owner)
        .filter(|owner| owner.level(host) == Some(level));
    level.spawn_entity(host, VOID, center, &spawn);
    if let Some(target) = event.entity.and_then(|id| host.entity(id)) {
        target.hurt(host, "minecraft:thrown", 0.0, Some(pearl), spawn.owner);
    }
    level.send_particles(host, portal, None, event.at, [0.0; 3], 3.0, 100);
    event.cancelled = true;
    pearl.discard(host);
}

struct GapingVoid {
    age: AttachmentKey<i32>,
}

#[mod_api::sunrise_part]
impl EntityPart for GapingVoid {
    fn general_entity_tick(&self, event: &mut GeneralEntityTickEvent<'_>) {
        let Some((entity, center)) = event
            .subject
            .with_view(|view| (view.handle(), view.position()))
        else {
            return;
        };
        let host = event.subject.host();
        let Some(level) = entity.level(host) else {
            return;
        };
        let holder = Holder::Entity(entity.id());
        let Ok(age) = self.age.get(host, holder, |age| *age) else {
            return;
        };
        let (next_age, breaks_blocks) = advance(age);
        let cfg = config::current();

        if let Some(next_age) = next_age {
            if self.age.set(host, holder, next_age).is_err() {
                return;
            }
            if age == 0 {
                level.play_sound(
                    host,
                    "avaritia:gaping_void",
                    center,
                    SoundSource::Hostile,
                    8.0,
                    1.0,
                    None,
                );
            }
        } else {
            collapse(host, level, entity, center, &cfg);
            entity.discard(host);
            return;
        }

        // The orbit's portal particles are the client's own (`client_tick`), from the synced age.
        let radius = void_scale(f64::from(age)) * 0.5;
        pull_entities(host, level, entity, center, radius);
        if cfg.endest_griefing && breaks_blocks {
            break_blocks(
                host,
                level,
                entity,
                center,
                radius * COLLAPSE,
                cfg.endest_tile_griefing,
            );
        }
    }
}

fn pull_entities(
    host: &mut dyn ServerHost,
    level: LevelRef,
    void: EntityRef,
    center: [f64; 3],
    radius: f64,
) {
    let mut nearby = Vec::new();
    let _ = level.visit_entities_in(
        host,
        center.map(|p| p - PULL_RANGE),
        center.map(|p| p + PULL_RANGE),
        &mut |entity| {
            if entity != void {
                nearby.push(entity);
            }
            ControlFlow::Continue(())
        },
    );

    for entity in nearby {
        let Some(pos) = entity.position(host) else {
            continue;
        };
        let offset = std::array::from_fn(|axis| center[axis] - pos[axis]);
        let distance = length(offset);
        let living = host.living(entity);
        let player = living.and_then(|living| living.player(host));
        let creative =
            player.is_some_and(|player| player.game_mode(host) == Some(GameMode::Creative));
        let creative_flight = creative
            && player
                .and_then(|player| player.abilities(host))
                .is_some_and(|abilities| abilities.flying);
        if !creative_flight && let Some(pull) = pull_vector(offset, radius) {
            if entity.push(host, pull).is_ok() && player.is_some() {
                let _ = entity.sync_velocity(host);
            }
        }
        let damage = void_damage(distance, radius);
        if living.is_some() && !creative && damage > 0.0 {
            entity.hurt(host, "minecraft:out_of_world", damage, None, None);
        }
    }
}

/// The player who threw the pearl (the Void's owner, as `impact` spawned it), if they are here in the Void's level.
fn thrower(host: &dyn Host, void: EntityRef) -> Option<PlayerRef> {
    host.living(void.owner(host)?)?.player(host)
}

/// The Void's destruction asks the thrower's break checks, the server's `break_block` vetoes (protection mods) and
/// vanilla's spawn protection for the thrower for each block, as the thrower breaking it would. Java breaks without asking; a Void with no thrower here (gone,
/// in another level, or none) breaks nothing.
fn break_blocks(
    host: &mut dyn ServerHost,
    level: LevelRef,
    void: EntityRef,
    center: [f64; 3],
    reach: f64,
    tile_griefing: bool,
) {
    let Some(thrower) = thrower(&*host, void) else {
        return;
    };
    let origin = center.map(|p| p.floor() as i32);
    let range = reach.round() as i32;
    for y in -range..=range {
        for z in -range..=range {
            for x in -range..=range {
                if f64::from(x * x + y * y + z * z) > reach * reach {
                    continue;
                }
                let pos = [origin[0] + x, origin[1] + y, origin[2] + z];
                let Some(state) = level.block_state(host, pos) else {
                    continue;
                };
                if host.block_states().is_air(state) != Some(false)
                    || !block_can_break(host, level, pos, state, tile_griefing)
                {
                    continue;
                }
                let resistance = level.explosion_resistance(
                    host,
                    pos,
                    Some(void),
                    center,
                    BLAST_RADIUS,
                    true,
                    ExplosionInteraction::Block,
                );
                if !matches!(resistance, Some(ExplosionResistance::Resists(value)) if value <= 10.0)
                {
                    continue;
                }
                if crate::gear::tools::break_refused(host, thrower, pos) {
                    continue;
                }
                let drop = level
                    .with_random(host, |rng| rng.next_float() < 0.9)
                    .unwrap_or(false);
                let _ = level.destroy_block(host, pos, drop, None, None, false);
            }
        }
    }
}

fn block_can_break(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    tile_griefing: bool,
) -> bool {
    host.block_states()
        .destroy_speed(state)
        .is_some_and(|hardness| hardness >= 0.0)
        && (tile_griefing || host.block_entity(level, pos).is_none())
}

struct Collapse {
    level: LevelRef,
    center: [f64; 3],
    tile_griefing: bool,
    thrower: Option<PlayerRef>,
}

thread_local! {
    // The detonate hook runs synchronously inside explode and only supplies the level and center.
    static COLLAPSE_BLAST: Cell<Option<Collapse>> = const { Cell::new(None) };
}

fn collapse(
    host: &mut dyn ServerHost,
    level: LevelRef,
    void: EntityRef,
    center: [f64; 3],
    cfg: &config::Config,
) {
    struct RestoreBlast(Option<Collapse>);
    impl Drop for RestoreBlast {
        fn drop(&mut self) {
            COLLAPSE_BLAST.set(self.0.take());
        }
    }
    let _scope = RestoreBlast(COLLAPSE_BLAST.replace(Some(Collapse {
        level,
        center,
        tile_griefing: cfg.endest_tile_griefing,
        thrower: thrower(&*host, void),
    })));
    let interaction = if cfg.endest_griefing {
        ExplosionInteraction::Block
    } else {
        ExplosionInteraction::None
    };
    let _ = level.explode(
        host,
        Some(void),
        center,
        BLAST_RADIUS,
        true,
        interaction,
        ExplosionSettings::default(),
    );
}

pub(crate) fn filter_collapse(host: &mut dyn ServerHost, event: &mut ExplosionDetonateEvent<'_>) {
    let Some(blast) = COLLAPSE_BLAST.take() else {
        return;
    };
    if Some(blast.level) != host.level(event.dimension) || blast.center != event.center {
        COLLAPSE_BLAST.set(Some(blast));
        return;
    }
    // Keep the air cells the explosion uses to place fire. A thrower here has their break vetoes and spawn protection
    // asked, as for the Void's own destruction (a veto drops the block; no answer leaves the explosion's own rules); without a thrower
    // it is an ordinary explosion under the server's explosion rules.
    event.blocks.retain(|&pos| {
        let Some(state) = blast.level.block_state(host, pos) else {
            return false;
        };
        if host.block_states().is_air(state) == Some(true) {
            return true;
        }
        block_can_break(host, blast.level, pos, state, blast.tile_griefing)
            && blast
                .thrower
                .is_none_or(|p| crate::gear::tools::break_canceled(host, p, pos) != Some(true))
    });
}

/// One orbit particle from two random floats in `0..1`: a point on the sphere of radius `size` and its direction out
/// from the centre. The original passes the angles (0..180 and 0..360) straight to Vec3's radian rotations.
fn orbit_particle(a: f32, b: f32, size: f64) -> ([f64; 3], [f64; 3]) {
    let (sin_y, cos_y) = (a * 180.0).sin_cos();
    let (sin_x, cos_x) = (b * 360.0).sin_cos();
    let unit = [f64::from(sin_y), f64::from(cos_y * sin_x), f64::from(cos_y * cos_x)];
    let offset = unit.map(|p| p * size);
    let distance = length(offset);
    let direction = if distance < 1e-4 { [0.0; 3] } else { offset.map(|p| p / distance) };
    (offset, direction)
}

/// The client's random for the orbit (xorshift; the look is all that depends on it).
static ORBIT_RANDOM: Mutex<u64> = Mutex::new(0x9E37_79B9_7F4A_7C15);

fn next_float(state: &mut u64) -> f32 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 40) as f32 / (1u64 << 24) as f32
}

/// The local player's client tick: each Gaping Void within 32 blocks gets its 50 portal particles on the sphere of
/// its current size, as the server's `ServerLevel.sendParticles` with count 0 had them (velocity = direction × 4.5).
/// Java spawned them on the client too (`worldObj.spawnParticle`); nothing goes over the network.
pub(crate) fn client_tick(host: &mut dyn ClientHost, player: PlayerRef) {
    if host.local_player().is_none_or(|p| p.uuid() != player.uuid()) {
        return;
    }
    let Some((age_key, portal)) = CLIENT.get() else { return };
    let h: &dyn Host = &*host;
    let (Some(level), Some(at)) = (player.level(h), player.entity().position(h)) else { return };
    let mut voids = Vec::new();
    {
        // A void that resolved once and no longer does has left the client; one not yet resolved may not have joined.
        let mut ids = CLIENT_VOIDS.lock().unwrap_or_else(|e| e.into_inner());
        ids.retain_mut(|(id, seen, _)| match h.entity(*id) {
            Some(entity) => {
                *seen = true;
                let near = entity.position(h).is_some_and(|p| (0..3).all(|axis| (p[axis] - at[axis]).abs() <= PARTICLE_RANGE));
                if near && entity.level(h) == Some(level) {
                    voids.push(entity);
                }
                true
            }
            None => !*seen,
        });
    }
    let mut snapshots = Vec::with_capacity(voids.len());
    for void in voids {
        let Some(center) = void.position(&*host) else { continue };
        let host_any: &mut dyn Host = &mut *host;
        let Ok(age) = age_key.get(host_any, Holder::Entity(void.id()), |age| *age) else { continue };
        {
            let mut ids = CLIENT_VOIDS.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(entry) = ids.iter_mut().find(|(known, _, _)| *known == void.id()) {
                entry.2 = age;
            }
        }
        snapshots.push(VoidSnapshot { pos: center, age });
        let size = void_scale(f64::from(age)) * 0.5 - 0.2;
        let mut rng = ORBIT_RANDOM.lock().unwrap_or_else(|e| e.into_inner());
        for _ in 0..ORBIT_PARTICLES {
            let (a, b) = (next_float(&mut rng), next_float(&mut rng));
            let (offset, direction) = orbit_particle(a, b, size);
            let pos = std::array::from_fn(|axis| center[axis] + offset[axis]);
            let _ = host.add_particle(portal, pos, direction.map(|d| d * 4.5));
        }
    }
    *NEARBY_VOIDS.lock().unwrap_or_else(|e| e.into_inner()) = snapshots;
}

/// Collects live Gaping Voids in the local player's level (resolving tracked entity IDs directly so frame 0 and
/// voids whose 0.1-block center is outside the entity frustum are always included), updates the fullscreen fade ARGB,
/// and draws each void's halo billboard and 3D tessellated sphere through `WorldDrawContext`.
pub(crate) fn submit_world_voids(
    host: &dyn ClientHost,
    event: &mut SubmitCustomGeometryEvent<'_>,
    render: &VoidRenderState,
) {
    let camera = event.view.camera_position();
    let partial = f64::from(event.view.partial_tick);
    let h: &dyn Host = host;
    let player_level = host.local_player().and_then(|p| p.entity().level(h));

    let mut active: Vec<VoidSnapshot> = Vec::new();
    {
        let ids = CLIENT_VOIDS.lock().unwrap_or_else(|e| e.into_inner());
        for &(id, _, age) in ids.iter() {
            let Some(entity) = h.entity(id) else { continue };
            if player_level.is_some() && entity.level(h) != player_level {
                continue;
            }
            if let Some(pos) = entity.position(h) {
                active.push(VoidSnapshot { pos, age });
            }
        }
    }
    if active.is_empty() {
        let cached = NEARBY_VOIDS.lock().unwrap_or_else(|e| e.into_inner());
        active.extend(cached.iter().copied());
    }

    let argb = combine_fades(active.iter().map(|v| {
        let offset = std::array::from_fn(|axis| v.pos[axis] - camera[axis]);
        fade_argb(f64::from(v.age) + partial, length(offset))
    }));
    VOID_FADE_ARGB.store(argb, Ordering::Relaxed);

    if active.is_empty() {
        return;
    }

    let (core_pipeline, halo_pipeline) = render.pipelines();
    let (Some(core_pipeline), Some(halo_pipeline)) = (core_pipeline, halo_pipeline) else {
        return;
    };
    let Ok(halo_tex_id) = Identifier::parse(HALO_TEXTURE_ID) else { return };
    let mesh = unit_sphere();
    let halo_indices = quad_index_bytes();

    for v in active {
        let age = f64::from(v.age) + partial;
        let scale = void_scale(age);
        if scale <= 0.0 {
            continue;
        }
        let rel = [
            (v.pos[0] - camera[0]) as f32,
            (v.pos[1] - camera[1]) as f32,
            (v.pos[2] - camera[2]) as f32,
        ];
        let dist = length([
            v.pos[0] - camera[0],
            v.pos[1] - camera[1],
            v.pos[2] - camera[2],
        ]);
        let glow = void_glow(age) as f32;

        // 1. Halo billboard in the equatorial plane perpendicular to the void->camera ray (`RenderGapingVoid.java:58-93`).
        let to_camera = [-rel[0], -rel[1], -rel[2]];
        let (right, up) = void_basis_toward(to_camera);
        let half_halo = halo_radius(scale, dist) as f32;
        let halo_vbytes = pack_halo_vertices(rel, right, up, half_halo, glow);
        let halo_bindings =
            DrawBindings::new().texture("haloTexture", TextureSource::StandaloneTexture(&halo_tex_id));
        if let Err(err) = event.draw.draw_vertices(
            halo_pipeline,
            &[&halo_vbytes],
            Some((IndexFormat::Uint16, &halo_indices)),
            MeshDraw::indexed(0..6, 0),
            &halo_bindings,
        ) {
            render.warn_once("halo", err);
        }

        // 2. Opaque 3D tessellated sphere of radius `0.5 * scale` (`RenderGapingVoid.java:95-100`).
        let core_vbytes = pack_sphere_vertices(&mesh.vertices, rel, scale as f32, glow);
        if let Err(err) = event.draw.draw_vertices(
            core_pipeline,
            &[&core_vbytes],
            Some((IndexFormat::Uint16, &mesh.index_bytes)),
            MeshDraw::indexed(0..mesh.index_count, 0),
            &DrawBindings::EMPTY,
        ) {
            render.warn_once("core", err);
        }
    }
}

/// Registers the `avaritia:gaping_void_fade` HUD layer (`GuiLayerPlacement::BelowAll`, matching Java drawing the
/// fade in the world pass underneath the HUD, and still dispatching under F1).
pub(crate) fn register_fade_layer(event: &mut RegisterGuiLayersEvent<'_>) {
    event.layers.register(
        FADE_LAYER_ID.into(),
        GuiLayerPlacement::BelowAll,
        Box::new(|host, draw| {
            if host.local_player().is_none() {
                // Out of a world: forget the last world's voids so none flashes on the next join.
                VOID_FADE_ARGB.store(0, Ordering::Relaxed);
                NEARBY_VOIDS.lock().unwrap_or_else(|e| e.into_inner()).clear();
                CLIENT_VOIDS.lock().unwrap_or_else(|e| e.into_inner()).clear();
                return;
            }
            let argb = VOID_FADE_ARGB.load(Ordering::Relaxed);
            if (argb >> 24) != 0 {
                let [w, h] = draw.size();
                draw.fill([0.0, 0.0, w, h], argb);
            }
        }),
    );
}

fn length(vector: [f64; 3]) -> f64 {
    vector
        .into_iter()
        .map(|value| value * value)
        .sum::<f64>()
        .sqrt()
}

fn advance(age: i32) -> (Option<i32>, bool) {
    if age >= LIFETIME {
        (None, false)
    } else {
        (Some(age + 1), age % 10 == 0)
    }
}

fn void_scale(age: f64) -> f64 {
    let life = age.clamp(0.0, f64::from(LIFETIME)) / f64::from(LIFETIME);
    let ease = |time: f64| (1.0 - (time - 1.0).powi(2)).sqrt();
    10.0 * if life < COLLAPSE {
        0.005 + ease(life / COLLAPSE) * 0.995
    } else {
        ease((1.0 - life) / (1.0 - COLLAPSE))
    }
}

fn pull_vector(offset: [f64; 3], radius: f64) -> Option<[f64; 3]> {
    let distance = length(offset);
    if distance == 0.0 || distance >= PULL_RANGE {
        return None;
    }
    let strength = (1.0 - distance / PULL_RANGE).powi(2) * 0.075 * radius;
    Some(offset.map(|delta| delta / distance * strength))
}

fn void_damage(distance: f64, radius: f64) -> f32 {
    if distance <= radius * COLLAPSE {
        3.0
    } else {
        0.0
    }
}

/// `RenderGapingVoid.setColour`: white flash at birth (`life < 1/30`) and collapse (`life > 0.95`), black in between.
pub(crate) fn void_glow(age: f64) -> f64 {
    let life = age.clamp(0.0, f64::from(LIFETIME)) / f64::from(LIFETIME);
    ((life - COLLAPSE) / (1.0 - COLLAPSE))
        .max(0.0)
        .max(1.0 - life * 30.0)
        .clamp(0.0, 1.0)
}

/// `RenderGapingVoid.java:40-41`: `(fullfadedist, fadedist)` for a void of `scale`.
pub(crate) fn fade_distances(scale: f64) -> (f64, f64) {
    let full = 0.6 * scale;
    (full, full + 1.5)
}

/// `RenderGapingVoid.java:104-109`: smoothstep fullscreen fade alpha for camera `distance` and void `scale`.
pub(crate) fn fade_alpha(distance: f64, scale: f64) -> f64 {
    if scale <= 0.0 {
        return 0.0;
    }
    let (full, fade) = fade_distances(scale);
    if distance > fade {
        return 0.0;
    }
    if distance < full {
        return 1.0;
    }
    let t = (1.0 - (distance - full) / (fade - full)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Fullscreen fade ARGB (`0xAARRGGBB`) for a single Gaping Void at `age` and camera `distance`.
pub(crate) fn fade_argb(age: f64, distance: f64) -> u32 {
    let alpha = fade_alpha(distance, void_scale(age));
    let a = (alpha * 255.0).round().clamp(0.0, 255.0) as u32;
    if a == 0 {
        return 0;
    }
    let c = (void_glow(age) * 255.0).round().clamp(0.0, 255.0) as u32;
    (a << 24) | (c * 0x010101)
}

/// Composites multiple grayscale fade ARGB overlays using standard source-over blending.
pub(crate) fn combine_fades(fades: impl IntoIterator<Item = u32>) -> u32 {
    let mut dst_a = 0.0_f64;
    let mut dst_c = 0.0_f64;
    for argb in fades {
        let sa = f64::from(argb >> 24) / 255.0;
        if sa <= 0.0 {
            continue;
        }
        let sc = f64::from(argb & 0xFF) / 255.0;
        let out_a = sa + dst_a * (1.0 - sa);
        if out_a > 0.0 {
            dst_c = (sc * sa + dst_c * dst_a * (1.0 - sa)) / out_a;
            dst_a = out_a;
        }
    }
    let a = (dst_a * 255.0).round().clamp(0.0, 255.0) as u32;
    if a == 0 {
        return 0;
    }
    let c = (dst_c * 255.0).round().clamp(0.0, 255.0) as u32;
    (a << 24) | (c * 0x010101)
}

/// `RenderGapingVoid.java:43-56`: halo billboard half-extent for a void of `scale` at camera `distance`.
pub(crate) fn halo_radius(scale: f64, distance: f64) -> f64 {
    if scale <= 0.0 {
        return 0.0;
    }
    let haloscaledist = 2.2 * scale;
    let mut r = 0.58 * scale;
    if distance <= haloscaledist {
        let close = ((haloscaledist - distance) / haloscaledist).clamp(0.0, 1.0);
        r *= 1.0 + close.powi(4) * 1.5;
    }
    r
}

/// Orthonormal `(right, up)` basis in the plane perpendicular to `to_camera` (the equatorial plane of Java's
/// `RenderGapingVoid.java:58-76`), with a safe fallback when looking straight along +/-Y or at zero distance.
pub(crate) fn void_basis_toward(to_camera: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let len = (to_camera[0] * to_camera[0] + to_camera[1] * to_camera[1] + to_camera[2] * to_camera[2]).sqrt();
    if len < 1e-6 {
        return ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    }
    let n = [to_camera[0] / len, to_camera[1] / len, to_camera[2] / len];
    let ref_up = if n[1].abs() > 0.999 {
        [0.0f32, 0.0, 1.0]
    } else {
        [0.0f32, 1.0, 0.0]
    };
    let rx = ref_up[1] * n[2] - ref_up[2] * n[1];
    let ry = ref_up[2] * n[0] - ref_up[0] * n[2];
    let rz = ref_up[0] * n[1] - ref_up[1] * n[0];
    let rlen = (rx * rx + ry * ry + rz * rz).sqrt();
    let right = [rx / rlen, ry / rlen, rz / rlen];
    let up = [
        n[1] * right[2] - n[2] * right[1],
        n[2] * right[0] - n[0] * right[2],
        n[0] * right[1] - n[1] * right[0],
    ];
    (right, up)
}

/// Tessellated UV-sphere of radius `0.5` (matching `hemisphere.obj`'s `0.5` radius before `glScaled(scale, scale, scale)`).
pub(crate) fn build_unit_sphere(stacks: usize, slices: usize) -> (Vec<[f32; 3]>, Vec<u16>) {
    let mut vertices = Vec::with_capacity((stacks + 1) * (slices + 1));
    for stack in 0..=stacks {
        let phi = PI * (stack as f64) / (stacks as f64);
        let (sin_phi, cos_phi) = phi.sin_cos();
        let y = (0.5 * cos_phi) as f32;
        let r = 0.5 * sin_phi;
        for slice in 0..=slices {
            let theta = TAU * (slice as f64) / (slices as f64);
            let (sin_t, cos_t) = theta.sin_cos();
            vertices.push([(r * cos_t) as f32, y, (r * sin_t) as f32]);
        }
    }
    let stride = slices + 1;
    let mut indices = Vec::with_capacity(stacks * slices * 6);
    for stack in 0..stacks {
        for slice in 0..slices {
            let i0 = (stack * stride + slice) as u16;
            let i1 = i0 + 1;
            let i2 = ((stack + 1) * stride + slice) as u16;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
        }
    }
    (vertices, indices)
}

struct CachedSphere {
    vertices: Vec<[f32; 3]>,
    index_bytes: Vec<u8>,
    index_count: u32,
}

fn unit_sphere() -> &'static CachedSphere {
    static SPHERE: OnceLock<CachedSphere> = OnceLock::new();
    SPHERE.get_or_init(|| {
        let (vertices, indices) = build_unit_sphere(SPHERE_STACKS, SPHERE_SLICES);
        let mut index_bytes = Vec::with_capacity(indices.len() * 2);
        for idx in &indices {
            index_bytes.extend_from_slice(&idx.to_le_bytes());
        }
        CachedSphere {
            vertices,
            index_bytes,
            index_count: indices.len() as u32,
        }
    })
}

fn quad_index_bytes() -> [u8; 12] {
    let indices: [u16; 6] = [0, 1, 2, 0, 2, 3];
    let mut out = [0u8; 12];
    for (i, idx) in indices.iter().enumerate() {
        out[i * 2..(i + 1) * 2].copy_from_slice(&idx.to_le_bytes());
    }
    out
}

/// Packs scaled sphere vertices (`Position` Float32x3 + `Color` Float32x4 = 28 bytes/vertex).
pub(crate) fn pack_sphere_vertices(
    unit_verts: &[[f32; 3]],
    center: [f32; 3],
    scale: f32,
    glow: f32,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(unit_verts.len() * 28);
    for v in unit_verts {
        let vals: [f32; 7] = [
            center[0] + v[0] * scale,
            center[1] + v[1] * scale,
            center[2] + v[2] * scale,
            glow,
            glow,
            glow,
            1.0,
        ];
        for f in vals {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
    out
}

/// Packs the 4 corners of the halo billboard (`Position` Float32x3 + `UV0` Float32x2 + `Color` Float32x4 = 36 bytes/vertex).
pub(crate) fn pack_halo_vertices(
    center: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    half: f32,
    glow: f32,
) -> [u8; 4 * 36] {
    let corners: [([f32; 3], [f32; 2]); 4] = [
        (
            [
                center[0] - right[0] * half + up[0] * half,
                center[1] - right[1] * half + up[1] * half,
                center[2] - right[2] * half + up[2] * half,
            ],
            [0.0, 0.0],
        ),
        (
            [
                center[0] - right[0] * half - up[0] * half,
                center[1] - right[1] * half - up[1] * half,
                center[2] - right[2] * half - up[2] * half,
            ],
            [0.0, 1.0],
        ),
        (
            [
                center[0] + right[0] * half - up[0] * half,
                center[1] + right[1] * half - up[1] * half,
                center[2] + right[2] * half - up[2] * half,
            ],
            [1.0, 1.0],
        ),
        (
            [
                center[0] + right[0] * half + up[0] * half,
                center[1] + right[1] * half + up[1] * half,
                center[2] + right[2] * half + up[2] * half,
            ],
            [1.0, 0.0],
        ),
    ];
    let mut out = [0u8; 4 * 36];
    for (vi, (p, uv)) in corners.iter().enumerate() {
        let base = vi * 36;
        let vals: [f32; 9] = [p[0], p[1], p[2], uv[0], uv[1], glow, glow, glow, 1.0];
        for (fi, val) in vals.iter().enumerate() {
            out[base + fi * 4..base + (fi + 1) * 4].copy_from_slice(&val.to_le_bytes());
        }
    }
    out
}

/// World render pipelines for the Gaping Void's 3D sphere core (`avaritia:gaping_void_core`) and
/// halo billboard (`avaritia:gaping_void_halo`).
pub(crate) struct VoidRenderState {
    core: Mutex<Option<RenderPipelineRef>>,
    halo: Mutex<Option<RenderPipelineRef>>,
    warned_draw_err: AtomicBool,
}

impl Default for VoidRenderState {
    fn default() -> Self {
        Self {
            core: Mutex::new(None),
            halo: Mutex::new(None),
            warned_draw_err: AtomicBool::new(false),
        }
    }
}

impl VoidRenderState {
    pub(crate) fn register_pipelines(&self, event: &mut RegisterRenderPipelinesEvent<'_>) {
        if let (Ok(id), Ok(shader), Ok(fmt)) = (
            Identifier::parse(CORE_PIPELINE_ID),
            Identifier::parse(CORE_SHADER_ID),
            VertexFormat::builder(VertexStepMode::Vertex)
                .attribute("Position", VertexAttributeFormat::Float32x3)
                .attribute("Color", VertexAttributeFormat::Float32x4)
                .build(),
        ) {
            event.register(
                RenderPipeline::new(id, shader, PipelineBlend::Opaque, WorldDepth::Tested)
                    .depth_write(true)
                    .cull(false)
                    .topology(PrimitiveTopology::Triangles)
                    .vertex_binding(0, fmt),
            );
        }

        if let (Ok(id), Ok(shader), Ok(fmt)) = (
            Identifier::parse(HALO_PIPELINE_ID),
            Identifier::parse(HALO_SHADER_ID),
            VertexFormat::builder(VertexStepMode::Vertex)
                .attribute("Position", VertexAttributeFormat::Float32x3)
                .attribute("UV0", VertexAttributeFormat::Float32x2)
                .attribute("Color", VertexAttributeFormat::Float32x4)
                .build(),
        ) {
            let sampler = Sampler::new(SamplerFilter::Linear, SamplerAddress::ClampToEdge);
            event.register(
                RenderPipeline::new(id, shader, PipelineBlend::Translucent, WorldDepth::Tested)
                    .depth_write(false)
                    .cull(false)
                    .topology(PrimitiveTopology::Triangles)
                    .vertex_binding(0, fmt)
                    .sampler("haloTexture", sampler),
            );
        }
    }

    pub(crate) fn resolve(&self, assets: &dyn RenderAssets) {
        if let Ok(id) = Identifier::parse(CORE_PIPELINE_ID) {
            let handle = assets.render_pipeline(&id).ok();
            if let Ok(mut guard) = self.core.lock() {
                *guard = handle;
            }
        }
        if let Ok(id) = Identifier::parse(HALO_PIPELINE_ID) {
            let handle = assets.render_pipeline(&id).ok();
            if let Ok(mut guard) = self.halo.lock() {
                *guard = handle;
            }
        }
    }

    fn pipelines(&self) -> (Option<RenderPipelineRef>, Option<RenderPipelineRef>) {
        let core = self.core.lock().ok().and_then(|g| *g);
        let halo = self.halo.lock().ok().and_then(|g| *g);
        (core, halo)
    }

    fn warn_once(&self, part: &str, err: PipelineDrawError) {
        if !self.warned_draw_err.swap(true, Ordering::Relaxed) {
            eprintln!("[avaritia] gaping_void {part} draw_vertices failed: {err:?}");
        }
    }
}

/// Entity renderer registered for `avaritia:gaping_void`: discovers live void entities and records
/// their synced age so `submit_world_voids` draws the real 3D sphere and halo through `WorldDrawContext`
/// (and `client_tick` spawns orbit particles). No atlas-disk quads are submitted here.
pub(crate) struct Renderer(pub AttachmentKey<i32>);

impl EntityRenderer for Renderer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        _draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let age = entity
            .attachments
            .as_ref()
            .and_then(|snapshot| snapshot.get(&self.0).ok().flatten())
            .copied()
            .unwrap_or_default();
        note_drawn(entity.id, age);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_particles_lie_on_the_sphere_and_point_out() {
        let mut state = 1u64;
        for _ in 0..200 {
            let (a, b) = (next_float(&mut state), next_float(&mut state));
            assert!((0.0..1.0).contains(&a) && (0.0..1.0).contains(&b));
            let (offset, direction) = orbit_particle(a, b, 2.5);
            assert!((length(offset) - 2.5).abs() < 1e-5);
            assert!((length(direction) - 1.0).abs() < 1e-5);
        }
        let (offset, direction) = orbit_particle(0.3, 0.7, 0.0);
        assert_eq!((offset, direction), ([0.0; 3], [0.0; 3]));
    }

    #[test]
    fn void_grows_and_collapses_at_the_java_ages() {
        assert_eq!(void_scale(0.0), 0.05);
        assert_eq!(void_scale(186.0 * COLLAPSE), 10.0);
        assert!(void_scale(185.0) < void_scale(177.0));
        assert_eq!(void_scale(186.0), 0.0);
        assert_eq!(advance(0), (Some(1), true));
        assert_eq!(advance(170), (Some(171), true));
        assert_eq!(advance(185), (Some(186), false));
        assert_eq!(advance(186), (None, false));
    }

    #[test]
    fn pull_is_radial_quadratic_and_zero_at_the_center_and_edge() {
        assert_eq!(pull_vector([0.0; 3], 5.0), None);
        assert_eq!(pull_vector([20.0, 0.0, 0.0], 5.0), None);
        assert_eq!(pull_vector([20.001, 0.0, 0.0], 5.0), None);
        let pull = pull_vector([0.0, 6.0, -8.0], 5.0).unwrap();
        assert!((pull[1] - 0.05625).abs() < 1e-12);
        assert!((pull[2] + 0.075).abs() < 1e-12);
        assert_eq!(pull_vector([10.0, 0.0, 0.0], 2.0).unwrap()[0], 0.0375);
    }

    #[test]
    fn damage_is_three_inside_the_age_dependent_radius() {
        let early = void_scale(0.0) * 0.5;
        let full = void_scale(186.0 * COLLAPSE) * 0.5;
        assert_eq!(void_damage(0.0, early), 3.0);
        assert_eq!(void_damage(1.0, early), 0.0);
        assert_eq!(void_damage(4.75, full), 3.0);
        assert_eq!(void_damage(4.751, full), 0.0);
    }

    #[test]
    fn fullscreen_fade_follows_java_smoothstep_and_glow_curve() {
        // At peak size (scale = 10.0), fullfadedist = 6.0 and fadedist = 7.5.
        let peak_age = f64::from(LIFETIME) * COLLAPSE;
        assert_eq!(fade_distances(10.0), (6.0, 7.5));
        assert_eq!(fade_alpha(0.0, 10.0), 1.0);
        assert_eq!(fade_alpha(5.99, 10.0), 1.0);
        assert_eq!(fade_alpha(6.0, 10.0), 1.0);
        // Midpoint of [6.0, 7.5] is 6.75 -> smoothstep(0.5) == 0.5.
        assert!((fade_alpha(6.75, 10.0) - 0.5).abs() < 1e-12);
        assert_eq!(fade_alpha(7.5, 10.0), 0.0);
        assert_eq!(fade_alpha(7.51, 10.0), 0.0);
        assert_eq!(fade_alpha(0.0, 0.0), 0.0);

        // Birth flash (age 0) is white; mid-life (age 90) is pitch black; collapse (age 186) is white.
        assert_eq!(void_glow(0.0), 1.0);
        assert_eq!(void_glow(90.0), 0.0);
        assert_eq!(void_glow(f64::from(LIFETIME)), 1.0);

        // Inside full fade at mid-life: opaque black (0xFF00_0000).
        assert_eq!(fade_argb(90.0, 1.0), 0xFF00_0000);
        // Inside full fade at birth: opaque white (0xFFFF_FFFF).
        assert_eq!(fade_argb(0.0, 0.0), 0xFFFF_FFFF);
        // Outside fade range: transparent (0).
        assert_eq!(fade_argb(peak_age, 8.0), 0);

        // Combining fades: single void unchanged; empty is 0; two overlapping black fades intensify alpha.
        assert_eq!(combine_fades([]), 0);
        assert_eq!(combine_fades([0x8000_0000]), 0x8000_0000);
        let combined = combine_fades([0x8000_0000, 0x8000_0000]);
        assert!((combined >> 24) > 0xB0 && (combined & 0x00FF_FFFF) == 0);
    }

    #[test]
    fn unit_sphere_has_radius_half_and_valid_triangle_indices() {
        let (verts, indices) = build_unit_sphere(SPHERE_STACKS, SPHERE_SLICES);
        assert_eq!(verts.len(), (SPHERE_STACKS + 1) * (SPHERE_SLICES + 1));
        assert_eq!(indices.len(), SPHERE_STACKS * SPHERE_SLICES * 6);
        assert_eq!(indices.len() % 3, 0);
        for v in &verts {
            let r = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            assert!((r - 0.5).abs() < 1e-5, "vertex {v:?} has radius {r}");
        }
        // North and south poles at y = +0.5 and -0.5.
        assert!((verts[0][1] - 0.5).abs() < 1e-6);
        assert!((verts.last().unwrap()[1] + 0.5).abs() < 1e-6);
        for &idx in &indices {
            assert!((idx as usize) < verts.len(), "index {idx} out of bounds");
        }
    }

    #[test]
    fn halo_radius_matches_java_close_quartic_curve() {
        assert_eq!(halo_radius(0.0, 5.0), 0.0);
        // Farther than 2.2 * scale: exact 0.58 * scale.
        assert!((halo_radius(10.0, 25.0) - 5.8).abs() < 1e-12);
        assert!((halo_radius(10.0, 22.0) - 5.8).abs() < 1e-12);
        // Halfway inside haloscaledist (distance = 1.1 * scale): close = 0.5, 1 + 1.5 * 0.5^4 = 1.09375.
        assert!((halo_radius(10.0, 11.0) - 5.8 * 1.09375).abs() < 1e-12);
        // At distance 0: close = 1.0 -> 2.5 * 0.58 * scale = 1.45 * scale.
        assert!((halo_radius(10.0, 0.0) - 14.5).abs() < 1e-12);
    }

    #[test]
    fn void_basis_is_orthonormal_and_perpendicular_to_camera_ray() {
        for ray in [
            [1.0f32, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
            [3.0, -4.0, 5.0],
            [0.0, 0.0, 0.0],
        ] {
            let (r, u) = void_basis_toward(ray);
            let rlen = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
            let ulen = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt();
            let dot_ru = r[0] * u[0] + r[1] * u[1] + r[2] * u[2];
            assert!((rlen - 1.0).abs() < 1e-5, "ray {ray:?} right len {rlen}");
            assert!((ulen - 1.0).abs() < 1e-5, "ray {ray:?} up len {ulen}");
            assert!(dot_ru.abs() < 1e-5, "ray {ray:?} dot(r,u)={dot_ru}");
            let ray_len = (ray[0] * ray[0] + ray[1] * ray[1] + ray[2] * ray[2]).sqrt();
            if ray_len > 1e-5 {
                let n = [ray[0] / ray_len, ray[1] / ray_len, ray[2] / ray_len];
                let dot_rn = r[0] * n[0] + r[1] * n[1] + r[2] * n[2];
                let dot_un = u[0] * n[0] + u[1] * n[1] + u[2] * n[2];
                assert!(dot_rn.abs() < 1e-5, "ray {ray:?} dot(r,n)={dot_rn}");
                assert!(dot_un.abs() < 1e-5, "ray {ray:?} dot(u,n)={dot_un}");
            }
        }
    }

    #[test]
    fn vertex_packers_emit_expected_strides_and_scaled_positions() {
        let (verts, _) = build_unit_sphere(4, 6);
        let packed = pack_sphere_vertices(&verts, [1.0, 2.0, 3.0], 10.0, 0.25);
        assert_eq!(packed.len(), verts.len() * 28);
        // First vertex is the north pole (0, 0.5, 0) -> (1, 7, 3) with color (0.25, 0.25, 0.25, 1.0).
        let f = |i: usize| f32::from_le_bytes(packed[i * 4..(i + 1) * 4].try_into().unwrap());
        assert!((f(0) - 1.0).abs() < 1e-5);
        assert!((f(1) - 7.0).abs() < 1e-5);
        assert!((f(2) - 3.0).abs() < 1e-5);
        assert!((f(3) - 0.25).abs() < 1e-6);
        assert!((f(6) - 1.0).abs() < 1e-6);

        let halo = pack_halo_vertices([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 5.8, 1.0);
        assert_eq!(halo.len(), 4 * 36);
        let hf = |i: usize| f32::from_le_bytes(halo[i * 4..(i + 1) * 4].try_into().unwrap());
        // Corner 0: (-5.8, +5.8, 0), UV (0, 0), RGBA (1, 1, 1, 1).
        assert!((hf(0) + 5.8).abs() < 1e-5);
        assert!((hf(1) - 5.8).abs() < 1e-5);
        assert!((hf(3) - 0.0).abs() < 1e-6);
        assert!((hf(4) - 0.0).abs() < 1e-6);
        assert!((hf(8) - 1.0).abs() < 1e-6);
    }
}
