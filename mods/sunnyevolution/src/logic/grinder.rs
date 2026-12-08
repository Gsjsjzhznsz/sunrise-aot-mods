//! The mob grinder (06 "Mob grinder") and its entity filter tree (Q14).

use super::{Dir, Pos};

pub const CAPACITY: i64 = 1_000_000;
pub const MAX_IN: i64 = 128_000;
pub const XP_MAX: i32 = 8192;
pub const MAX_NODES: usize = 256;
pub const MAX_GROUP_DEPTH: usize = 4;
pub const TEXT_MAX: usize = 256;

/// The kill zone: a cube of side 2a-1 centred a blocks in front (same height as the grinder). Inclusive bounds.
pub fn zone(pos: Pos, facing: Dir, a: i32) -> (Pos, Pos) {
    let a = a.clamp(1, 4);
    let c = pos + facing.offset() * a;
    let r = a - 1;
    (c - Pos::new(r, r, r), c + Pos::new(r, r, r))
}

/// Active when enabled and stored >= 50 * energyPerHealth.
pub fn active(stored: i64, enabled: bool, per_health: i64) -> bool {
    enabled && stored >= 50 * per_health
}

/// The outcome of attacking one target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    /// Enough energy: kill outright, pay `cost`.
    Kill { cost: i64 },
    /// Not enough: spend all and deal this damage.
    Partial { spent: i64, damage: f32 },
}

pub fn hit(stored: i64, health: f32, per_health: i64) -> Hit {
    let cost = (health.max(5.0) as f64 * per_health as f64).ceil() as i64;
    if stored >= cost {
        Hit::Kill { cost }
    } else {
        Hit::Partial { spent: stored, damage: (stored as f64 / per_health as f64 * 1.1) as f32 }
    }
}

/// Ticks until the next attempt: 5 after a hit, 100 when nothing found, 5 when only invulnerable mobs were found.
pub fn next_delay(hit_something: bool, only_invulnerable: bool) -> u32 {
    if hit_something || only_invulnerable { 5 } else { 100 }
}

/// Points for "claim n levels": what the player needs for each next level, n times, limited by stored.
pub fn claim_levels(stored: i32, mut level: i32, mut progress_points: i32, n: i32) -> i32 {
    let mut total = 0i32;
    for _ in 0..n {
        let need = xp_for_next(level) - progress_points;
        progress_points = 0;
        if total + need > stored {
            return stored;
        }
        total += need;
        level += 1;
    }
    total
}

/// Vanilla's points from a level to the next.
pub fn xp_for_next(level: i32) -> i32 {
    if level >= 30 { 112 + (level - 30) * 9 } else if level >= 15 { 37 + (level - 15) * 5 } else { 7 + level * 2 }
}

/// Weapon wear: each hit costs 1 durability but stops at 1 left.
pub fn wear(damage: i32, max_damage: i32) -> i32 {
    if max_damage <= 0 { damage } else { (damage + 1).min(max_damage - 1).max(damage) }
}

// ----------------------------------------------------------------------------------------------------------------
// The entity filter (Q14)
// ----------------------------------------------------------------------------------------------------------------

/// What a filter test sees of an entity.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityFacts {
    pub id: String,
    pub is_player: bool,
    pub player_name: String,
    pub player_uuid: Option<u128>,
    pub monster: bool,
    pub tamable: bool,
    pub owned: bool,
    pub ageable: bool,
    pub baby: bool,
    /// A dropped item entity's stack (advanced entity sensor "Item" nodes); None for every other entity.
    pub item: Option<ItemFacts>,
}

/// What an "Item" filter node sees of a dropped item.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemFacts {
    pub id: String,
    /// The stack's component patch, as a canonical text (equal texts = same components).
    pub components: String,
    pub count: u32,
    pub is_block: bool,
    /// The item tags (of the ones the filter names) the item is in.
    pub tags: Vec<String>,
}

/// An "Item" node's sample stack (set from the node's ghost slot).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ItemSample {
    pub id: String,
    pub components: String,
    pub count: u32,
}

/// With no sample and no tag: which items an "Item" node takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ItemKind {
    #[default]
    Any = 0,
    Blocks = 1,
    Items = 2,
}

impl ItemKind {
    pub fn from_index(i: i32) -> ItemKind {
        match i {
            1 => ItemKind::Blocks,
            2 => ItemKind::Items,
            _ => ItemKind::Any,
        }
    }
    pub fn next(self) -> ItemKind {
        ItemKind::from_index((self as i32 + 1) % 3)
    }
}

