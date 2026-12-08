//! The energy vault (03-energy-vault.md): shell layouts, structure and stabilizer checks, large stabilizers, the
//! gradual builder, pylon rules, comparator and the server's checks on every setting a client sends (Q26).
//! Everything here works on a small world view (`VaultWorld`), so it is the same code in the game and in tests.

use super::{Axis, Dir, Pos};
use std::collections::HashMap;
use std::sync::OnceLock;

/// What a shell position must hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Need {
    /// `c:storage_blocks/solarium`
    Solarium,
    /// `c:storage_blocks/redstone`
    Redstone,
    /// `c:storage_blocks/radiant_solarium`
    Radiant,
}

/// What a world position holds, as the vault sees it. A formed block reports the block it stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Air,
    Controller,
    Block(Need),
    /// Anything else (the name is the game side's to show).
    Other,
}

/// The shell of one tier: offsets from the controller and what each needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub tier: u8,
    pub size: i32,
    pub cells: Vec<(Pos, Need)>,
}

fn parse_layouts() -> Vec<Layout> {
    let text = super::vault_layouts::LAYOUTS;
    let mut out = Vec::new();
    let mut tier = 0u8;
    let mut cells = Vec::new();
    let mut y = 0;
    let mut rows: Vec<&str> = Vec::new();
    let flush = |tier: u8, cells: &mut Vec<(Pos, Need)>, rows: &mut Vec<&str>, y: i32| {
        let n = rows.len() as i32;
        for (z, row) in rows.iter().enumerate() {
            for (x, ch) in row.chars().enumerate() {
                let p = Pos::new(x as i32 - n / 2, y, z as i32 - n / 2);
                let need = match ch {
                    'S' => Need::Solarium,
                    'R' => Need::Redstone,
                    'A' => Need::Radiant,
                    'V' => {
                        assert_eq!(p, Pos::new(0, 0, 0), "tier {tier}: controller off centre");
                        continue;
                    }
                    _ => continue,
                };
                cells.push((p, need));
            }
        }
        rows.clear();
    };
    for line in text.lines() {
        let t = line.trim();
        if let Some(n) = t.strip_prefix("tier ") {
            if tier != 0 {
                flush(tier, &mut cells, &mut rows, y);
                out.push(Layout { tier, size: 0, cells: std::mem::take(&mut cells) });
            }
            tier = n.parse().unwrap();
        } else if let Some(l) = t.strip_prefix("layer y=") {
            flush(tier, &mut cells, &mut rows, y);
            y = l.trim_start_matches('+').parse().unwrap();
        } else if !t.is_empty() {
            rows.push(t);
        }
    }
    flush(tier, &mut cells, &mut rows, y);
    out.push(Layout { tier, size: 0, cells });
    for l in &mut out {
        l.size = [1, 3, 3, 5, 7, 9, 11, 13][(l.tier - 1) as usize];
    }
    out
}

pub fn layout(tier: u8) -> &'static Layout {
    static L: OnceLock<Vec<Layout>> = OnceLock::new();
    &L.get_or_init(parse_layouts)[(tier.clamp(1, 8) - 1) as usize]
}

/// Tiers 5..8 need large stabilizers.
pub fn needs_large(tier: u8) -> bool {
    tier >= 5
}

/// The vault's view of the world.
pub trait VaultWorld {
    fn cell(&self, p: Pos) -> Cell;
    /// A stabilizer block (single or a large one's centre) at `p`, or a large stabilizer's formed outer part.
    fn stabilizer(&self, p: Pos) -> Option<Stabilizer>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stabilizer {
    /// The stabilizer's own position (a large one's centre).
    pub at: Pos,
    pub large: bool,
    /// A large stabilizer's plane normal.
    pub axis: Axis,
    /// The vault it belongs to, if any.
    pub owner: Option<Pos>,
}

/// The result of a structure check.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Check {
    pub structure_ok: bool,
    pub stabilizers_ok: bool,
    /// Single stabilizers found in a plane but this tier needs large ones.
    pub needs_large: bool,
    /// The four stabilizers used, when found.
    pub stabilizers: Vec<Pos>,
    /// Shell positions that are wrong (for the build guide).
    pub wrong: Vec<(Pos, Need)>,
}

