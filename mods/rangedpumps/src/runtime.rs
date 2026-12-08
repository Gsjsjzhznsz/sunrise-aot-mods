// Pure scan and tank logic for Ranged Pumps (standalone crate lib, injected
// as `crate::game::rangedpumps`). No game access lives here.
//
// Upstream keeps a pump's scan as `range`, `columnIndex` and `currentPos`:
// it walks one column of the world below the pump down to the dimension's
// minimum Y, then the eight columns of a radius-1 ring, then radius 2, and so
// on out to the configured range. Only a still source block (level 0) is
// drained, one whole bucket at a time, into a single 32-bucket tank.

pub type Pos = [i32; 3];

/// Upstream `ServerConfig` default for `range`.
pub const DEFAULT_RANGE: i32 = 64;
/// Upstream `ServerConfig` clamps the range to 0..=1024.
pub const MAX_RANGE: i32 = 1024;
/// Upstream `ServerConfig` default for `speed`: one move every 8 ticks.
pub const SPEED_TICKS: u32 = 8;
/// Upstream `tankCapacity`: 32 buckets, in millibuckets.
pub const TANK_CAPACITY: i32 = 32_000;
/// One bucket in millibuckets (`FluidType.BUCKET_VOLUME`).
pub const BUCKET: i32 = 1_000;

/// The saved state of one pump's scan (upstream `range`, `columnIndex`,
/// `currentPos`). `range` starts at -1, which names the single column below
/// the pump.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scan {
    pub range: i32,
    pub column_index: i32,
    pub current: Option<Pos>,
}

impl Default for Scan {
    fn default() -> Self {
        Scan::new()
    }
}

impl Scan {
    pub const fn new() -> Self {
        Scan {
            range: -1,
            column_index: 0,
            current: None,
        }
    }

    /// Upstream `getColumnCount`: one column below the pump at range -1 and
    /// a `2 * range + 1` square's perimeter afterwards (`8 + 8 * range`).
    pub fn column_count(range: i32) -> i32 {
        if range < 0 { 1 } else { 8 + 8 * range }
    }

    /// Upstream `getColumn`: the top block of the column at `index`, one
    /// block below the pump. Indexes outside the perimeter are clamped to the
    /// last column by the caller's count.
    pub fn column(origin: Pos, range: i32, index: i32) -> Pos {
        let [x, y, z] = origin;
        let top = y - 1;
        if range < 0 {
            return [x, top, z];
        }
        let horizontal = 3 + 2 * range;
        let vertical = 1 + 2 * range;
        let mut i = index;
        if i < horizontal {
            // Top edge, left to right.
            return [x - range - 1 + i, top, z - range - 1];
        }
        i -= horizontal;
        if i < vertical {
            // Right edge, top to bottom.
            return [x - range - 1 + vertical + 1, top, z - range - 1 + i + 1];
        }
        i -= vertical;
        if i < horizontal {
            // Bottom edge, right to left.
            return [
                x - range - 1 + horizontal - i - 1,
                top,
                z - range - 1 + horizontal - 1,
            ];
        }
        i -= horizontal;
        // Left edge, bottom to top.
        [x - range - 1, top, z - range - 1 + vertical - i]
    }

