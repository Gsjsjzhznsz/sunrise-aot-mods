//! `TileCaner`'s rules with no host in them: the saved state, `pushPattern`'s checks, `isDone` and the tank's room.

use crate::api::storage::{key_from_string, key_to_string};
use crate::api::{AeKey, KeyType};
use mod_api::{Compound, Direction, JavaString, Tag};

pub(super) const POWER_MAX: f64 = 3200.0;
pub(super) const POWER_USAGE: f64 = 80.0;
/// `GenericSlotCapacities` for fluids: what the tank takes through its handler (a pushed pattern may hold more).
pub(super) const TANK_MB: i64 = 4000;

pub(super) const STUFF: &str = "stuff";
const TARGET: &str = "target";
const EJECT_SIDE: &str = "ejectSide";
const MODE: &str = "mode";
const EMPTY_KEY: &str = "emptyKey";
const KEY: &str = "key";
const AMOUNT: &str = "amount";

pub(super) type Tank = Option<(AeKey, i64)>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Mode {
    #[default]
    Fill,
    Empty,
}

impl Mode {
    pub(super) fn toggled(self) -> Self {
        match self {
            Self::Fill => Self::Empty,
            Self::Empty => Self::Fill,
        }
    }

    pub(super) fn ordinal(self) -> i8 {
        match self {
            Self::Fill => 0,
            Self::Empty => 1,
        }
    }
}

fn js(s: &str) -> JavaString {
    JavaString::from(s)
}

fn string(nbt: &Compound, key: &str) -> Option<String> {
    match nbt.get(&js(key)) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()).filter(|s| !s.is_empty()),
        _ => None,
    }
}

fn key_tag(key: Option<&AeKey>) -> Tag {
    Tag::String(js(&key.map(key_to_string).unwrap_or_default()))
}

pub(super) fn read_tank(nbt: &Compound) -> Tank {
    let Some(Tag::List(list)) = nbt.get(&js(STUFF)) else { return None };
    let Some(Tag::Compound(c)) = list.first() else { return None };
    let key = key_from_string(&string(c, KEY)?)?;
    match c.get(&js(AMOUNT)) {
        Some(Tag::Long(n)) if *n > 0 => Some((key, *n)),
        _ => None,
    }
}

/// A list, so a merge into the entity's data replaces it whole (an emptied tank included).
pub(super) fn tank_tag(tank: &Tank) -> Tag {
    let mut c = Compound::new();
    if let Some((key, amount)) = tank {
        c.insert(js(KEY), Tag::String(js(&key_to_string(key))));
        c.insert(js(AMOUNT), Tag::Long(*amount));
    }
    Tag::List(vec![Tag::Compound(c)])
}

pub(super) fn read_mode(nbt: &Compound) -> Mode {
    match nbt.get(&js(MODE)) {
        Some(Tag::Byte(1)) => Mode::Empty,
        _ => Mode::Fill,
    }
}

pub(super) fn mode_entry(mode: Mode) -> (JavaString, Tag) {
    (js(MODE), Tag::Byte(mode.ordinal()))
}

pub(super) fn read_target(nbt: &Compound) -> Option<AeKey> {
    key_from_string(&string(nbt, TARGET)?)
}

/// What a finished and ejected job leaves behind.
pub(super) fn cleared_job() -> [(JavaString, Tag); 2] {
    [(js(TARGET), key_tag(None)), (js(EMPTY_KEY), key_tag(None))]
}

/// `Direction.name()`.
fn side_name(side: Direction) -> &'static str {
    match side {
        Direction::Down => "DOWN",
        Direction::Up => "UP",
        Direction::North => "NORTH",
        Direction::South => "SOUTH",
        Direction::West => "WEST",
        Direction::East => "EAST",
    }
}

pub(super) fn read_eject_side(nbt: &Compound) -> Option<Direction> {
    let name = string(nbt, EJECT_SIDE)?;
    Direction::ALL.into_iter().find(|d| side_name(*d) == name)
}

/// An accepted pattern push: what goes into the two slots and what finishes the job.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Job {
    pub(super) container: AeKey,
    pub(super) tank: Tank,
    pub(super) target: AeKey,
    pub(super) empty_key: Option<AeKey>,
}

impl Job {
    /// The entity data the push writes, `from` being the side to eject back to.
    pub(super) fn data(&self, from: Direction) -> Compound {
        let mut out = Compound::new();
        out.insert(js(STUFF), tank_tag(&self.tank));
        out.insert(js(TARGET), key_tag(Some(&self.target)));
        out.insert(js(EJECT_SIDE), Tag::String(js(side_name(from))));
        out.insert(js(EMPTY_KEY), key_tag(self.empty_key.as_ref()));
        out
    }
}

