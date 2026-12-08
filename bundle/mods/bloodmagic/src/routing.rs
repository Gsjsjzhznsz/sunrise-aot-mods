//! Item routing (milestone 3): the routing nodes (TileRoutingNode, TileInputRoutingNode, TileOutputRoutingNode,
//! TileFilteredRoutingNode), the Master Routing Node (TileMasterRoutingNode), the Node Router (ItemNodeRouter), the
//! standard filter (ItemStandardFilter with BasicItemFilter and BasicFilterKey) and the master's two upgrades.
//!
//! Nodes are linked with the Node Router (two clicks, at most 16 blocks apart). A node linked to a master, or to a
//! node that is, joins that master's network (its `generalList`, and `inputList` / `outputList` by kind). Each
//! second (less a tick per speed upgrade) the master moves items: each output node face with a filter wants what
//! its filter names (up to the amount, 0 meaning any) into the inventory beside it, highest priority first, and
//! each input node face with a filter offers the inventory beside it (all but the amount kept), up to 16 items a
//! run (plus 16 per stack upgrade). A redstone signal on a node or the master cuts it off.
//!
//! The tag, mod and enchantment filters (ItemTagFilter, ItemModFilter, ItemEnchantFilterCore) and the blacklist
//! mode are ported too: the filter menu's buttons set the mode, the selected ghost's amount, its tag, and its
//! enchantment key (any, all or one; exact or any level).
//!
//! Differences: a node's menu shows its six faces' filter slots at once (Java's shows the selected face's and side
//! buttons), each with its priority between `<` and `>`; the filter's amount is set by steps (`-`/`+`, right-click
//! for 10) instead of a text box; the master's connection map (never read in Java) isn't kept; breaking a node by hand
//! unlinks it (Java's onRemove also covers other removals). Not ported: the composite filter and the beams between
//! linked nodes.

use crate::util::*;
use mod_api::*;

pub const RELAY: &str = "bloodmagic:itemroutingnode";
pub const INPUT: &str = "bloodmagic:inputroutingnode";
pub const OUTPUT: &str = "bloodmagic:outputroutingnode";
pub const MASTER: &str = "bloodmagic:masterroutingnode";
pub const ROUTER: &str = "bloodmagic:noderouter";
pub const FILTER: &str = "bloodmagic:itemrouterfilterexact";
/// ItemTagFilter and ItemModFilter.
pub const TAG_FILTER: &str = "bloodmagic:itemrouterfilteroredict";
pub const MOD_FILTER: &str = "bloodmagic:itemrouterfiltermoditems";
pub const ENCHANT_FILTER: &str = "bloodmagic:itemrouterfilterenchant";
pub const FILTERS: [&str; 4] = [FILTER, TAG_FILTER, MOD_FILTER, ENCHANT_FILTER];

fn is_filter(id: &str) -> bool {
    FILTERS.contains(&id)
}
pub const NODE_MENU: &str = "bloodmagic:routing_node";
pub const MASTER_MENU: &str = "bloodmagic:master_routing_node";
pub const FILTER_MENU: &str = "bloodmagic:filter";
const TICK_RATE: i64 = 20;
const TREE_OFFSET: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Relay,
    Input,
    Output,
    Master,
}

pub fn kind_of(id: &str) -> Option<Kind> {
    Some(match id {
        RELAY => Kind::Relay,
        INPUT => Kind::Input,
        OUTPUT => Kind::Output,
        MASTER => Kind::Master,
        _ => return None,
    })
}

fn kind_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Kind> {
    kind_of(&block_id(host, level, pos)?)
}

fn pos_tag(p: Pos) -> Tag {
    let mut c = Compound::new();
    set_i(&mut c, "xCoord", p[0]);
    set_i(&mut c, "yCoord", p[1]);
    set_i(&mut c, "zCoord", p[2]);
    Tag::Compound(c)
}

fn pos_of(c: &Compound) -> Pos {
    [get_i(c, "xCoord"), get_i(c, "yCoord"), get_i(c, "zCoord")]
}

fn pos_list(tag: &Compound, key: &str) -> Vec<Pos> {
    match tag.get(&java(key)) {
        Some(Tag::List(l)) => l.iter().filter_map(|t| if let Tag::Compound(c) = t { Some(pos_of(c)) } else { None }).collect(),
        _ => Vec::new(),
    }
}

fn put_list(tag: &mut Compound, key: &str, list: &[Pos]) {
    tag.insert(java(key), Tag::List(list.iter().map(|&p| pos_tag(p)).collect()));
}

/// A node's saved links (TileRoutingNode.serialize): its master (the origin when none) and its connections.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    pub master: Pos,
    pub connections: Vec<Pos>,
    pub priorities: [i32; 6],
}

impl Node {
    pub fn read(tag: &Compound) -> Node {
        let mut priorities = [0; 6];
        if let Some(Tag::IntArray(v)) = tag.get(&java("prioritiesPeople"))
            && v.len() == 6
        {
            priorities.copy_from_slice(v);
        }
        Node { master: get_c(tag, "master").map_or([0; 3], |c| pos_of(&c)), connections: pos_list(tag, "connections"), priorities }
    }

    pub fn write(&self, tag: &mut Compound) {
        tag.insert(java("master"), pos_tag(self.master));
        put_list(tag, "connections", &self.connections);
        tag.insert(java("prioritiesPeople"), Tag::IntArray(self.priorities.to_vec()));
    }
}

/// The master's node lists (TileMasterRoutingNode.serialize).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Master {
    pub general: Vec<Pos>,
    pub inputs: Vec<Pos>,
    pub outputs: Vec<Pos>,
}

impl Master {
    pub fn read(tag: &Compound) -> Master {
        Master { general: pos_list(tag, "generalList"), inputs: pos_list(tag, "inputList"), outputs: pos_list(tag, "outputList") }
    }

    pub fn write(&self, tag: &mut Compound) {
        put_list(tag, "generalList", &self.general);
        put_list(tag, "inputList", &self.inputs);
        put_list(tag, "outputList", &self.outputs);
    }

    /// addNodeToList.
    fn add(&mut self, pos: Pos, kind: Kind) {
        if !self.general.contains(&pos) {
            self.general.push(pos);
        }
        if kind == Kind::Input && !self.inputs.contains(&pos) {
            self.inputs.push(pos);
        }
        if kind == Kind::Output && !self.outputs.contains(&pos) {
            self.outputs.push(pos);
        }
    }

    /// removeConnection(pos) on the master: the node leaves its lists.
    fn remove(&mut self, pos: Pos) {
        self.general.retain(|&p| p != pos);
        self.inputs.retain(|&p| p != pos);
        self.outputs.retain(|&p| p != pos);
    }
}