impl Check {
    pub fn valid(&self) -> bool {
        self.structure_ok && self.stabilizers_ok
    }
}

/// Max distance of a stabilizer from the vault.
pub const STABILIZER_RANGE: i32 = 15;

/// Check the shell and the stabilizers of `tier` around the controller at `c`.
pub fn check(world: &dyn VaultWorld, c: Pos, tier: u8) -> Check {
    let mut out = Check::default();
    for &(off, need) in &layout(tier).cells {
        let p = c + off;
        if world.cell(p) != Cell::Block(need) {
            out.wrong.push((p, need));
        }
    }
    out.structure_ok = out.wrong.is_empty();
    // The first stabilizer walking outward in each direction.
    let mut found: HashMap<Dir, Stabilizer> = HashMap::new();
    for d in Dir::ALL {
        for k in 1..=STABILIZER_RANGE {
            let p = c + d.offset() * k;
            if let Some(s) = world.stabilizer(p) {
                if s.owner.is_none_or(|o| o == c) {
                    found.insert(d, s);
                }
                break;
            }
        }
    }
    let planes = [[Dir::East, Dir::West, Dir::South, Dir::North], [Dir::East, Dir::West, Dir::Up, Dir::Down],
        [Dir::Up, Dir::Down, Dir::South, Dir::North]];
    for plane in planes {
        let all: Option<Vec<(Dir, Stabilizer)>> = plane.iter().map(|d| found.get(d).map(|s| (*d, *s))).collect();
        let Some(all) = all else { continue };
        let ok = all.iter().all(|(d, s)| if needs_large(tier) { s.large && s.axis == d.axis() } else { !s.large });
        if ok {
            out.stabilizers_ok = true;
            out.stabilizers = all.iter().map(|(_, s)| s.at).collect();
            out.needs_large = false;
            break;
        }
        if needs_large(tier) && all.iter().all(|(_, s)| !s.large) {
            out.needs_large = true;
        }
    }
    out
}

/// A 3x3 large stabilizer that `placed` completes: (centre, plane normal). Every one of the 9 must be a single
/// stabilizer that does not belong to an active vault (`free`).
pub fn find_large(placed: Pos, is_free_single: &dyn Fn(Pos) -> bool) -> Option<(Pos, Axis)> {
    for axis in [Axis::Y, Axis::X, Axis::Z] {
        let (u, v) = axis.plane();
        for du in -1..=1 {
            for dv in -1..=1 {
                let centre = placed + u * du + v * dv;
                let all = (-1..=1).all(|a| (-1..=1).all(|b| is_free_single(centre + u * a + v * b)));
                if all {
                    return Some((centre, axis));
                }
            }
        }
    }
    None
}

/// The 8 outer blocks of a large stabilizer.
pub fn large_parts(centre: Pos, axis: Axis) -> Vec<Pos> {
    let (u, v) = axis.plane();
    let mut out = Vec::new();
    for a in -1..=1 {
        for b in -1..=1 {
            if a != 0 || b != 0 {
                out.push(centre + u * a + v * b);
            }
        }
    }
    out
}

/// Where a stabilizer right-click looks for an inactive vault: the 6 straight lines out to 15 blocks.
pub fn search_lines(from: Pos) -> impl Iterator<Item = Pos> {
    Dir::ALL.into_iter().flat_map(move |d| (1..=STABILIZER_RANGE).map(move |k| from + d.offset() * k))
}

// ----------------------------------------------------------------------------------------------------------------
// The builder (Q7)
// ----------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    /// Positions to fill, nearest first.
    Build(Vec<(Pos, Need)>),
    /// A non-air, non-matching block in the way: "found invalid block <name> at [X, Y, Z]".
    Invalid(Pos),
}

/// Plan the shell of `tier` around `c`: every position that does not already match, sorted by squared distance
/// from the controller, ties lower Y, then Z, then X (our rule).
pub fn plan(world: &dyn VaultWorld, c: Pos, tier: u8) -> Plan {
    let mut todo = Vec::new();
    for &(off, need) in &layout(tier).cells {
        let p = c + off;
        match world.cell(p) {
            Cell::Block(n) if n == need => {}
            Cell::Air => todo.push((p, need)),
            _ => return Plan::Invalid(p),
        }
    }
    todo.sort_by_key(|(p, _)| {
        let d = *p - c;
        (d.x as i64 * d.x as i64 + d.y as i64 * d.y as i64 + d.z as i64 * d.z as i64, p.y, p.z, p.x)
    });
    Plan::Build(todo)
}