fn one_item(stack: &(AeKey, i64)) -> bool {
    stack.0.key_type() == KeyType::Items && stack.1 == 1
}

/// A fluid the tank holds: a plain one (the world's tanks and containers are asked by id), in a positive amount.
fn tankable(stack: &(AeKey, i64)) -> bool {
    stack.0.key_type() == KeyType::Fluids && stack.0.components().is_empty() && stack.1 > 0
}

/// The pair with its item second, as upstream swaps them.
fn item_last<'a>(a: &'a (AeKey, i64), b: &'a (AeKey, i64)) -> [&'a (AeKey, i64); 2] {
    if a.0.key_type() == KeyType::Items { [b, a] } else { [a, b] }
}

/// `TileCaner.pushPattern`'s checks, for a caner whose slots are both empty.
pub(super) fn plan(mode: Mode, inputs: &[Vec<(AeKey, i64)>], outputs: &[(AeKey, i64)]) -> Option<Job> {
    match mode {
        Mode::Fill => {
            let [a, b] = inputs else { return None };
            let [fluid, container] = item_last(a.first()?, b.first()?);
            let result = outputs.first()?;
            (tankable(fluid) && one_item(container) && one_item(result)).then(|| Job {
                container: container.0.clone(),
                tank: Some(fluid.clone()),
                target: result.0.clone(),
                empty_key: None,
            })
        }
        Mode::Empty => {
            let ([input], [a, b]) = (inputs, outputs) else { return None };
            let container = input.first()?;
            let [fluid, result] = item_last(a, b);
            (tankable(fluid) && one_item(container) && one_item(result)).then(|| Job {
                container: container.0.clone(),
                tank: None,
                target: result.0.clone(),
                empty_key: Some(fluid.0.clone()),
            })
        }
    }
}

/// `isDone`: the container slot holds exactly the pattern's result.
pub(super) fn is_done(target: Option<&AeKey>, container: Option<(&AeKey, u32)>) -> bool {
    matches!((target, container), (Some(t), Some((held, 1))) if t == held)
}

/// How much of `fluid` the tank still takes.
pub(super) fn room(tank: &Tank, fluid: &AeKey) -> i64 {
    match tank {
        None => TANK_MB,
        Some((held, n)) if held == fluid => (TANK_MB - n).max(0),
        Some(_) => 0,
    }
}

/// The tank with `amount` more of `fluid`; the caller has checked `room`.
pub(super) fn filled(tank: &Tank, fluid: &AeKey, amount: i64) -> Tank {
    let held = tank.as_ref().map_or(0, |t| t.1);
    (held + amount > 0).then(|| (fluid.clone(), held + amount))
}

