//! Durability Ping for Sunrise (native .smod): warns with a red
//! action-bar message and a short sound when a held tool, weapon, or
//! armor piece is about to break.
//!
//! The game thread calls [`tick`] once per client tick; the hooks in
//! `lib.rs` do the game's I/O (slot reads, the action-bar line, the
//! sound, settings). All state lives behind one mutex.
//!
//! This is a clean-room reimplementation in Rust of the idea behind
//! the well-known Fabric mod of the same name: watch the durability
//! of the six worn and held slots, and warn once per item when it
//! drops to the configured threshold, taking Unbreaking into account.
//! No code from any other mod is used.
//!
//! Warn-on-crossing: a slot warns when its remaining durability
//! crosses from above the effective threshold to at or below it, or
//! when an item first appears in a slot already below the threshold.
//! A repair (or a swap for a healthier item of the same type) raises
//! the remaining durability back above the threshold, so the next
//! crossing warns again. That also fixes the upstream wart where a
//! broken item replaced in the same slot by another low-durability
//! item of the same type never warned: the replacement is a new item
//! in the slot (the slot was empty, or holds a different item, in
//! between), so it warns on sight when it is already below the
//! threshold. One case stays indistinguishable from continued use
//! and is not fixed: a direct hotbar swap to a more damaged item of
//! the same type, with no empty tick in between, looks exactly like
//! the old item wearing down, so it does not warn.

use std::sync::{LazyLock, Mutex, MutexGuard};

pub const ID: &str = "durability_ping";

const KEY_THRESHOLD: &str = "threshold";
const KEY_ENABLE_SOUND: &str = "enable_sound";

/// Unbreaking multipliers from the original: I x1.2, II x1.5, III x2.0.
const UNBREAKING_MULTIPLIERS: [f64; 4] = [1.0, 1.2, 1.5, 2.0];

/// The mod's settings.
#[derive(Clone, Debug)]
pub struct Config {
    /// Warn when this fraction (or less) of durability remains.
    pub threshold: f64,
    /// Play the warning sound.
    pub sound: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            threshold: 0.10,
            sound: true,
        }
    }
}

impl Config {
    /// Read the settings. The settings page holds the threshold as a
    /// percent (1-50); the engine keeps the fraction.
    fn load(get: &dyn Fn(&str) -> Option<String>) -> Self {
        let d = Self::default();
        let threshold = get(KEY_THRESHOLD)
            .and_then(|v| v.parse::<f64>().ok())
            .map(|percent| percent / 100.0)
            .unwrap_or(d.threshold)
            .clamp(0.01, 0.50);
        let sound = match get(KEY_ENABLE_SOUND).as_deref() {
            Some("false") => false,
            Some("true") => true,
            _ => d.sound,
        };
        Self { threshold, sound }
    }
}

/// One monitored slot as the adapter saw it this tick.
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    /// The item id, e.g. `minecraft:diamond_pickaxe`.
    pub item: String,
    /// Damage taken so far.
    pub damage: u32,
    /// Maximum durability; 0 means not damageable (or unknown).
    pub max_damage: u32,
    /// Unbreaking level, 0-3.
    pub unbreaking: u32,
}

impl Slot {
    /// Fraction of durability left, 0.0-1.0. None when not damageable.
    pub fn remaining(&self) -> Option<f64> {
        if self.max_damage == 0 {
            return None;
        }
        if self.damage >= self.max_damage {
            return Some(0.0);
        }
        Some((self.max_damage - self.damage) as f64 / self.max_damage as f64)
    }

    /// Raw uses left before the item breaks, ignoring Unbreaking:
    /// the reminder urgency tiers key off this, since the same
    /// percentage means very different urgency on different items
    /// (10% of a netherite pickaxe is about 200 uses, 10% of an iron
    /// tool is about 25).
    pub fn uses_left(&self) -> u32 {
        self.max_damage.saturating_sub(self.damage)
    }

    /// The effective warn threshold for this stack: the configured
    /// threshold scaled by Unbreaking, capped at 1.0.
    pub fn effective_threshold(&self, threshold: f64) -> f64 {
        let multiplier = UNBREAKING_MULTIPLIERS[self.unbreaking.min(3) as usize];
        (threshold * multiplier).min(1.0)
    }
}

/// What the adapter saw this tick: the six slots, in main hand, off
/// hand, helmet, chestplate, leggings, boots order. `None` is an empty
/// slot or one holding nothing damageable.
#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub slots: [Option<Slot>; 6],
}

