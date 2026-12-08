//! Modular tools, weapons, the bow and the energy arrow, capacitors, chestpiece movement, night vision, auto feed,
//! undying charge and the energy link (07-tools-and-armour.md).

use super::config::Config;
use super::modules::{Grid, Host, Kind};
use super::{Dir, Pos, Rng, Tier};

/// The per-type multipliers' index in the config lists: staff, sword, axe, pickaxe, shovel, hoe.
pub fn type_index(h: Host) -> Option<usize> {
    Some(match h {
        Host::Staff => 0,
        Host::Sword => 1,
        Host::Axe => 2,
        Host::Pickaxe => 3,
        Host::Shovel => 4,
        Host::Hoe => 5,
        _ => return None,
    })
}

/// Total attack damage (tooltip value): T.damage * typeMultiplier + D, D = 0 while stored < 1024 * D.
pub fn attack_damage(c: &Config, h: Host, tier: Tier, damage_modules: f64, stored: i64) -> f64 {
    let Some(i) = type_index(h) else { return 1.0 };
    let base = c.base_damage[tier.index()] * c.damage_mult[i];
    let accepts = h.accepts().contains(&super::modules::Category::Melee);
    let d = if accepts && (stored as f64) >= c.energy_per_damage as f64 * damage_modules { damage_modules } else { 0.0 };
    base + d
}

/// Attacks per second = T.swing * typeSwing * (1 + S).
pub fn attack_speed(c: &Config, h: Host, tier: Tier, speed_modules: f64) -> f64 {
    let Some(i) = type_index(h) else { return 4.0 };
    c.swing_speed[tier.index()] * c.swing_mult[i] * (1.0 + speed_modules)
}

/// Energy per hit: 1024 * total attack damage (sword and staff only).
pub fn energy_per_hit(c: &Config, h: Host, damage: f64) -> i64 {
    if h.sweeps() { (c.energy_per_damage as f64 * damage).round() as i64 } else { 0 }
}

/// Base mining efficiency (staff x3).
pub fn efficiency(c: &Config, h: Host, tier: Tier) -> f64 {
    let e = c.harvest_speed[tier.index()];
    if h == Host::Staff { e * c.staff_efficiency_mult } else { e }
}

/// The mining speed multiplier m (07 "Mining speed").
pub fn speed_multiplier(c: &Config, speed_modules: f64, setting: f64, aoe: i32, stored: i64) -> (f64, f64) {
    let q = setting.clamp(0.0, 1.0).powi(2);
    let mut m = 1.0 + 0.65 * ((1.0 + speed_modules).powi(2) - 1.0);
    if stored < c.energy_per_block {
        m = 0.0;
    } else if aoe > 0 {
        m = (m * q).min(m / (1.0 + 10.0 * aoe as f64));
    } else {
        m *= q;
    }
    (m, q)
}

/// Block break speed for the tool.
pub fn break_speed(efficiency: f64, m: f64, q: f64, correct: bool) -> f64 {
    if q == 0.0 {
        return 0.0;
    }
    if correct && m > 0.0 { efficiency * m } else { 1.0 }
}

/// The AoE square (2a+1)^2 on the clicked face; wall faces shift up so the bottom row is one below the clicked block.
pub fn aoe_area(clicked: Pos, face: Dir, a: i32) -> Vec<Pos> {
    let mut out = Vec::new();
    for i in -a..=a {
        for j in -a..=a {
            let p = match face.axis() {
                super::Axis::Y => clicked + Pos::new(i, 0, j),
                axis => {
                    let horizontal = if axis == super::Axis::X { Pos::new(0, 0, 1) } else { Pos::new(1, 0, 0) };
                    clicked + horizontal * i + Pos::new(0, j + (a - 1), 0)
                }
            };
            out.push(p);
        }
    }
    out
}

/// Skip a block of the area when (clicked strength / its strength) > 10 (strength = digSpeed / hardness / 30|100).
pub fn aoe_skip(clicked_hardness: f32, hardness: f32, dig_speed: f32, correct: bool, clicked_correct: bool) -> bool {
    if hardness < 0.0 {
        return true;
    }
    let s = |h: f32, ok: bool| if h <= 0.0 { f32::INFINITY } else { dig_speed / h / if ok { 30.0 } else { 100.0 } };
    let ratio = s(clicked_hardness, clicked_correct) / s(hardness, correct);
    ratio > 10.0
}