/// One builder step's outcome.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// Already matched now: the tick is used up.
    Skip,
    /// Place this need's block (the game takes one item, or nothing in creative).
    Place(Pos, Need),
    /// The position is now blocked.
    Invalid(Pos),
    Done,
}

/// The builder: one position per server tick.
#[derive(Clone, Debug, PartialEq)]
pub struct Builder {
    pub queue: Vec<(Pos, Need)>,
    pub next: usize,
}

impl Builder {
    pub fn new(queue: Vec<(Pos, Need)>) -> Self {
        Builder { queue, next: 0 }
    }
    pub fn step(&mut self, world: &dyn VaultWorld) -> Step {
        let Some(&(p, need)) = self.queue.get(self.next) else { return Step::Done };
        self.next += 1;
        match world.cell(p) {
            Cell::Block(n) if n == need => Step::Skip,
            Cell::Air => Step::Place(p, need),
            _ => Step::Invalid(p),
        }
    }
}

// ----------------------------------------------------------------------------------------------------------------
// Readouts
// ----------------------------------------------------------------------------------------------------------------

/// Comparator: floor(15 * stored / capacity) clamped 0..15; tier 8: 15 * stored / (2^63-1).
pub fn comparator(stored: u128, capacity: Option<i64>) -> u8 {
    let cap = capacity.map(|c| c as u128).unwrap_or(i64::MAX as u128).max(1);
    ((15 * stored.min(cap)) / cap).min(15) as u8
}

/// Default sphere colour (03): tiers 1..7 (1, 0.3(1-f), 0.7(1-f), 1); tier 8 (1, 0.28, 0.05, 1).
pub fn sphere_colour(tier: u8, f: f64) -> [f32; 4] {
    if tier >= 8 {
        return [1.0, 0.28, 0.05, 1.0];
    }
    let f = f.clamp(0.0, 1.0) as f32;
    [1.0, 0.3 * (1.0 - f), 0.7 * (1.0 - f), 1.0]
}

/// The tier-8 bar: fraction = min(1, stored / target); blank or < 1 = 0.
pub fn target_fraction(stored: u128, target: &str) -> f64 {
    match target.parse::<u128>() {
        Ok(t) if t >= 1 => (stored as f64 / t as f64).min(1.0),
        _ => 0.0,
    }
}

/// Default colours: (frame, inner, effect).
pub fn default_colours(tier: u8) -> (u32, u32, u32) {
    if tier >= 8 { (0x191919, 0xA52600, 0xFF7F00) } else { (0x191919, 0x660099, 0x00F2F2) }
}

/// The IO readout: net change per tick averaged over the last second, and in/out separately.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IoMeter {
    ins: [i64; 20],
    outs: [i64; 20],
    i: usize,
}

impl IoMeter {
    pub fn push(&mut self, input: i64, output: i64) {
        self.ins[self.i] = input;
        self.outs[self.i] = output;
        self.i = (self.i + 1) % 20;
    }
    pub fn average(&self) -> (f64, f64) {
        (self.ins.iter().sum::<i64>() as f64 / 20.0, self.outs.iter().sum::<i64>() as f64 / 20.0)
    }
}

// ----------------------------------------------------------------------------------------------------------------
// Server validation of screen actions (Q26)
// ----------------------------------------------------------------------------------------------------------------

/// Everything a client may send for a vault.
#[derive(Clone, Debug, PartialEq)]
pub enum VaultAction {
    SetTier(i32),
    BuildGuide(bool),
    LegacyLook(bool),
    CustomColours(bool),
    Colour { which: u8, rgb: u32 },
    EnergyTarget(String),
    Activate,
    Deactivate,
    Assemble,
}

/// The sender as the server sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sender {
    pub has_screen_open: bool,
    pub same_dimension: bool,
    pub alive: bool,
    /// Squared distance from the controller centre.
    pub distance_sq: f64,
}