/// What the adapter last saw in one slot.
#[derive(Clone, Debug)]
struct Seen {
    item: String,
    remaining: f64,
}

#[derive(Default)]
struct State {
    config: Config,
    seen: [Option<Seen>; 6],
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Read the settings from the host. Runs at the start of every tick.
pub fn load(get: &dyn Fn(&str) -> Option<String>) {
    state().config = Config::load(get);
}

/// One warning: which item, in which slot, how much durability it
/// has left as a fraction, and how many raw uses that is.
#[derive(Clone, Debug, PartialEq)]
pub struct Warning {
    pub slot: usize,
    pub item: String,
    pub remaining: f64,
    pub uses_left: u32,
}

/// How long after a ping the next reminder double ping is due, in
/// ticks, by the most urgent low item's raw uses left: more than 50
/// uses, 30 seconds; 15 to 50 uses, 20 seconds; under 15 uses, 10
/// seconds. Keyed to uses left rather than material, so it covers
/// tools, armor, elytra, and modded items alike, and reminders
/// naturally speed up as an item wears down.
pub fn reminder_interval_ticks(uses_left: u32) -> u64 {
    if uses_left > 50 {
        600
    } else if uses_left >= 15 {
        400
    } else {
        200
    }
}

/// What a read-back of the action-bar slot showed, compared with
/// the line the mod last sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionBarReadBack {
    /// Our line is the one displayed.
    Ours,
    /// A different line is displayed: a server overwrote ours.
    Other,
    /// The slot is empty: our line was cleared or faded.
    Empty,
    /// The slot could not be read this tick.
    Unreadable,
}

/// Ticks an action-bar line lives after a send: vanilla fades it
/// after 60 ticks.
pub const ACTION_BAR_LIFETIME_TICKS: u64 = 60;

/// Refresh our line this many ticks after the last send, while it
/// is still displayed, so it never fades and blinks at 60 ticks.
pub const ACTION_BAR_REFRESH_TICKS: u64 = 50;

/// Whether the adapter should re-send the warning line this tick.
/// There is no blind periodic re-send: while the read-back shows
/// our line and it is not near expiry, nothing is sent, so the
/// warning and a server's own line do not take turns blinking.
/// A server overwrite (a different line, or the slot emptied well
/// before the 60 ticks are up) re-sends at once, as does an
/// action-bar packet the packet hook flagged. An unreadable slot
/// falls back to the pre-expiry refresh only.
pub fn action_bar_needs_resend(
    elapsed_since_send: u64,
    read_back: ActionBarReadBack,
    packet_flagged: bool,
) -> bool {
    if packet_flagged {
        return true;
    }
    match read_back {
        ActionBarReadBack::Ours | ActionBarReadBack::Unreadable => {
            elapsed_since_send >= ACTION_BAR_REFRESH_TICKS
        }
        ActionBarReadBack::Other | ActionBarReadBack::Empty => elapsed_since_send >= 1,
    }
}

/// Whether this tick's read-back (or flagged packet) counts as a
/// server override of our line, for the tagged-chat fallback
/// threshold. A slot emptied at or after the 60-tick lifetime is
/// natural expiry, not an override.
pub fn is_override(
    elapsed_since_send: u64,
    read_back: ActionBarReadBack,
    packet_flagged: bool,
) -> bool {
    if packet_flagged {
        return true;
    }
    match read_back {
        ActionBarReadBack::Other => elapsed_since_send >= 1,
        ActionBarReadBack::Empty => {
            elapsed_since_send >= 1 && elapsed_since_send < ACTION_BAR_LIFETIME_TICKS
        }
        ActionBarReadBack::Ours | ActionBarReadBack::Unreadable => false,
    }
}

/// Overrides needed inside the window before the tagged chat
/// fallback shows: a single override the re-assert fixes within a
/// tick stays action-bar only; repeated overrides mean the server
/// is spamming the action bar.
pub const CHAT_FALLBACK_OVERRIDES: usize = 3;
/// The window those overrides must fall in, in ticks (5 seconds).
pub const CHAT_FALLBACK_WINDOW_TICKS: u64 = 100;

/// Counts recent server overrides of the action-bar line.
#[derive(Clone, Debug, Default)]
pub struct OverrideTracker {
    ticks: Vec<u64>,
}

