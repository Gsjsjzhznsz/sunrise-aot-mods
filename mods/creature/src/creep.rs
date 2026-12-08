//! Creeping (SPECS §3.16): a small creature crawling by hand over the tops of blocks and up their sides, as a beetle or
//! a stick insect does: the ladybugs between flowers, the phasmids over the canopy and up the trunks. Unlike the small
//! crawlers' goal (`crawl`, walked by the engine's path finding), it moves itself, so it climbs.
//!
//! A mod gives a `Creeping` and adds `Creep::new(&HOW)` to its behaviours. A crawl picks a block top of its area (or a
//! point around where it is, for one with none), creeps straight toward it, and climbs while its target is above: up
//! the block in its way, or, under its target, up any side next to it (a trunk), through leaves as an insect goes
//! through foliage; then over the top. It pauses between crawls; while it pauses it doesn't claim, so the creature's
//! other behaviours (the small fliers' rest and flights) go on.
//!
//! A tree climber (`Creep::climber`: the phasmids) holds on to the side it is on, its belly to the bark, while it pauses or
//! keeps still, rather than dropping; under a target well above it, it first goes to the nearest trunk. Its renderer
//! draws it upright while it clings (`clinging`).
//!
//! A wall climber (`Creep::wall_climber`: the gecko) holds on to any solid side, not only bark, and goes under ceilings:
//! some of its crawls go up a wall to a spot on it, or up a wall into the corner with the ceiling and on across the
//! ceiling, upside down. While it holds on under one, `on_ceiling` tells its renderer; `side` tells which way the
//! side it holds on to is.

use mod_api::Host;

use crate::body::{Behaviour, Body, Vec3, World};
use crate::state::EntityMap;

