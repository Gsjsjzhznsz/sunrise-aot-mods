//! The solarium chest (11 "Solarium chest"): its slot layout, the blocked-names rule, the redstone and feed modes,
//! the built-in electric furnace (power, speed, energy, progress) and the auto-feed planner. The game side
//! (`game/chest.rs`) owns the items; these rules see counts and recipe facts only.

/// Main storage: 26 columns x 10 rows.
pub const MAIN: usize = 260;
pub const COLUMNS: usize = 26;
/// Furnace inputs, the energy item slot, the 3 x 3 grid and its result, in menu order after the main storage.
pub const FURNACE: usize = 5;
pub const FURNACE_AT: usize = MAIN;
pub const ENERGY_SLOT: usize = MAIN + FURNACE;
pub const GRID_AT: usize = ENERGY_SLOT + 1;
pub const GRID: usize = 9;
pub const RESULT: usize = GRID_AT + GRID;
/// Saved slots (everything but the crafting result, which is worked out from the grid).
pub const SAVED: usize = RESULT;
/// Menu slots.
pub const SLOTS: usize = RESULT + 1;

/// Energy store.
pub const CAPACITY: i64 = 1_000_000;
/// Most energy accepted per tick (from any side).
pub const MAX_INPUT: i64 = 128_000;
/// Default colour (violet).
pub const DEFAULT_COLOUR: u32 = 0x64_0096;

/// `chestBlockedNames` (12).
#[derive(Clone, Debug, PartialEq)]
pub struct ChestConfig {
    pub blocked_names: Vec<String>,
}

impl Default for ChestConfig {
    fn default() -> Self {
        ChestConfig { blocked_names: ["solarium_chest", "shulker_box", "pouch", "bag", "strongbox"].map(String::from).to_vec() }
    }
}

/// Whether an item id may not go into the main storage: an entry with ":" is tested against the full id, any
/// other against the path only; "matches" = contains.
pub fn blocked(id: &str, names: &[String]) -> bool {
    let path = id.split_once(':').map_or(id, |(_, p)| p);
    names.iter().filter(|n| !n.is_empty()).any(|n| if n.contains(':') { id.contains(n.as_str()) } else { path.contains(n.as_str()) })
}

/// The redstone switch: always / with signal / without signal (default always).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Redstone {
    #[default]
    Always,
    WithSignal,
    WithoutSignal,
}

impl Redstone {
    pub fn from_index(i: i32) -> Redstone {
        match i {
            1 => Redstone::WithSignal,
            2 => Redstone::WithoutSignal,
            _ => Redstone::Always,
        }
    }
    pub fn index(self) -> i32 {
        self as i32
    }
    pub fn next(self) -> Redstone {
        Redstone::from_index((self.index() + 1) % 3)
    }
    pub fn active(self, powered: bool) -> bool {
        match self {
            Redstone::Always => true,
            Redstone::WithSignal => powered,
            Redstone::WithoutSignal => !powered,
        }
    }
    pub fn key(self) -> &'static str {
        ["always", "with_signal", "without_signal"][self as usize]
    }
}

/// Auto-feed (default Off).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Feed {
    #[default]
    Off,
    All,
    Filtered,
    Sticky,
}

impl Feed {
    pub const ALL: [Feed; 4] = [Feed::Off, Feed::All, Feed::Filtered, Feed::Sticky];
    pub fn from_index(i: i32) -> Feed {
        Feed::ALL.get(i.clamp(0, 3) as usize).copied().unwrap_or_default()
    }
    pub fn index(self) -> i32 {
        self as i32
    }
    pub fn key(self) -> &'static str {
        ["off", "all", "filtered", "sticky"][self as usize]
    }
    /// The sticky rule: an input slot holding exactly 1 item is not smelted.
    pub fn sticky(self) -> bool {
        self == Feed::Sticky
    }
}

/// One furnace input slot as the furnace sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    pub count: u32,
    /// The smelting recipe's cook time in ticks; None when the item has no smelting recipe.
    pub cook_time: Option<u32>,
}

/// Whether a slot takes part in this batch.
pub fn valid(i: Option<Input>, sticky: bool) -> bool {
    i.is_some_and(|i| i.cook_time.is_some() && i.count > 0 && !(sticky && i.count == 1))
}

/// Energy per tick at speed `v` for `n` valid slots: max(1, floor(32 x (v if v < 1, else v^2))) x n.
pub fn energy_per_tick(v: f64, n: usize) -> i64 {
    let f = if v < 1.0 { v } else { v * v };
    ((32.0 * f).floor() as i64).max(1) * n as i64
}

/// The furnace's moving parts, saved in the block entity.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Furnace {
    /// The flame bar p, 0..1.
    pub power: f64,
    /// Batch progress, 0..1.
    pub progress: f64,
    /// Held at 100 % because no result fitted; cleared when the main storage changes.
    pub blocked: bool,
}

/// What one tick asks the game to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Nothing,
    /// Progress reached 1 last tick: try to finish every valid slot now (the energy is already paid).
    Finish,
}