    /// Upstream `updateCurrentPosition`: the next position this pump should
    /// inspect, or `Step::NONE` once it has passed `max_range`. A column
    /// descends one block per call until it reaches `min_y`; the next call
    /// starts the next column.
    ///
    /// A pump may legally stand on the dimension's bottom block, so every
    /// column of its scan can start *below* `min_y` (`origin.y - 1 < min_y`).
    /// Every column of a ring shares the pump's own top, so that is a property
    /// of the origin, not of one column: the scan ends at once when the top is
    /// below the floor. Walking the ring to skip column after column instead
    /// cost one server tick **4,206,601 columns** at the maximum range (17,161
    /// at the default) — the synchronous stall the source review found.
    ///
    /// The call opens at most one column, so its cost is constant however far
    /// out the ring reaches. A column also ends at or below `min_y` rather than
    /// only *on* it, otherwise the descent would never stop.
    pub fn advance(&mut self, origin: Pos, min_y: i32, max_range: i32) -> Step {
        if origin[1].saturating_sub(1) < min_y {
            // No column of this scan is inside the world: nothing to visit, ever.
            self.range = max_range.saturating_add(1);
            self.current = None;
            return Step::NONE;
        }
        let at_bottom = self.current.is_some_and(|pos| pos[1] <= min_y);
        if self.current.is_none() || at_bottom {
            if self.column_index >= Self::column_count(self.range) {
                self.range += 1;
                self.column_index = 0;
            }
            if self.range > max_range {
                self.current = None;
                return Step::NONE;
            }
            let pos = Self::column(origin, self.range, self.column_index);
            self.column_index += 1;
            self.current = Some(pos);
            return Step {
                pos: Some(pos),
                columns: 1,
            };
        }
        let mut pos = self.current.expect("a current column exists");
        pos[1] -= 1;
        self.current = Some(pos);
        Step {
            pos: Some(pos),
            columns: 0,
        }
    }

    /// The three saved fields (upstream `range`, `columnIndex`, `currentPos`).
    pub fn saved(&self) -> (i32, i32, Option<Pos>) {
        (self.range, self.column_index, self.current)
    }

    /// Restore from a save made by [`Scan::saved`].
    pub fn from_saved(range: i32, column_index: i32, current: Option<Pos>) -> Self {
        Scan {
            range,
            column_index: column_index.max(0),
            current,
        }
    }
}

/// What one [`Scan::advance`] call did: the next position to inspect, if any,
/// and the ring columns it opened to find it.
///
/// `columns` is the scan's own cost, and it is what the source review measured:
/// a call that opens no column and still finds nothing has decided the whole
/// scan is empty without walking it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// The next position to inspect, or `None` when the scan has nothing left.
    pub pos: Option<Pos>,
    /// Ring columns opened by this call: at most one.
    pub columns: u32,
}

impl Step {
    /// A call that visited nothing and finished (or found nothing).
    pub const NONE: Step = Step {
        pos: None,
        columns: 0,
    };
}

/// A still source block's fluid, as upstream `drainFluidAt` accepts it:
/// `LiquidBlock` with `LEVEL == 0`. A waterlogged stair is a stair block, and
/// flowing water (`level` 1..7) is not a source, so neither is pumped.
pub fn source_fluid(block: &str, level: Option<&str>) -> Option<&'static str> {
    match (block, level) {
        ("minecraft:water", Some("0")) => Some("minecraft:water"),
        ("minecraft:lava", Some("0")) => Some("minecraft:lava"),
        _ => None,
    }
}

/// The pump's single tank, in millibuckets. It holds one fluid at a time,
/// like the pin's `native_block_entity_fluids` tanks and upstream's
/// `FluidStacksResourceHandler`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tank {
    pub fluid: Option<String>,
    pub amount: i32,
}

impl Default for Tank {
    fn default() -> Self {
        Tank::EMPTY
    }
}

impl Tank {
    pub const EMPTY: Tank = Tank {
        fluid: None,
        amount: 0,
    };