/// How a creature creeps.
pub struct Creeping {
    /// Its speed on a top and up a side (blocks a tick); one that doesn't climb (a dung beetle) has 0 up a side and
    /// gives up at a wall.
    pub speed: f64,
    pub climb: f64,
    /// How long a crawl and a pause last (ticks).
    pub crawl: (i32, i32),
    pub pause: (i32, i32),
    /// How far around where it is it creeps when its area is empty (blocks).
    pub wander: f64,
    /// The blocks it may creep onto (their tops), from its mod (`creature::territory`'s area of a settled one, the
    /// leaves of a canopy); empty for anywhere around it. Asked at each crawl's start.
    pub area: fn(&dyn Host, u32) -> Vec<[i32; 3]>,
    /// Whether it may creep now (by day, not playing dead...).
    pub may: fn(&Body, &World<'_>) -> bool,
    /// The sound it now and then makes as it moves (a rustle of leaves), if any: one chance in `RUSTLE_ONE_IN` a tick.
    pub rustle: Option<&'static str>,
}

impl Creeping {
    /// Its neutral values, for a mod's literal to end with (`..Creeping::DEFAULT`): a field the library adds later then
    /// takes its default, and the mods built before go on building.
    pub const DEFAULT: Creeping = Creeping {
        speed: 0.0,
        climb: 0.0,
        crawl: (0, 0),
        pause: (0, 0),
        wander: 0.0,
        area: |_, _| Vec::new(),
        may: |_, _| true,
        rustle: None,
    };
}

/// How far from the bark a clinging creature's middle is held (blocks): a small creature's half width.
const CLING_GAP: f64 = 0.3;
/// How far it looks for a trunk to climb (blocks across), and how far above it a target sends it there (blocks).
const TRUNK_SEARCH: i32 = 4;
const WELL_ABOVE: f64 = 1.5;

/// The creatures clinging to a side now, and the side's direction (x, z): for their drawing (single player, as the
/// rest of the series: the behaviours and the renderer share the mob's id).
static CLINGING: EntityMap<[i32; 2]> = EntityMap::new();

/// The creatures holding on under a ceiling now, for their drawing.
static CEILING: EntityMap<()> = EntityMap::new();

/// Whether creature `id` clings to a side now (its renderer draws it upright, belly to the bark).
pub fn clinging(id: u32) -> bool {
    CLINGING.locked().contains_key(&id)
}

/// The side creature `id` clings to (x, z: the way to it), if it clings to one.
pub fn side(id: u32) -> Option<[i32; 2]> {
    CLINGING.locked().get(&id).copied()
}

/// Whether creature `id` holds on under a ceiling now, upside down (a wall climber).
pub fn on_ceiling(id: u32) -> bool {
    CEILING.locked().contains_key(&id)
}

/// It no longer clings (it let go, or it is gone).
pub fn let_go(id: u32) {
    CLINGING.locked().remove(&id);
    CEILING.locked().remove(&id);
}

/// `let_go`, and its gravity back: another behaviour of a climber's takes it down off a wall or a ceiling (the gecko's
/// hunt, its walk to food).
pub fn let_go_body(m: &mut Body) {
    if clinging(m.id) || on_ceiling(m.id) {
        let_go(m.id);
        m.no_gravity = false;
    }
}

/// The side next to `cell` (a block it can't walk through, at its feet), preferring the way it faces.
pub fn side_beside(cx: &World<'_>, cell: [i32; 3], yaw: f32) -> Option<[i32; 2]> {
    side_of(|p| !passable(cx, p), cell, yaw)
}

/// `side_beside`, the blocks' solidity told by `solid`.
fn side_of(solid: impl Fn([i32; 3]) -> bool, cell: [i32; 3], yaw: f32) -> Option<[i32; 2]> {
    let (s, c) = f64::from(yaw).to_radians().sin_cos();
    let facing = [(-s).round() as i32, c.round() as i32];
    std::iter::once(facing)
        .chain([[1, 0], [-1, 0], [0, 1], [0, -1]])
        .filter(|d| d[0].abs() + d[1].abs() == 1)
        .find(|d| solid([cell[0] + d[0], cell[1], cell[2] + d[1]]))
}

/// Holds `m` on the bark (a trunk, leaves) beside it, if there is some and nothing solid is under its feet: still, its belly to the bark (its
/// middle `CLING_GAP` from it), facing it. Whether it holds on; one that clung and has no side any more (its bark
/// broken) is let go, to fall.
pub fn hold_on(m: &mut Body, cx: &World<'_>) -> bool {
    hold(m, |p| is_bark(&cx.block(p)), |p| !passable(cx, p), CLING_GAP)
}

/// `hold_on` for a wall climber: any solid side (not water or lava), its middle `gap` from it; or, under a ceiling, on
/// it upside down (`hold_ceiling`).
pub fn hold_on_wall(m: &mut Body, cx: &World<'_>, gap: f64) -> bool {
    let solid = |p: [i32; 3]| holds(cx, p);
    // A wall up its whole length (drawn upright, its head `reach` over its feet), not one ending under its head.
    let head = head_of(m.position.y, gap);
    let wall = |p: [i32; 3]| holds(cx, p) && holds(cx, [p[0], head, p[2]]);
    hold_ceiling(m, solid, |p| passable(cx, p), gap) || hold(m, wall, solid, gap)
}

/// The block row of a wall climber's head when it holds on to a wall upright with its feet at `y`: its body is about
/// twice its `gap` long.
fn head_of(y: f64, gap: f64) -> i32 {
    (y + 2.0 * gap + 0.05).floor() as i32
}

/// Whether a wall climber holds on to block `p` (solid, not a liquid).
fn holds(cx: &World<'_>, p: [i32; 3]) -> bool {
    let name = cx.block(p);
    !passable(cx, p) && !name.is_empty() && name != "minecraft:water" && name != "minecraft:lava"
}

/// Holds `m` on the ceiling over it, upside down, if the block over its head (`gap` over its feet) is `solid` and its
/// own is `open`, nothing under its feet: still, its feet's height `gap` under the ceiling. Whether it holds on.
fn hold_ceiling(m: &mut Body, solid: impl Fn([i32; 3]) -> bool, open: impl Fn([i32; 3]) -> bool, gap: f64) -> bool {
    let (x, z) = (m.position.x.floor() as i32, m.position.z.floor() as i32);
    let top = (m.position.y + gap + 0.1).floor() as i32;
    let under =
        !m.on_ground && solid([x, top, z]) && open([x, top - 1, z]) && m.position.y + gap > f64::from(top) - 0.3;
    if !under {
        if CEILING.locked().remove(&m.id).is_some() {
            m.no_gravity = false;
        }
        return false;
    }
    m.no_gravity = true;
    m.velocity = Vec3::default();
    m.fall_distance = 0.0;
    m.position.y = f64::from(top) - gap;
    CLINGING.locked().remove(&m.id);
    CEILING.locked().insert(m.id, ());
    true
}

/// What a tree climber holds on to: a trunk's bark or leaves (not a wall, a fence or a plant its crawl doesn't know).
fn is_bark(name: &str) -> bool {
    is_trunk(name) || name.ends_with("leaves")
}

/// `hold_on`, the blocks' solidity told by `solid`, its middle `gap` from the bark.
fn hold(m: &mut Body, bark: impl Fn([i32; 3]) -> bool, solid: impl Fn([i32; 3]) -> bool, gap: f64) -> bool {
    let cell = [
        m.position.x.floor() as i32,
        (m.position.y + 0.05).floor() as i32,
        m.position.z.floor() as i32,
    ];
    // Only where it would fall: with ground under its feet it stands (and a creature just come out, not yet on the
    // ground, doesn't take the grass beside it for a trunk).
    let falls = !m.on_ground && !solid([cell[0], cell[1] - 1, cell[2]]);
    let side = falls.then(|| side_of(bark, cell, m.yaw)).flatten();
    let Some(d) = side else {
        if CLINGING.locked().remove(&m.id).is_some() {
            m.no_gravity = false;
        }
        return false;
    };
    pin(m, cell, d, gap);
    true
}

/// Holds `m` still against the side `d` (x, z) of `cell`, its middle `gap` from it, facing it.
fn pin(m: &mut Body, cell: [i32; 3], d: [i32; 2], gap: f64) {
    m.no_gravity = true;
    m.velocity = Vec3::default();
    m.fall_distance = 0.0;
    // Against the bark: the face of the side is the cell's edge that way.
    if d[0] != 0 {
        m.position.x = f64::from(cell[0]) + if d[0] > 0 { 1.0 - gap } else { gap };
    } else {
        m.position.z = f64::from(cell[2]) + if d[1] > 0 { 1.0 - gap } else { gap };
    }
    let yaw = face(d);
    m.yaw = yaw;
    m.body_yaw = yaw;
    m.head_yaw = yaw;
    CEILING.locked().remove(&m.id);
    CLINGING.locked().insert(m.id, d);
}

/// The side straight ahead along `dir` (x, z): its larger axis.
fn straight(dir: [f64; 2]) -> [i32; 2] {
    if dir[0].abs() >= dir[1].abs() {
        [if dir[0] < 0.0 { -1 } else { 1 }, 0]
    } else {
        [0, if dir[1] < 0.0 { -1 } else { 1 }]
    }
}

/// The yaw facing direction `d` (x, z).
fn face(d: [i32; 2]) -> f32 {
    (-f64::from(d[0])).atan2(f64::from(d[1])).to_degrees() as f32
}

/// The nearest trunk (a log) within `TRUNK_SEARCH` blocks across of `cell`, at its feet or a block up.
fn trunk_near(cx: &World<'_>, cell: [i32; 3]) -> Option<[f64; 3]> {
    trunk_in(|p| cx.block(p), cell)
}

/// `trunk_near`, the blocks named by `block`.
fn trunk_in(block: impl Fn([i32; 3]) -> String, cell: [i32; 3]) -> Option<[f64; 3]> {
    let mut best: Option<(i32, [i32; 3])> = None;
    for dx in -TRUNK_SEARCH..=TRUNK_SEARCH {
        for dz in -TRUNK_SEARCH..=TRUNK_SEARCH {
            for dy in 0..=1 {
                let p = [cell[0] + dx, cell[1] + dy, cell[2] + dz];
                let d = dx * dx + dz * dz;
                if best.is_none_or(|b| d < b.0) && is_trunk(&block(p)) {
                    best = Some((d, p));
                }
            }
        }
    }
    best.map(|(_, p)| [f64::from(p[0]) + 0.5, f64::from(cell[1]), f64::from(p[2]) + 0.5])
}

fn is_trunk(name: &str) -> bool {
    name.ends_with("_log") || name.ends_with("_wood") || name.ends_with("_stem")
}

/// How often a creeping creature's sound plays while it moves (one chance in so many ticks).
const RUSTLE_ONE_IN: i32 = 60;

/// Creeping, as a `Creeping` says.
pub struct Creep {
    how: &'static Creeping,
    target: Option<[f64; 3]>,
    ticks: i32,
    pausing: bool,
    area: Vec<[i32; 3]>,
    climbing: bool,
    /// The trunk it goes to first (a tree climber's, under a target well above it).
    trunk: Option<[f64; 3]>,
    /// A tree climber (`climber`).
    clings: bool,
    /// A wall climber (`wall_climber`): its middle's gap from a wall it holds on to, and its crawl across a ceiling
    /// (where it goes once up in the corner), if this crawl is one.
    walls: Option<f64>,
    across: Option<[f64; 3]>,
    crossing: bool,
}

impl std::fmt::Debug for Creep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Creep")
            .field("target", &self.target)
            .field("climbing", &self.climbing)
            .finish()
    }
}