fn data(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Compound> {
    host.block_entity(level, pos)?.data(host)
}

fn node_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Node> {
    match kind_at(host, level, pos)? {
        Kind::Master => None,
        _ => data(host, level, pos).map(|d| Node::read(&d)),
    }
}

fn save_node(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, node: &Node) {
    let Some(entity) = host.block_entity(level, pos) else { return };
    let mut tag = Compound::new();
    node.write(&mut tag);
    let _ = entity.merge_data(host, tag);
}

fn master_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Master> {
    (kind_at(host, level, pos)? == Kind::Master).then(|| data(host, level, pos).map(|d| Master::read(&d))).flatten()
}

fn save_master(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, master: &Master) {
    let Some(entity) = host.block_entity(level, pos) else { return };
    let mut tag = Compound::new();
    master.write(&mut tag);
    let _ = entity.merge_data(host, tag);
}

/// isConnectionEnabled: no redstone signal on the node (or the master).
fn enabled(host: &dyn Host, level: LevelRef, pos: Pos) -> bool {
    !level.has_neighbor_signal(host, pos)
}

/// TileMasterRoutingNode.isConnected: a path of enabled links from `node` back to the master.
fn connected(host: &dyn Host, level: LevelRef, master: Pos, path: &mut Vec<Pos>, node: Pos) -> bool {
    let Some(n) = node_at(host, level, node) else { return false };
    path.push(node);
    for &next in &n.connections {
        if path.contains(&next) {
            continue;
        }
        if next == master && enabled(host, level, node) {
            return true;
        }
        // NodeHelper.isNodeConnectionEnabled: both ends enabled.
        if enabled(host, level, node) && enabled(host, level, next) && connected(host, level, master, path, next) {
            return true;
        }
    }
    false
}

// ---- The Node Router.

fn router_pos(tag: &Compound) -> Pos {
    [get_i(tag, "xCoord"), get_i(tag, "yCoord"), get_i(tag, "zCoord")]
}

fn set_router_pos(tag: &mut Compound, p: Pos) {
    set_i(tag, "xCoord", p[0]);
    set_i(tag, "yCoord", p[1]);
    set_i(tag, "zCoord", p[2]);
}

/// connectMasterToRemainingNode: `node` and every unmastered node reachable from it join `master`.
fn join_master(host: &mut dyn ServerHost, level: LevelRef, master_pos: Pos, master: &mut Master, node_pos: Pos, checked: &mut Vec<Pos>) {
    let Some(mut node) = node_at(&*host, level, node_pos) else { return };
    node.master = master_pos;
    save_node(host, level, node_pos, &node);
    for &next in &node.connections {
        if checked.contains(&next) {
            continue;
        }
        checked.push(next);
        let Some(kind) = kind_at(&*host, level, next) else { continue };
        if let Some(other) = node_at(&*host, level, next)
            && other.master == [0; 3]
        {
            master.add(next, kind);
            join_master(host, level, master_pos, master, next, checked);
        }
    }
}

fn add_connection(host: &mut dyn ServerHost, level: LevelRef, at: Pos, to: Pos) {
    if let Some(mut node) = node_at(&*host, level, at)
        && !node.connections.contains(&to)
    {
        node.connections.push(to);
        save_node(host, level, at, &node);
    }
}

/// ItemNodeRouter.useOn on the server.
pub fn router_use_on(host: &mut dyn ServerHost, player: u128, hand: Hand, pos: Pos) -> Option<InteractionResult> {
    let p = host.player(player)?;
    let level = p.level(&*host)?;
    let stack = crate::orbs::held(host, player, hand)?;
    let held = router_pos(&custom_data(&stack));
    let say = |host: &mut dyn ServerHost, key: &str| {
        let _ = p.action_bar(host, Text::translate(key, Vec::new()));
    };
    let set_held = |host: &mut dyn ServerHost, at: Pos| crate::orbs::edit_held_tag(host, player, hand, |t| set_router_pos(t, at));
    let Some(kind) = kind_at(&*host, level, pos) else {
        if held != [0; 3] {
            set_held(host, [0; 3]);
            say(host, "chat.bloodmagic.routing.remove");
        }
        return Some(InteractionResult::Fail);
    };
    if held == [0; 3] {
        set_held(host, pos);
        say(host, "chat.bloodmagic.routing.set");
        return Some(InteractionResult::Success);
    }
    let d: i64 = (0..3).map(|k| i64::from(held[k] - pos[k]).pow(2)).sum();
    if d > 16 * 16 {
        say(host, "chat.bloodmagic.routing.distance");
        return Some(InteractionResult::Success);
    }
    if held == pos {
        say(host, "chat.bloodmagic.routing.same");
        return Some(InteractionResult::Success);
    }
    let Some(past_kind) = kind_at(&*host, level, held) else { return Some(InteractionResult::Success) };
    let linked = match (past_kind, kind) {
        (Kind::Master, Kind::Master) => false,
        (Kind::Master, _) | (_, Kind::Master) => {
            let (master_pos, node_pos, node_kind) = if past_kind == Kind::Master { (held, pos, kind) } else { (pos, held, past_kind) };
            let Some(mut master) = master_at(&*host, level, master_pos) else { return Some(InteractionResult::Success) };
            let node = node_at(&*host, level, node_pos).unwrap_or_default();
            if node.master == master_pos || node.master == [0; 3] {
                add_connection(host, level, node_pos, master_pos);
                if node.master == [0; 3] {
                    master.add(node_pos, node_kind);
                    join_master(host, level, master_pos, &mut master, node_pos, &mut Vec::new());
                }
                save_master(host, level, master_pos, &master);
                say(host, "chat.bloodmagic.routing.link.master");
                true
            } else {
                false
            }
        }
        _ => {
            let (a, b) = (node_at(&*host, level, held).unwrap_or_default(), node_at(&*host, level, pos).unwrap_or_default());
            let joined = if a.master == b.master {
                true
            } else if a.master == [0; 3] || b.master == [0; 3] {
                // The unmastered side joins the other's master.
                let (master_pos, newcomer, newcomer_kind) = if a.master == [0; 3] { (b.master, held, past_kind) } else { (a.master, pos, kind) };
                if let Some(mut master) = master_at(&*host, level, master_pos) {
                    master.add(newcomer, newcomer_kind);
                    join_master(host, level, master_pos, &mut master, newcomer, &mut Vec::new());
                    save_master(host, level, master_pos, &master);
                }
                true
            } else {
                false
            };
            if joined {
                add_connection(host, level, held, pos);
                add_connection(host, level, pos, held);
                say(host, "chat.bloodmagic.routing.link");
            }
            joined
        }
    };
    if linked {
        set_held(host, [0; 3]);
    }
    Some(InteractionResult::Success)
}

/// The Node Router's tooltip: the node it holds.
pub fn router_tooltip(stack: &ItemStack, lines: &mut Vec<Text>) {
    let Some(tag) = stack.get(&CustomData) else { return };
    let p = router_pos(&tag);
    if p != [0; 3] {
        let args = p.iter().map(|v| Text::literal(v.to_string())).collect();
        lines.push(crate::sigils::gray(Text::translate("tooltip.bloodmagic.telepositionfocus.coords", args)));
    }
}

/// BlockItemRoutingNode.onRemove, for a node broken: it leaves its links and its master; a node cut off from the
/// master by it leaves the master too (checkAndPurgeConnectionToMaster).
pub fn removed(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let Some(kind) = kind_at(&*host, level, pos) else { return };
    if kind == Kind::Master {
        // TileMasterRoutingNode.removeAllConnections: every node forgets it.
        let Some(master) = master_at(&*host, level, pos) else { return };
        for &p in &master.general {
            if let Some(mut n) = node_at(&*host, level, p) {
                n.connections.retain(|&c| c != pos);
                if n.master == pos {
                    n.master = [0; 3];
                }
                save_node(host, level, p, &n);
            }
        }
        return;
    }
    let Some(node) = node_at(&*host, level, pos) else { return };
    let mut master = master_at(&*host, level, node.master);
    if let Some(m) = master.as_mut() {
        m.remove(pos);
    }
    for &p in &node.connections {
        if let Some(mut n) = node_at(&*host, level, p) {
            n.connections.retain(|&c| c != pos);
            save_node(host, level, p, &n);
        }
    }
    // The nodes no longer reaching the master leave it.
    if let Some(m) = master.as_mut() {
        let cut: Vec<Pos> = m.general.iter().copied().filter(|&p| !connected(&*host, level, node.master, &mut vec![pos], p)).collect();
        for p in cut {
            m.remove(p);
            if let Some(mut n) = node_at(&*host, level, p) {
                n.master = [0; 3];
                save_node(host, level, p, &n);
            }
        }
        save_master(host, level, node.master, m);
    }
}

// ---- The node's arms (BlockRoutingNode's six booleans).

pub const FACES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
/// The six faces' offsets, in Direction's order.
const DIRS: [Pos; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
const BLOCK_FACES: [BlockFace; 6] = [BlockFace::Down, BlockFace::Up, BlockFace::North, BlockFace::South, BlockFace::West, BlockFace::East];

/// canConnect: the neighbour's face toward the node is sturdy.
fn arm(level: &dyn LevelHost, pos: Pos, face: usize) -> bool {
    let d = DIRS[face];
    let at = [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]];
    level.block_face_sturdy(at, BLOCK_FACES[face ^ 1], SupportType::Full).unwrap_or(false)
}

/// updateShape: the arm toward the neighbour that changed.
pub fn update_shape(level: &dyn LevelHost, state: BlockState, direction: Direction, pos: Pos) -> Option<BlockState> {
    let face = crate::table::dir_index(direction);
    let value = if arm(level, pos, face) { "true" } else { "false" };
    let next = state.with(&level.block_states(), FACES[face], value).ok()?;
    (next != state).then_some(next)
}

/// getStateForPlacement: every arm, once placed.
pub fn on_place(level: &mut dyn LevelWriteHost, pos: Pos, state: BlockState) {
    let mut next = state;
    for (face, name) in FACES.iter().enumerate() {
        let value = if arm(&*level, pos, face) { "true" } else { "false" };
        if let Ok(s) = next.with(&level.block_states(), name, value) {
            next = s;
        }
    }
    if next != state {
        let _ = level.set_block(pos, next, BlockUpdateFlags::from_bits_retain(2));
    }
}

// ---- The filters (ItemStandardFilter: BasicItemFilter of BasicFilterKey, by item).

/// A filter's ghost items: (item, amount), from `itemInventory`'s `Items` (each ghost's amount its `stackSize`).
pub fn ghosts(host: &dyn Host, filter: &ItemStack) -> Vec<(Option<ItemStack>, i32)> {
    let tag = custom_data(filter);
    let mut out: Vec<(Option<ItemStack>, i32)> = (0..9).map(|_| (None, 0)).collect();
    let inv = get_c(&tag, "itemInventory").unwrap_or_default();
    if let Some(Tag::List(items)) = inv.get(&java("Items")) {
        for t in items {
            let Tag::Compound(c) = t else { continue };
            let slot = get_i(c, "Slot");
            if let Some(cell) = usize::try_from(slot).ok().and_then(|i| out.get_mut(i)) {
                let stack = ItemStack::from_nbt(host, c);
                let amount = stack.as_ref().map_or(0, |s| get_i(&custom_data(s), "stackSize"));
                *cell = (stack, amount);
            }
        }
    }
    out
}

pub fn write_ghosts(host: &dyn Host, tag: &mut Compound, slots: &[Option<ItemStack>]) {
    let mut list = Vec::new();
    for (i, s) in slots.iter().enumerate() {
        let Some(mut c) = s.as_ref().and_then(|s| s.to_nbt(host)) else { continue };
        set_i(&mut c, "Slot", i as i32);
        list.push(Tag::Compound(c));
    }
    let mut inv = Compound::new();
    inv.insert(java("Items"), Tag::List(list));
    set_i(&mut inv, "Size", 9);
    tag.insert(java("itemInventory"), Tag::Compound(inv));
}

/// A filter readied against an inventory (BasicItemFilter.initializeFilter): what it still wants by item.
/// IFilterKey: BasicFilterKey (the item), ModFilterKey (the item's namespace), TagFilterKey and
/// CollectionTagFilterKey (any of the tags), CollectionEnchantFilterKey and EnchantFilterKey (enchantments, exact
/// levels or any level; all of them or any), NoEnchantsFilterKey.
#[derive(Clone, Debug, PartialEq)]
enum Key {
    Item(ItemKey),
    Mod(String),
    Tags(Vec<TagKey<ItemKey>>),
    Enchants { list: Vec<(String, i32)>, fuzzy: bool, match_all: bool },
    NoEnchants,
}

/// EnchantmentHelper.getEnchantments: a book's stored enchantments, else the item's, in their order.
pub fn enchantments_of(host: &dyn Host, stack: &ItemStack) -> Vec<(String, i32)> {
    let component = if id_of(host, stack.item()) == "minecraft:enchanted_book" { "minecraft:stored_enchantments" } else { "minecraft:enchantments" };
    let Some(Tag::Compound(c)) = stack.components().and_then(|p| p.as_nbt().get(&java(component)).cloned()) else { return Vec::new() };
    let levels = match c.get(&java("levels")) {
        Some(Tag::Compound(l)) => l.clone(),
        _ => c,
    };
    levels
        .keys()
        .filter_map(|k| {
            let id = k.to_string().ok()?;
            let level = get_i(&levels, &id);
            (level > 0).then_some((id, level))
        })
        .collect()
}

impl Key {
    fn matches(&self, host: &dyn Host, stack: &ItemStack) -> bool {
        let item = stack.item();
        match self {
            Key::Item(k) => *k == item,
            Key::Mod(ns) => id_of(host, item).split(':').next() == Some(ns.as_str()),
            Key::Tags(tags) => tags.iter().any(|&t| item.is_in_tag(host.tags(), t) == Some(true)),
            Key::NoEnchants => enchantments_of(host, stack).is_empty(),
            Key::Enchants { list, fuzzy, match_all } => {
                let book = id_of(host, item) == "minecraft:enchanted_book";
                let have = enchantments_of(host, stack);
                for (id, want) in list {
                    let level = have.iter().find(|(k, _)| k == id).map(|(_, l)| *l);
                    if book && level.is_none() {
                        return false;
                    }
                    let level = level.unwrap_or(0);
                    if if *fuzzy { level > 0 } else { level == *want } {
                        if !match_all {
                            return true;
                        }
                    } else if *match_all {
                        return false;
                    }
                }
                // CollectionEnchantFilterKey ends with true either way (an "any" key nothing matched included).
                true
            }
        }
    }
}

struct Filter {
    at: Pos,
    side: Direction,
    keys: Vec<(Key, i64)>,
    /// BlacklistItemFilter: the ghosts are refused, anything else passes, any amount.
    deny: bool,
}

impl Filter {
    /// How much of `item` this filter still lets through (None: not at all); the first matching key decides.
    fn allows(&self, host: &dyn Host, item: &ItemStack) -> Option<i64> {
        if self.deny {
            return (!self.keys.iter().any(|k| k.0.matches(host, item))).then_some(i64::MAX);
        }
        self.keys.iter().find(|k| k.0.matches(host, item)).map(|k| k.1)
    }

    /// What moved counts against every (whitelist) key it matches.
    fn take(&mut self, host: &dyn Host, item: &ItemStack, moved: i64) {
        if self.deny {
            return;
        }
        for key in self.keys.iter_mut().filter(|k| k.0.matches(host, item)) {
            key.1 -= moved;
        }
        self.keys.retain(|k| k.1 > 0);
    }
}

/// The filter's mode (`button:blackwhitelist`, ItemRouterFilter.getFilterTypeFromConfig): 1 refuses its items.
pub fn deny_mode(filter: &ItemStack) -> bool {
    get_i(&custom_data(filter), "button:blackwhitelist") == 1
}

/// The inventory beside `at` across `side` (as seen from the node), its stacks by slot.
fn contents(host: &mut dyn ServerHost, level: LevelRef, at: Pos, side: Direction) -> Option<Vec<(usize, ItemResource, u32)>> {
    let handler = level.capability(host, &ITEMS, at, Some(side))?;
    let mut out = Vec::new();
    for i in 0..handler.size(host) {
        if let Some(r) = handler.resource(host, i) {
            let n = handler.amount(host, i);
            if n > 0 {
                out.push((i, r, n));
            }
        }
    }
    Some(out)
}

/// getOutputItemFilter / getInputItemFilter for the filter stack on a node face.
fn ready(host: &mut dyn ServerHost, level: LevelRef, at: Pos, side: Direction, filter: &ItemStack, output: bool) -> Option<Filter> {
    let kind = id_of(&*host, filter.item());
    if !is_filter(&kind) {
        return None;
    }
    let deny = deny_mode(filter);
    let tag = custom_data(filter);
    let key_of = |host: &dyn Host, slot: usize, ghost: &ItemStack| -> Key {
        match kind.as_str() {
            MOD_FILTER => Key::Mod(id_of(host, ghost.item()).split(':').next().unwrap_or("").to_owned()),
            ENCHANT_FILTER => {
                // ItemEnchantFilterCore.getFilterKey: index 0 any of the ghost's enchantments, 1 all of them, 2.. the
                // one chosen; `button:enchant_fuzzy<slot>` any level.
                let index = get_i(&tag, &format!("button:enchant{slot}"));
                let fuzzy = get_b(&tag, &format!("button:enchant_fuzzy{slot}"));
                let all = enchantments_of(host, ghost);
                if index <= 1 {
                    if all.is_empty() { Key::NoEnchants } else { Key::Enchants { list: all, fuzzy, match_all: index == 1 } }
                } else {
                    match all.get((index - 2) as usize) {
                        Some(one) => Key::Enchants { list: vec![one.clone()], fuzzy, match_all: true },
                        None => Key::NoEnchants,
                    }
                }
            }
            TAG_FILTER => {
                // ItemTagFilter.getFilterKey: index 0 any of the ghost's tags, else the one chosen (`tag<slot>`).
                let chosen = get_s(&tag, &format!("tag{slot}"));
                let names: Vec<Identifier> = if get_i(&tag, &format!("button:itemtag{slot}")) > 0 && !chosen.is_empty() {
                    Identifier::parse(&chosen).ok().into_iter().collect()
                } else {
                    host.tags().item_tags(ghost.item()).unwrap_or_default()
                };
                let keys: Vec<TagKey<ItemKey>> = names.iter().filter_map(|n| host.tags().key(n)).map(|k| k.typed::<ItemKey>()).collect();
                if keys.is_empty() { Key::Item(ghost.item()) } else { Key::Tags(keys) }
            }
            _ => Key::Item(ghost.item()),
        }
    };
    let found: Vec<(usize, ItemStack, i32)> =
        ghosts(&*host, filter).into_iter().enumerate().filter_map(|(i, (s, amount))| Some((i, s?, amount))).collect();
    if deny {
        let keys = found.iter().map(|(i, s, _)| (key_of(&*host, *i, s), 0)).collect();
        return Some(Filter { at, side, keys, deny });
    }
    let mut keys: Vec<(Key, i64)> = found
        .iter()
        .map(|(i, s, amount)| {
            let amount = if output && *amount == 0 { i64::from(i32::MAX) } else { i64::from(*amount) };
            (key_of(&*host, *i, s), if output { amount } else { -amount })
        })
        .collect();
    for (_, r, n) in contents(host, level, at, side)? {
        let item = r.as_stack();
        for key in keys.iter_mut().filter(|k| k.0.matches(&*host, item)) {
            if output {
                if key.1 != 0 {
                    key.1 = (key.1 - i64::from(n)).max(0);
                }
            } else {
                key.1 += i64::from(n);
            }
        }
    }
    keys.retain(|k| k.1 > 0);
    Some(Filter { at, side, keys, deny })
}

/// BasicItemFilter.transferThroughInputFilter: up to `max` from the input's inventory into the output's, by what
/// both still want; what moved.
fn transfer(host: &mut dyn ServerHost, level: LevelRef, input: &mut Filter, output: &mut Filter, mut max: i64) -> i64 {
    let mut total = 0;
    let Some(items) = contents(host, level, input.at, input.side) else { return 0 };
    for (slot, resource, _) in items {
        let item = resource.as_stack().clone();
        let item = &item;
        let Some(allowed_in) = input.allows(&*host, item) else { continue };
        let Some(allowed_out) = output.allows(&*host, item) else { continue };
        let want = max.min(allowed_in).min(allowed_out).clamp(0, i64::from(u32::MAX)) as u32;
        if want == 0 {
            continue;
        }
        // Extract what's wanted, insert it, and put back what the output didn't take.
        let moved = host
            .transaction(|host, tx| {
                let (Some(from), Some(to)) =
                    (level.capability(host, &ITEMS, input.at, Some(input.side)), level.capability(host, &ITEMS, output.at, Some(output.side)))
                else {
                    return Err(());
                };
                let got = from.extract_at(host, tx, slot, &resource, want).unwrap_or(0);
                if got == 0 {
                    return Err(());
                }
                let put = to.insert(host, tx, &resource, got).unwrap_or(0);
                if put == 0 {
                    return Err(());
                }
                if put < got && from.insert(host, tx, &resource, got - put).unwrap_or(0) != got - put {
                    return Err(());
                }
                Ok(put)
            })
            .unwrap_or(0);
        if moved == 0 {
            continue;
        }
        let moved = i64::from(moved);
        input.take(&*host, item, moved);
        output.take(&*host, item, moved);
        max -= moved;
        total += moved;
        if max <= 0 {
            break;
        }
    }
    total
}

const DIRECTIONS: [Direction; 6] = [Direction::Down, Direction::Up, Direction::North, Direction::South, Direction::West, Direction::East];

/// The filters of the node faces of `nodes` (by priority, highest first): the face's inventory and its filter.
fn filters(host: &mut dyn ServerHost, level: LevelRef, master: Pos, nodes: &[Pos], output: bool) -> Vec<Filter> {
    let mut by_priority: Vec<(i32, Filter)> = Vec::new();
    for &node_pos in nodes {
        if !connected(&*host, level, master, &mut Vec::new(), node_pos) {
            continue;
        }
        let Some(node) = node_at(&*host, level, node_pos) else { continue };
        let Some(entity) = host.block_entity(level, node_pos) else { continue };
        for (face, dir) in DIRECTIONS.into_iter().enumerate() {
            let Ok(Some(filter)) = entity.item_slot(&*host, face as u32) else { continue };
            let d = DIRS[face];
            let at = [node_pos[0] + d[0], node_pos[1] + d[1], node_pos[2] + d[2]];
            let side = DIRECTIONS[face ^ 1];
            let _ = dir;
            if let Some(f) = ready(host, level, at, side, &filter, output) {
                by_priority.push((TREE_OFFSET - node.priorities[face], f));
            }
        }
    }
    // TreeMap order, then insertion order within a priority.
    by_priority.sort_by_key(|(k, _)| *k);
    by_priority.into_iter().map(|(_, f)| f).collect()
}

/// TileMasterRoutingNode.tick on the server.
pub fn master_tick(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, fields: &mut item::containers::ModBlockEntityFields) {
    let speed = fields.items.get(1).cloned().flatten().map_or(0, |s| i64::from(s.count()));
    let now = level.game_time(&*host).unwrap_or(0);
    if now % (TICK_RATE - speed).max(1) != 0 || !enabled(&*host, level, pos) {
        return;
    }
    let master = Master::read(&fields.nbt);
    let mut outputs = filters(host, level, pos, &master.outputs, true);
    let mut inputs = filters(host, level, pos, &master.inputs, false);
    // getMaxTransferForDemonWill: 16, and 16 a stack upgrade.
    let stack_upgrades = fields.items.first().cloned().flatten().map_or(0, |s| i64::from(s.count()));
    let mut max = 16 + 16 * stack_upgrades;
    for out in outputs.iter_mut() {
        for input in inputs.iter_mut() {
            max -= transfer(host, level, input, out, max);
            if max <= 0 {
                return;
            }
        }
    }
}

/// A filtered node's tick: its six face priorities shown to its menu (ScreenItemRoutingNode's number).
pub fn node_tick(_host: &mut dyn ServerHost, _level: LevelRef, _pos: Pos, fields: &mut item::containers::ModBlockEntityFields) {
    fields.data = Node::read(&fields.nbt).priorities.to_vec();
}

/// The node menu's buttons: `face * 2` lowers that face's priority, `face * 2 + 1` raises it (0 to 9, as
/// ItemRoutingNodeButtonPacket's increment and decrement); the changed tag, or None for another id.
pub fn node_button(id: i32, nbt: &Compound) -> Option<Compound> {
    if !(0..12).contains(&id) {
        return None;
    }
    let (face, up) = (id as usize / 2, id % 2 == 1);
    let mut node = Node::read(nbt);
    node.priorities[face] = if up { (node.priorities[face] + 1).min(9) } else { (node.priorities[face] - 1).max(0) };
    let mut out = Compound::new();
    out.insert(java("prioritiesPeople"), Tag::IntArray(node.priorities.to_vec()));
    Some(out)
}

/// SlotItemFilter / SlotRouterUpgrade: what each menu's slots take.
pub fn may_place(host: &dyn Host, menu: &str, slot: usize, stack: &ItemStack) -> bool {
    let id = id_of(host, stack.item());
    match menu {
        NODE_MENU => is_filter(&id),
        MASTER_MENU => (slot == 0 && id == "bloodmagic:mastercore") || (slot == 1 && id == "bloodmagic:mastercorespeed"),
        FILTER_MENU => !is_filter(&id),
        _ => true,
    }
}

// ---- The filter's menu (ContainerFilter, ghost slots).

/// ItemRouterFilter.use: its menu, from the main hand.
pub fn open_filter(host: &mut dyn ServerHost, player: u128, hand: Hand) -> Option<InteractionResult> {
    if hand != Hand::Main {
        return None;
    }
    let p = host.player(player)?;
    let menu = host.menu_keys().into_iter().find(|&k| k.id(&*host).is_some_and(|id| id == FILTER_MENU))?;
    let mut request = ModMenuOpen::new(menu, Text::translate("item.bloodmagic.itemrouterfilterexact", Vec::new()));
    request.opening_hand = Some(Hand::Main);
    let _ = p.open_mod_menu(host, request);
    Some(InteractionResult::Success)
}

/// player_container_open for the filter menu: the ghosts shown.
pub fn filter_opened(host: &mut dyn ServerHost, player: u128, menu: MenuRef) {
    SELECTED.lock().unwrap_or_else(|e| e.into_inner()).retain(|(p, _)| *p != player);
    let Some(stack) = crate::orbs::held(host, player, Hand::Main) else { return };
    let ghosts = ghosts(&*host, &stack);
    let _ = host.transaction(|host, tx| {
        for (slot, (s, _)) in ghosts.iter().enumerate() {
            if let Some(s) = s {
                let _ = ItemPlace::MenuSlot { menu, slot }.insert(host, tx, &ItemResource::of(s), 1);
            }
        }
        Ok::<(), ()>(())
    });
    show_filter(host, player, menu);
}

/// The filter menu's data slots: the selected ghost slot, the mode (1 refuses), the selected ghost's amount.
const DATA_SELECTED: usize = 0;
const DATA_DENY: usize = 1;
const DATA_AMOUNT: usize = 2;
const DATA_TAG: usize = 3;
/// The enchantment filter's selected ghost: its enchantment index and whether any level counts.
const DATA_ENCHANT: usize = 4;
const DATA_FUZZY: usize = 5;

fn ghost_amount(stack: &ItemStack) -> i32 {
    get_i(&custom_data(stack), "stackSize")
}

/// Which ghost slot each player's open filter menu has selected (the menu's data slot, kept here to read back).
static SELECTED: std::sync::Mutex<Vec<(u128, usize)>> = std::sync::Mutex::new(Vec::new());

fn selected_of(player: u128) -> Option<usize> {
    SELECTED.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(p, _)| *p == player).map(|(_, s)| *s)
}

