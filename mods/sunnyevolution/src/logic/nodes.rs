//! Energy nodes (04-energy-nodes.md): per-tier numbers, balancing, link rules, the node linker and wireless
//! machine links.

use super::{Pos, Tier};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Relay,
    Io,
    Wireless,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Relay => "relay",
            Kind::Io => "io",
            Kind::Wireless => "wireless",
        }
    }
}

/// Node tiers are Solarium, Corona, Radiant only.
pub fn buffer(t: Tier) -> i64 {
    [4_000_000, 16_000_000, 64_000_000, 64_000_000][t.index()]
}
pub fn range(t: Tier) -> f64 {
    [32.0, 64.0, 127.0, 127.0][t.index()]
}
pub fn max_links(t: Tier, k: Kind) -> usize {
    let i = t.index().min(2);
    match k {
        Kind::Relay => [8, 16, 32][i],
        Kind::Io => [2, 3, 4][i],
        Kind::Wireless => [4, 8, 16][i],
    }
}
pub fn max_machine_links(t: Tier) -> usize {
    [16, 32, 64][t.index().min(2)]
}
pub fn machine_rate(t: Tier) -> i64 {
    [32_000, 128_000, 512_000][t.index().min(2)]
}

/// How much node A (ticking) moves to node B on one link this tick.
pub fn balance(a_stored: i64, a_cap: i64, b_stored: i64, b_cap: i64) -> i64 {
    if a_cap <= 0 || b_cap <= 0 {
        return 0;
    }
    let fa = a_stored as f64 / a_cap as f64;
    let fb = b_stored as f64 / b_cap as f64;
    let d = fa - fb;
    if d <= 0.0 {
        return 0;
    }
    let c = a_cap.min(b_cap) as f64;
    let to_equal = (d * b_cap as f64 / 2.1).floor();
    let max_flow = to_equal.min(c).min((b_cap - b_stored) as f64);
    let rate = (10.0 * d).min(1.0);
    let mut t = (rate * max_flow).floor();
    if t < 0.002 * c {
        t = (0.002 * c).min(to_equal).floor();
    }
    let t = t.max(0.0) as i64;
    t.min(a_stored).min(b_cap - b_stored).max(0)
}

/// The last 20 amounts moved on a link, for display.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlowHistory {
    moved: [i64; 20],
    i: usize,
}

impl FlowHistory {
    pub fn push(&mut self, v: i64) {
        self.moved[self.i] = v;
        self.i = (self.i + 1) % 20;
    }
    pub fn average(&self) -> f64 {
        self.moved.iter().sum::<i64>() as f64 / 20.0
    }
    /// Beam brightness 0..255: b = avg / (A.capacity * 0.001 + avg).
    pub fn brightness(&self, a_cap: i64) -> u8 {
        let avg = self.average();
        let den = a_cap as f64 * 0.001 + avg;
        if den <= 0.0 { 0 } else { ((avg / den) * 255.0).round().clamp(0.0, 255.0) as u8 }
    }
}

/// Offsets stored per axis as -128..127 (04 "Links are stored as relative offsets").
pub fn fits_offset(node: Pos, other: Pos) -> bool {
    let d = other - node;
    [d.x, d.y, d.z].iter().all(|v| (-128..=127).contains(v))
}

/// What the game knows about a node for linking.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeView {
    pub pos: Pos,
    pub dim: String,
    pub tier: Tier,
    pub kind: Kind,
    pub links: Vec<Pos>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkResult {
    Linked,
    Unlinked,
    OtherDimension,
    SameNode,
    RememberedGone,
    NotANode,
    RememberedFull,
    ClickedFull,
    OutOfRange,
}

impl LinkResult {
    pub fn key(&self) -> &'static str {
        match self {
            LinkResult::Linked => "linked",
            LinkResult::Unlinked => "unlinked",
            LinkResult::OtherDimension => "other_dimension",
            LinkResult::SameNode => "same_node",
            LinkResult::RememberedGone => "remembered_gone",
            LinkResult::NotANode => "not_a_node",
            LinkResult::RememberedFull => "link_limit",
            LinkResult::ClickedFull => "link_limit",
            LinkResult::OutOfRange => "out_of_range",
        }
    }
    pub fn ok(&self) -> bool {
        matches!(self, LinkResult::Linked | LinkResult::Unlinked)
    }
}

/// Link or unlink the remembered node `a` with the clicked node `b` (both may be None when not nodes).
pub fn link(a_dim: &str, a: Option<&NodeView>, b_dim: &str, b_pos: Pos, b: Option<&NodeView>, a_pos: Pos) -> LinkResult {
    if a_dim != b_dim {
        return LinkResult::OtherDimension;
    }
    if a_pos == b_pos {
        return LinkResult::SameNode;
    }
    let Some(a) = a else { return LinkResult::RememberedGone };
    let Some(b) = b else { return LinkResult::NotANode };
    if a.links.contains(&b.pos) {
        return LinkResult::Unlinked;
    }
    if a.links.len() >= max_links(a.tier, a.kind) {
        return LinkResult::RememberedFull;
    }
    if b.links.len() >= max_links(b.tier, b.kind) {
        return LinkResult::ClickedFull;
    }
    let dist = (a.pos.dist_sq(b.pos) as f64).sqrt();
    if dist > range(a.tier) || dist > range(b.tier) || !fits_offset(a.pos, b.pos) {
        return LinkResult::OutOfRange;
    }
    LinkResult::Linked
}