pub const ACCESS_DISTANCE_SQ: f64 = 1024.0;
pub const ENERGY_TARGET_MAX: usize = 40;
/// At most this many setting packets per second per player per vault.
pub const PACKETS_PER_SECOND: usize = 20;

/// Whether the server applies `action` (no partial apply: a failed check ignores the whole packet).
pub fn allowed(action: &VaultAction, sender: &Sender, active: bool) -> bool {
    if !(sender.has_screen_open && sender.same_dimension && sender.alive && sender.distance_sq <= ACCESS_DISTANCE_SQ) {
        return false;
    }
    match action {
        VaultAction::SetTier(t) => (1..=8).contains(t) && !active,
        VaultAction::BuildGuide(_) => !active,
        VaultAction::LegacyLook(_) | VaultAction::CustomColours(_) => true,
        VaultAction::Colour { which, rgb } => *which < 3 && *rgb <= 0xFF_FFFF,
        VaultAction::EnergyTarget(t) => t.len() <= ENERGY_TARGET_MAX && t.bytes().all(|b| b.is_ascii_digit()),
        VaultAction::Activate | VaultAction::Assemble => !active,
        VaultAction::Deactivate => active,
    }
}

/// Per player per vault: at most 20 setting packets in any one-second (20-tick) window.
#[derive(Default, Debug)]
pub struct RateLimit {
    seen: HashMap<(u128, Pos), Vec<u64>>,
}

impl RateLimit {
    pub fn admit(&mut self, player: u128, vault: Pos, tick: u64) -> bool {
        let list = self.seen.entry((player, vault)).or_default();
        list.retain(|&t| t + 20 > tick);
        if list.len() >= PACKETS_PER_SECOND {
            return false;
        }
        list.push(tick);
        true
    }
    pub fn forget_before(&mut self, tick: u64) {
        self.seen.retain(|_, l| l.iter().any(|&t| t + 20 > tick));
    }
}

/// The settings a vault keeps (none of them is saved on the dropped item, Q6).
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub tier: u8,
    pub build_guide: bool,
    pub legacy: bool,
    pub custom_colours: bool,
    pub colours: [u32; 3],
    pub energy_target: String,
}

impl Default for Settings {
    fn default() -> Self {
        let (a, b, c) = default_colours(1);
        Settings { tier: 1, build_guide: false, legacy: false, custom_colours: false, colours: [a, b, c], energy_target: String::new() }
    }
}

