//! What a click does, over a small view of the world so every refusal can be tested without a host.

use super::data::{Bind, Link, Queue};
use crate::addons::extendedae::wireless::{self, SetFreq};
use crate::api::Pos;

/// `wirelessMaxQueueSize`.
pub(super) const MAX_QUEUE: usize = 10;

/// `WirelessFail`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fail {
    OutOfRange,
    SelfReference,
    CrossDimension,
    Missing,
    OutOfPort,
}

impl Fail {
    pub(super) fn key(self) -> &'static str {
        match self {
            Self::OutOfRange => "chat.wireless_connect.out_of_range",
            Self::SelfReference => "chat.wireless_connect.self_reference",
            Self::CrossDimension => "chat.wireless_connect.cross_dimension",
            Self::Missing => "chat.wireless_connect.missing",
            Self::OutOfPort => "chat.wireless_connect.out_of_port",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Device {
    Connector,
    /// A hub takes many links, so it may be queued many times.
    Hub,
}

/// The clicked level as the kits see it.
pub(super) trait Wires {
    /// The id of the level being clicked in.
    fn dimension(&self) -> String;
    /// The wireless block standing at `pos`, if any.
    fn device(&self, pos: Pos) -> Option<Device>;
    fn loaded(&self, pos: Pos) -> bool;
    /// What a write at `pos` would answer, writing nothing.
    fn check(&self, pos: Pos) -> SetFreq;
    fn set(&mut self, pos: Pos, freq: i64) -> SetFreq;
    fn new_frequency(&mut self) -> i64;
}

/// What a click tells the player (action bar).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Msg {
    Bound(Pos),
    Connected(Pos),
    Added(Pos),
    Failed(Fail),
    Cleared,
    QueueLimit,
    Duplicate,
    Mode(bool),
    QueueCleared,
}

/// A setup kit's click on the wireless block at `here`: bind, or connect to the bound end. `link` is the kit's state.
pub(super) fn kit_click(w: &mut dyn Wires, link: &mut Option<Link>, here: Pos) -> Msg {
    let Some(bound) = link.clone() else {
        let freq = w.new_frequency();
        *link = Some(Link { freq, bind: Bind { dimension: w.dimension(), pos: here } });
        return Msg::Bound(here);
    };
    match connect(w, &bound, here) {
        Ok(()) => {
            *link = None;
            Msg::Connected(bound.bind.pos)
        }
        Err(fail) => Msg::Failed(fail),
    }
}

/// `WirelessHelpers.connectWireless`: both ends take the frequency, or neither does.
fn connect(w: &mut dyn Wires, link: &Link, here: Pos) -> Result<(), Fail> {
    let there = link.bind.pos;
    if link.bind.dimension != w.dimension() {
        return Err(Fail::CrossDimension);
    }
    if there == here {
        return Err(Fail::SelfReference);
    }
    if !wireless::in_range(there, here) {
        return Err(Fail::OutOfRange);
    }
    for end in [there, here] {
        refuse(w.check(end))?;
    }
    for end in [there, here] {
        refuse(w.set(end, link.freq))?;
    }
    Ok(())
}

fn refuse(answer: SetFreq) -> Result<(), Fail> {
    match answer {
        SetFreq::Done => Ok(()),
        SetFreq::NoPort => Err(Fail::OutOfPort),
        SetFreq::NotWireless => Err(Fail::Missing),
    }
}

/// The advanced kit's click on the wireless block at `here`: queue it in add mode, connect it to the queue's head otherwise.
pub(super) fn advanced_click(w: &mut dyn Wires, queue: &mut Queue, here: Pos) -> Option<Msg> {
    if queue.add_mode {
        return Some(add(w, queue, here));
    }
    use_head(w, queue, here)
}

fn add(w: &mut dyn Wires, queue: &mut Queue, here: Pos) -> Msg {
    let Some(device) = w.device(here) else { return Msg::Failed(Fail::Missing) };
    if queue.entries.len() >= MAX_QUEUE {
        return Msg::QueueLimit;
    }
    let dimension = w.dimension();
    if device == Device::Connector && queue.entries.iter().any(|e| e.bind.dimension == dimension && e.bind.pos == here) {
        return Msg::Duplicate;
    }
    let freq = w.new_frequency();
    queue.entries.push(Link { freq, bind: Bind { dimension, pos: here } });
    Msg::Added(here)
}

/// Connects `here` to the first queued end and takes it off; an end that is loaded and gone is taken off too.
fn use_head(w: &mut dyn Wires, queue: &mut Queue, here: Pos) -> Option<Msg> {
    let head = queue.entries.first()?.clone();
    let result = connect(w, &head, here);
    let broken = result == Err(Fail::Missing)
        && head.bind.dimension == w.dimension()
        && w.loaded(head.bind.pos)
        && w.check(head.bind.pos) == SetFreq::NotWireless;
    if result.is_ok() || broken {
        queue.entries.remove(0);
    }
    Some(match result {
        Ok(()) => Msg::Connected(head.bind.pos),
        Err(fail) => Msg::Failed(fail),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    const OVERWORLD: &str = "minecraft:overworld";

    struct Level {
        dimension: &'static str,
        blocks: HashMap<Pos, Device>,
        ports: HashMap<Pos, usize>,
        unloaded: Vec<Pos>,
        freqs: Vec<(Pos, i64)>,
        next: i64,
    }

    impl Level {
        fn new() -> Self {
            Self { dimension: OVERWORLD, blocks: HashMap::new(), ports: HashMap::new(), unloaded: Vec::new(), freqs: Vec::new(), next: 100 }
        }

        fn with(mut self, pos: Pos, device: Device) -> Self {
            self.blocks.insert(pos, device);
            self.ports.insert(pos, if device == Device::Hub { 8 } else { 1 });
            self
        }
    }

    impl Wires for Level {
        fn dimension(&self) -> String {
            self.dimension.to_owned()
        }

        fn device(&self, pos: Pos) -> Option<Device> {
            self.blocks.get(&pos).copied()
        }

        fn loaded(&self, pos: Pos) -> bool {
            !self.unloaded.contains(&pos)
        }

        fn check(&self, pos: Pos) -> SetFreq {
            if !self.blocks.contains_key(&pos) || !self.loaded(pos) {
                return SetFreq::NotWireless;
            }
            let used = self.freqs.iter().filter(|(p, _)| *p == pos).count();
            if used >= self.ports[&pos] { SetFreq::NoPort } else { SetFreq::Done }
        }

        fn set(&mut self, pos: Pos, freq: i64) -> SetFreq {
            let answer = self.check(pos);
            if answer == SetFreq::Done {
                self.freqs.push((pos, freq));
            }
            answer
        }

        fn new_frequency(&mut self) -> i64 {
            self.next += 1;
            self.next
        }
    }

    const A: Pos = [0, 64, 0];
    const B: Pos = [30, 64, 0];
    const C: Pos = [60, 64, 0];

    fn link(freq: i64, dimension: &str, pos: Pos) -> Link {
        Link { freq, bind: Bind { dimension: dimension.into(), pos } }
    }

    fn pair() -> Level {
        Level::new().with(A, Device::Connector).with(B, Device::Connector)
    }

    // ---- setup kit

    #[test]
    fn the_first_click_binds_with_a_new_frequency_and_writes_nothing() {
        let mut level = pair();
        let mut kit = None;
        assert_eq!(kit_click(&mut level, &mut kit, A), Msg::Bound(A));
        assert_eq!(kit, Some(link(101, OVERWORLD, A)));
        assert!(level.freqs.is_empty());
    }

    #[test]
    fn the_second_click_gives_both_ends_the_frequency_and_clears_the_kit() {
        let mut level = pair();
        let mut kit = None;
        kit_click(&mut level, &mut kit, A);
        assert_eq!(kit_click(&mut level, &mut kit, B), Msg::Connected(A));
        assert_eq!(level.freqs, vec![(A, 101), (B, 101)]);
        assert_eq!(kit, None);
    }

    #[test]
    fn a_hub_end_takes_the_frequency_on_a_port() {
        let mut level = Level::new().with(A, Device::Hub).with(B, Device::Connector);
        let mut kit = Some(link(7, OVERWORLD, A));
        assert_eq!(kit_click(&mut level, &mut kit, B), Msg::Connected(A));
        assert_eq!(level.freqs, vec![(A, 7), (B, 7)]);
    }

    #[test]
    fn another_level_is_cross_dimension() {
        let mut level = pair();
        let mut kit = Some(link(7, "minecraft:the_nether", A));
        assert_eq!(kit_click(&mut level, &mut kit, B), Msg::Failed(Fail::CrossDimension));
        assert!(kit.is_some() && level.freqs.is_empty());
    }

    #[test]
    fn cross_dimension_is_told_before_self_reference() {
        let mut level = pair();
        let mut kit = Some(link(7, "minecraft:the_nether", A));
        assert_eq!(kit_click(&mut level, &mut kit, A), Msg::Failed(Fail::CrossDimension));
    }

    #[test]
    fn the_same_block_twice_is_self_reference() {
        let mut level = pair();
        let mut kit = None;
        kit_click(&mut level, &mut kit, A);
        assert_eq!(kit_click(&mut level, &mut kit, A), Msg::Failed(Fail::SelfReference));
        assert!(kit.is_some() && level.freqs.is_empty());
    }

    #[test]
    fn more_than_a_thousand_blocks_is_out_of_range() {
        let far = [1001, 64, 0];
        let mut level = pair().with(far, Device::Connector);
        let mut kit = Some(link(7, OVERWORLD, A));
        assert_eq!(kit_click(&mut level, &mut kit, far), Msg::Failed(Fail::OutOfRange));
        assert!(level.freqs.is_empty());
        let edge = [1000, 64, 0];
        level.blocks.insert(edge, Device::Connector);
        level.ports.insert(edge, 1);
        assert_eq!(kit_click(&mut level, &mut kit, edge), Msg::Connected(A));
    }

    #[test]
    fn a_hub_with_every_port_linked_is_out_of_port_on_either_end() {
        let mut level = Level::new().with(A, Device::Hub).with(B, Device::Connector);
        level.freqs.extend((0..8).map(|i| (A, i)));
        let mut kit = Some(link(7, OVERWORLD, A));
        assert_eq!(kit_click(&mut level, &mut kit, B), Msg::Failed(Fail::OutOfPort));
        let mut kit = Some(link(7, OVERWORLD, B));
        assert_eq!(kit_click(&mut level, &mut kit, A), Msg::Failed(Fail::OutOfPort));
        assert_eq!(level.freqs.len(), 8);
    }

    #[test]
    fn a_missing_bound_end_is_missing_and_the_clicked_end_is_left_alone() {
        let mut level = Level::new().with(B, Device::Connector);
        let mut kit = Some(link(7, OVERWORLD, A));
        assert_eq!(kit_click(&mut level, &mut kit, B), Msg::Failed(Fail::Missing));
        assert!(level.freqs.is_empty() && kit.is_some());
    }

    #[test]
    fn a_failing_end_stops_the_write_before_either_end_changes() {
        let mut level = Level::new().with(A, Device::Connector).with(B, Device::Hub);
        level.freqs.extend((0..8).map(|i| (B, i)));
        let mut kit = Some(link(7, OVERWORLD, A));
        assert_eq!(kit_click(&mut level, &mut kit, B), Msg::Failed(Fail::OutOfPort));
        assert!(level.freqs.iter().all(|(p, _)| *p == B), "the bound end must not be half-connected");
    }

    // ---- advanced kit

    fn adding() -> Queue {
        Queue { add_mode: true, entries: Vec::new() }
    }

    #[test]
    fn add_mode_queues_the_end_with_its_own_frequency() {
        let mut level = pair();
        let mut queue = adding();
        assert_eq!(advanced_click(&mut level, &mut queue, A), Some(Msg::Added(A)));
        assert_eq!(advanced_click(&mut level, &mut queue, B), Some(Msg::Added(B)));
        assert_eq!(queue.entries, vec![link(101, OVERWORLD, A), link(102, OVERWORLD, B)]);
        assert!(level.freqs.is_empty());
    }

    #[test]
    fn a_connector_may_not_be_queued_twice() {
        let mut level = pair();
        let mut queue = adding();
        advanced_click(&mut level, &mut queue, A);
        assert_eq!(advanced_click(&mut level, &mut queue, A), Some(Msg::Duplicate));
        assert_eq!(queue.entries.len(), 1);
    }

    #[test]
    fn a_hub_may_be_queued_many_times() {
        let mut level = Level::new().with(A, Device::Hub);
        let mut queue = adding();
        for _ in 0..3 {
            assert_eq!(advanced_click(&mut level, &mut queue, A), Some(Msg::Added(A)));
        }
        assert_eq!(queue.entries.iter().map(|e| e.freq).collect::<Vec<_>>(), vec![101, 102, 103]);
    }

    #[test]
    fn the_queue_holds_ten() {
        let mut level = Level::new().with(A, Device::Hub);
        let mut queue = adding();
        for _ in 0..MAX_QUEUE {
            assert_eq!(advanced_click(&mut level, &mut queue, A), Some(Msg::Added(A)));
        }
        assert_eq!(advanced_click(&mut level, &mut queue, A), Some(Msg::QueueLimit));
        assert_eq!(queue.entries.len(), 10);
    }

    #[test]
    fn a_connector_queued_in_another_level_is_not_a_duplicate() {
        let mut level = pair();
        let mut queue = Queue { add_mode: true, entries: vec![link(1, "minecraft:the_nether", A)] };
        assert_eq!(advanced_click(&mut level, &mut queue, A), Some(Msg::Added(A)));
    }

    #[test]
    fn use_mode_connects_to_the_head_and_pops_it() {
        let mut level = Level::new().with(A, Device::Connector).with(B, Device::Connector).with(C, Device::Connector);
        let mut queue = Queue { add_mode: false, entries: vec![link(11, OVERWORLD, A), link(12, OVERWORLD, C)] };
        assert_eq!(advanced_click(&mut level, &mut queue, B), Some(Msg::Connected(A)));
        assert_eq!(level.freqs, vec![(A, 11), (B, 11)]);
        assert_eq!(queue.entries, vec![link(12, OVERWORLD, C)]);
    }

    #[test]
    fn use_mode_with_nothing_queued_does_nothing() {
        let mut level = pair();
        let mut queue = Queue::default();
        assert_eq!(advanced_click(&mut level, &mut queue, A), None);
    }

    #[test]
    fn a_failure_in_use_mode_keeps_the_entry() {
        let far = [2000, 64, 0];
        let mut level = pair().with(far, Device::Connector);
        let mut queue = Queue { add_mode: false, entries: vec![link(11, OVERWORLD, A)] };
        assert_eq!(advanced_click(&mut level, &mut queue, far), Some(Msg::Failed(Fail::OutOfRange)));
        assert_eq!(advanced_click(&mut level, &mut queue, A), Some(Msg::Failed(Fail::SelfReference)));
        assert_eq!(queue.entries.len(), 1);
    }

    #[test]
    fn a_loaded_end_that_is_gone_is_popped() {
        let mut level = Level::new().with(B, Device::Connector);
        let mut queue = Queue { add_mode: false, entries: vec![link(11, OVERWORLD, A), link(12, OVERWORLD, C)] };
        assert_eq!(advanced_click(&mut level, &mut queue, B), Some(Msg::Failed(Fail::Missing)));
        assert_eq!(queue.entries, vec![link(12, OVERWORLD, C)]);
    }

    #[test]
    fn an_unloaded_end_is_kept() {
        let mut level = pair();
        level.unloaded.push(A);
        let mut queue = Queue { add_mode: false, entries: vec![link(11, OVERWORLD, A)] };
        assert_eq!(advanced_click(&mut level, &mut queue, B), Some(Msg::Failed(Fail::Missing)));
        assert_eq!(queue.entries.len(), 1);
    }

    #[test]
    fn an_end_in_another_level_is_kept() {
        let mut level = pair();
        let mut queue = Queue { add_mode: false, entries: vec![link(11, "minecraft:the_nether", A)] };
        assert_eq!(advanced_click(&mut level, &mut queue, B), Some(Msg::Failed(Fail::CrossDimension)));
        assert_eq!(queue.entries.len(), 1);
    }

    #[test]
    fn a_hub_with_no_free_port_keeps_its_entry() {
        let mut level = Level::new().with(A, Device::Hub).with(B, Device::Connector);
        level.freqs.extend((0..8).map(|i| (A, i)));
        let mut queue = Queue { add_mode: false, entries: vec![link(11, OVERWORLD, A)] };
        assert_eq!(advanced_click(&mut level, &mut queue, B), Some(Msg::Failed(Fail::OutOfPort)));
        assert_eq!(queue.entries.len(), 1);
    }

    #[test]
    fn the_five_failures_have_their_own_messages() {
        let keys: Vec<_> = [Fail::OutOfRange, Fail::SelfReference, Fail::CrossDimension, Fail::Missing, Fail::OutOfPort].map(Fail::key).to_vec();
        assert_eq!(
            keys,
            [
                "chat.wireless_connect.out_of_range",
                "chat.wireless_connect.self_reference",
                "chat.wireless_connect.cross_dimension",
                "chat.wireless_connect.missing",
                "chat.wireless_connect.out_of_port",
            ]
        );
    }
}