fn select(player: u128, slot: usize) {
    let mut sel = SELECTED.lock().unwrap_or_else(|e| e.into_inner());
    sel.retain(|(p, _)| *p != player);
    sel.push((player, slot));
}

/// The filter menu's data shown again: the selected slot, the hand filter's mode and the selected ghost's amount.
fn show_filter(host: &mut dyn ServerHost, player: u128, menu: MenuRef) {
    let deny = crate::orbs::held(host, player, Hand::Main).is_some_and(|s| deny_mode(&s));
    let _ = menu.set_data_slot(host, DATA_DENY, i32::from(deny));
    let selected = selected_of(player);
    let _ = menu.set_data_slot(host, DATA_SELECTED, selected.map_or(-1, |s| s as i32));
    let amount = selected.and_then(|slot| menu.slot(&*host, slot).flatten()).map_or(0, |s| ghost_amount(&s));
    let _ = menu.set_data_slot(host, DATA_AMOUNT, amount);
    let index = match (selected, crate::orbs::held(host, player, Hand::Main)) {
        (Some(slot), Some(filter)) => get_i(&custom_data(&filter), &format!("button:itemtag{slot}")),
        _ => 0,
    };
    let _ = menu.set_data_slot(host, DATA_TAG, index);
    let (enchant, fuzzy) = match (selected, crate::orbs::held(host, player, Hand::Main)) {
        (Some(slot), Some(filter)) => {
            let t = custom_data(&filter);
            (get_i(&t, &format!("button:enchant{slot}")), i32::from(get_b(&t, &format!("button:enchant_fuzzy{slot}"))))
        }
        _ => (0, 0),
    };
    let _ = menu.set_data_slot(host, DATA_ENCHANT, enchant);
    let _ = menu.set_data_slot(host, DATA_FUZZY, fuzzy);
}