/// Which filter kinds a machine offers (06 grinder; 11 entity sensors).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    /// The mob grinder: every kind but Item; players only when the config allows.
    Grinder { players: bool },
    /// The basic entity sensor: player and hostility nodes only, no groups.
    BasicSensor,
    /// The advanced entity sensor: every kind, players always, and Item.
    AdvancedSensor,
}

impl Profile {
    fn players(self) -> bool {
        !matches!(self, Profile::Grinder { players: false })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Node {
    Group { match_all: bool, children: Vec<u32> },
    Hostility { hostile: bool },
    Tamed { tamed_only: bool, include_tamable: bool },
    Adults { adults_only: bool, include_non_ageable: bool },
    EntityType { include: bool, id: String },
    Player { include: bool, name: String, uuid: Option<u128> },
    /// Dropped item entities (advanced sensor): a sample stack or an item tag; with neither, any / blocks / items.
    Item {
        include: bool,
        sample: Option<ItemSample>,
        tag: String,
        tag_mode: bool,
        ignore_components: bool,
        match_count: bool,
        which: ItemKind,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Group,
    Hostility,
    Tamed,
    Adults,
    EntityType,
    Player,
    Item,
}

impl Node {
    pub fn kind(&self) -> NodeKind {
        match self {
            Node::Group { .. } => NodeKind::Group,
            Node::Hostility { .. } => NodeKind::Hostility,
            Node::Tamed { .. } => NodeKind::Tamed,
            Node::Adults { .. } => NodeKind::Adults,
            Node::EntityType { .. } => NodeKind::EntityType,
            Node::Player { .. } => NodeKind::Player,
            Node::Item { .. } => NodeKind::Item,
        }
    }
    pub fn new(kind: NodeKind) -> Node {
        match kind {
            NodeKind::Group => Node::Group { match_all: false, children: Vec::new() },
            NodeKind::Hostility => Node::Hostility { hostile: true },
            NodeKind::Tamed => Node::Tamed { tamed_only: true, include_tamable: true },
            NodeKind::Adults => Node::Adults { adults_only: true, include_non_ageable: true },
            NodeKind::EntityType => Node::EntityType { include: true, id: String::new() },
            NodeKind::Player => Node::Player { include: true, name: String::new(), uuid: None },
            NodeKind::Item => Node::Item {
                include: true,
                sample: None,
                tag: String::new(),
                tag_mode: false,
                ignore_components: false,
                match_count: false,
                which: ItemKind::Any,
            },
        }
    }
}

/// The tree: node 0 is the root group (match all).
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub nodes: Vec<(u32, Option<Node>)>,
    pub next_id: u32,
}

impl Default for Filter {
    fn default() -> Self {
        Filter { nodes: vec![(0, Some(Node::Group { match_all: true, children: Vec::new() }))], next_id: 1 }
    }
}

/// An edit a client asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Add { parent: u32, kind: NodeKind },
    Remove { id: u32 },
    Clear,
    SetGroup { id: u32, match_all: bool },
    SetHostility { id: u32, hostile: bool },
    SetTamed { id: u32, tamed_only: bool, include_tamable: bool },
    SetAdults { id: u32, adults_only: bool, include_non_ageable: bool },
    SetEntityType { id: u32, include: bool, text: String },
    SetPlayer { id: u32, include: bool, text: String },
    /// An Item node's toggles.
    SetItemFlags { id: u32, include: bool, tag_mode: bool, ignore_components: bool, match_count: bool, which: ItemKind },
    /// An Item node's sample (None clears it).
    SetItemSample { id: u32, sample: Option<ItemSample> },
    /// An Item node's tag id (typed).
    SetItemTag { id: u32, include: bool, text: String },
}

fn normalise_id(id: &str) -> String {
    if id.contains(':') { id.to_string() } else { format!("minecraft:{id}") }
}

impl Filter {
    pub fn get(&self, id: u32) -> Option<&Node> {
        self.nodes.iter().find(|(i, _)| *i == id).and_then(|(_, n)| n.as_ref())
    }
    fn get_mut(&mut self, id: u32) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|(i, _)| *i == id).and_then(|(_, n)| n.as_mut())
    }
    pub fn count(&self) -> usize {
        self.nodes.iter().filter(|(_, n)| n.is_some()).count()
    }
    fn parent_of(&self, id: u32) -> Option<u32> {
        self.nodes.iter().find_map(|(pid, n)| match n {
            Some(Node::Group { children, .. }) if children.contains(&id) => Some(*pid),
            _ => None,
        })
    }
    /// Group depth below the root (root = 0).
    pub fn depth(&self, id: u32) -> usize {
        let mut d = 0;
        let mut cur = id;
        while let Some(p) = self.parent_of(cur) {
            d += 1;
            cur = p;
        }
        d
    }
    /// Kinds the add menu offers under `parent` (groups only 4 levels deep; players only if allowed).
    pub fn addable(&self, parent: u32, players_allowed: bool) -> Vec<NodeKind> {
        self.addable_in(parent, Profile::Grinder { players: players_allowed })
    }

    /// Kinds the add menu offers under `parent` for a machine's profile.
    pub fn addable_in(&self, parent: u32, profile: Profile) -> Vec<NodeKind> {
        if profile == Profile::BasicSensor {
            return vec![NodeKind::Hostility, NodeKind::Player];
        }
        let mut v = vec![NodeKind::Hostility, NodeKind::Tamed, NodeKind::Adults, NodeKind::EntityType];
        if self.depth(parent) < MAX_GROUP_DEPTH {
            v.insert(0, NodeKind::Group);
        }
        if profile.players() {
            v.push(NodeKind::Player);
        }
        if profile == Profile::AdvancedSensor {
            v.push(NodeKind::Item);
        }
        v
    }

    /// Apply an edit the server accepted; returns false if it was ignored (bad id, wrong kind, full, ...).
    pub fn apply(&mut self, e: &Edit, players_allowed: bool) -> bool {
        self.apply_in(e, Profile::Grinder { players: players_allowed })
    }

    /// Apply an edit for a machine's profile.
    pub fn apply_in(&mut self, e: &Edit, profile: Profile) -> bool {
        let players_allowed = profile.players();
        let text_ok = |t: &str| t.chars().count() <= TEXT_MAX;
        match e {
            Edit::Add { parent, kind } => {
                if self.count() >= MAX_NODES || !matches!(self.get(*parent), Some(Node::Group { .. })) {
                    return false;
                }
                if !self.addable_in(*parent, profile).contains(kind) {
                    return false;
                }
                let id = self.next_id;
                self.next_id += 1;
                self.nodes.push((id, Some(Node::new(*kind))));
                if let Some(Node::Group { children, .. }) = self.get_mut(*parent) {
                    children.push(id);
                }
                true
            }
            Edit::Remove { id } => {
                if *id == 0 || self.get(*id).is_none() {
                    return false;
                }
                let mut stack = vec![*id];
                while let Some(n) = stack.pop() {
                    if let Some(Node::Group { children, .. }) = self.get(n) {
                        stack.extend(children.iter().copied());
                    }
                    self.nodes.retain(|(i, _)| *i != n);
                }
                for (_, n) in &mut self.nodes {
                    if let Some(Node::Group { children, .. }) = n {
                        children.retain(|c| c != id);
                    }
                }
                true
            }
            Edit::Clear => {
                *self = Filter::default();
                true
            }
            Edit::SetGroup { id, match_all } => match self.get_mut(*id) {
                Some(Node::Group { match_all: m, .. }) if *id != 0 => { *m = *match_all; true }
                _ => false,
            },
            Edit::SetHostility { id, hostile } => match self.get_mut(*id) {
                Some(Node::Hostility { hostile: h }) => { *h = *hostile; true }
                _ => false,
            },
            Edit::SetTamed { id, tamed_only, include_tamable } => match self.get_mut(*id) {
                Some(Node::Tamed { tamed_only: a, include_tamable: b }) => { *a = *tamed_only; *b = *include_tamable; true }
                _ => false,
            },
            Edit::SetAdults { id, adults_only, include_non_ageable } => match self.get_mut(*id) {
                Some(Node::Adults { adults_only: a, include_non_ageable: b }) => { *a = *adults_only; *b = *include_non_ageable; true }
                _ => false,
            },
            Edit::SetEntityType { id, include, text } => {
                if !text_ok(text) {
                    return false;
                }
                match self.get_mut(*id) {
                    Some(Node::EntityType { include: a, id: t }) => { *a = *include; *t = text.clone(); true }
                    _ => false,
                }
            }
            Edit::SetPlayer { id, include, text } => {
                if !text_ok(text) || !players_allowed {
                    return false;
                }
                match self.get_mut(*id) {
                    Some(Node::Player { include: a, name, uuid }) => { *a = *include; *name = text.clone(); *uuid = None; true }
                    _ => false,
                }
            }
            Edit::SetItemFlags { id, include, tag_mode, ignore_components, match_count, which } => match self.get_mut(*id) {
                Some(Node::Item { include: a, tag_mode: t, ignore_components: c, match_count: m, which: w, .. }) => {
                    *a = *include;
                    *t = *tag_mode;
                    *c = *ignore_components;
                    *m = *match_count;
                    *w = *which;
                    true
                }
                _ => false,
            },
            Edit::SetItemSample { id, sample } => {
                if sample.as_ref().is_some_and(|s| !text_ok(&s.id)) {
                    return false;
                }
                match self.get_mut(*id) {
                    Some(Node::Item { sample: s, .. }) => { *s = sample.clone(); true }
                    _ => false,
                }
            }
            Edit::SetItemTag { id, include, text } => {
                if !text_ok(text) {
                    return false;
                }
                match self.get_mut(*id) {
                    Some(Node::Item { include: a, tag, .. }) => { *a = *include; *tag = text.clone(); true }
                    _ => false,
                }
            }
        }
    }

    /// The item tags the filter's Item nodes name (the game checks only these for each item entity).
    pub fn item_tags(&self) -> Vec<String> {
        let mut v: Vec<String> = self.nodes.iter().filter_map(|(_, n)| match n {
            Some(Node::Item { tag_mode: true, tag, .. }) if !tag.is_empty() => Some(normalise_id(tag.trim_start_matches('#'))),
            _ => None,
        }).collect();
        v.sort();
        v.dedup();
        v
    }

    /// Does the entity pass? `known(id)` tells whether an entity type id exists.
    pub fn passes(&self, e: &EntityFacts, known: &dyn Fn(&str) -> bool) -> bool {
        self.test(0, e, known)
    }

    fn test(&self, id: u32, e: &EntityFacts, known: &dyn Fn(&str) -> bool) -> bool {
        let Some(n) = self.get(id) else { return true };
        if e.is_player && !matches!(n, Node::Group { .. } | Node::Player { .. } | Node::Item { .. }) {
            return false;
        }
        match n {
            Node::Group { match_all, children } => {
                if children.is_empty() {
                    return true;
                }
                if *match_all {
                    children.iter().all(|c| self.test(*c, e, known))
                } else {
                    children.iter().any(|c| self.test(*c, e, known))
                }
            }
            Node::Hostility { hostile } => e.monster == *hostile,
            Node::Tamed { tamed_only, include_tamable } => {
                if *tamed_only {
                    if e.owned { true } else if e.tamable { *include_tamable } else { false }
                } else if e.owned {
                    false
                } else if e.tamable {
                    *include_tamable
                } else {
                    true
                }
            }
            Node::Adults { adults_only, include_non_ageable } => {
                if e.ageable { e.baby != *adults_only } else { *include_non_ageable }
            }
            Node::EntityType { include, id } => {
                let valid = !id.is_empty() && known(&normalise_id(id));
                if !valid {
                    return !*include;
                }
                (normalise_id(id) == e.id) == *include
            }
            Node::Player { include, name, uuid } => {
                if !e.is_player {
                    return !*include;
                }
                let m = if name.is_empty() {
                    true
                } else if let Some(u) = uuid {
                    e.player_uuid == Some(*u)
                } else {
                    e.player_name.eq_ignore_ascii_case(name)
                };
                m == *include
            }
            Node::Item { include, sample, tag, tag_mode, ignore_components, match_count, which } => {
                let Some(it) = &e.item else { return !*include };
                let m = if *tag_mode {
                    !tag.is_empty() && it.tags.contains(&normalise_id(tag.trim_start_matches('#')))
                } else if let Some(s) = sample {
                    normalise_id(&s.id) == it.id
                        && (*ignore_components || s.components == it.components)
                        && (!*match_count || s.count == it.count)
                } else {
                    match which {
                        ItemKind::Any => true,
                        ItemKind::Blocks => it.is_block,
                        ItemKind::Items => !it.is_block,
                    }
                };
                m == *include
            }
        }
    }
}