impl Furnace {
    /// One server tick. `active` is the redstone rule; `stored` is the energy store, paid from here.
    pub fn tick(&mut self, active: bool, stored: &mut i64, inputs: &[Option<Input>; FURNACE], sticky: bool) -> Action {
        let enabled = active && *stored > 0;
        let valid_n = inputs.iter().filter(|i| valid(**i, sticky)).count();
        let smelting = enabled && valid_n > 0 && !self.blocked;
        let target = if smelting { (*stored as f64 / (CAPACITY as f64 / 4.0)).min(1.0) } else { 0.0 };
        if self.power < target {
            self.power = (self.power + 0.1).min(target);
        } else {
            self.power = (self.power - 0.1).max(target);
        }
        let v = self.power * 4.0;
        if self.blocked {
            return Action::Nothing;
        }
        if !smelting {
            self.progress = (self.progress - 0.01).max(0.0);
            return Action::Nothing;
        }
        let cost = energy_per_tick(v, valid_n);
        let paid = cost.min(*stored);
        *stored -= paid;
        if self.progress >= 1.0 - 1e-9 {
            return Action::Finish;
        }
        let slowest = inputs.iter().filter(|i| valid(**i, sticky)).filter_map(|i| i.and_then(|i| i.cook_time)).max().unwrap_or(200).max(1);
        let fraction = if cost > 0 { paid as f64 / cost as f64 } else { 1.0 };
        self.progress += v / f64::from(slowest) * fraction;
        if self.progress >= 1.0 - 1e-9 {
            self.progress = 1.0;
        }
        Action::Nothing
    }

    /// After a Finish: at least one item finished resets the batch; none (the main storage full for all of them)
    /// holds it at 100 % until the main storage changes.
    pub fn finished(&mut self, any: bool) {
        if any {
            self.progress = 0.0;
        } else {
            self.blocked = true;
            self.progress = 1.0;
        }
    }

    /// The main storage changed: a held batch may try again.
    pub fn unblock(&mut self) {
        self.blocked = false;
    }
}

/// A stack for the feed planner: an identity (item and components), a count and its stack limit.
#[derive(Clone, Debug, PartialEq)]
pub struct Stack {
    pub key: String,
    pub count: u32,
    pub max: u32,
    pub smeltable: bool,
}

/// One move of the planner: `count` items from main slot `from` into furnace slot `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Move {
    pub from: usize,
    pub to: usize,
    pub count: u32,
}

/// The auto-feed walk: from the first main slot, each smeltable stack tops up furnace slots holding the same item,
/// then (All only) fills empty ones; it stops once every furnace slot is full (at its limit, or empty when the mode
/// is not All). The moves are applied to `furnace` and `main` here too.
pub fn auto_feed(mode: Feed, furnace: &mut [Option<Stack>; FURNACE], main: &mut [Option<Stack>]) -> Vec<Move> {
    let mut moves = Vec::new();
    if mode == Feed::Off {
        return moves;
    }
    let all = mode == Feed::All;
    let full = |f: &[Option<Stack>; FURNACE]| f.iter().all(|s| match s {
        Some(s) => s.count >= s.max,
        None => !all,
    });
    for (from, cell) in main.iter_mut().enumerate() {
        if full(furnace) {
            break;
        }
        let Some(src) = cell.as_mut() else { continue };
        if !src.smeltable {
            continue;
        }
        for (to, slot) in furnace.iter_mut().enumerate() {
            if src.count == 0 {
                break;
            }
            if let Some(dst) = slot.as_mut().filter(|d| d.key == src.key && d.count < d.max) {
                let n = (dst.max - dst.count).min(src.count);
                dst.count += n;
                src.count -= n;
                moves.push(Move { from, to, count: n });
            }
        }
        if all {
            for (to, slot) in furnace.iter_mut().enumerate() {
                if src.count == 0 {
                    break;
                }
                if slot.is_none() {
                    let n = src.count.min(src.max);
                    *slot = Some(Stack { count: n, ..src.clone() });
                    src.count -= n;
                    moves.push(Move { from, to, count: n });
                }
            }
        }
        if src.count == 0 {
            *cell = None;
        }
    }
    moves
}