/// ContainerFilter.clicked on a ghost slot. Left with an item on an empty slot copies it in (one, amount 0); left
/// with an empty hand selects the slot (for the amount); right clears it. Each click selects the slot. Nothing is
/// taken from or given to the player.
pub fn filter_clicked(host: &mut dyn ServerHost, player: u128, slot: i32, button: i32) -> bool {
    let Ok(slot) = usize::try_from(slot) else { return false };
    if slot >= 9 {
        return false;
    }
    let Some(menu) = host.player(player).and_then(|p| p.container_menu(&*host)) else { return false };
    let carried = menu.carried(&*host).flatten();
    let current = menu.slot(&*host, slot).flatten();
    let _ = host.transaction(|host, tx| {
        let place = ItemPlace::MenuSlot { menu, slot };
        match (button, &carried, &current) {
            (0, Some(held), None) => {
                let mut ghost = held.clone();
                let mut tag = ghost.get(&CustomData).unwrap_or_default();
                set_i(&mut tag, "stackSize", 0);
                let _ = ghost.set(&CustomData, tag);
                let _ = place.insert(host, tx, &ItemResource::of(&ghost), 1);
            }
            (1, _, Some(c)) => {
                let _ = place.extract(host, tx, &ItemResource::of(c), c.count());
            }
            _ => {}
        }
        Ok::<(), ()>(())
    });
    select(player, slot);
    show_filter(host, player, menu);
    true
}