// ----------------------------------------------------------------------------------------------------------------
// Bow and energy arrow
// ----------------------------------------------------------------------------------------------------------------

/// Draw ticks for full power: ceil(20 / (1 + S)).
pub fn full_draw(speed: f64) -> i32 {
    (20.0 / (1.0 + speed)).ceil() as i32
}

/// Power for draw time t: x = t / full; min(1, (x^2 + 2x) / 3) * (1 + V).
pub fn bow_power(ticks: i32, full: i32, velocity: f64) -> f64 {
    let x = ticks as f64 / full.max(1) as f64;
    ((x * x + 2.0 * x) / 3.0).min(1.0) * (1.0 + velocity)
}

/// Energy needed before drawing: 1024 * (2 * (1+Dp) * 3 * (1+V)).
pub fn shot_energy(c: &Config, proj_damage: f64, velocity: f64) -> i64 {
    (c.bow_energy_per_damage as f64 * (2.0 * (1.0 + proj_damage) * 3.0 * (1.0 + velocity))).round() as i64
}

/// Energy per shot: 1024 * arrowBaseDamage * power * 3.
pub fn shot_cost(c: &Config, base_damage: f64, power: f64) -> i64 {
    (c.bow_energy_per_damage as f64 * base_damage * power * 3.0).round() as i64
}

/// Penetration count from value P: while P > random [0,1): n += 1, P -= 0.25; capped at 127.
pub fn penetration_count(mut p: f64, rng: &mut Rng) -> u8 {
    let mut n = 0u8;
    while n < 127 && p > rng.f64() {
        n += 1;
        p -= 0.25;
    }
    n
}

/// Gravity per tick for an energy arrow: 0.05 * (1 - a*g), a = min(1, speed / max(0.75 v0, 2)).
pub fn arrow_gravity(speed: f64, v0: f64, g: f64) -> f64 {
    let a = (speed / (0.75 * v0).max(2.0)).min(1.0);
    0.05 * (1.0 - a * g.clamp(0.0, 1.0))
}

/// Shrapnel requires r > 0 and n >= 1.5 * tier index.
pub fn shrapnel(n: u8, used: u8, hits: u8, tier: Tier) -> Option<u8> {
    let r = n as i32 - used as i32 - hits as i32;
    (r > 0 && n as f64 >= 1.5 * tier.index() as f64).then_some(r as u8)
}

// ----------------------------------------------------------------------------------------------------------------
// Chestpiece
// ----------------------------------------------------------------------------------------------------------------

pub fn max_speed(c: &Config, speed_modules: f64) -> f64 {
    if c.armour_speed_cap < 0.0 { speed_modules } else { speed_modules.min(c.armour_speed_cap) }
}

/// Movement speed attribute (multiplied on base): min(S, walk or run setting).
pub fn move_boost(s: f64, walk: f64, run: f64, sprinting: bool) -> f64 {
    s.min(if sprinting { run } else { walk }).max(0.0)
}

/// Extra upward push on jump: 0.1 * (J' + 1), J' = min(J, setting).
pub fn jump_push(j: f64, setting: f64) -> f64 {
    0.1 * (j.min(setting) + 1.0)
}

/// Fall distance after the jump module: reduced by 2 * J... applied as the spec's "counts as" factor.
pub fn fall_after_jump(distance: f64, j: f64) -> f64 {
    // A 5-block fall with J = 1.25 counts as 2.5 (T-SH-10): distance - 2 * J.
    (distance - 2.0 * j).max(0.0)
}

/// Night vision every 20 ticks: needs stored >= 400 and light <= L.
pub fn night_vision_apply(c: &Config, stored: i64, light: i32, threshold: i32) -> bool {
    stored >= c.night_vision_energy * 20 && light <= threshold
}

/// Auto feed: may this food go into storage? (overflow <= 25 % of its value).
pub fn feed_accepts(stored: f64, capacity: f64, value: f64) -> bool {
    stored < capacity && stored + value - capacity <= 0.25 * value
}

/// Undying charge per tick: energy / ticks (07: "if the item has >= totalEnergy / rechargeTicks").
pub fn undying_step(energy: i64, ticks: u32) -> i64 {
    (energy as f64 / ticks as f64).ceil() as i64
}

/// Creative flight allowed / cost; elytra cost.
pub fn creative_flight_ok(c: &Config, stored: i64) -> bool {
    stored >= c.creative_flight_energy
}

