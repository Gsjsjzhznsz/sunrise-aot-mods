//! Item magnets (11 "Item magnets", Q24): the toggle, the scan cadence, which dropped items are left alone, where a
//! pulled item lands, the pickup sound and the XP orbs. The game side (`game/magnet.rs`) reads the world into these
//! views and carries out the result.

/// `item_magnet` reach (half the side of the scanned cube), in blocks.
pub const BASIC_RANGE: f64 = 8.0;
/// `advanced_item_magnet` reach.
pub const ADVANCED_RANGE: f64 = 32.0;
/// Between full scans only this close cube is scanned (so near items come at once).
pub const NEAR_HALF: f64 = 5.0;
/// A full-range scan on every 10th tick of the player's age.
pub const FULL_SCAN_EVERY: i32 = 10;
/// An item whose nearest player within this distance is someone else is left for them.
pub const OTHER_PLAYER_RADIUS: f64 = 4.0;
/// A `displacement_inhibitor` within this many blocks of the item (a cube, 11 x 11 x 11) stops the pull.
pub const INHIBITOR_RADIUS: i32 = 5;
/// XP orbs in this cube around the player are absorbed (both tiers).
pub const XP_HALF: f64 = 4.0;
/// The pickup sound plays when a moved item was farther than this.
pub const SOUND_DISTANCE: f64 = 2.0;
/// Every magnet sound (toggle, pull, orbs) plays at this volume.
pub const VOLUME: f32 = 0.1;
/// Below the player's eye level, where a pulled item is put.
pub const BELOW_EYE: f64 = 0.6;
/// The random sideways offset of a pulled item (+- in X and Z).
pub const SIDE_JITTER: f64 = 0.2;

/// The reach of a magnet tier.
pub fn range(advanced: bool) -> f64 {
    if advanced { ADVANCED_RANGE } else { BASIC_RANGE }
}

/// The half-size of the cube scanned for items this tick: the full range every 10th tick of the player's age, else
/// the close cube (never more than the range).
pub fn scan_half(player_age: i32, range: f64) -> f64 {
    if player_age.rem_euclid(FULL_SCAN_EVERY) == 0 { range } else { NEAR_HALF.min(range) }
}

/// A magnet acts while it is on and its carrier is not sneaking.
pub fn active(on: bool, sneaking: bool) -> bool {
    on && !sneaking
}

/// What a use of the magnet does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Toggle {
    /// The new state.
    pub on: bool,
    /// The XP-orb pickup sound's pitch: 1.0 turning on, 0.5 turning off.
    pub pitch: f32,
}

/// Sneak + use toggles the magnet; a plain use does nothing (None).
pub fn toggle(on: bool, sneaking: bool) -> Option<Toggle> {
    if !sneaking {
        return None;
    }
    let on = !on;
    Some(Toggle { on, pitch: if on { 1.0 } else { 0.5 } })
}

/// The toggle key (13 "Toggle magnet") flips the magnet without the sneak rule.
pub fn key_toggle(on: bool) -> Toggle {
    let on = !on;
    Toggle { on, pitch: if on { 1.0 } else { 0.5 } }
}

/// One dropped item as the magnet sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ItemView {
    /// Dead or removed items are skipped.
    pub alive: bool,
    /// It carries the "prevent remote movement" marker other mods set.
    pub no_remote_movement: bool,
    /// This player dropped or threw it.
    pub owned_by_player: bool,
    /// Its pickup delay (vanilla 40 after a drop).
    pub pickup_delay: i32,
    /// The nearest player within 4 blocks of it is someone else.
    pub other_player_nearer: bool,
    /// A displacement inhibitor stands within 5 blocks.
    pub inhibited: bool,
}

/// Whether the magnet moves this item (no item blacklist exists).
pub fn may_pull(v: &ItemView) -> bool {
    v.alive
        && !v.no_remote_movement
        && !(v.owned_by_player && v.pickup_delay > 0)
        && !v.other_player_nearer
        && !v.inhibited
}

/// Whether `p` lies in the cube `box_min..box_max` grown by `half` on every side.
pub fn in_box(box_min: [f64; 3], box_max: [f64; 3], half: f64, p: [f64; 3]) -> bool {
    (0..3).all(|i| p[i] >= box_min[i] - half && p[i] <= box_max[i] + half)
}

/// The nearest of `players` (uuid, position) within `radius` of `at`, ignoring none (spectators are left out by
/// the caller).
pub fn nearest_player(at: [f64; 3], players: &[(u128, [f64; 3])], radius: f64) -> Option<u128> {
    let mut best: Option<(u128, f64)> = None;
    for &(uuid, p) in players {
        let d = (0..3).map(|i| (p[i] - at[i]) * (p[i] - at[i])).sum::<f64>();
        if d <= radius * radius && best.is_none_or(|(_, b)| d < b) {
            best = Some((uuid, d));
        }
    }
    best.map(|(u, _)| u)
}

/// Where a pulled item is put: the player's X and Z with a random offset of +-0.2 (`rx`, `rz` uniform in 0..1),
/// 0.6 below the eye level, never below the feet.
pub fn landing(feet: [f64; 3], eye_y: f64, rx: f64, rz: f64) -> [f64; 3] {
    let y = (eye_y - BELOW_EYE).max(feet[1]);
    [feet[0] + (rx * 2.0 - 1.0) * SIDE_JITTER, y, feet[2] + (rz * 2.0 - 1.0) * SIDE_JITTER]
}

/// The pull sound plays once when at least one moved item was farther than 2 blocks.
pub fn pull_sound(distances: &[f64]) -> bool {
    distances.iter().any(|&d| d > SOUND_DISTANCE)
}