/// What a linker right-click on a block does (Q11 order).
#[derive(Clone, Debug, PartialEq)]
pub enum LinkerAction {
    /// Offhand click while the main hand also holds a linker.
    Ignore,
    Remember,
    NotBoundHint,
    /// Bound: run the link / unlink / machine-link logic.
    LinkLogic,
    /// Unbound, not a node: try one clockwise rotation, else normal use.
    Rotate,
}

pub fn linker_action(offhand: bool, main_also_linker: bool, sneaking: bool, is_node: bool, bound: bool) -> LinkerAction {
    if offhand && main_also_linker {
        return LinkerAction::Ignore;
    }
    if sneaking && is_node {
        return LinkerAction::Remember;
    }
    if is_node && !bound {
        return LinkerAction::NotBoundHint;
    }
    if bound {
        return LinkerAction::LinkLogic;
    }
    LinkerAction::Rotate
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Input,
    Output,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MachineLink {
    Added,
    Removed,
    NotValidDevice,
    CannotReceive,
    CannotExtract,
    MaxReceivers,
    OutOfRange,
}

/// A wireless node links a machine face (Q10: per-axis -128..127, no straight-line limit).
pub fn machine_link(node: Pos, tier: Tier, mode: Mode, links: &[(Pos, u8)], machine: Pos, face: u8,
                    has_store: bool, can_receive: bool, can_extract: bool) -> MachineLink {
    if links.iter().any(|&(p, _)| p == machine) {
        return MachineLink::Removed;
    }
    if !has_store {
        return MachineLink::NotValidDevice;
    }
    match mode {
        Mode::Output if !can_receive => return MachineLink::CannotReceive,
        Mode::Input if !can_extract => return MachineLink::CannotExtract,
        _ => {}
    }
    if links.len() >= max_machine_links(tier) {
        return MachineLink::MaxReceivers;
    }
    if !fits_offset(node, machine) {
        return MachineLink::OutOfRange;
    }
    let _ = face;
    MachineLink::Added
}

/// A wireless machine link's service state (idle optimisation and failed checks).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LinkService {
    pub idle_ticks: u32,
    pub failed_checks: u32,
    pub wait: u32,
}

impl LinkService {
    /// Whether to service this link this tick.
    pub fn due(&mut self) -> bool {
        if self.wait > 0 {
            self.wait -= 1;
            return false;
        }
        true
    }
    /// After a service: `moved` energy, `ok` = the block still has a store. Returns false to remove the link.
    pub fn done(&mut self, moved: i64, ok: bool) -> bool {
        if !ok {
            self.failed_checks += 1;
            return self.failed_checks < 100;
        }
        self.failed_checks = 0;
        if moved > 0 {
            self.idle_ticks = 0;
        } else {
            self.idle_ticks += 1;
            if self.idle_ticks > 40 {
                self.wait = 79;
            }
        }
        true
    }
}