/// Ticks between a change to the furnace inputs or the main storage and the auto-feed run.
pub const FEED_DELAY: i32 = 10;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout() {
        assert_eq!((FURNACE_AT, ENERGY_SLOT, GRID_AT, RESULT, SLOTS), (260, 265, 266, 275, 276));
        assert_eq!(MAIN, COLUMNS * 10);
    }

    #[test]
    fn blocked_names() {
        let c = ChestConfig::default().blocked_names;
        assert!(blocked("sunnyevolution:solarium_chest", &c));
        assert!(blocked("minecraft:red_shulker_box", &c));
        assert!(blocked("somemod:big_bag", &c));
        assert!(!blocked("minecraft:chest", &c));
        let full = vec!["minecraft:bundle".to_owned()];
        assert!(blocked("minecraft:bundle", &full));
        // A namespace-only entry with ":" tests the full id; without ":" only the path.
        assert!(!blocked("bagmod:stone", &["bag".to_owned()]));
        assert!(blocked("bagmod:stone", &["bagmod:".to_owned()]));
    }

    #[test]
    fn redstone_modes() {
        assert!(Redstone::Always.active(false) && Redstone::Always.active(true));
        assert!(Redstone::WithSignal.active(true) && !Redstone::WithSignal.active(false));
        assert!(Redstone::WithoutSignal.active(false) && !Redstone::WithoutSignal.active(true));
        assert_eq!(Redstone::WithoutSignal.next(), Redstone::Always);
    }

    #[test]
    fn energy_formula() {
        // Full speed v = 4: 32 x 16 = 512 per slot.
        assert_eq!(energy_per_tick(4.0, 1), 512);
        assert_eq!(energy_per_tick(4.0, 5), 2560);
        assert_eq!(energy_per_tick(0.5, 2), 32);
        assert_eq!(energy_per_tick(0.0, 3), 3);
    }

    fn ore(count: u32) -> Option<Input> {
        Some(Input { count, cook_time: Some(200) })
    }

    /// At full speed a 200-tick recipe takes 50 ticks of progress (after the flame bar has risen).
    #[test]
    fn full_speed_batch() {
        let mut f = Furnace { power: 1.0, ..Furnace::default() };
        let mut e = CAPACITY;
        let inputs = [ore(5), ore(5), None, None, None];
        let mut ticks = 0;
        while f.tick(true, &mut e, &inputs, false) != Action::Finish {
            ticks += 1;
            assert!(ticks < 100);
        }
        assert_eq!(ticks, 50);
        assert_eq!(CAPACITY - e, 51 * 1024);
        f.finished(true);
        assert_eq!(f.progress, 0.0);
    }

    #[test]
    fn power_rises_and_follows_store() {
        let mut f = Furnace::default();
        let mut e = CAPACITY / 8; // target 0.5
        let inputs = [ore(1), None, None, None, None];
        f.tick(true, &mut e, &inputs, false);
        assert!((f.power - 0.1).abs() < 1e-9);
        for _ in 0..10 {
            f.tick(true, &mut e, &inputs, false);
        }
        assert!(f.power <= 0.5 + 1e-9);
    }

    #[test]
    fn idle_progress_falls_and_blocked_holds() {
        let mut f = Furnace { progress: 0.5, ..Furnace::default() };
        let mut e = 0;
        f.tick(true, &mut e, &[ore(3), None, None, None, None], false);
        assert!((f.progress - 0.49).abs() < 1e-9);
        let mut b = Furnace { progress: 1.0, power: 1.0, blocked: false };
        b.finished(false);
        let mut e = CAPACITY;
        for _ in 0..50 {
            assert_eq!(b.tick(true, &mut e, &[ore(3), None, None, None, None], false), Action::Nothing);
        }
        assert_eq!(b.progress, 1.0);
        b.unblock();
        assert_eq!(b.tick(true, &mut e, &[ore(3), None, None, None, None], false), Action::Finish);
    }

    #[test]
    fn sticky_keeps_the_last_item() {
        assert!(!valid(ore(1), true));
        assert!(valid(ore(2), true));
        assert!(valid(ore(1), false));
        assert!(!valid(Some(Input { count: 4, cook_time: None }), false));
    }

    #[test]
    fn short_energy_scales_the_step() {
        let mut f = Furnace { power: 1.0, ..Furnace::default() };
        let mut e = 256; // half of 512
        // The power target falls with the store, so the speed drops too; the step is scaled by what was paid.
        f.tick(true, &mut e, &[ore(4), None, None, None, None], false);
        assert_eq!(e, 0);
        assert!(f.progress > 0.0 && f.progress < 4.0 / 200.0);
    }

    fn st(key: &str, count: u32, smeltable: bool) -> Option<Stack> {
        Some(Stack { key: key.into(), count, max: 64, smeltable })
    }

    #[test]
    fn feed_all_fills_and_tops_up() {
        let mut furnace = [st("iron", 60, true), None, None, None, None];
        let mut main = vec![st("dirt", 64, false), st("iron", 10, true), st("gold", 64, true), st("sand", 200, true)];
        let moves = auto_feed(Feed::All, &mut furnace, &mut main);
        assert_eq!(moves[0], Move { from: 1, to: 0, count: 4 });
        assert_eq!(moves[1], Move { from: 1, to: 1, count: 6 });
        assert_eq!(furnace[0].as_ref().unwrap().count, 64);
        assert_eq!(furnace[2].as_ref().unwrap().key, "gold");
        assert!(main[1].is_none() && main[2].is_none());
        assert_eq!(furnace.iter().filter(|s| s.is_some()).count(), 5);
    }

    #[test]
    fn feed_filtered_only_tops_up() {
        let mut furnace = [st("iron", 10, true), None, None, None, None];
        let mut main = vec![st("gold", 64, true), st("iron", 64, true)];
        let moves = auto_feed(Feed::Filtered, &mut furnace, &mut main);
        assert_eq!(moves, vec![Move { from: 1, to: 0, count: 54 }]);
        assert!(furnace[1].is_none());
        assert_eq!(main[0].as_ref().unwrap().count, 64);
        assert!(auto_feed(Feed::Off, &mut furnace, &mut main).is_empty());
    }
}