/// The tank with `amount` less; None once empty.
pub(super) fn drained(tank: &Tank, amount: i64) -> Tank {
    let (key, held) = tank.as_ref()?;
    (*held > amount).then(|| (key.clone(), held - amount))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn water() -> AeKey {
        AeKey::fluid("minecraft:water", "")
    }

    fn item(id: &str) -> AeKey {
        AeKey::item(id, "", 0, 0)
    }

    fn bucket() -> AeKey {
        item("minecraft:bucket")
    }

    fn water_bucket() -> AeKey {
        item("minecraft:water_bucket")
    }

    fn fill_inputs(fluid_first: bool, count: i64) -> Vec<Vec<(AeKey, i64)>> {
        let mut inputs = vec![vec![(water(), 1000)], vec![(bucket(), count)]];
        if !fluid_first {
            inputs.reverse();
        }
        inputs
    }

    #[test]
    fn fill_accepts_water_and_a_bucket_in_either_order() {
        for fluid_first in [true, false] {
            let job = plan(Mode::Fill, &fill_inputs(fluid_first, 1), &[(water_bucket(), 1)]).expect("accepted");
            assert_eq!(job, Job { container: bucket(), tank: Some((water(), 1000)), target: water_bucket(), empty_key: None });
        }
        let big = [vec![(water(), 64_000)], vec![(bucket(), 1)]];
        assert_eq!(plan(Mode::Fill, &big, &[(water_bucket(), 1)]).expect("any amount").tank, Some((water(), 64_000)));
    }

    #[test]
    fn fill_rejects_what_upstream_rejects() {
        let out = [(water_bucket(), 1)];
        assert_eq!(plan(Mode::Fill, &fill_inputs(true, 2), &out), None);
        assert_eq!(plan(Mode::Fill, &fill_inputs(true, 1), &[(water_bucket(), 2)]), None);
        assert_eq!(plan(Mode::Fill, &fill_inputs(true, 1), &[(water(), 1)]), None);
        assert_eq!(plan(Mode::Fill, &[vec![(bucket(), 1)]], &out), None);
        assert_eq!(plan(Mode::Fill, &[vec![(item("minecraft:sand"), 1)], vec![(bucket(), 1)]], &out), None);
        assert_eq!(plan(Mode::Fill, &[vec![(water(), 1000)], vec![(water(), 1000)]], &out), None);
        assert_eq!(plan(Mode::Fill, &[vec![], vec![(bucket(), 1)]], &out), None);
        assert_eq!(plan(Mode::Fill, &[vec![(AeKey::fluid("minecraft:water", "tagged"), 1000)], vec![(bucket(), 1)]], &out), None);
    }

    #[test]
    fn empty_accepts_a_container_for_a_fluid_and_an_item() {
        let inputs = [vec![(water_bucket(), 1)]];
        for outputs in [[(water(), 1000), (bucket(), 1)], [(bucket(), 1), (water(), 1000)]] {
            let job = plan(Mode::Empty, &inputs, &outputs).expect("accepted");
            assert_eq!(job, Job { container: water_bucket(), tank: None, target: bucket(), empty_key: Some(water()) });
        }
    }

    #[test]
    fn empty_rejects_other_shapes() {
        let outputs = [(water(), 1000), (bucket(), 1)];
        assert_eq!(plan(Mode::Empty, &[vec![(water_bucket(), 2)]], &outputs), None);
        assert_eq!(plan(Mode::Empty, &[vec![(water_bucket(), 1)]], &[(bucket(), 1)]), None);
        assert_eq!(plan(Mode::Empty, &[vec![(water_bucket(), 1)]], &[(water(), 1000), (bucket(), 2)]), None);
        assert_eq!(plan(Mode::Empty, &[vec![(water_bucket(), 1)]], &[(item("minecraft:sand"), 1), (bucket(), 1)]), None);
        assert_eq!(plan(Mode::Empty, &fill_inputs(true, 1), &outputs), None);
    }

    #[test]
    fn a_job_is_done_only_with_the_result_in_the_slot() {
        let target = water_bucket();
        assert!(is_done(Some(&target), Some((&water_bucket(), 1))));
        assert!(!is_done(Some(&target), Some((&bucket(), 1))));
        assert!(!is_done(Some(&target), Some((&water_bucket(), 2))));
        assert!(!is_done(Some(&target), None));
        assert!(!is_done(None, Some((&water_bucket(), 1))));
    }

    #[test]
    fn the_pushed_data_round_trips_and_a_finished_job_clears() {
        let job = plan(Mode::Empty, &[vec![(water_bucket(), 1)]], &[(water(), 1000), (bucket(), 1)]).expect("accepted");
        let mut nbt = job.data(Direction::East);
        assert_eq!(read_target(&nbt), Some(bucket()));
        assert_eq!(read_eject_side(&nbt), Some(Direction::East));
        assert_eq!(read_tank(&nbt), None);
        assert_eq!(string(&nbt, EMPTY_KEY), Some(key_to_string(&water())));
        for (k, v) in cleared_job() {
            nbt.insert(k, v);
        }
        assert_eq!((read_target(&nbt), string(&nbt, EMPTY_KEY)), (None, None));
        assert_eq!(read_eject_side(&nbt), Some(Direction::East));
    }

    #[test]
    fn mode_and_tank_save_and_load() {
        let mut nbt = Compound::new();
        assert_eq!((read_mode(&nbt), read_tank(&nbt)), (Mode::Fill, None));
        let (k, v) = mode_entry(Mode::Fill.toggled());
        nbt.insert(k, v);
        nbt.insert(js(STUFF), tank_tag(&Some((water(), 1500))));
        assert_eq!((read_mode(&nbt), read_tank(&nbt)), (Mode::Empty, Some((water(), 1500))));
        nbt.insert(js(STUFF), tank_tag(&None));
        assert_eq!(read_tank(&nbt), None);
    }

    #[test]
    fn the_tank_holds_four_buckets_of_one_fluid() {
        let lava = AeKey::fluid("minecraft:lava", "");
        let tank = filled(&None, &water(), 3000);
        assert_eq!((room(&None, &water()), room(&tank, &water()), room(&tank, &lava)), (4000, 1000, 0));
        assert_eq!(room(&Some((water(), 64_000)), &water()), 0);
        assert_eq!(drained(&tank, 1000), Some((water(), 2000)));
        assert_eq!(drained(&tank, 3000), None);
        assert_eq!(filled(&None, &water(), 0), None);
    }
}