impl OverrideTracker {
    /// Record an override at tick `now`; returns true when it is
    /// at least the third inside the last 100 ticks, so the tagged
    /// chat fallback should show.
    pub fn record(&mut self, now: u64) -> bool {
        self.ticks
            .retain(|&t| now.saturating_sub(t) < CHAT_FALLBACK_WINDOW_TICKS);
        self.ticks.push(now);
        self.ticks.len() >= CHAT_FALLBACK_OVERRIDES
    }

    /// Forget all recorded overrides, e.g. when the notice clears.
    pub fn clear(&mut self) {
        self.ticks.clear();
    }
}

/// What a tick does: the warnings to show, whether to play the sound,
/// and every slot currently below its effective threshold (`active`,
/// in slot order: main hand, off hand, helmet, chestplate, leggings,
/// boots). `warnings` fires only on a new crossing or first sight, so
/// the double ping plays once per crossing; `active` stays populated
/// on every later tick while the items are still low, so the adapter
/// can list them all on the action-bar line, re-send it (vanilla
/// fades it after 60 ticks, and a server's own action-bar packet
/// replaces it), and time the reminder double pings off the most
/// urgent item's uses left. `sound_enabled` mirrors the setting so
/// the adapter can gate reminder and second pings on it too.
#[derive(Default, Debug)]
pub struct TickOut {
    pub warnings: Vec<Warning>,
    pub play_sound: bool,
    pub sound_enabled: bool,
    pub active: Vec<Warning>,
}

/// Reset the per-slot memory, e.g. on joining a server or when the
/// mod is turned off.
pub fn reset() {
    state().seen = Default::default();
}