impl Creep {
    pub fn new(how: &'static Creeping) -> Self {
        Self {
            how,
            target: None,
            ticks: 0,
            pausing: true,
            area: Vec::new(),
            climbing: false,
            trunk: None,
            clings: false,
            walls: None,
            across: None,
            crossing: false,
        }
    }

    /// Creeping as `how` says, as a wall climber (the gecko): it holds on to any solid side, its middle `gap` from it
    /// (its half width), or under a ceiling (`gap` its height); some crawls go up a wall to a spot on it, some up into
    /// a corner and across the ceiling.
    pub fn wall_climber(how: &'static Creeping, gap: f64) -> Self {
        Self {
            walls: Some(gap),
            ..Self::new(how)
        }
    }

    /// Creeping as `how` says, as a tree climber (the phasmids): it holds on to a side (a trunk) when it stops there,
    /// and goes to a trunk to climb to a target well above it. A constructor rather than a field of `Creeping`, which
    /// the mods build as a literal: a new field there would break the mods already built against the library.
    pub fn climber(how: &'static Creeping) -> Self {
        Self {
            clings: true,
            ..Self::new(how)
        }
    }

    /// Stopped (paused, keeping still, or another behaviour runs): a tree climber on a side holds on there, the others
    /// are let go to the ground.
    fn halt(&mut self, m: &mut Body, cx: &World<'_>) {
        self.trunk = None;
        self.across = None;
        self.crossing = false;
        let held = match self.walls {
            // A wall climber near the top of its wall (it ends under its head): onto its top rather than hang there.
            Some(gap) => hold_on_wall(m, cx, gap) || (self.climbing && self.finish_climb(m, cx, gap)),
            None => self.clings && hold_on(m, cx),
        };
        if self.climbing && !held {
            m.no_gravity = false;
        }
        self.climbing = false;
    }