/// Pitch of the pull sound, 1.0..1.1 (`r` uniform in 0..1).
pub fn pull_pitch(r: f64) -> f32 {
    (1.0 + 0.1 * r) as f32
}

/// Pitch of an absorbed orb's sound, 0.5..1.4 (`r` uniform in 0..1).
pub fn orb_pitch(r: f64) -> f32 {
    (0.5 + 0.9 * r) as f32
}

/// The XP an orb gives: its value times how many orbs are merged into it (never negative).
/// A vanilla orb always counts at least 1 (a summoned orb may report 0).
pub fn orb_xp(value: i32, count: u32) -> i32 {
    (value.max(0) as i64 * count.max(1) as i64).min(i32::MAX as i64) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn free() -> ItemView {
        ItemView { alive: true, ..Default::default() }
    }

    /// T-MAG-1 (Q24): sneak + use turns it on (the glow follows the state); a plain use does not toggle it.
    #[test]
    fn t_mag_1_toggle() {
        assert_eq!(toggle(false, false), None);
        assert_eq!(toggle(true, false), None);
        assert_eq!(toggle(false, true), Some(Toggle { on: true, pitch: 1.0 }));
        assert_eq!(toggle(true, true), Some(Toggle { on: false, pitch: 0.5 }));
        assert!(active(true, false));
        assert!(!active(true, true), "a sneaking carrier pulls nothing");
        assert!(!active(false, false), "off by default");
        assert_eq!(key_toggle(false).on, true);
    }

    /// T-MAG-2 (Q24): an item 7 blocks away is reached by the full scan within 10 ticks; one 4 blocks away on the
    /// next tick.
    #[test]
    fn t_mag_2_scan_cadence() {
        let (min, max) = ([0.0, 0.0, 0.0], [0.6, 1.8, 0.6]);
        let far = [7.6, 0.5, 0.3];
        let near = [4.6, 0.5, 0.3];
        let ticks_far: Vec<i32> = (1..=10).filter(|&a| in_box(min, max, scan_half(a, BASIC_RANGE), far)).collect();
        assert_eq!(ticks_far, vec![10]);
        assert!((1..=10).all(|a| in_box(min, max, scan_half(a, BASIC_RANGE), near)));
        assert!(!in_box(min, max, scan_half(10, BASIC_RANGE), [9.0, 0.5, 0.3]), "beyond 8 blocks");
        assert!(in_box(min, max, scan_half(20, ADVANCED_RANGE), [30.0, 0.5, 0.3]));
        assert!(may_pull(&free()));
        let at = landing([10.0, 64.0, 10.0], 65.62, 0.5, 1.0);
        assert!((at[0] - 10.0).abs() < 1e-9 && (at[2] - 10.2).abs() < 1e-9 && (at[1] - 65.02).abs() < 1e-9);
        assert_eq!(landing([0.0, 64.0, 0.0], 64.2, 0.0, 0.0)[1], 64.0, "never below the feet");
    }

    /// T-MAG-3 (Q24): the player's own drop (pickup delay 40) stays until the delay runs out, then it is pulled.
    #[test]
    fn t_mag_3_own_drops_wait() {
        let mut v = ItemView { owned_by_player: true, pickup_delay: 40, ..free() };
        assert!(!may_pull(&v));
        v.pickup_delay = 0;
        assert!(may_pull(&v));
        // Someone else's item with a delay is pulled at once.
        let other = ItemView { pickup_delay: 40, ..free() };
        assert!(may_pull(&other));
    }

    /// T-MAG-4 (Q24): an inhibitor within 5 blocks keeps the item; another player nearer than 4 blocks keeps it for
    /// them; the marker and dead items too.
    #[test]
    fn t_mag_4_inhibitor_and_other_players() {
        assert!(!may_pull(&ItemView { inhibited: true, ..free() }));
        assert!(!may_pull(&ItemView { other_player_nearer: true, ..free() }));
        assert!(!may_pull(&ItemView { no_remote_movement: true, ..free() }));
        assert!(!may_pull(&ItemView { alive: false, ..free() }));
        let me = 1u128;
        let them = 2u128;
        let item = [0.0, 64.0, 0.0];
        assert_eq!(nearest_player(item, &[(me, [3.5, 64.0, 0.0]), (them, [2.0, 64.0, 0.0])], OTHER_PLAYER_RADIUS), Some(them));
        assert_eq!(nearest_player(item, &[(me, [1.0, 64.0, 0.0]), (them, [2.0, 64.0, 0.0])], OTHER_PLAYER_RADIUS), Some(me));
        assert_eq!(nearest_player(item, &[(them, [5.0, 64.0, 0.0])], OTHER_PLAYER_RADIUS), None);
    }

    /// T-MAG-5 (Q24): an advanced magnet leaves orbs 6 blocks away alone; at 4 blocks they are absorbed at once.
    #[test]
    fn t_mag_5_orbs() {
        let (min, max) = ([0.0, 64.0, 0.0], [0.6, 65.8, 0.6]);
        assert!(!in_box(min, max, XP_HALF, [6.6, 64.5, 0.3]));
        assert!(in_box(min, max, XP_HALF, [4.6, 64.5, 0.3]));
        assert_eq!(orb_xp(7, 3), 21);
        assert_eq!(orb_xp(-2, 3), 0);
        assert!(pull_sound(&[1.0, 2.5]) && !pull_sound(&[1.0, 2.0]));
        assert!((pull_pitch(1.0) - 1.1).abs() < 1e-6 && (orb_pitch(0.0) - 0.5).abs() < 1e-6 && (orb_pitch(1.0) - 1.4).abs() < 1e-6);
    }
}