/// One client tick.
pub fn tick(snap: Snapshot) -> TickOut {
    let mut out = TickOut::default();
    let mut s = state();
    for (i, slot) in snap.slots.iter().enumerate() {
        let Some(slot) = slot else {
            s.seen[i] = None;
            continue;
        };
        let Some(remaining) = slot.remaining() else {
            s.seen[i] = None;
            continue;
        };
        let threshold = slot.effective_threshold(s.config.threshold);
        // A fully repaired item never warns, even when the
        // Unbreaking-scaled threshold caps at 1.0.
        let warnable = slot.damage > 0 && remaining <= threshold;
        // Still low this tick, whether it just crossed or has been
        // low for a while: the adapter re-asserts the line for these.
        if warnable {
            out.active.push(Warning {
                slot: i,
                item: slot.item.clone(),
                remaining,
                uses_left: slot.uses_left(),
            });
        }
        match &s.seen[i] {
            None => {
                // First sight of an item in this slot: warn at once
                // when it is already below the threshold.
                if warnable {
                    out.warnings.push(Warning {
                        slot: i,
                        item: slot.item.clone(),
                        remaining,
                        uses_left: slot.uses_left(),
                    });
                }
                s.seen[i] = Some(Seen {
                    item: slot.item.clone(),
                    remaining,
                });
            }
            Some(seen) if seen.item != slot.item => {
                // A different item in the slot: the old item's warned
                // state does not carry over, so a low-durability
                // replacement warns on sight.
                if warnable {
                    out.warnings.push(Warning {
                        slot: i,
                        item: slot.item.clone(),
                        remaining,
                        uses_left: slot.uses_left(),
                    });
                }
                s.seen[i] = Some(Seen {
                    item: slot.item.clone(),
                    remaining,
                });
            }
            Some(seen) => {
                if remaining > seen.remaining {
                    // Repaired, or swapped for a healthier item of
                    // the same type: the remaining durability rose,
                    // so the next crossing warns again.
                    s.seen[i] = Some(Seen {
                        item: slot.item.clone(),
                        remaining,
                    });
                } else {
                    // Same item, wearing down: warn on the crossing.
                    if warnable && seen.remaining > threshold {
                        out.warnings.push(Warning {
                            slot: i,
                            item: slot.item.clone(),
                            remaining,
                            uses_left: slot.uses_left(),
                        });
                    }
                    s.seen[i] = Some(Seen {
                        item: slot.item.clone(),
                        remaining,
                    });
                }
            }
        }
    }
    out.sound_enabled = s.config.sound;
    out.play_sound = s.config.sound && !out.warnings.is_empty();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(item: &str, damage: u32, max_damage: u32, unbreaking: u32) -> Slot {
        Slot {
            item: item.to_string(),
            damage,
            max_damage,
            unbreaking,
        }
    }

    /// A snapshot with one item in the main hand (slot 0).
    fn snap(slot: Option<Slot>) -> Snapshot {
        let mut snap = Snapshot::default();
        snap.slots[0] = slot;
        snap
    }

    fn reset_state() {
        let mut s = state();
        *s = State::default();
    }

    fn set_config(threshold_percent: &str, sound: &str) {
        load(&|key| match key {
            "threshold" => Some(threshold_percent.to_string()),
            "enable_sound" => Some(sound.to_string()),
            _ => None,
        });
    }

    #[test]
    fn no_warning_above_the_threshold() {
        reset_state();
        set_config("10", "true");
        // 50% left: nothing.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 500, 1000, 0))));
        assert!(out.warnings.is_empty());
        assert!(!out.play_sound);
        // Still nothing after more wear above the threshold.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 800, 1000, 0))));
        assert!(out.warnings.is_empty());
    }

    #[test]
    fn crossing_the_threshold_warns_once() {
        reset_state();
        set_config("10", "true");
        // First sight at 20% left: no warning.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 800, 1000, 0))));
        assert!(out.warnings.is_empty());
        // Crossing to exactly 10% left: one warning, with sound.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 900, 1000, 0))));
        assert_eq!(out.warnings.len(), 1);
        assert_eq!(out.warnings[0].item, "minecraft:diamond_pickaxe");
        assert_eq!(out.warnings[0].slot, 0);
        assert!(out.play_sound);
        // Wearing further down: no repeat.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 950, 1000, 0))));
        assert!(out.warnings.is_empty());
        assert!(!out.play_sound);
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 990, 1000, 0))));
        assert!(out.warnings.is_empty());
    }

    #[test]
    fn low_item_stays_active_without_rewarning_or_sound() {
        reset_state();
        set_config("10", "true");
        // First sight at 20% left: not low, nothing active.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 800, 1000, 0))));
        assert!(out.warnings.is_empty());
        assert!(out.active.is_empty());
        // Crossing to 10% left: one warning, with sound, and active.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 900, 1000, 0))));
        assert_eq!(out.warnings.len(), 1);
        assert!(out.play_sound);
        assert_eq!(out.active.len(), 1);
        assert_eq!(out.active[0].item, "minecraft:diamond_pickaxe");
        // Still low on later ticks: stays active, no new warning,
        // no sound.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 950, 1000, 0))));
        assert!(out.warnings.is_empty());
        assert!(!out.play_sound);
        assert_eq!(out.active.len(), 1);
        assert_eq!(out.active[0].remaining, 0.05);
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 990, 1000, 0))));
        assert!(out.warnings.is_empty());
        assert!(!out.play_sound);
        assert_eq!(out.active.len(), 1);
    }

    #[test]
    fn repair_above_the_threshold_clears_active() {
        reset_state();
        set_config("10", "true");
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 900, 1000, 0))));
        assert_eq!(out.warnings.len(), 1);
        assert_eq!(out.active.len(), 1);
        // Mending/anvil repair back to 50% left.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 500, 1000, 0))));
        assert!(out.warnings.is_empty());
        assert!(out.active.is_empty());
    }

    #[test]
    fn different_low_item_replacing_it_appears_in_active() {
        reset_state();
        set_config("10", "true");
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 900, 1000, 0))));
        assert_eq!(out.warnings.len(), 1);
        assert_eq!(out.active[0].item, "minecraft:diamond_pickaxe");
        // A different low-durability item takes the slot.
        let out = tick(snap(Some(slot(
            "minecraft:netherite_pickaxe",
            1900,
            2031,
            0,
        ))));
        assert_eq!(out.warnings.len(), 1);
        assert_eq!(out.active.len(), 1);
        assert_eq!(out.active[0].item, "minecraft:netherite_pickaxe");
    }

    #[test]
    fn empty_slot_clears_active() {
        reset_state();
        set_config("10", "true");
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 900, 1000, 0))));
        assert_eq!(out.warnings.len(), 1);
        assert_eq!(out.active.len(), 1);
        let out = tick(snap(None));
        assert!(out.warnings.is_empty());
        assert!(out.active.is_empty());
    }

    #[test]
    fn first_sight_below_the_threshold_warns() {
        reset_state();
        set_config("10", "true");
        // The mod loads (or the item is picked up) already at 5% left.
        let out = tick(snap(Some(slot("minecraft:iron_sword", 238, 250, 0))));
        assert_eq!(out.warnings.len(), 1);
        assert_eq!(out.warnings[0].item, "minecraft:iron_sword");
        // And only once.
        let out = tick(snap(Some(slot("minecraft:iron_sword", 240, 250, 0))));
        assert!(out.warnings.is_empty());
    }

    #[test]
    fn repair_above_the_threshold_re_arms() {
        reset_state();
        set_config("10", "true");
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 900, 1000, 0))));
        assert_eq!(out.warnings.len(), 1);
        // Mending/anvil repair back to 50% left.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 500, 1000, 0))));
        assert!(out.warnings.is_empty());
        // Wearing down again: warns again on the crossing.
        tick(snap(Some(slot("minecraft:diamond_pickaxe", 800, 1000, 0))));
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 900, 1000, 0))));
        assert_eq!(out.warnings.len(), 1);
    }

    #[test]
    fn repair_that_stays_below_the_threshold_does_not_re_warn() {
        reset_state();
        set_config("10", "true");
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 950, 1000, 0))));
        assert_eq!(out.warnings.len(), 1);
        // Repaired a little, still below the threshold: no new warning.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 920, 1000, 0))));
        assert!(out.warnings.is_empty());
        // Wearing down from there: still no warning, it never re-armed.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 960, 1000, 0))));
        assert!(out.warnings.is_empty());
    }

    #[test]
    fn same_type_replacement_after_a_break_warns_again() {
        reset_state();
        set_config("10", "true");
        // The first pickaxe warns at 10% left, then breaks.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 900, 1000, 0))));
        assert_eq!(out.warnings.len(), 1);
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 999, 1000, 0))));
        assert!(out.warnings.is_empty());
        // It breaks: the slot is empty for a tick.
        let out = tick(snap(None));
        assert!(out.warnings.is_empty());
        // A fresh pickaxe of the same type, already at 5% left,
        // goes into the slot: it warns, the upstream wart fixed.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 950, 1000, 0))));
        assert_eq!(out.warnings.len(), 1);
    }

    #[test]
    fn different_item_in_the_slot_warns_on_sight() {
        reset_state();
        set_config("10", "true");
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 900, 1000, 0))));
        assert_eq!(out.warnings.len(), 1);
        // A different low-durability item takes the slot.
        let out = tick(snap(Some(slot(
            "minecraft:netherite_pickaxe",
            1900,
            2031,
            0,
        ))));
        assert_eq!(out.warnings.len(), 1);
        assert_eq!(out.warnings[0].item, "minecraft:netherite_pickaxe");
    }

    #[test]
    fn unbreaking_scales_the_threshold() {
        reset_state();
        set_config("10", "true");
        // 11% left: above the plain 10% threshold, so no warning.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 890, 1000, 0))));
        assert!(out.warnings.is_empty());
        // The same durability with Unbreaking I (12% threshold) warns
        // on first sight. (Unbreaking only changes while the item is
        // out of the slot, at a table or anvil, so the two cases are
        // separate first sights, not one item changing in place.)
        reset_state();
        set_config("10", "true");
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 890, 1000, 1))));
        assert_eq!(out.warnings.len(), 1);
    }

    #[test]
    fn unbreaking_three_warns_at_twenty_percent() {
        reset_state();
        set_config("10", "true");
        // 15% left: below Unbreaking III's 20% threshold.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 850, 1000, 3))));
        assert_eq!(out.warnings.len(), 1);
        // 25% left: above it.
        reset_state();
        set_config("10", "true");
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 750, 1000, 3))));
        assert!(out.warnings.is_empty());
    }

    #[test]
    fn unbreaking_level_above_three_is_capped() {
        reset_state();
        set_config("10", "true");
        // Level 9 (not obtainable in survival) scales like III.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 850, 1000, 9))));
        assert_eq!(out.warnings.len(), 1);
    }

    #[test]
    fn threshold_is_capped_at_one() {
        reset_state();
        // 50% threshold with Unbreaking III: 50% x 2.0 = 100%.
        set_config("50", "true");
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 100, 1000, 3))));
        assert_eq!(out.warnings.len(), 1);
        // But an undamaged item at 100% left does not warn.
        reset_state();
        set_config("50", "true");
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 0, 1000, 3))));
        assert!(out.warnings.is_empty());
    }

    #[test]
    fn non_damageable_items_never_warn() {
        reset_state();
        set_config("10", "true");
        // max_damage 0: a stack that cannot take damage.
        let mut s = snap(Some(slot("minecraft:stone", 0, 0, 0)));
        // An undamaged damageable item is fine too.
        let out = tick(s);
        assert!(out.warnings.is_empty());
        s = snap(Some(slot("minecraft:diamond_pickaxe", 0, 1000, 0)));
        let out = tick(s);
        assert!(out.warnings.is_empty());
    }

    #[test]
    fn empty_slot_clears_the_memory() {
        reset_state();
        set_config("10", "true");
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 900, 1000, 0))));
        assert_eq!(out.warnings.len(), 1);
        tick(snap(None));
        // The same item put back, still below the threshold: it is a
        // first sight again, so it warns.
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 900, 1000, 0))));
        assert_eq!(out.warnings.len(), 1);
    }

    #[test]
    fn sound_off_suppresses_the_sound_but_not_the_warning() {
        reset_state();
        set_config("10", "false");
        let out = tick(snap(Some(slot("minecraft:diamond_pickaxe", 900, 1000, 0))));
        assert_eq!(out.warnings.len(), 1);
        assert!(!out.play_sound);
    }

    #[test]
    fn all_six_slots_are_watched() {
        reset_state();
        set_config("10", "true");
        let mut snap = Snapshot::default();
        snap.slots[0] = Some(slot("minecraft:diamond_pickaxe", 800, 1000, 0));
        snap.slots[1] = Some(slot("minecraft:shield", 300, 336, 0));
        snap.slots[2] = Some(slot("minecraft:diamond_helmet", 330, 363, 0));
        snap.slots[3] = Some(slot("minecraft:elytra", 400, 432, 0));
        snap.slots[4] = Some(slot("minecraft:diamond_leggings", 400, 496, 0));
        snap.slots[5] = Some(slot("minecraft:diamond_boots", 380, 429, 0));
        // Helmet 33/363 left (9%), elytra 32/432 (7%): those two warn.
        // Pickaxe 20%, shield 11%, leggings 19%, boots 11% do not.
        let out = tick(snap);
        assert_eq!(out.warnings.len(), 2);
        assert_eq!(out.warnings[0].slot, 2);
        assert_eq!(out.warnings[1].slot, 3);
        assert!(out.play_sound);
    }

    #[test]
    fn threshold_clamps_to_the_settings_range() {
        reset_state();
        // Below 1% clamps to 1%; above 50% clamps to 50%.
        load(&|key| match key {
            "threshold" => Some("0".to_string()),
            "enable_sound" => Some("true".to_string()),
            _ => None,
        });
        assert_eq!(state().config.threshold, 0.01);
        load(&|key| match key {
            "threshold" => Some("99".to_string()),
            "enable_sound" => Some("true".to_string()),
            _ => None,
        });
        assert_eq!(state().config.threshold, 0.50);
        // Unparseable reads as the default.
        load(&|key| match key {
            "threshold" => Some("not-a-number".to_string()),
            "enable_sound" => Some("true".to_string()),
            _ => None,
        });
        assert_eq!(state().config.threshold, 0.10);
    }

    #[test]
    fn reminder_interval_tiers_by_uses_left() {
        // More than 50 uses left: 30 seconds.
        assert_eq!(reminder_interval_ticks(203), 600);
        assert_eq!(reminder_interval_ticks(51), 600);
        // 15 to 50 uses left: 20 seconds, both boundaries included.
        assert_eq!(reminder_interval_ticks(50), 400);
        assert_eq!(reminder_interval_ticks(25), 400);
        assert_eq!(reminder_interval_ticks(15), 400);
        // Under 15 uses left: 10 seconds.
        assert_eq!(reminder_interval_ticks(14), 200);
        assert_eq!(reminder_interval_ticks(3), 200);
        assert_eq!(reminder_interval_ticks(0), 200);
    }

    #[test]
    fn active_lists_every_low_slot_in_slot_order() {
        reset_state();
        set_config("10", "true");
        let mut snap = Snapshot::default();
        // Main hand low, off hand fine, helmet and boots low,
        // chestplate and leggings fine.
        snap.slots[0] = Some(slot("minecraft:diamond_pickaxe", 1450, 1561, 0));
        snap.slots[1] = Some(slot("minecraft:shield", 100, 336, 0));
        snap.slots[2] = Some(slot("minecraft:diamond_helmet", 340, 363, 0));
        snap.slots[3] = Some(slot("minecraft:diamond_chestplate", 100, 528, 0));
        snap.slots[4] = Some(slot("minecraft:diamond_leggings", 100, 496, 0));
        snap.slots[5] = Some(slot("minecraft:diamond_boots", 400, 429, 0));
        let out = tick(snap);
        // Every low item is active, in slot order, not just the lowest.
        let active: Vec<(usize, &str)> = out
            .active
            .iter()
            .map(|w| (w.slot, w.item.as_str()))
            .collect();
        assert_eq!(
            active,
            vec![
                (0, "minecraft:diamond_pickaxe"),
                (2, "minecraft:diamond_helmet"),
                (5, "minecraft:diamond_boots"),
            ]
        );
        // Uses left is the raw remaining durability per item.
        assert_eq!(out.active[0].uses_left, 111);
        assert_eq!(out.active[1].uses_left, 23);
        assert_eq!(out.active[2].uses_left, 29);
        // First sight below the threshold warns for each of them.
        assert_eq!(out.warnings.len(), 3);
        assert_eq!(out.warnings[0].uses_left, 111);
        assert!(out.play_sound);
        assert!(out.sound_enabled);
    }

    #[test]
    fn uses_left_is_max_minus_damage() {
        let s = slot("minecraft:iron_pickaxe", 225, 250, 0);
        assert_eq!(s.uses_left(), 25);
        // Damage at or past the maximum saturates at zero.
        let s = slot("minecraft:iron_pickaxe", 250, 250, 0);
        assert_eq!(s.uses_left(), 0);
        let s = slot("minecraft:iron_pickaxe", 300, 250, 0);
        assert_eq!(s.uses_left(), 0);
    }

    #[test]
    fn no_blind_resend_while_our_line_shows() {
        use ActionBarReadBack::*;
        // Our line up and not near expiry: never re-send, so the
        // warning does not blink against a server line.
        for elapsed in [0, 1, 20, 49] {
            assert!(!action_bar_needs_resend(elapsed, Ours, false));
        }
        // Refresh once before the 60-tick fade.
        assert!(action_bar_needs_resend(50, Ours, false));
        assert!(action_bar_needs_resend(59, Ours, false));
        // Unreadable falls back to the same refresh timing.
        assert!(!action_bar_needs_resend(20, Unreadable, false));
        assert!(action_bar_needs_resend(50, Unreadable, false));
    }

    #[test]
    fn overwrite_or_packet_resends_at_once() {
        use ActionBarReadBack::*;
        // A different line, or an emptied slot: re-send next tick.
        assert!(action_bar_needs_resend(1, Other, false));
        assert!(action_bar_needs_resend(1, Empty, false));
        assert!(action_bar_needs_resend(30, Other, false));
        // Not on the send tick itself, the read-back may be stale.
        assert!(!action_bar_needs_resend(0, Other, false));
        // A flagged action-bar packet re-asserts regardless.
        assert!(action_bar_needs_resend(1, Ours, true));
        assert!(action_bar_needs_resend(0, Ours, true));
    }

    #[test]
    fn override_detection_ignores_natural_expiry() {
        use ActionBarReadBack::*;
        assert!(is_override(1, Other, false));
        assert!(is_override(30, Empty, false));
        // Emptied at or after the 60-tick lifetime: expiry.
        assert!(!is_override(60, Empty, false));
        assert!(!is_override(90, Empty, false));
        assert!(!is_override(30, Ours, false));
        assert!(!is_override(30, Unreadable, false));
        assert!(is_override(30, Ours, true));
    }

    #[test]
    fn chat_fallback_needs_three_overrides_in_the_window() {
        let mut tracker = OverrideTracker::default();
        // One or two overrides: re-assert fixes them, no chat line.
        assert!(!tracker.record(10));
        assert!(!tracker.record(30));
        // The third inside 100 ticks: the server is spamming.
        assert!(tracker.record(50));
        // Overrides spread past the window do not add up.
        let mut tracker = OverrideTracker::default();
        assert!(!tracker.record(0));
        assert!(!tracker.record(60));
        assert!(!tracker.record(120));
        // Clearing forgets them, e.g. when the notice goes away.
        tracker.clear();
        assert!(!tracker.record(130));
    }
}