    fn pick(&mut self, m: &mut Body, cx: &World<'_>) -> [f64; 3] {
        if self.walls.is_some() {
            // One crawl in three up a wall, one in three across a ceiling, when there are some near.
            match m.random.next_int_bound(3) {
                Some(0) => {
                    if let Some((corner, across)) = self.ceiling_spot(m, cx) {
                        self.across = Some(across);
                        return corner;
                    }
                }
                Some(1) => {
                    if let Some(spot) = self.wall_spot(m, cx) {
                        return spot;
                    }
                }
                _ => {}
            }
        }
        if !self.area.is_empty() {
            let b = self.area[m.random.next_int_bound(self.area.len() as i32).unwrap_or(0) as usize];
            return [f64::from(b[0]) + 0.5, f64::from(b[1]) + 1.0, f64::from(b[2]) + 0.5];
        }
        let mut r = || (f64::from(m.random.next_float()) * 2.0 - 1.0) * self.how.wander;
        let (dx, dz) = (r(), r());
        [m.position.x + dx, m.position.y, m.position.z + dz]
    }
}

/// How fast a wall climber steps onto the top of what it climbed (blocks a tick, forward and up), and how far past a
/// wall's edge it steps onto its top (blocks).
const OVER_THE_TOP: f64 = 0.12;
const ONTO: f64 = 0.3;
/// How high up a wall a wall climber's crawl may go, and how far across a ceiling (blocks).
const WALL_UP: i32 = 5;
const ACROSS: i32 = 4;

impl Creep {
    /// A spot up a wall near it: an open cell beside a solid side, 1 to `WALL_UP` blocks over its feet, over a column it
    /// can walk to.
    fn wall_spot(&self, m: &mut Body, cx: &World<'_>) -> Option<[f64; 3]> {
        let y = (m.position.y + 0.05).floor() as i32;
        for _ in 0..8 {
            let mut r = || ((f64::from(m.random.next_float()) * 2.0 - 1.0) * self.how.wander).round() as i32;
            let (x, z) = (m.position.x.floor() as i32 + r(), m.position.z.floor() as i32 + r());
            let h = 1 + m.random.next_int_bound(WALL_UP).unwrap_or(0);
            let open = (0..=h).all(|d| passable(cx, [x, y + d, z]));
            let walled = [[1, 0], [-1, 0], [0, 1], [0, -1]]
                .iter()
                .any(|d| (1..=h).all(|k| holds(cx, [x + d[0], y + k, z + d[1]])));
            if open && walled {
                return Some([f64::from(x) + 0.5, f64::from(y + h), f64::from(z) + 0.5]);
            }
        }
        None
    }

    /// A crawl across a ceiling near it: the corner up a wall where it meets the ceiling (its first target), and a spot
    /// under the ceiling 1 to `ACROSS` blocks out from the wall, every cell on the way open under a solid ceiling.
    fn ceiling_spot(&self, m: &mut Body, cx: &World<'_>) -> Option<([f64; 3], [f64; 3])> {
        let gap = self.walls?;
        let y = (m.position.y + 0.05).floor() as i32;
        for _ in 0..8 {
            let mut r = || ((f64::from(m.random.next_float()) * 2.0 - 1.0) * self.how.wander).round() as i32;
            let (x, z) = (m.position.x.floor() as i32 + r(), m.position.z.floor() as i32 + r());
            // The ceiling over this column, 2 to WALL_UP + 1 blocks up.
            let Some(top) = (y + 2..=y + WALL_UP + 1).find(|&t| holds(cx, [x, t, z])) else {
                continue;
            };
            if !(y..top).all(|t| passable(cx, [x, t, z])) {
                continue;
            }
            for d in [[1, 0], [-1, 0], [0, 1], [0, -1]] {
                // A wall on that side all the way up to the ceiling.
                if !(y + 1..top).all(|t| holds(cx, [x + d[0], t, z + d[1]])) {
                    continue;
                }
                let out = 1 + m.random.next_int_bound(ACROSS).unwrap_or(0);
                let mut far = 0;
                for k in 1..=out {
                    let c = [x - d[0] * k, top - 1, z - d[1] * k];
                    if passable(cx, c) && holds(cx, [c[0], top, c[2]]) {
                        far = k;
                    } else {
                        break;
                    }
                }
                if far == 0 {
                    continue;
                }
                let corner = [f64::from(x) + 0.5, f64::from(top) - gap, f64::from(z) + 0.5];
                let across = [
                    f64::from(x - d[0] * far) + 0.5,
                    f64::from(top) - gap,
                    f64::from(z - d[1] * far) + 0.5,
                ];
                return Some((corner, across));
            }
        }
        None
    }