/// One elytra tick: (energy taken, slow down).
pub fn elytra_tick(c: &Config, stored: i64) -> (i64, bool) {
    if stored >= c.elytra_energy { (c.elytra_energy, false) } else { (10.min(stored), true) }
}

/// Elytra boost velocity change: += look * a + (look * 1.5b - v) * a, a = 0.01b.
pub fn boost(v: [f64; 3], look: [f64; 3], b: f64) -> [f64; 3] {
    let a = 0.01 * b;
    let mut out = v;
    for i in 0..3 {
        out[i] += look[i] * a + (look[i] * 1.5 * b - v[i]) * a;
    }
    out
}

// ----------------------------------------------------------------------------------------------------------------
// Capacitor and energy link
// ----------------------------------------------------------------------------------------------------------------

/// The link's state on an installed energy link module.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Link {
    pub charge: i64,
    pub flow: f64,
}

/// One energy-link tick (07 Q18 steps 3..6). `item_free` = free space in the item; returns (moved into the item,
/// energy taken from the item for charging, upkeep taken from the vault) or None to disconnect.
pub fn link_tick(link: &mut Link, activation: i64, upkeep: i64, transfer: i64, vault_stored: i64, item_stored: i64,
                 item_free: i64) -> Option<(i64, i64, i64)> {
    if vault_stored < 20 * upkeep {
        *link = Link::default();
        return None;
    }
    if link.charge < activation {
        let step = (activation - link.charge).min((activation / 600).max(1)).min(item_stored);
        link.charge += step;
        return Some((0, step, 0));
    }
    let up = (0.1 * upkeep as f64 + 0.9 * upkeep as f64 * link.flow / transfer.max(1) as f64).floor() as i64;
    if vault_stored < up {
        *link = Link::default();
        return None;
    }
    let moved = transfer.min(vault_stored - up).min(item_free).max(0);
    link.flow += (moved as f64 - link.flow) / 20.0;
    Some((moved, 0, up))
}

/// Which item groups a capacitor charges.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ChargeGroups {
    pub held: bool,
    pub armour: bool,
    pub hotbar: bool,
    pub main: bool,
}

/// Inventory slots the capacitor charges (main 0..35, armour 36..39, offhand 40), never `own`.
pub fn charge_slots(g: ChargeGroups, selected: usize, own: usize) -> Vec<usize> {
    let mut v = Vec::new();
    if g.hotbar {
        v.extend(0..9);
    }
    if g.main {
        v.extend(9..36);
    }
    if g.armour {
        v.extend(36..40);
    }
    if g.held {
        v.push(40);
        if !g.hotbar {
            v.push(selected);
        }
    }
    v.sort();
    v.dedup();
    v.retain(|&s| s != own);
    v
}

/// The energy bar: width round(13 * f), hue f/3 (red empty, green full).
pub fn energy_bar(stored: i64, capacity: i64) -> Option<(u8, u32)> {
    if capacity <= 0 || stored >= capacity {
        return None;
    }
    let f = (stored as f64 / capacity as f64).clamp(0.0, 1.0);
    let w = (13.0 * f).round() as u8;
    Some((w, hsv(f / 3.0, 1.0, 1.0)))
}

fn hsv(h: f64, s: f64, v: f64) -> u32 {
    let i = (h * 6.0).floor();
    let f = h * 6.0 - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - f * s), v * (1.0 - (1.0 - f) * s));
    let (r, g, b) = match (i as i32).rem_euclid(6) {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    ((r * 255.0) as u32) << 16 | ((g * 255.0) as u32) << 8 | (b * 255.0) as u32
}

/// Reaper level (02): sword, axe, bow = tier index; staff = tier + 1; others 0.
pub fn reaper_level(h: Host, tier: Tier) -> u8 {
    match h {
        Host::Sword | Host::Axe | Host::Bow => tier.index() as u8,
        Host::Staff => tier.index() as u8 + 1,
        _ => 0,
    }
}