    /// A tank holding `fluid` millibuckets, clamped to `0..=TANK_CAPACITY`.
    /// No fluid is an empty tank.
    pub fn new(fluid: &str, amount: i32) -> Self {
        if amount <= 0 {
            return Tank::EMPTY;
        }
        Tank {
            fluid: Some(fluid.to_owned()),
            amount: amount.min(TANK_CAPACITY),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.fluid.is_none() || self.amount <= 0
    }

    /// Room for `fluid`: all of the capacity when empty, the free part when
    /// it holds the same fluid, and none when it holds another.
    pub fn room_for(&self, fluid: &str) -> i32 {
        if self.is_empty() {
            return TANK_CAPACITY;
        }
        if self.fluid.as_deref() == Some(fluid) {
            return (TANK_CAPACITY - self.amount).max(0);
        }
        0
    }

    /// Whether a whole bucket fits, which is what upstream requires before it
    /// removes a source block.
    pub fn can_take_bucket(&self, fluid: &str) -> bool {
        self.room_for(fluid) >= BUCKET
    }

    /// Insert exactly one bucket; `false` (and no change) when it does not
    /// fit, mirroring upstream's `internalInsert(...) != BUCKET_VOLUME` guard.
    pub fn insert_bucket(&mut self, fluid: &str) -> bool {
        if !self.can_take_bucket(fluid) {
            return false;
        }
        if self.is_empty() {
            self.fluid = Some(fluid.to_owned());
            self.amount = 0;
        }
        self.amount += BUCKET;
        true
    }
}

/// The message a right click reports (upstream `PumpState`), without the
/// energy states of the energy-gated slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PumpState {
    Working,
    Full,
    Done,
}