    /// A tick of a wall climber's climb: up the wall beside it, its belly to it; a ceiling over its head stops it there
    /// (for its crawl across, when that is where it goes). With no wall beside it at its new height, a climb under way
    /// is over the top: it steps onto what it climbed. Whether the tick was the climb's (false: nothing to climb).
    fn climb_wall(&mut self, m: &mut Body, cx: &World<'_>, dir: [f64; 2], gap: f64) -> bool {
        let (x, z) = (m.position.x.floor() as i32, m.position.z.floor() as i32);
        let head = [x, (m.position.y + gap + self.how.climb + 0.05).floor() as i32, z];
        if self.climbing && !passable(cx, head) && !cx.block(head).ends_with("leaves") {
            if self.across.is_none() {
                self.ticks = 0;
            }
            m.velocity = Vec3::default();
            return true;
        }
        let up = m.position.y + self.how.climb;
        let cell = [x, (up + 0.05).floor() as i32, z];
        // Only the wall straight ahead, and once on one, that same wall to its top: never a wall beside it (a corner, a
        // block at its side), which would turn it about.
        let wall = if self.climbing {
            self::side(m.id)
        } else {
            Some(straight(dir))
        };
        let side = wall.filter(|d| holds(cx, [x + d[0], cell[1], z + d[1]]));
        match side {
            Some(d) => {
                m.position.y = up;
                pin(m, cell, d, gap);
                self.climbing = true;
                self.trunk = None;
                self.rustle(m);
                true
            }
            None if self.climbing => {
                // Over the top: onto it, by the side it held on to (else a hop forward).
                if let Some(d) = self::side(m.id) {
                    return self.onto_top(m, cx, cell, d, gap);
                }
                self.climbing = false;
                let_go(m.id);
                m.no_gravity = false;
                m.velocity = Vec3 {
                    x: dir[0] * OVER_THE_TOP,
                    y: OVER_THE_TOP,
                    z: dir[1] * OVER_THE_TOP,
                };
                true
            }
            None => false,
        }
    }

    /// Up at the top of the wall `d` of `cell` (its feet up to it, or near it when its crawl ends): it steps onto the wall's
    /// top, over its edge, and its crawl goes on across it, flat; with no room there it holds on where it is (its crawl
    /// over).
    fn onto_top(&mut self, m: &mut Body, cx: &World<'_>, cell: [i32; 3], d: [i32; 2], gap: f64) -> bool {
        let block = [cell[0] + d[0], cell[1], cell[2] + d[1]];
        let Some(top) = (cell[1]..=cell[1] + 2).find(|&y| !holds(cx, [block[0], y, block[2]])) else {
            self.ticks = 0;
            return true;
        };
        if !passable(cx, [block[0], top, block[2]]) {
            self.ticks = 0;
            m.velocity = Vec3::default();
            return true;
        }
        self.climbing = false;
        let_go(m.id);
        m.no_gravity = false;
        m.velocity = Vec3::default();
        m.position = Vec3 {
            x: m.position.x + f64::from(d[0]) * (gap + ONTO),
            y: f64::from(top) + 0.01,
            z: m.position.z + f64::from(d[1]) * (gap + ONTO),
        };
        self.rustle(m);
        true
    }

    /// Its crawl over near the top of the wall it climbs (the wall ending under its head): it steps onto the top.
    /// Whether it did.
    fn finish_climb(&mut self, m: &mut Body, cx: &World<'_>, gap: f64) -> bool {
        let Some(d) = self::side(m.id) else {
            return false;
        };
        let cell = [
            m.position.x.floor() as i32,
            (m.position.y + 0.05).floor() as i32,
            m.position.z.floor() as i32,
        ];
        let ticks = self.ticks;
        self.onto_top(m, cx, cell, d, gap);
        self.ticks = ticks;
        !clinging(m.id)
    }