impl Settings {
    /// Apply an allowed setting action; returns true when the tier changed (stabilizers released, re-validate).
    pub fn apply(&mut self, action: &VaultAction) -> bool {
        match action {
            VaultAction::SetTier(t) => {
                let changed = self.tier != *t as u8;
                self.tier = *t as u8;
                if !self.custom_colours {
                    let (a, b, c) = default_colours(self.tier);
                    self.colours = [a, b, c];
                }
                changed
            }
            VaultAction::BuildGuide(b) => { self.build_guide = *b; false }
            VaultAction::LegacyLook(b) => { self.legacy = *b; false }
            VaultAction::CustomColours(b) => {
                self.custom_colours = *b;
                if !*b {
                    let (a, b2, c) = default_colours(self.tier);
                    self.colours = [a, b2, c];
                }
                false
            }
            VaultAction::Colour { which, rgb } => { self.colours[*which as usize] = rgb & 0xFF_FFFF; false }
            VaultAction::EnergyTarget(t) => { self.energy_target = t.clone(); false }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    pub(crate) struct World {
        pub cells: HashMap<Pos, Cell>,
        pub stabs: HashMap<Pos, Stabilizer>,
    }

    impl VaultWorld for World {
        fn cell(&self, p: Pos) -> Cell {
            *self.cells.get(&p).unwrap_or(&Cell::Air)
        }
        fn stabilizer(&self, p: Pos) -> Option<Stabilizer> {
            self.stabs.get(&p).copied()
        }
    }

    fn single(p: Pos) -> Stabilizer {
        Stabilizer { at: p, large: false, axis: Axis::Y, owner: None }
    }

    fn build_shell(w: &mut World, c: Pos, tier: u8) {
        w.cells.insert(c, Cell::Controller);
        for &(o, n) in &layout(tier).cells {
            w.cells.insert(c + o, Cell::Block(n));
        }
    }

    #[test]
    fn layout_counts_match_the_spec() {
        // (S, R, A) per tier from 03's headings.
        let want = [(0, 0, 0), (6, 0, 0), (26, 0, 0), (54, 26, 0), (90, 80, 0), (150, 178, 0), (210, 328, 0), (786, 0, 378)];
        for t in 1..=8u8 {
            let l = layout(t);
            let count = |n| l.cells.iter().filter(|c| c.1 == n).count();
            assert_eq!((count(Need::Solarium), count(Need::Redstone), count(Need::Radiant)), want[(t - 1) as usize], "tier {t}");
        }
    }

    fn plus(w: &mut World, c: Pos, k: i32) {
        for d in [Dir::East, Dir::West, Dir::North, Dir::South] {
            let p = c + d.offset() * k;
            w.stabs.insert(p, single(p));
        }
    }

    /// T-VLT-1: tier 1 with 4 single stabilizers 5 away in a "+" on XZ is valid.
    #[test]
    fn t_vlt_1_tier1_plus() {
        let mut w = World::default();
        let c = Pos::new(0, 64, 0);
        build_shell(&mut w, c, 1);
        plus(&mut w, c, 5);
        let r = check(&w, c, 1);
        assert!(r.valid(), "{r:?}");
        assert_eq!(r.stabilizers.len(), 4);
        assert_eq!(super::super::config::Config::default().vault_cap(1), Some(45_500_000));
    }

    /// T-VLT-2: tier 3 is 26 shell blocks.
    #[test]
    fn t_vlt_2_tier3_shell() {
        let mut w = World::default();
        let c = Pos::new(0, 64, 0);
        build_shell(&mut w, c, 3);
        plus(&mut w, c, 5);
        assert!(check(&w, c, 3).valid());
        assert_eq!(layout(3).cells.len(), 26);
    }

    /// T-VLT-3/4: tier 5 needs large stabilizers facing the vault.
    #[test]
    fn t_vlt_3_4_large_stabilizers() {
        let mut w = World::default();
        let c = Pos::new(0, 64, 0);
        build_shell(&mut w, c, 5);
        plus(&mut w, c, 8);
        let r = check(&w, c, 5);
        assert!(!r.stabilizers_ok);
        assert!(r.needs_large);
        for d in [Dir::East, Dir::West, Dir::North, Dir::South] {
            let p = c + d.offset() * 8;
            w.stabs.insert(p, Stabilizer { at: p, large: true, axis: d.axis(), owner: None });
        }
        assert!(check(&w, c, 5).valid());
        // One faces sideways (its plane parallel to the line to the vault).
        let p = c + Dir::East.offset() * 8;
        w.stabs.insert(p, Stabilizer { at: p, large: true, axis: Axis::Z, owner: None });
        assert!(!check(&w, c, 5).stabilizers_ok);
    }

    /// T-VLT-5: a stabilizer 16 blocks away is not found.
    #[test]
    fn t_vlt_5_range_15() {
        let mut w = World::default();
        let c = Pos::new(0, 64, 0);
        build_shell(&mut w, c, 1);
        plus(&mut w, c, 15);
        assert!(check(&w, c, 1).valid());
        let mut w = World::default();
        build_shell(&mut w, c, 1);
        plus(&mut w, c, 16);
        assert!(!check(&w, c, 1).stabilizers_ok);
    }

    #[test]
    fn other_vaults_stabilizer_is_skipped() {
        let mut w = World::default();
        let c = Pos::new(0, 64, 0);
        build_shell(&mut w, c, 1);
        plus(&mut w, c, 5);
        let p = c + Dir::East.offset() * 5;
        w.stabs.insert(p, Stabilizer { owner: Some(Pos::new(100, 0, 0)), ..single(p) });
        assert!(!check(&w, c, 1).stabilizers_ok);
    }

    #[test]
    fn large_formation() {
        let set: Vec<Pos> = (-1..=1).flat_map(|a| (-1..=1).map(move |b| Pos::new(10 + a, 64 + b, 0))).collect();
        let free = |p: Pos| set.contains(&p);
        assert_eq!(find_large(Pos::new(11, 65, 0), &free), Some((Pos::new(10, 64, 0), Axis::Z)));
        assert_eq!(large_parts(Pos::new(10, 64, 0), Axis::Z).len(), 8);
        let few = |p: Pos| set[..8].contains(&p);
        assert_eq!(find_large(Pos::new(11, 65, 0), &few), None);
    }

    /// T-VLT-14/15: the builder plans nearest first, one block per tick; a dirt block blocks the plan.
    #[test]
    fn t_vlt_14_15_builder() {
        let mut w = World::default();
        let c = Pos::new(0, 64, 0);
        w.cells.insert(c, Cell::Controller);
        let Plan::Build(q) = plan(&w, c, 2) else { panic!() };
        assert_eq!(q.len(), 6);
        assert_eq!(q[0].0, Pos::new(0, 63, 0)); // lower Y first among equal distances
        assert_eq!(q[5].0, Pos::new(0, 65, 0));
        let mut b = Builder::new(q);
        let mut placed = 0;
        loop {
            match b.step(&w) {
                Step::Place(p, n) => {
                    w.cells.insert(p, Cell::Block(n));
                    placed += 1;
                }
                Step::Done => break,
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(placed, 6);
        assert!(check(&w, c, 2).structure_ok);
        let mut w2 = World::default();
        w2.cells.insert(Pos::new(1, 64, 0), Cell::Other);
        assert_eq!(plan(&w2, c, 2), Plan::Invalid(Pos::new(1, 64, 0)));
    }

    /// T-VLT-10: a tier-2 vault at 50 % reads 7.
    #[test]
    fn t_vlt_10_comparator() {
        assert_eq!(comparator(136_500_000, Some(273_000_000)), 7);
        assert_eq!(comparator(273_000_000, Some(273_000_000)), 15);
        assert_eq!(comparator(0, Some(273_000_000)), 0);
        assert_eq!(comparator(u128::MAX, None), 15);
    }

    /// T-VLT-17: forged tier packets, far players and no open screen are ignored; an active vault ignores tier.
    #[test]
    fn t_vlt_17_server_checks() {
        let near = Sender { has_screen_open: true, same_dimension: true, alive: true, distance_sq: 100.0 };
        assert!(allowed(&VaultAction::SetTier(3), &near, false));
        assert!(!allowed(&VaultAction::SetTier(9), &near, false));
        assert!(!allowed(&VaultAction::SetTier(0), &near, false));
        assert!(!allowed(&VaultAction::SetTier(3), &near, true));
        let far = Sender { distance_sq: 40.0 * 40.0, ..near.clone() };
        assert!(!allowed(&VaultAction::LegacyLook(true), &far, false));
        let closed = Sender { has_screen_open: false, ..near.clone() };
        assert!(!allowed(&VaultAction::LegacyLook(true), &closed, false));
    }

    /// T-VLT-18: energy target text: at most 40 digits.
    #[test]
    fn t_vlt_18_energy_target() {
        let near = Sender { has_screen_open: true, same_dimension: true, alive: true, distance_sq: 1.0 };
        assert!(!allowed(&VaultAction::EnergyTarget("1".repeat(41)), &near, false));
        assert!(!allowed(&VaultAction::EnergyTarget("12x".into()), &near, false));
        assert!(allowed(&VaultAction::EnergyTarget("500000000000".into()), &near, false));
        assert!((target_fraction(250_000_000_000, "500000000000") - 0.5).abs() < 1e-12);
        assert_eq!(target_fraction(5, ""), 0.0);
    }

    #[test]
    fn rate_limit_twenty_per_second() {
        let mut r = RateLimit::default();
        let v = Pos::new(0, 0, 0);
        for _ in 0..20 {
            assert!(r.admit(1, v, 100));
        }
        assert!(!r.admit(1, v, 105));
        assert!(r.admit(2, v, 105));
        assert!(r.admit(1, v, 120));
    }

    /// T-VIS-1/2: default colours and the sphere tint.
    #[test]
    fn t_vis_1_2_colours() {
        assert_eq!(default_colours(1), (0x191919, 0x660099, 0x00F2F2));
        assert_eq!(default_colours(8), (0x191919, 0xA52600, 0xFF7F00));
        assert_eq!(sphere_colour(3, 0.0), [1.0, 0.3, 0.7, 1.0]);
        assert_eq!(sphere_colour(3, 1.0), [1.0, 0.0, 0.0, 1.0]);
    }
}