/// The delete button: twice within 5 s for a node, three times for the root (clears the tree).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeleteClicks {
    pub node: Option<u32>,
    pub clicks: u32,
    pub first_tick: u64,
}

impl DeleteClicks {
    /// Returns true when this click completes the delete.
    pub fn click(&mut self, node: u32, tick: u64) -> bool {
        if self.node != Some(node) || tick > self.first_tick + 100 {
            self.node = Some(node);
            self.clicks = 0;
            self.first_tick = tick;
        }
        self.clicks += 1;
        let need = if node == 0 { 3 } else { 2 };
        if self.clicks >= need {
            *self = DeleteClicks::default();
            return true;
        }
        false
    }
    /// The red pie's fill (half per click; thirds for the root).
    pub fn fill(&self, node: u32) -> f32 {
        if self.node != Some(node) { 0.0 } else { self.clicks as f32 / if node == 0 { 3.0 } else { 2.0 } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mob(id: &str, monster: bool) -> EntityFacts {
        EntityFacts { id: id.into(), monster, ..Default::default() }
    }
    fn known(_: &str) -> bool {
        true
    }

    /// T-GRD-1/2/4: kill costs; partial damage.
    #[test]
    fn t_grd_1_2_4_costs() {
        assert_eq!(hit(1_000_000, 20.0, 80), Hit::Kill { cost: 1600 });
        assert_eq!(hit(1_000_000, 4.0, 80), Hit::Kill { cost: 400 });
        assert_eq!(hit(5000, 100.0, 80), Hit::Partial { spent: 5000, damage: 68.75 });
    }

    /// T-GRD-3: 3,999 E is inactive.
    #[test]
    fn t_grd_3_threshold() {
        assert!(!active(3999, true, 80));
        assert!(active(4000, true, 80));
    }

    /// T-GRD-5: a = 4 facing north at (0,64,0): x -3..3, y 61..67, z -7..-1.
    #[test]
    fn t_grd_5_zone() {
        assert_eq!(zone(Pos::new(0, 64, 0), Dir::North, 4), (Pos::new(-3, 61, -7), Pos::new(3, 67, -1)));
    }

    /// T-GRD-6: one kill per 5 ticks at most.
    #[test]
    fn t_grd_6_pace() {
        assert_eq!(next_delay(true, false), 5);
        assert_eq!(next_delay(false, false), 100);
    }

    /// T-GRD-7: the weapon stops at 1 durability left.
    #[test]
    fn t_grd_7_wear() {
        assert_eq!(wear(1560, 1561), 1560);
        assert_eq!(wear(10, 1561), 11);
    }

    /// T-GRD-10..12: default passes everything; hostility; match-any entity types.
    #[test]
    fn t_grd_10_11_12_filters() {
        let f = Filter::default();
        for m in [mob("minecraft:cow", false), mob("minecraft:sheep", false), mob("minecraft:zombie", true)] {
            assert!(f.passes(&m, &known));
        }
        let mut h = Filter::default();
        assert!(h.apply(&Edit::Add { parent: 0, kind: NodeKind::Hostility }, false));
        assert!(h.passes(&mob("minecraft:zombie", true), &known));
        assert!(!h.passes(&mob("minecraft:cow", false), &known));
        assert!(h.apply(&Edit::SetHostility { id: 1, hostile: false }, false));
        assert!(h.passes(&mob("minecraft:cow", false), &known));
        let mut g = Filter::default();
        g.apply(&Edit::Add { parent: 0, kind: NodeKind::Group }, false);
        g.apply(&Edit::Add { parent: 1, kind: NodeKind::EntityType }, false);
        g.apply(&Edit::Add { parent: 1, kind: NodeKind::EntityType }, false);
        g.apply(&Edit::SetEntityType { id: 2, include: true, text: "cow".into() }, false);
        g.apply(&Edit::SetEntityType { id: 3, include: true, text: "minecraft:pig".into() }, false);
        assert!(g.passes(&mob("minecraft:cow", false), &known));
        assert!(g.passes(&mob("minecraft:pig", false), &known));
        assert!(!g.passes(&mob("minecraft:zombie", true), &known));
        // Players fail every kind but "player".
        let p = EntityFacts { is_player: true, ..Default::default() };
        assert!(!h.passes(&p, &known));
    }

    /// T-GRD-13: 256 nodes max; no groups 4 levels deep.
    #[test]
    fn t_grd_13_limits() {
        let mut f = Filter::default();
        while f.count() < MAX_NODES {
            assert!(f.apply(&Edit::Add { parent: 0, kind: NodeKind::Hostility }, false));
        }
        assert!(!f.apply(&Edit::Add { parent: 0, kind: NodeKind::Hostility }, false));
        let mut d = Filter::default();
        let mut parent = 0;
        for _ in 0..4 {
            assert!(d.apply(&Edit::Add { parent, kind: NodeKind::Group }, false));
            parent = d.next_id - 1;
        }
        assert_eq!(d.depth(parent), 4);
        assert!(!d.addable(parent, false).contains(&NodeKind::Group));
        assert!(!d.apply(&Edit::Add { parent, kind: NodeKind::Group }, false));
    }

    /// 11 advanced sensor "Item" node: non-items fail include and pass exclude; sample, tag, components, count, kind.
    #[test]
    fn item_nodes() {
        let mut f = Filter::default();
        assert!(!f.apply_in(&Edit::Add { parent: 0, kind: NodeKind::Item }, Profile::Grinder { players: true }));
        assert!(f.apply_in(&Edit::Add { parent: 0, kind: NodeKind::Item }, Profile::AdvancedSensor));
        let cow = mob("minecraft:cow", false);
        let stack = |id: &str, comps: &str, count: u32, block: bool| EntityFacts {
            id: "minecraft:item".into(),
            item: Some(ItemFacts { id: id.into(), components: comps.into(), count, is_block: block, tags: vec!["minecraft:logs".into()] }),
            ..Default::default()
        };
        assert!(!f.passes(&cow, &known));
        assert!(f.passes(&stack("minecraft:stone", "", 1, true), &known));
        let flags = |include, tag_mode, ignore_components, match_count, which| Edit::SetItemFlags { id: 1, include, tag_mode, ignore_components, match_count, which };
        f.apply_in(&flags(true, false, false, false, ItemKind::Items), Profile::AdvancedSensor);
        assert!(!f.passes(&stack("minecraft:stone", "", 1, true), &known));
        assert!(f.passes(&stack("minecraft:stick", "", 1, false), &known));
        let sample = ItemSample { id: "minecraft:stick".into(), components: "{a}".into(), count: 4 };
        assert!(f.apply_in(&Edit::SetItemSample { id: 1, sample: Some(sample) }, Profile::AdvancedSensor));
        assert!(!f.passes(&stack("minecraft:stick", "", 4, false), &known));
        assert!(f.passes(&stack("minecraft:stick", "{a}", 9, false), &known));
        f.apply_in(&flags(true, false, true, true, ItemKind::Any), Profile::AdvancedSensor);
        assert!(f.passes(&stack("minecraft:stick", "", 4, false), &known));
        assert!(!f.passes(&stack("minecraft:stick", "", 3, false), &known));
        f.apply_in(&Edit::SetItemTag { id: 1, include: true, text: "#logs".into() }, Profile::AdvancedSensor);
        f.apply_in(&flags(false, true, false, false, ItemKind::Any), Profile::AdvancedSensor);
        assert_eq!(f.item_tags(), vec!["minecraft:logs".to_string()]);
        assert!(!f.passes(&stack("minecraft:oak_log", "", 1, true), &known));
        assert!(f.passes(&cow, &known), "exclude passes non-items");
        // The basic sensor offers only player and hostility nodes.
        let b = Filter::default();
        assert_eq!(b.addable_in(0, Profile::BasicSensor), vec![NodeKind::Hostility, NodeKind::Player]);
    }

    /// T-GRD-14: delete needs 2 clicks within 5 s (root 3).
    #[test]
    fn t_grd_14_delete_clicks() {
        let mut c = DeleteClicks::default();
        assert!(!c.click(5, 0));
        assert!(!c.click(5, 120)); // 6 s later: starts over
        assert!(c.click(5, 150));
        assert!(!c.click(0, 200));
        assert!(!c.click(0, 210));
        assert!(c.click(0, 220));
    }

    #[test]
    fn claim_levels_math() {
        assert_eq!(claim_levels(8192, 0, 0, 1), 7);
        assert_eq!(claim_levels(8192, 0, 0, 5), 7 + 9 + 11 + 13 + 15);
        assert_eq!(claim_levels(10, 0, 0, 5), 10);
    }
}