    /// A tick of its crawl across a ceiling, upside down, toward `to`: there, or with no ceiling ahead, it stops (and
    /// holds on where it is).
    fn cross(&mut self, m: &mut Body, cx: &World<'_>, to: [f64; 3], gap: f64) {
        let (dx, dz) = (to[0] - m.position.x, to[2] - m.position.z);
        let flat = dx.hypot(dz);
        if flat < 0.15 {
            self.ticks = 0;
            m.velocity = Vec3::default();
            return;
        }
        let dir = [dx / flat, dz / flat];
        let next = [
            (m.position.x + dir[0] * 0.3).floor() as i32,
            (m.position.y + gap + 0.1).floor() as i32,
            (m.position.z + dir[1] * 0.3).floor() as i32,
        ];
        if !holds(cx, next) || !passable(cx, [next[0], next[1] - 1, next[2]]) {
            self.ticks = 0;
            m.velocity = Vec3::default();
            return;
        }
        self.crossing = true;
        let_go(m.id);
        CEILING.locked().insert(m.id, ());
        m.no_gravity = true;
        m.fall_distance = 0.0;
        m.position.y = to[1];
        m.velocity = Vec3 {
            x: dir[0] * self.how.speed,
            y: 0.0,
            z: dir[1] * self.how.speed,
        };
        let yaw = (-dir[0]).atan2(dir[1]).to_degrees() as f32;
        m.yaw = yaw;
        m.body_yaw = yaw;
        m.head_yaw = yaw;
        self.rustle(m);
    }
}

/// Whether a creature walks through block `name` (air, grass, flowers and the like) rather than climbing it.
pub fn passable(cx: &World<'_>, p: [i32; 3]) -> bool {
    let name = cx.block(p);
    open_block(&name) || cx.ground.flower_at(p)
}

/// Whether block `name` lets a creature through or is too thin to climb (no collision, or a sliver lying on the
/// ground: leaf litter, a carpet, petals, a snow layer): walked over, never climbed.
pub fn open_block(name: &str) -> bool {
    let thin = [
        "_carpet",
        "_sapling",
        "_button",
        "_pressure_plate",
        "torch",
        "_mushroom",
        "_fungus",
        "rail",
    ];
    matches!(
        name,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:short_grass"
            | "minecraft:tall_grass"
            | "minecraft:fern"
            | "minecraft:large_fern"
            | "minecraft:dead_bush"
            | "minecraft:bush"
            | "minecraft:short_dry_grass"
            | "minecraft:tall_dry_grass"
            | "minecraft:firefly_bush"
            | "minecraft:vine"
            | "minecraft:glow_lichen"
            | "minecraft:snow"
            | "minecraft:leaf_litter"
            | "minecraft:pink_petals"
            | "minecraft:wildflowers"
            | "minecraft:redstone_wire"
            | "minecraft:tripwire"
            | "minecraft:nether_sprouts"
            | "minecraft:crimson_roots"
            | "minecraft:warped_roots"
            | "minecraft:hanging_roots"
            | "minecraft:sugar_cane"
            | "minecraft:cobweb"
            | "minecraft:sweet_berry_bush"
    ) || thin.iter().any(|t| name.ends_with(t))
}

/// Whether block `name` is taller than a step a walker climbs (a fence, a wall, a fence gate): a creature that steps
/// up a block turns aside at it.
pub fn too_tall(name: &str) -> bool {
    name.ends_with("fence") || name.ends_with("wall") || name.ends_with("fence_gate")
}