/// The filter screen's buttons, sent as payload `bloodmagic:filter`: `[1]` the mode, `[2, sign, n]` the selected
/// ghost's amount by n (sign 1 lowers it).
pub const FILTER_CHANNEL: &str = "bloodmagic:filter";

static FILTER_INBOX: std::sync::Mutex<Vec<(u128, Vec<u8>)>> = std::sync::Mutex::new(Vec::new());
static FILTER_OUT: std::sync::Mutex<Vec<Vec<u8>>> = std::sync::Mutex::new(Vec::new());

pub fn filter_from_client(player: u128, data: &[u8]) {
    if data.is_empty() || data.len() > 3 || data[0] > 5 {
        return;
    }
    let mut inbox = FILTER_INBOX.lock().unwrap_or_else(|e| e.into_inner());
    if inbox.iter().filter(|(p, _)| *p == player).count() < 32 {
        inbox.push((player, data.to_vec()));
    }
}

/// The player's tick: the filter screen's waiting buttons, on the filter menu they have open.
pub fn filter_player_tick(host: &mut dyn ServerHost, player: u128) {
    let mine: Vec<Vec<u8>> = {
        let mut inbox = FILTER_INBOX.lock().unwrap_or_else(|e| e.into_inner());
        let mut mine = Vec::new();
        inbox.retain(|(p, d)| {
            if *p == player {
                mine.push(d.clone());
                false
            } else {
                true
            }
        });
        mine
    };
    if mine.is_empty() {
        return;
    }
    let Some(menu) = host.player(player).and_then(|p| p.container_menu(&*host)) else { return };
    if menu.kind(&*host).flatten().as_deref() != Some(FILTER_MENU) {
        return;
    }
    for msg in mine {
        match msg.as_slice() {
            // ItemRouterFilter.receiveButtonPress(BLACKWHITELIST): 0 and 1 in turn.
            [1] => crate::orbs::edit_held_tag(host, player, Hand::Main, |t| {
                let next = if get_i(t, "button:blackwhitelist") == 1 { 0 } else { 1 };
                set_i(t, "button:blackwhitelist", next);
            }),
            // ItemTagFilter.cycleToNextTag: the selected ghost's next tag (0, any of them, after the last).
            [3] => {
                let Some(slot) = selected_of(player) else { continue };
                let Some(ghost) = menu.slot(&*host, slot).flatten() else { continue };
                let mut names: Vec<String> =
                    host.tags().item_tags(ghost.item()).unwrap_or_default().iter().map(|n| n.to_string()).collect();
                names.sort();
                crate::orbs::edit_held_tag(host, player, Hand::Main, |t| {
                    let mut index = get_i(t, &format!("button:itemtag{slot}")) + 1;
                    if index as usize > names.len() {
                        index = 0;
                    }
                    set_i(t, &format!("button:itemtag{slot}"), index);
                    let chosen = if index > 0 { names[index as usize - 1].clone() } else { String::new() };
                    set_s(t, &format!("tag{slot}"), &chosen);
                });
            }
            // ItemEnchantFilterCore.cycleToNextEnchant: any, all, then each enchantment of the selected ghost.
            [4] => {
                let Some(slot) = selected_of(player) else { continue };
                let Some(ghost) = menu.slot(&*host, slot).flatten() else { continue };
                let count = enchantments_of(&*host, &ghost).len() as i32;
                crate::orbs::edit_held_tag(host, player, Hand::Main, |t| {
                    let mut index = get_i(t, &format!("button:enchant{slot}")) + 1;
                    if index >= count + 2 || count == 0 {
                        index = 0;
                    }
                    if count == 1 && index == 1 {
                        index = 2;
                    }
                    set_i(t, &format!("button:enchant{slot}"), index);
                });
            }
            // The level button (ENCHANT_LVL): exact or any level.
            [5] => {
                let Some(slot) = selected_of(player) else { continue };
                crate::orbs::edit_held_tag(host, player, Hand::Main, |t| {
                    let fuzzy = get_b(t, &format!("button:enchant_fuzzy{slot}"));
                    set_b(t, &format!("button:enchant_fuzzy{slot}"), !fuzzy);
                });
            }
            // ScreenFilter's amount box (setValueOfGhostItemInSlot), here by steps, at least 0.
            &[2, sign, n] => {
                let Some(slot) = selected_of(player) else { continue };
                let Some(ghost) = menu.slot(&*host, slot).flatten() else { continue };
                let delta = i32::from(n) * if sign == 1 { -1 } else { 1 };
                let mut edited = ghost.clone();
                let mut tag = edited.get(&CustomData).unwrap_or_default();
                set_i(&mut tag, "stackSize", (ghost_amount(&ghost) + delta).max(0));
                let _ = edited.set(&CustomData, tag);
                let _ = host.transaction(|host, tx| {
                    let place = ItemPlace::MenuSlot { menu, slot };
                    let _ = place.extract(host, tx, &ItemResource::of(&ghost), ghost.count());
                    let _ = place.insert(host, tx, &ItemResource::of(&edited), 1);
                    Ok::<(), ()>(())
                });
            }
            _ => {}
        }
    }
    show_filter(host, player, menu);
}