impl PumpState {
    pub fn of(scan: &Scan, max_range: i32, tank: &Tank) -> Self {
        if scan.range > max_range {
            PumpState::Done
        } else if tank.amount > TANK_CAPACITY - BUCKET {
            PumpState::Full
        } else {
            PumpState::Working
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The position a call found, for the tests that only care about it.
    fn next(scan: &mut Scan, origin: Pos, min_y: i32, max_range: i32) -> Option<Pos> {
        scan.advance(origin, min_y, max_range).pos
    }

    #[test]
    fn column_counts_match_the_upstream_ring() {
        assert_eq!(Scan::column_count(-1), 1);
        assert_eq!(Scan::column_count(0), 8);
        assert_eq!(Scan::column_count(1), 16);
        assert_eq!(Scan::column_count(2), 24);
    }

    #[test]
    fn the_first_column_is_the_block_below_the_pump() {
        let mut scan = Scan::new();
        assert_eq!(next(&mut scan, [0, 64, 0], -64, 64), Some([0, 63, 0]));
    }

    #[test]
    fn a_column_descends_one_block_per_advance() {
        let mut scan = Scan::new();
        assert_eq!(next(&mut scan, [0, 64, 0], -64, 64), Some([0, 63, 0]));
        assert_eq!(next(&mut scan, [0, 64, 0], -64, 64), Some([0, 62, 0]));
        assert_eq!(next(&mut scan, [0, 64, 0], -64, 64), Some([0, 61, 0]));
    }

    #[test]
    fn range_zero_visits_the_eight_neighbours_after_the_below_column() {
        let mut scan = Scan::new();
        // The column below the pump is the whole of range -1.
        assert_eq!(next(&mut scan, [0, 64, 0], 63, 64), Some([0, 63, 0]));
        let mut ring = Vec::new();
        for _ in 0..8 {
            ring.push(next(&mut scan, [0, 64, 0], 63, 64).expect("a ring column"));
        }
        ring.sort_unstable();
        assert_eq!(
            ring,
            vec![
                [-1, 63, -1],
                [-1, 63, 0],
                [-1, 63, 1],
                [0, 63, -1],
                [0, 63, 1],
                [1, 63, -1],
                [1, 63, 0],
                [1, 63, 1],
            ]
        );
    }

    #[test]
    fn range_one_visits_a_sixteen_column_ring_at_radius_two() {
        let mut scan = Scan::new();
        assert_eq!(next(&mut scan, [0, 64, 0], 63, 1), Some([0, 63, 0]));
        // Consume the range-0 ring.
        for _ in 0..8 {
            next(&mut scan, [0, 64, 0], 63, 1);
        }
        let mut ring = Vec::new();
        for _ in 0..16 {
            ring.push(next(&mut scan, [0, 64, 0], 63, 1).expect("a ring column"));
        }
        assert_eq!(
            ring.iter()
                .filter(|p| p[0].abs() == 2 || p[2].abs() == 2)
                .count(),
            16
        );
        assert!(ring.iter().all(|p| p[0].abs() <= 2 && p[2].abs() <= 2));
    }

    #[test]
    fn the_scan_is_done_after_the_configured_range() {
        let mut scan = Scan::new();
        assert_eq!(next(&mut scan, [0, 64, 0], 63, 0), Some([0, 63, 0]));
        // The next advance switches to the range-0 ring.
        assert_eq!(next(&mut scan, [0, 64, 0], 63, 0), Some([-1, 63, -1]));
        for _ in 0..7 {
            assert!(next(&mut scan, [0, 64, 0], 63, 0).is_some());
        }
        assert_eq!(next(&mut scan, [0, 64, 0], 63, 0), None);
        assert_eq!(next(&mut scan, [0, 64, 0], 63, 0), None);
        assert_eq!(scan.range, 1);
    }

    #[test]
    fn a_pump_below_the_floor_ends_its_scan_without_opening_a_column() {
        // A pump standing on a dimension's lowest buildable layer: its columns all start below
        // `min_y`, so the whole scan is empty from the origin alone. Opening even one column here
        // is the unbounded tick the source review found: the ring holds `1 + 8 * (r + 1) +
        // 8 * r * (r + 1) / 2` columns, 17,161 at the default range and 4,206,601 at the maximum.
        for max_range in [DEFAULT_RANGE, MAX_RANGE] {
            let mut scan = Scan::new();
            let step = scan.advance([0, -64, 0], -64, max_range);
            assert_eq!(step.pos, None);
            assert_eq!(
                step.columns, 0,
                "range {max_range}: the scan opened a column although none can hold a block"
            );
            assert_eq!(
                scan.range,
                max_range + 1,
                "range {max_range}: the scan must be finished, not merely idle"
            );
            assert_eq!(scan.current, None);
            assert_eq!(
                PumpState::of(&scan, max_range, &Tank::EMPTY),
                PumpState::Done,
                "range {max_range}: the pump reports the finished scan"
            );
            // And it stays finished instead of starting the ring over.
            assert_eq!(scan.advance([0, -64, 0], -64, max_range), Step::NONE);
            assert_eq!(scan.range, max_range + 1);
        }
    }

    #[test]
    fn one_call_opens_at_most_one_column() {
        // The scan's cost per call, whatever the ring: a call either descends its current column
        // or opens the next one, never walks a run of columns.
        let mut scan = Scan::new();
        let mut calls = 0_u32;
        loop {
            let step = scan.advance([0, 8, 0], 6, 8);
            assert!(
                step.columns <= 1,
                "call {calls} opened {} columns",
                step.columns
            );
            calls += 1;
            if step.pos.is_none() {
                break;
            }
            assert!(calls < 10_000, "a range-8 scan is far smaller than this");
        }
        assert_eq!(scan.range, 9, "the scan finished at its configured range");
    }

    #[test]
    fn a_pump_on_the_bottom_block_stops_instead_of_descending_forever() {
        // A pump standing on the legal bottom block: every column of its scan starts below
        // `min_y`, so there is nothing to drain — the scan must finish, never decrement past
        // the floor, and never open a column to discover it.
        let mut scan = Scan::new();
        let mut seen = Vec::new();
        for _ in 0..64 {
            let step = scan.advance([0, -64, 0], -64, 0);
            assert_eq!(step.columns, 0);
            match step.pos {
                Some(pos) => seen.push(pos),
                None => break,
            }
        }
        assert!(
            seen.is_empty(),
            "a column that starts below min_y yields no position, got {seen:?}"
        );
        assert_eq!(
            scan.advance([0, -64, 0], -64, 0),
            Step::NONE,
            "and the scan is finished rather than stuck"
        );
    }

    #[test]
    fn a_column_ends_at_the_floor_and_the_next_one_starts() {
        // Reaching `min_y` is the end of the column; the next call moves on.
        let mut scan = Scan::new();
        assert_eq!(next(&mut scan, [0, -61, 0], -64, 0), Some([0, -62, 0]));
        assert_eq!(next(&mut scan, [0, -61, 0], -64, 0), Some([0, -63, 0]));
        assert_eq!(next(&mut scan, [0, -61, 0], -64, 0), Some([0, -64, 0]));
        assert_eq!(
            next(&mut scan, [0, -61, 0], -64, 0),
            Some([-1, -62, -1]),
            "the column below the pump ends at the floor, not past it"
        );
    }

    #[test]
    fn only_still_water_and_lava_sources_are_drained() {
        assert_eq!(
            source_fluid("minecraft:water", Some("0")),
            Some("minecraft:water")
        );
        assert_eq!(
            source_fluid("minecraft:lava", Some("0")),
            Some("minecraft:lava")
        );
        assert_eq!(source_fluid("minecraft:water", Some("1")), None);
        assert_eq!(source_fluid("minecraft:water", Some("7")), None);
        assert_eq!(source_fluid("minecraft:water", None), None);
        assert_eq!(source_fluid("minecraft:stone", None), None);
        assert_eq!(
            source_fluid("minecraft:oak_stairs", Some("0")),
            None,
            "a waterlogged stair is a stair block, not a source"
        );
    }

    #[test]
    fn a_tank_takes_whole_buckets_of_one_fluid_up_to_its_capacity() {
        let mut tank = Tank::EMPTY;
        assert_eq!(tank.room_for("minecraft:water"), TANK_CAPACITY);
        assert!(tank.insert_bucket("minecraft:water"));
        assert_eq!(tank.fluid.as_deref(), Some("minecraft:water"));
        assert_eq!(tank.amount, BUCKET);
        assert_eq!(tank.room_for("minecraft:water"), TANK_CAPACITY - BUCKET);
        assert!(tank.insert_bucket("minecraft:water"));
        assert_eq!(tank.amount, 2 * BUCKET);
    }

    #[test]
    fn a_tank_refuses_a_different_fluid_and_a_partial_bucket() {
        let mut tank = Tank::new("minecraft:water", BUCKET);
        assert_eq!(tank.room_for("minecraft:lava"), 0);
        assert!(!tank.can_take_bucket("minecraft:lava"));
        assert!(!tank.insert_bucket("minecraft:lava"));
        assert_eq!(tank.amount, BUCKET);

        let mut nearly = Tank::new("minecraft:water", TANK_CAPACITY - 999);
        assert!(!nearly.can_take_bucket("minecraft:water"));
        assert!(!nearly.insert_bucket("minecraft:water"));
        assert_eq!(nearly.amount, TANK_CAPACITY - 999);
    }

    #[test]
    fn the_state_is_done_then_full_else_working() {
        let working = Scan::new();
        assert_eq!(
            PumpState::of(&working, 64, &Tank::EMPTY),
            PumpState::Working
        );
        let full = Tank::new("minecraft:water", TANK_CAPACITY - 999);
        assert_eq!(PumpState::of(&working, 64, &full), PumpState::Full);
        let mut done = Scan::new();
        next(&mut done, [0, 64, 0], 63, 0);
        for _ in 0..9 {
            next(&mut done, [0, 64, 0], 63, 0);
        }
        assert_eq!(PumpState::of(&done, 0, &Tank::EMPTY), PumpState::Done);
    }

    #[test]
    fn scan_round_trips_through_its_saved_fields() {
        let mut scan = Scan::new();
        next(&mut scan, [0, 64, 0], -64, 64);
        let (range, column_index, current) = scan.saved();
        let restored = Scan::from_saved(range, column_index, current);
        assert_eq!(restored, scan);
    }
}