impl Behaviour for Creep {
    fn can_use(&mut self, m: &mut Body, cx: &World<'_>) -> bool {
        if !(self.how.may)(m, cx) {
            self.halt(m, cx);
            return false;
        }
        self.ticks -= 1;
        if self.pausing {
            if self.ticks > 0 {
                return false;
            }
            self.pausing = false;
            self.ticks = m.random.between(self.how.crawl);
            self.area = (self.how.area)(cx.host(), m.id);
            self.across = None;
            self.target = Some(self.pick(m, cx));
        }
        if self.ticks <= 0 {
            self.pausing = true;
            self.ticks = m.random.between(self.how.pause);
            self.target = None;
            self.halt(m, cx);
            return false;
        }
        true
    }
    fn stop(&mut self, m: &mut Body, cx: &World<'_>) {
        self.halt(m, cx);
    }
    fn tick(&mut self, m: &mut Body, cx: &World<'_>) {
        m.fall_distance = 0.0;
        let Some(t) = self.target else {
            return;
        };
        // A wall climber up in its corner (or already under the ceiling): across the ceiling.
        if let (Some(gap), Some(to)) = (self.walls, self.across) {
            let head = [
                m.position.x.floor() as i32,
                (m.position.y + gap + 0.1).floor() as i32,
                m.position.z.floor() as i32,
            ];
            if self.crossing || (self.climbing && holds(cx, head)) {
                self.cross(m, cx, to, gap);
                return;
            }
        }
        let feet = m.position.y + 0.05;
        let cell = [
            m.position.x.floor() as i32,
            feet.floor() as i32,
            m.position.z.floor() as i32,
        ];
        // A tree climber under a target well above it, with nothing to climb beside it: to the nearest trunk first.
        if self.clings && !self.climbing && t[1] > feet + WELL_ABOVE && side_beside(cx, cell, m.yaw).is_none() {
            self.trunk = self.trunk.or_else(|| trunk_near(cx, cell));
        } else {
            self.trunk = None;
        }
        let way = self.trunk.unwrap_or(t);
        let (dx, dz) = (way[0] - m.position.x, way[2] - m.position.z);
        let flat = dx.hypot(dz);
        if self.trunk.is_none() && flat < 0.15 && (m.position.y - t[1]).abs() < 0.6 {
            // There: a pause.
            self.ticks = 0;
            m.velocity.x = 0.0;
            m.velocity.z = 0.0;
            return;
        }
        let dir = if flat > 0.001 {
            [dx / flat, dz / flat]
        } else {
            [0.0, 0.0]
        };
        let ahead = [
            (m.position.x + dir[0] * 0.4).floor() as i32,
            cell[1],
            (m.position.z + dir[1] * 0.4).floor() as i32,
        ];
        let wall = !passable(cx, ahead);
        // Its target above it: it climbs the wall in its way, or, under its target, any side next to it (a trunk).
        let above = t[1] > feet + if self.climbing { 0.0 } else { 0.5 };
        let side = flat < 0.8
            && [[1, 0], [-1, 0], [0, 1], [0, -1]]
                .iter()
                .any(|d| !passable(cx, [cell[0] + d[0], cell[1], cell[2] + d[1]]));
        // A wall climber climbs any wall in its way (a step as a wall), and goes on up only while there is a wall beside
        // it; over the top, it steps onto it.
        if let Some(gap) = self.walls {
            if wall || (self.climbing && above) {
                if self.climb_wall(m, cx, dir, gap) {
                    return;
                }
            } else if self.climbing {
                // Up its wall to its spot: there, it holds on (`halt`).
                self.ticks = 0;
                m.velocity = Vec3::default();
                return;
            }
        }
        if self.walls.is_none() && self.how.climb > 0.0 && above && (wall || side || self.climbing) {
            // Up, through foliage as an insect goes (leaves don't stop it); a solid ceiling ends the crawl.
            // Its head's block: a wall climber is low (its `gap`), the others about a block tall.
            let head_y = match self.walls {
                Some(gap) => (m.position.y + gap + self.how.climb + 0.05).floor() as i32,
                None => (m.position.y + 0.3).floor() as i32 + 1,
            };
            let head = [cell[0], head_y, cell[2]];
            let ceiling = !passable(cx, head) && !cx.block(head).ends_with("leaves");
            if ceiling {
                // A wall climber holds on where it is (its crawl across the ceiling goes on next tick from there).
                if self.across.is_none() {
                    self.ticks = 0;
                }
                return;
            }
            self.climbing = true;
            self.trunk = None;
            m.position = Vec3 {
                y: m.position.y + self.how.climb,
                ..m.position
            };
            // A tree climber goes up with its belly to the bark (`hold_on` faces it there), a wall climber to the wall.
            let held = match self.walls {
                Some(gap) => hold(m, |p| holds(cx, p), |p| holds(cx, p), gap),
                None => self.clings && hold_on(m, cx),
            };
            m.no_gravity = true;
            m.velocity = Vec3 { x: 0.0, y: 0.0, z: 0.0 };
            if held {
                self.rustle(m);
                return;
            }
        } else {
            // Over the top of a climb, or off a flower it sat on: walking, it is held by the ground.
            self.climbing = false;
            let_go(m.id);
            m.no_gravity = false;
            m.velocity.x = dir[0] * self.how.speed;
            m.velocity.z = dir[1] * self.how.speed;
            if wall {
                // A wall in the way of a target below it: given up.
                self.ticks = 0;
            }
        }
        self.rustle(m);
        let yaw = (-dir[0]).atan2(dir[1]).to_degrees() as f32;
        m.yaw = yaw;
        m.body_yaw = yaw;
        m.head_yaw = yaw;
    }
}