/// The client tick: the filter screen's queued buttons sent.
pub fn filter_client_tick(host: &mut dyn ClientHost) {
    let out: Vec<Vec<u8>> = std::mem::take(&mut *FILTER_OUT.lock().unwrap_or_else(|e| e.into_inner()));
    for msg in out {
        let _ = host.send_payload_to_server(&PayloadId(FILTER_CHANNEL.to_owned()), PayloadBytes(msg));
    }
}

fn queue_filter(msg: Vec<u8>) {
    FILTER_OUT.lock().unwrap_or_else(|e| e.into_inner()).push(msg);
}

/// menu_removed: the ghosts saved into the filter in the opening hand.
pub fn filter_closed(host: &mut dyn ServerHost, player: u128, hand: Hand, slots: &[Option<ItemStack>]) {
    let Some(stack) = crate::orbs::held(host, player, hand) else { return };
    if !is_filter(&id_of(&*host, stack.item())) {
        return;
    }
    let mut tag = Compound::new();
    write_ghosts(&*host, &mut tag, slots);
    let inv = tag.remove(&java("itemInventory")).unwrap_or(Tag::Compound(Compound::new()));
    crate::orbs::edit_held_tag(host, player, hand, |t| {
        t.insert(java("itemInventory"), inv);
    });
}