/// Does the host have the kind (convenience for the game side).
pub fn has(grid: &Grid, k: Kind) -> bool {
    grid.has(k)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::modules::ModuleState;

    fn c() -> Config {
        Config::default()
    }

    /// T-TL-1: corona sword, no damage module: 8.75 damage, 2.0 attacks/s.
    #[test]
    fn t_tl_1_sword() {
        assert!((attack_damage(&c(), Host::Sword, Tier::Corona, 0.0, 0) - 8.75).abs() < 1e-9);
        assert!((attack_speed(&c(), Host::Sword, Tier::Corona, 0.0) - 2.0).abs() < 1e-9);
    }

    /// T-TL-2/3: +4 damage with >= 13,056 E: 12.75 and 13,056 per hit; with 4,000 E: 8.75.
    #[test]
    fn t_tl_2_3_damage_module() {
        let d = attack_damage(&c(), Host::Sword, Tier::Corona, 4.0, 13_056);
        assert!((d - 12.75).abs() < 1e-9);
        assert_eq!(energy_per_hit(&c(), Host::Sword, d), 13_056);
        assert!((attack_damage(&c(), Host::Sword, Tier::Corona, 4.0, 4000) - 8.75).abs() < 1e-9);
    }

    /// T-TL-4..8: mining speed.
    #[test]
    fn t_tl_4_to_8_mining() {
        let e = efficiency(&c(), Host::Pickaxe, Tier::Corona);
        let (m, q) = speed_multiplier(&c(), 0.25, 1.0, 0, 10_000);
        assert!((break_speed(e, m, q, true) - 20.484375).abs() < 1e-9);
        let (m, q) = speed_multiplier(&c(), 0.25, 1.0, 2, 10_000);
        assert!((break_speed(e, m, q, true) - 15.0 * 1.365625 / 21.0).abs() < 1e-9);
        let (m, _) = speed_multiplier(&c(), 0.25, 0.5, 0, 10_000);
        assert!((m - 1.365625 * 0.25).abs() < 1e-12);
        let (m, q) = speed_multiplier(&c(), 0.25, 0.0, 0, 10_000);
        assert_eq!(break_speed(e, m, q, true), 0.0);
        let (m, q) = speed_multiplier(&c(), 0.25, 1.0, 0, 255);
        assert_eq!(break_speed(e, m, q, true), 1.0);
    }

    /// T-TL-9: AoE squares on a wall face.
    #[test]
    fn t_tl_9_aoe_area() {
        let clicked = Pos::new(0, 64, 0);
        let a1 = aoe_area(clicked, Dir::North, 1);
        assert_eq!(a1.len(), 9);
        assert!(a1.contains(&Pos::new(-1, 63, 0)) && a1.contains(&Pos::new(1, 65, 0)));
        let a2 = aoe_area(clicked, Dir::North, 2);
        assert_eq!(a2.len(), 25);
        assert_eq!(a2.iter().map(|p| p.y).min(), Some(63));
        assert_eq!(a2.iter().map(|p| p.y).max(), Some(67));
        let floor = aoe_area(clicked, Dir::Up, 1);
        assert!(floor.iter().all(|p| p.y == 64));
    }

    /// T-TL-11: obsidian is skipped when mining stone.
    #[test]
    fn t_tl_11_obsidian_skipped() {
        assert!(aoe_skip(1.5, 50.0, 20.0, true, true));
        assert!(!aoe_skip(1.5, 1.5, 20.0, true, true));
        assert!(aoe_skip(1.5, -1.0, 20.0, true, true));
    }

    /// T-TL-12: radiant staff 15.75 damage, 0.75/s, efficiency 75.
    #[test]
    fn t_tl_12_staff() {
        assert!((attack_damage(&c(), Host::Staff, Tier::Radiant, 0.0, 0) - 15.75).abs() < 1e-9);
        assert!((attack_speed(&c(), Host::Staff, Tier::Radiant, 0.0) - 0.75).abs() < 1e-9);
        assert_eq!(efficiency(&c(), Host::Staff, Tier::Radiant), 75.0);
    }

    /// T-TL-13/14: draw time and power; shot energy.
    #[test]
    fn t_tl_13_14_bow() {
        assert_eq!(full_draw(0.5), 14);
        assert!((bow_power(10, 20, 0.0) - 0.416_666_666).abs() < 1e-6);
        assert_eq!(shot_energy(&c(), 0.0, 0.0), 6144);
    }

    /// T-TL-23: P = 0.75 gives n in 0..3 always.
    #[test]
    fn t_tl_23_penetration() {
        let mut rng = Rng(12345);
        let mut seen = [false; 4];
        for _ in 0..1000 {
            let n = penetration_count(0.75, &mut rng);
            assert!(n <= 3);
            seen[n as usize] = true;
        }
        assert!(seen[0] && seen[1] && seen[2]);
        assert_eq!(penetration_count(0.0, &mut rng), 0);
    }

    /// T-TL-24: g = 1 at full speed: no gravity; g = 0: 0.05.
    #[test]
    fn t_tl_24_gravity() {
        assert_eq!(arrow_gravity(3.0, 3.0, 1.0), 0.0);
        assert_eq!(arrow_gravity(3.0, 3.0, 0.0), 0.05);
        assert!(arrow_gravity(1.0, 3.0, 1.0) > 0.0);
    }

    /// T-TL-25: shrapnel needs n >= 1.5 * tier.
    #[test]
    fn t_tl_25_shrapnel() {
        assert_eq!(shrapnel(3, 0, 0, Tier::Eclipse), None);
        assert_eq!(shrapnel(3, 0, 0, Tier::Corona), Some(3));
    }

    /// T-TL-20: the capacitor never charges itself.
    #[test]
    fn t_tl_20_capacitor_slots() {
        let s = charge_slots(ChargeGroups { hotbar: true, ..Default::default() }, 0, 3);
        assert_eq!(s, vec![0, 1, 2, 4, 5, 6, 7, 8]);
    }

    /// T-TL-31: the corona link charges for >= 600 ticks, then moves up to 2,048 with 51..512 upkeep.
    #[test]
    fn t_tl_31_link() {
        let mut l = Link::default();
        let mut ticks = 0;
        let mut item = 8_000_000i64;
        while l.charge < 4_000_000 {
            let (moved, from_item, up) = link_tick(&mut l, 4_000_000, 512, 2048, 1_000_000_000, item, 1_000_000).unwrap();
            assert_eq!((moved, up), (0, 0));
            item -= from_item;
            ticks += 1;
        }
        assert!(ticks >= 600, "{ticks}");
        let (moved, _, up) = link_tick(&mut l, 4_000_000, 512, 2048, 1_000_000_000, item, 1_000_000).unwrap();
        assert_eq!(moved, 2048);
        assert_eq!(up, 51);
        for _ in 0..400 {
            let (_, _, up) = link_tick(&mut l, 4_000_000, 512, 2048, 1_000_000_000, item, 1_000_000).unwrap();
            assert!((51..=512).contains(&up));
        }
        assert!(link_tick(&mut l, 4_000_000, 512, 2048, 100, item, 1_000_000).is_none());
    }

    /// T-SH-9/10: speed and jump.
    #[test]
    fn t_sh_9_10_moves() {
        assert_eq!(move_boost(0.5, 0.0, 0.5, false), 0.0);
        assert_eq!(move_boost(0.5, 0.0, 0.5, true), 0.5);
        assert!((jump_push(1.25, 1.25) - 0.225).abs() < 1e-12);
        assert!((fall_after_jump(5.0, 1.25) - 2.5).abs() < 1e-12);
    }

    /// T-SH-11: corona undying recharge 2,400 ticks at 2,083 E/t.
    #[test]
    fn t_sh_11_undying_recharge() {
        let u = super::super::modules::undying(Tier::Corona);
        assert_eq!(u.recharge_ticks, 2400);
        assert_eq!((u.energy / u.recharge_ticks as i64), 2083);
        assert_eq!((u.heal, u.boost, u.boost_ticks, u.invulnerable_ticks), (6.0, 25.0, 300, 40));
    }

    /// T-SH-13/14/15.
    #[test]
    fn t_sh_13_14_15_energy_gates() {
        assert!(!creative_flight_ok(&c(), 4095));
        assert!(creative_flight_ok(&c(), 4096));
        assert_eq!(elytra_tick(&c(), 1000), (10, true));
        assert_eq!(elytra_tick(&c(), 5000), (1024, false));
        assert!(!night_vision_apply(&c(), 399, 0, 7));
        assert!(night_vision_apply(&c(), 400, 0, 7));
    }

    #[test]
    fn bar_and_reaper() {
        assert_eq!(energy_bar(0, 100).unwrap(), (0, 0xFF0000));
        assert!(energy_bar(100, 100).is_none());
        assert_eq!(reaper_level(Host::Staff, Tier::Radiant), 3);
        let mut g = Grid::new(Host::Sword, Tier::Corona);
        g.install(Kind::Damage, Tier::Corona, 0, 0, ModuleState::default(), 0);
        assert!(has(&g, Kind::Damage));
    }
}