impl Creep {
    /// Now and then, its sound as it moves.
    fn rustle(&self, m: &mut Body) {
        if let Some(sound) = self.how.rustle
            && m.chance(RUSTLE_ONE_IN)
        {
            crate::sounds::queue(m.id, sound, 0.3, 0.9 + m.random.next_float() * 0.3);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_creep_starts_paused() {
        static HOW: Creeping = Creeping {
            speed: 0.02,
            climb: 0.03,
            crawl: (40, 80),
            pause: (40, 80),
            wander: 2.0,
            area: |_, _| Vec::new(),
            may: |_, _| true,
            rustle: None,
        };
        let c = Creep::new(&HOW);
        assert!(c.pausing && c.target.is_none());
    }

    /// A trunk east of the cell at the origin, a block up, open air around it otherwise; `bare`, none.
    fn solid(bare: bool) -> impl Fn([i32; 3]) -> bool {
        move |p| !bare && p == [1, 1, 0]
    }

    /// The same, with the ground under the cell.
    fn on_ground(p: [i32; 3]) -> bool {
        p == [1, 1, 0] || p == [0, 0, 0]
    }

    #[test]
    fn a_climber_holds_on_to_the_bark_belly_to_it_and_lets_go_when_it_is_gone() {
        let mut m = crate::body::tests::body(4_100_000);
        m.position = Vec3 { x: 0.5, y: 1.0, z: 0.5 };
        m.on_ground = false;
        assert!(hold(&mut m, solid(false), solid(false), CLING_GAP));
        assert!(m.no_gravity && clinging(m.id));
        assert!((m.position.x - 0.7).abs() < 1e-9, "its middle 0.3 from the bark");
        assert_eq!(m.yaw, -90.0, "facing east, the bark");
        assert_eq!(side_of(solid(false), [0, 1, 0], m.yaw), Some([1, 0]));
        assert!(!hold(&mut m, solid(true), solid(true), CLING_GAP));
        assert!(!m.no_gravity && !clinging(m.id), "let go, to fall");
    }

    #[test]
    fn a_creature_on_the_ground_never_clings() {
        let mut m = crate::body::tests::body(4_100_010);
        m.position = Vec3 { x: 0.5, y: 1.0, z: 0.5 };
        m.on_ground = true;
        assert!(!hold(&mut m, solid(false), solid(false), CLING_GAP));
        assert!(!m.no_gravity && !clinging(m.id));
        // Just come out, not yet on the ground, but over it: it stands.
        m.on_ground = false;
        assert!(!hold(&mut m, solid(false), on_ground, CLING_GAP));
        // Beside a plant or a wall rather than bark: nothing to hold on to.
        assert!(!hold(&mut m, |_| false, solid(false), CLING_GAP));
        assert!(!m.no_gravity && !clinging(m.id));
    }

    #[test]
    fn a_wall_climber_holds_on_under_a_ceiling_upside_down() {
        let mut m = crate::body::tests::body(4_100_020);
        // Its feet a little under a ceiling at y 3 (the block at y 3 solid, its own cell open).
        m.position = Vec3 {
            x: 0.5,
            y: 2.75,
            z: 0.5,
        };
        m.on_ground = false;
        let solid = |p: [i32; 3]| p[1] == 3;
        let open = |p: [i32; 3]| p[1] != 3;
        assert!(hold_ceiling(&mut m, solid, open, 0.21));
        assert!(m.no_gravity && on_ceiling(m.id) && !clinging(m.id));
        assert!(
            (m.position.y - 2.79).abs() < 1e-9,
            "its feet its height under the ceiling"
        );
        // No ceiling over it any more: let go, to fall.
        assert!(!hold_ceiling(&mut m, |_| false, open, 0.21));
        assert!(!m.no_gravity && !on_ceiling(m.id));
    }

    #[test]
    fn thin_blocks_are_walked_over_not_climbed() {
        for name in [
            "minecraft:leaf_litter",
            "minecraft:moss_carpet",
            "minecraft:white_carpet",
            "minecraft:oak_sapling",
        ] {
            assert!(open_block(name), "{name}");
        }
        for name in [
            "minecraft:stone",
            "minecraft:oak_log",
            "minecraft:oak_leaves",
            "minecraft:grass_block",
        ] {
            assert!(!open_block(name), "{name}");
        }
    }

    #[test]
    fn a_wall_climber_climbs_only_the_wall_straight_ahead() {
        assert_eq!(straight([0.9, 0.2]), [1, 0]);
        assert_eq!(straight([-0.1, -0.8]), [0, -1]);
    }

    #[test]
    fn the_nearest_trunk_is_found() {
        let block = |p: [i32; 3]| match p {
            [1, 1, 0] => "minecraft:oak_log".to_string(),
            [3, 2, 3] => "minecraft:birch_log".to_string(),
            _ => "minecraft:air".to_string(),
        };
        assert_eq!(trunk_in(block, [0, 1, 0]), Some([1.5, 1.0, 0.5]));
        assert_eq!(trunk_in(|_| "minecraft:air".to_string(), [0, 1, 0]), None);
    }
}