/// The HUD line "Charge: <stored> / <capacity> E [<percent>%]".
pub fn charge_line(stored: i64, cap: i64) -> String {
    let pct = if cap > 0 { stored as f64 * 100.0 / cap as f64 } else { 0.0 };
    format!("{} / {} E [{:.2}%]", super::energy::grouped(&stored.to_string()), super::energy::grouped(&cap.to_string()), pct)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T-NOD-1: A full, B empty, both solarium: 1,904,761 E move.
    #[test]
    fn t_nod_1_full_to_empty() {
        assert_eq!(balance(4_000_000, 4_000_000, 0, 4_000_000), 1_904_761);
    }

    /// T-NOD-2: the minimum flow rule gives 8,000.
    #[test]
    fn t_nod_2_minimum_flow() {
        assert_eq!(balance(2_020_000, 4_000_000, 2_000_000, 4_000_000), 8_000);
    }

    /// T-NOD-3: from the emptier node nothing moves.
    #[test]
    fn t_nod_3_no_backflow() {
        assert_eq!(balance(1_600_000, 4_000_000, 2_400_000, 4_000_000), 0);
    }

    fn node(x: i32, tier: Tier, kind: Kind, links: Vec<Pos>) -> NodeView {
        NodeView { pos: Pos::new(x, 64, 0), dim: "minecraft:overworld".into(), tier, kind, links }
    }

    /// T-NOD-4/5/6/10: range, limits, unlink, other dimension.
    #[test]
    fn t_nod_4_5_6_10_linking() {
        let a = node(0, Tier::Solarium, Kind::Relay, vec![]);
        let b = node(33, Tier::Solarium, Kind::Relay, vec![]);
        assert_eq!(link("o", Some(&a), "o", b.pos, Some(&b), a.pos), LinkResult::OutOfRange);
        let b32 = node(32, Tier::Solarium, Kind::Relay, vec![]);
        assert_eq!(link("o", Some(&a), "o", b32.pos, Some(&b32), a.pos), LinkResult::Linked);
        let io = node(0, Tier::Solarium, Kind::Io, vec![Pos::new(1, 64, 0), Pos::new(2, 64, 0)]);
        assert_eq!(link("o", Some(&io), "o", b32.pos, Some(&b32), io.pos), LinkResult::RememberedFull);
        let linked = node(0, Tier::Solarium, Kind::Relay, vec![b32.pos]);
        assert_eq!(link("o", Some(&linked), "o", b32.pos, Some(&b32), linked.pos), LinkResult::Unlinked);
        assert_eq!(link("overworld", Some(&a), "nether", b32.pos, Some(&b32), a.pos), LinkResult::OtherDimension);
        assert_eq!(link("o", Some(&a), "o", a.pos, Some(&a), a.pos), LinkResult::SameNode);
    }

    /// T-NOD-8/9: corona wireless output at 128,000 per link; the 17th machine on a solarium node is refused.
    #[test]
    fn t_nod_8_9_wireless() {
        assert_eq!(machine_rate(Tier::Corona), 128_000);
        let n = Pos::new(0, 64, 0);
        let links: Vec<(Pos, u8)> = (1..=16).map(|i| (Pos::new(i, 64, 0), 0)).collect();
        assert_eq!(machine_link(n, Tier::Solarium, Mode::Output, &links, Pos::new(0, 64, 5), 0, true, true, true),
                   MachineLink::MaxReceivers);
        assert_eq!(machine_link(n, Tier::Solarium, Mode::Output, &links, Pos::new(3, 64, 0), 0, true, true, true),
                   MachineLink::Removed);
    }

    /// T-NOD-11: radiant + solarium relays settle at an equal fill fraction.
    #[test]
    fn t_nod_11_settles() {
        let (mut a, ac) = (64_000_000i64, 64_000_000i64);
        let (mut b, bc) = (0i64, 4_000_000i64);
        for _ in 0..2000 {
            let t = balance(a, ac, b, bc);
            a -= t;
            b += t;
            let t = balance(b, bc, a, ac);
            b -= t;
            a += t;
        }
        let (fa, fb) = (a as f64 / ac as f64, b as f64 / bc as f64);
        assert!((fa - fb).abs() < 0.002, "{fa} {fb}");
        assert_eq!(a + b, 64_000_000);
    }

    /// T-NOD-13: 130 east is out of range; 127 east and 127 up is accepted.
    #[test]
    fn t_nod_13_machine_range() {
        let n = Pos::new(0, 64, 0);
        assert_eq!(machine_link(n, Tier::Radiant, Mode::Output, &[], Pos::new(130, 64, 0), 0, true, true, true),
                   MachineLink::OutOfRange);
        assert_eq!(machine_link(n, Tier::Radiant, Mode::Output, &[], Pos::new(127, 191, 0), 0, true, true, true),
                   MachineLink::Added);
        assert_eq!(machine_link(n, Tier::Radiant, Mode::Output, &[], Pos::new(1, 64, 0), 0, false, false, false),
                   MachineLink::NotValidDevice);
        assert_eq!(machine_link(n, Tier::Radiant, Mode::Input, &[], Pos::new(1, 64, 0), 0, true, true, false),
                   MachineLink::CannotExtract);
    }

    /// T-NOD-14/15: the linker's click order.
    #[test]
    fn t_nod_14_15_linker_order() {
        assert_eq!(linker_action(false, false, false, false, false), LinkerAction::Rotate);
        assert_eq!(linker_action(false, false, false, false, true), LinkerAction::LinkLogic);
        assert_eq!(linker_action(true, true, true, true, true), LinkerAction::Ignore);
        assert_eq!(linker_action(false, false, true, true, true), LinkerAction::Remember);
        assert_eq!(linker_action(false, false, false, true, false), LinkerAction::NotBoundHint);
    }

    #[test]
    fn idle_links_wait() {
        let mut s = LinkService::default();
        for _ in 0..41 {
            assert!(s.due());
            s.done(0, true);
        }
        assert!(!s.due());
        let mut f = LinkService::default();
        for _ in 0..99 {
            assert!(f.done(0, false));
        }
        assert!(!f.done(0, false));
    }

    #[test]
    fn hud_line() {
        assert_eq!(charge_line(1_000_000, 4_000_000), "1,000,000 / 4,000,000 E [25.00%]");
        let mut h = FlowHistory::default();
        for _ in 0..20 {
            h.push(4000);
        }
        assert_eq!(h.brightness(4_000_000), 128);
    }
}