/// The filter's tooltip: its ghosts.
pub fn filter_tooltip(host: &dyn Host, stack: &ItemStack, lines: &mut Vec<Text>) {
    let kind = id_of(host, stack.item());
    let tag = custom_data(stack);
    let deny = deny_mode(stack);
    let mode = if deny { "tooltip.bloodmagic.filter.blacklist" } else { "tooltip.bloodmagic.filter.whitelist" };
    lines.push(crate::sigils::gray(Text::translate(mode, Vec::new())));
    for (slot, (s, amount)) in ghosts(host, stack).into_iter().enumerate() {
        let Some(s) = s else { continue };
        let id = id_of(host, s.item());
        let item_name = Text::translate(format!("item.{}", id.replace(':', ".")), Vec::new());
        let name = match kind.as_str() {
            MOD_FILTER => Text::translate("tooltip.bloodmagic.filter.from_mod", vec![Text::literal(id.split(':').next().unwrap_or("").to_owned())]),
            TAG_FILTER => {
                let chosen = get_s(&tag, &format!("tag{slot}"));
                if chosen.is_empty() { Text::translate("tooltip.bloodmagic.filter.anytag", vec![item_name]) } else { Text::literal(chosen) }
            }
            _ => item_name,
        };
        if deny {
            lines.push(crate::sigils::gray(name));
            continue;
        }
        let line = if amount == 0 { Text::translate("tooltip.bloodmagic.filter.all", vec![name]) } else { Text::translate("tooltip.bloodmagic.filter.count", vec![Text::literal(amount.to_string()), name]) };
        lines.push(crate::sigils::gray(line));
    }
}

// ---- The screens.

fn layout(height: f32, slots: Vec<Option<ScreenSlot>>, inv_y: f32) -> MenuScreenLayout {
    MenuScreenLayout {
        width: 176.0,
        height,
        slots,
        inventory_x: 8.0,
        inventory_y: inv_y,
        title_label: Some([8.0, 4.0]),
        inventory_label: None,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn slot_at(x: f32, y: f32) -> Option<ScreenSlot> {
    Some(ScreenSlot { position: [x, y], no_item_icon: None })
}

/// ScreenItemRoutingNode (its six face slots in a row), ScreenMasterRoutingNode and ScreenFilter.
pub fn screen(host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let (gui, height, slots, inv_y) = match open.menu {
        NODE_MENU => ("bloodmagic:gui/routingnode", 187.0, (0..6).map(|i| slot_at(17.0 + 24.0 * i as f32, 33.0)).collect(), 87.0),
        MASTER_MENU => ("bloodmagic:gui/masterroutingnode", 121.0, vec![slot_at(62.0, 15.0), slot_at(98.0, 15.0)], 39.0),
        FILTER_MENU => ("bloodmagic:gui/routingfilter", 187.0, (0..9).map(|i| slot_at(110.0 + 21.0 * (i % 3) as f32, 15.0 + 21.0 * (i / 3) as f32)).collect(), 87.0),
        _ => return None,
    };
    if open.menu == FILTER_MENU {
        // The tag filter's menu has its tag button (the filter in the main hand says which kind is open).
        let held = host
            .local_player()
            .and_then(|p| {
                let slot = p.selected_slot(host)? as u32;
                p.with_inventory(host, |view| view.get(slot).map(|s| id_of(host, s.item()))).flatten()
            })
            .unwrap_or_default();
        let tags = held == TAG_FILTER;
        let enchants = held == ENCHANT_FILTER;
        let screen = MenuScreen::new(layout(height, slots, inv_y)).with_draw(move |_host, frame, draw| {
            let o = frame.origin;
            draw.sprite(gui, [0.0, 0.0, 176.0, height], [o[0], o[1], 176.0, height], None);
            let deny = frame.data.get(DATA_DENY).copied().unwrap_or(0) == 1;
            let amount = frame.data.get(DATA_AMOUNT).copied().unwrap_or(0);
            let selected = frame.data.get(DATA_SELECTED).copied().unwrap_or(-1);
            // The amount of the selected ghost (0, any, shown as *), between - and +.
            let shown = if amount == 0 { "*".to_owned() } else { amount.to_string() };
            draw.text("-", [o[0] + 10.0, o[1] + 19.0], 0xFFFF_FFFF, true);
            draw.text(&shown, [o[0] + 30.0, o[1] + 19.0], 0xFFFF_FFFF, true);
            draw.text("+", [o[0] + 80.0, o[1] + 19.0], 0xFFFF_FFFF, true);
            draw.text(if deny { "Deny" } else { "Allow" }, [o[0] + 10.0, o[1] + 40.0], 0xFF40_4040, false);
            if tags {
                // The selected ghost's tag: any of them, or the n-th (its name is in the filter's tooltip).
                let index = frame.data.get(DATA_TAG).copied().unwrap_or(0);
                let label = if index == 0 { "Tag: any".to_owned() } else { format!("Tag: #{index}") };
                draw.text(&label, [o[0] + 10.0, o[1] + 60.0], 0xFF40_4040, false);
            }
            if enchants {
                // The selected ghost's enchantment key and level mode.
                let index = frame.data.get(DATA_ENCHANT).copied().unwrap_or(0);
                let label = match index {
                    0 => "Ench: any".to_owned(),
                    1 => "Ench: all".to_owned(),
                    n => format!("Ench: #{}", n - 1),
                };
                draw.text(&label, [o[0] + 10.0, o[1] + 60.0], 0xFF40_4040, false);
                let fuzzy = frame.data.get(DATA_FUZZY).copied().unwrap_or(0) == 1;
                draw.text(if fuzzy { "Level: any" } else { "Level: exact" }, [o[0] + 10.0, o[1] + 72.0], 0xFF40_4040, false);
            }
            if (0..9).contains(&selected) {
                let (x, y) = (110.0 + 21.0 * (selected % 3) as f32, 15.0 + 21.0 * (selected / 3) as f32);
                draw.fill([o[0] + x - 1.0, o[1] + y + 16.0, 18.0, 1.0], 0xFFFF_FFFF);
            }
        });
        return Some(screen.with_click(move |_host, frame, right| {
            let [x, y] = frame.at;
            let step: u8 = if right { 10 } else { 1 };
            if (16.0..28.0).contains(&y) && (6.0..18.0).contains(&x) {
                queue_filter(vec![2, 1, step]);
            } else if (16.0..28.0).contains(&y) && (76.0..88.0).contains(&x) {
                queue_filter(vec![2, 0, step]);
            } else if (37.0..49.0).contains(&y) && (6.0..40.0).contains(&x) {
                queue_filter(vec![1]);
            } else if tags && (57.0..69.0).contains(&y) && (6.0..70.0).contains(&x) {
                queue_filter(vec![3]);
            } else if enchants && (57.0..69.0).contains(&y) && (6.0..70.0).contains(&x) {
                queue_filter(vec![4]);
            } else if enchants && (69.0..81.0).contains(&y) && (6.0..80.0).contains(&x) {
                queue_filter(vec![5]);
            }
            None
        }));
    }
    let node = open.menu == NODE_MENU;
    let screen = MenuScreen::new(layout(height, slots, inv_y)).with_draw(move |_host, frame, draw| {
        let o = frame.origin;
        draw.sprite(gui, [0.0, 0.0, 176.0, height], [o[0], o[1], 176.0, height], None);
        if node {
            // Each face's letter above its slot, and its priority between `<` and `>` below.
            for (face, letter) in ["D", "U", "N", "S", "W", "E"].iter().enumerate() {
                let x = o[0] + 17.0 + 24.0 * face as f32;
                draw.text(letter, [x + 5.0, o[1] + 22.0], 0xFF40_4040, false);
                let priority = frame.data.get(face).copied().unwrap_or(0);
                draw.text("<", [x - 2.0, o[1] + 53.0], 0xFF40_4040, false);
                draw.text(&priority.to_string(), [x + 5.0, o[1] + 53.0], 0xFF40_4040, false);
                draw.text(">", [x + 13.0, o[1] + 53.0], 0xFF40_4040, false);
            }
        }
    });
    if !node {
        return Some(screen);
    }
    Some(screen.with_click(|_host, frame, _right| {
        let [x, y] = frame.at;
        if !(50.0..62.0).contains(&y) {
            return None;
        }
        (0..6).find_map(|face| {
            let left = 17.0 + 24.0 * face as f32;
            if (left - 3.0..left + 4.0).contains(&x) {
                Some(face * 2)
            } else if (left + 12.0..left + 19.0).contains(&x) {
                Some(face * 2 + 1)
            } else {
                None
            }
        })
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_buttons_clamp() {
        let mut tag = Compound::new();
        Node::default().write(&mut tag);
        let up = node_button(3, &tag).unwrap();
        tag.insert(java("prioritiesPeople"), up.get(&java("prioritiesPeople")).unwrap().clone());
        assert_eq!(Node::read(&tag).priorities[1], 1);
        assert_eq!(Node::read(&node_button(2, &tag).unwrap()).priorities[1], 0);
        assert!(node_button(12, &tag).is_none());
        let low = node_button(0, &tag).unwrap();
        assert_eq!(Node::read(&low).priorities[0], 0);
    }

    #[test]
    fn node_data_round_trips_under_javas_keys() {
        let node = Node { master: [1, 2, 3], connections: vec![[4, 5, 6], [-1, 0, 7]], priorities: [0, 1, 2, 3, 4, 5] };
        let mut tag = Compound::new();
        node.write(&mut tag);
        assert!(tag.contains_key(&java("prioritiesPeople")));
        assert_eq!(Node::read(&tag), node);
        let mut m = Master::default();
        m.add([1, 0, 0], Kind::Input);
        m.add([2, 0, 0], Kind::Output);
        m.add([1, 0, 0], Kind::Input);
        let mut t = Compound::new();
        m.write(&mut t);
        let back = Master::read(&t);
        assert_eq!(back.general.len(), 2);
        assert_eq!(back.inputs, vec![[1, 0, 0]]);
        assert_eq!(back.outputs, vec![[2, 0, 0]]);
    }
}
