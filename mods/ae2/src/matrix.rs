//! The assembler matrix (ExtendedAE's `TileAssemblerMatrix*`): its menu (ContainerAssemblerMatrix) and pattern capability.

use crate::access_term::{slot_action, sort_value, take_shifts};
use crate::api::Pos;
use crate::api::hosts::{MatrixRole, MatrixRule, matrix_role, matrix_rule};
use crate::api::menu::{MatrixView, PatternClick, PatternProviderView};
use crate::autocraft::ENC;
use crate::cells::{key_from_string, key_of, key_to_string, sid, with_count};
use crate::util::{Fields, here, nbt_i64, set_nbt_i64};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A formed matrix, as `net` worked it out at the last rebuild.
pub(crate) struct Matrix {
    pub(crate) min: Pos,
    pub(crate) max: Pos,
    /// Every member, sorted.
    pub(crate) members: Vec<Pos>,
    /// Pattern cores and their slots, sorted by position.
    pub(crate) patterns: Vec<(Pos, usize)>,
    /// Craft cores and their threads, sorted by position.
    pub(crate) crafters: Vec<(Pos, usize)>,
    /// The raw count of speed cores (the rule caps it).
    pub(crate) speed_cores: usize,
    pub(crate) rule: &'static dyn MatrixRule,
}

impl Matrix {
    /// AE2 acceleration cards and the pace multiplier the rule gives this many speed cores.
    pub(crate) fn pace(&self) -> (usize, u32) {
        self.rule.pace(self.speed_cores)
    }
}

/// Server to client: the open assembler matrix (core slots, running jobs, show setting).
pub(crate) const NET_MTX: &str = "ae2:mtx";
/// The menu's cancel button (stop every craft core) and its show-in-pattern-access-terminal toggle.
pub(crate) const BTN_CANCEL: i32 = ENC | 80;
pub(crate) const BTN_SHOW: i32 = ENC | 81;
/// A pattern core slot click: `MTX_SLOT + (core << 8 | slot << 2 | click)`, as `access_term::slot_button`.
pub(crate) const MTX_SLOT: i32 = ENC | (1 << 24);

/// The most pattern cores a menu addresses (the longest edge cap, 17, leaves 15³ interior blocks).
pub(crate) const MAX_CORES: usize = 1 << 16;

/// The button of a slot click: `MTX_SLOT + (core << 8 | slot << 2 | click)`.
pub(crate) fn slot_button(core: usize, slot: usize, click: PatternClick) -> i32 {
    debug_assert!(core < MAX_CORES && slot < 64);
    MTX_SLOT + (((core as i32) << 8) | ((slot as i32) << 2) | click as i32)
}

/// `slot_button` back; None outside the slot range.
pub(crate) fn button_slot(id: i32) -> Option<(usize, usize, PatternClick)> {
    let n = id.checked_sub(MTX_SLOT).filter(|n| (0..(MAX_CORES as i32) << 8).contains(n))?;
    let click = [PatternClick::Pickup, PatternClick::Split, PatternClick::Shift, PatternClick::Duplicate][(n & 3) as usize];
    Some(((n >> 8) as usize, ((n >> 2) & 63) as usize, click))
}

/// Crafting-type pattern items (IMolecularAssemblerSupportedPattern): not processing, not a processing extension.
pub(crate) fn assembler_pattern(item: &str) -> bool {
    match item {
        "ae2:crafting_pattern" | "ae2:smithing_table_pattern" | "ae2:stonecutting_pattern" => true,
        "ae2:processing_pattern" => false,
        _ => crate::api::hosts::pattern_item(item) == Some(false),
    }
}

// ---- Container and capability

/// The slots of a matrix block's container (`Mod::container_of`): a pattern core's patterns, none for the rest.
pub(crate) fn container_of(block: &str) -> Option<ModContainer> {
    let slots = match matrix_role(block)?.0 {
        MatrixRole::Pattern { slots } => slots,
        _ => 0,
    };
    Some(ModContainer {
        slots,
        faces: std::array::from_fn(|_| Vec::new()),
        inputs: Vec::new(),
        outputs: Vec::new(),
        insert_rules: Vec::new(),
        // The engine drops a menu whose slot count differs, so only the slotless members open it.
        menu: matrix_rule(block).map(|r| r.menu().to_owned()),
    })
}

/// The pattern core and slot behind the capability's `index`: every core's slots, in the cores' order.
fn slot_at(patterns: &[(Pos, usize)], mut index: usize) -> Option<(Pos, usize)> {
    for &(core, slots) in patterns {
        if index < slots {
            return Some((core, index));
        }
        index -= slots;
    }
    None
}

/// How many of `amount` of `item` a core slot takes: one pattern an assembler runs, into an empty slot.
fn insertable(item: &str, filled: bool, amount: u32) -> u32 {
    u32::from(amount > 0 && !filled && assembler_pattern(item))
}

/// getPatternInv: insert-only over the pattern cores of the matrix `pos` is in at each call, none while unformed.
struct PatternItems {
    level: LevelRef,
    dim: &'static str,
    pos: Pos,
}

impl PatternItems {
    fn core(&self, host: &dyn Host, index: usize) -> Option<(BlockEntityRef, u32)> {
        let matrix = crate::net::matrix_of(self.dim, self.pos)?;
        let (core, slot) = slot_at(&matrix.patterns, index)?;
        Some((host.block_entity(self.level, core)?, slot as u32))
    }

    fn held(&self, host: &dyn Host, index: usize) -> Option<ItemStack> {
        let (be, slot) = self.core(host, index)?;
        be.item_slot(host, slot).ok().flatten()
    }
}

impl ResourceHandler<ItemResource> for PatternItems {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        crate::net::matrix_of(self.dim, self.pos).map_or(0, |m| m.patterns.iter().map(|(_, slots)| slots).sum())
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.held(&*host, index).map(|s| ItemResource::of(&s))
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.held(&*host, index).map_or(0, |s| s.count())
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&ItemResource>) -> u32 {
        let takes = resource.is_none_or(|r| assembler_pattern(sid(r.as_stack())));
        u32::from(takes && self.core(&*host, index).is_some())
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        self.capacity(host, index, Some(resource)) > 0
    }
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some((be, slot)) = self.core(&*host, index) else { return Ok(0) };
        let filled = !matches!(be.item_slot(&*host, slot), Ok(None));
        let n = insertable(sid(resource.as_stack()), filled, amount);
        let Some(stack) = (n > 0).then(|| resource.to_stack(n)).flatten() else { return Ok(0) };
        if be.set_item_slot(host, tx, slot, Some(stack)).is_ok() { Ok(n) } else { Ok(0) }
    }
    fn extract_at(&self, _host: &mut dyn ServerHost, _tx: &TransactionContext, _index: usize, _resource: &ItemResource, _amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(0)
    }
}

/// The insert-only item capability on every side of a matrix block.
pub(crate) fn items(host: &mut dyn ServerHost, at: BlockSide) -> Option<Box<dyn ResourceHandler<ItemResource>>> {
    Some(Box::new(PatternItems { level: at.level, dim: host.dimension(), pos: at.pos }))
}

// ---- Server menu

/// The most bytes of a streamed view (a clientbound payload holds 1 MiB); whole cores past it are left out.
const VIEW_LIMIT: usize = 1_000_000;

#[derive(Default)]
struct Server {
    /// The pattern cores each viewer was last sent, in order.
    sent: HashMap<u128, Vec<Pos>>,
    /// Shift-clicks waiting for the player's tick: (player, dimension, (menu block, core, slot)).
    shifts: Vec<(u128, &'static str, (Pos, Pos, usize))>,
}

static SERVER: Mutex<Option<Server>> = Mutex::new(None);

fn with_server<R>(f: impl FnOnce(&mut Server) -> R) -> R {
    let mut g = SERVER.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Server::default))
}

pub(crate) fn forget_all() {
    *SERVER.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The formed matrix of the block at `pos`, on a powered network (isFormed and isActive).
fn active(dim: &'static str, pos: Pos) -> Option<Arc<Matrix>> {
    crate::net::matrix_of(dim, pos).filter(|_| crate::net::device_state(dim, pos).1)
}

fn has_slot(patterns: &[(Pos, usize)], core: Pos, slot: usize) -> bool {
    patterns.iter().any(|&(p, slots)| p == core && slot < slots)
}

/// The core a click on `index` reaches: the one the viewer was sent there, if their matrix has that slot of it.
fn target(sent: &[Pos], patterns: &[(Pos, usize)], index: usize, slot: usize) -> Option<Pos> {
    sent.get(index).copied().filter(|&core| has_slot(patterns, core, slot))
}

fn hidden(nbt: &Compound) -> bool {
    nbt_i64(nbt, "pat_hide") != 0
}

/// pattern_mode: every core takes the opposite of what the menu shows (the first core's setting).
fn toggle_shown(cores: &mut [Compound]) {
    let hide = cores.first().is_some_and(|n| !hidden(n));
    for nbt in cores {
        set_nbt_i64(nbt, "pat_hide", i64::from(hide));
    }
}

/// A pattern core as streamed: where it is, its block and its slots' keys.
struct Core {
    pos: Pos,
    block: String,
    slots: Vec<Option<String>>,
}

/// `#run <busy threads>`, `#show <0|1>`, then each core's `@x y z block` and a line a slot (a key, or `-`).
fn stream(running: usize, shown: bool, cores: impl Iterator<Item = Core>) -> (String, Vec<Pos>) {
    let mut out = format!("#run {running}\n#show {}\n", u8::from(shown));
    let mut sent = Vec::new();
    for core in cores {
        let [x, y, z] = core.pos;
        let mut lines = format!("@{x} {y} {z} {}\n", core.block);
        for key in &core.slots {
            lines.push_str(key.as_deref().unwrap_or("-"));
            lines.push('\n');
        }
        if out.len() + lines.len() > VIEW_LIMIT {
            break;
        }
        out.push_str(&lines);
        sent.push(core.pos);
    }
    (out, sent)
}

/// The text streamed on `NET_MTX` to a player with the matrix open at `pos`; `#off` without an active matrix.
pub(crate) fn view(host: &mut dyn ServerHost, level: LevelRef, dim: &'static str, player: u128, pos: Pos) -> String {
    let Some(matrix) = active(dim, pos) else {
        with_server(|s| s.sent.remove(&player));
        return "#off".to_owned();
    };
    let host = &*host;
    let running = crate::autocraft::matrix_running(dim, &positions(&matrix.crafters));
    let shown = matrix.patterns.first().is_some_and(|&(core, _)| !crate::bus::nbt_at(host, level, core).is_some_and(|n| hidden(&n)));
    let cores = matrix.patterns.iter().map(|&(core, slots)| Core {
        pos: core,
        block: crate::net::block_id(host, level, core),
        slots: (0..slots).map(|i| crate::bus::item_slot(host, level, core, i).map(|st| key_to_string(&key_of(host, &st)))).collect(),
    });
    let (text, sent) = stream(running, shown, cores);
    with_server(|s| s.sent.insert(player, sent));
    text
}

fn positions(cores: &[(Pos, usize)]) -> Vec<Pos> {
    cores.iter().map(|&(p, _)| p).collect()
}

/// A button on the open matrix menu (the caller checked the player's menu and the rate).
pub(crate) fn button(host: &mut dyn ServerHost, player: u128, pos: Pos, id: i32, _fields: &mut Fields, carried: &mut Option<ItemStack>) {
    let dim = host.dimension();
    let (Some(level), Some(matrix)) = (here(&*host), active(dim, pos)) else { return };
    if id == BTN_CANCEL {
        crate::autocraft::matrix_cancel(host, dim, pos, &positions(&matrix.crafters));
        return;
    }
    if id == BTN_SHOW {
        let cores = positions(&matrix.patterns);
        let mut nbts: Vec<Compound> = cores.iter().map(|&p| crate::bus::nbt_at(&*host, level, p).unwrap_or_default()).collect();
        toggle_shown(&mut nbts);
        for (p, nbt) in cores.into_iter().zip(nbts) {
            crate::bus::set_nbt_at(host, level, p, nbt);
        }
        return;
    }
    let Some((index, slot, click)) = button_slot(id) else { return };
    let Some(core) = with_server(|s| s.sent.get(&player).and_then(|sent| target(sent, &matrix.patterns, index, slot))) else { return };
    if click == PatternClick::Shift {
        with_server(|s| {
            if s.shifts.len() < 256 {
                s.shifts.push((player, dim, (pos, core, slot)));
            }
        });
        return;
    }
    let held = crate::bus::item_slot(&*host, level, core, slot);
    let creative = host.player(player).and_then(|p| p.is_creative(&*host)).unwrap_or(false);
    let cursor = carried.as_ref().map(|c| (c.clone(), c.count()));
    let pattern = carried.as_ref().is_some_and(|c| assembler_pattern(sid(c)));
    let Some((into, back)) = slot_action(click, held, cursor, pattern, creative) else { return };
    let into = into.and_then(|s| with_count(&s, 1));
    let back = back.and_then(|(s, n)| with_count(&s, n));
    if click == PatternClick::Duplicate || crate::bus::set_item_slot(host, level, core, slot, into) {
        *carried = back;
    }
}

/// The player's tick: their shift-clicks on core slots, each pattern into the inventory if it fits there.
pub(crate) fn player_tick(host: &mut dyn ServerHost, player: u128) {
    let dim = host.dimension();
    let mine = with_server(|s| take_shifts(&mut s.shifts, player, dim));
    if mine.is_empty() {
        return;
    }
    let Some(level) = here(&*host) else { return };
    for (menu, core, slot) in mine {
        if !active(dim, menu).is_some_and(|m| has_slot(&m.patterns, core, slot)) {
            continue;
        }
        let Some(stack) = crate::bus::item_slot(&*host, level, core, slot) else { continue };
        if crate::storage::inventory_room(host, player, &stack) < stack.count() || !crate::bus::set_item_slot(host, level, core, slot, None) {
            continue;
        }
        if crate::storage::add_to_inventory(host, player, &stack) > 0 {
            crate::bus::set_item_slot(host, level, core, slot, Some(stack));
        }
    }
}

/// The first core slot, in the cores' order, that `filled` says is empty.
fn first_empty(patterns: &[(Pos, usize)], filled: impl Fn(Pos, usize) -> bool) -> Option<(Pos, usize)> {
    patterns.iter().flat_map(|&(core, slots)| (0..slots).map(move |slot| (core, slot))).find(|&(core, slot)| !filled(core, slot))
}

/// transferStackToMenu: a shift-clicked pattern into the first empty core slot; false leaves the click to the game.
pub(crate) fn quick_move(host: &mut dyn ServerHost, pos: Pos, source: &mut Option<ItemStack>) -> bool {
    let Some(stack) = source.clone().filter(|s| assembler_pattern(sid(s))) else { return false };
    let dim = host.dimension();
    let (Some(level), Some(matrix)) = (here(&*host), active(dim, pos)) else { return false };
    let Some((core, slot)) = first_empty(&matrix.patterns, |core, slot| crate::bus::item_slot(&*host, level, core, slot).is_some()) else { return false };
    // The engine runs this hook in the click's transaction, so a refused move rolls this write back.
    if !crate::bus::set_item_slot(host, level, core, slot, with_count(&stack, 1)) {
        return false;
    }
    *source = with_count(&stack, stack.count() - 1);
    true
}

// ---- Client

static CLIENT: Mutex<Option<MatrixView>> = Mutex::new(None);

fn core_line(line: &str) -> Option<PatternProviderView> {
    let mut words = line.split(' ');
    let mut pos = [0; 3];
    for c in &mut pos {
        *c = words.next()?.parse().ok()?;
    }
    let group = words.next()?.to_owned();
    Some(PatternProviderView { group, machines: Vec::new(), sort: sort_value(pos), pos, side: None, slots: Vec::new() })
}

/// `stream` back; None for `#off`.
fn parse(text: &str) -> Option<MatrixView> {
    let mut view = MatrixView { cores: Vec::new(), running: 0, shown: false };
    for line in text.lines() {
        if line == "#off" {
            return None;
        } else if let Some(n) = line.strip_prefix("#run ") {
            view.running = n.parse().ok()?;
        } else if let Some(v) = line.strip_prefix("#show ") {
            view.shown = v == "1";
        } else if let Some(rest) = line.strip_prefix('@') {
            view.cores.push(core_line(rest)?);
        } else {
            view.cores.last_mut()?.slots.push(if line == "-" { None } else { key_from_string(line) });
        }
    }
    Some(view)
}

/// The server's `NET_MTX` (see `view`).
pub(crate) fn from_server(text: &str) {
    *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = parse(text);
}

/// The matrix as the server last streamed it; None before any, and while it is off.
pub(crate) fn client_view() -> Option<MatrixView> {
    CLIENT.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub(crate) fn client_forget() {
    *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::AeKey;

    #[test]
    fn assembler_patterns_are_the_crafting_types() {
        for item in ["ae2:crafting_pattern", "ae2:smithing_table_pattern", "ae2:stonecutting_pattern"] {
            assert!(assembler_pattern(item), "{item}");
        }
        for item in ["ae2:processing_pattern", "minecraft:stick", "unreg:pattern"] {
            assert!(!assembler_pattern(item), "{item}");
        }
    }

    #[test]
    fn button_ids_are_apart() {
        assert_ne!(BTN_CANCEL, BTN_SHOW);
        let priority = crate::autocraft::PP_PRIORITY..crate::autocraft::PP_PRIORITY + 8;
        assert!(!priority.contains(&BTN_CANCEL) && !priority.contains(&BTN_SHOW));
        assert!(MTX_SLOT > crate::autocraft::PAT_SLOT + (1 << 18));
    }

    #[test]
    fn slot_buttons_round_trip() {
        for (core, slot, click) in [(0, 0, PatternClick::Pickup), (124, 35, PatternClick::Duplicate), (3374, 63, PatternClick::Shift)] {
            assert_eq!(button_slot(slot_button(core, slot, click)), Some((core, slot, click)));
        }
        assert_eq!(button_slot(BTN_CANCEL), None);
        assert_eq!(button_slot(crate::autocraft::PAT_SLOT), None);
        assert!(slot_button(MAX_CORES - 1, 63, PatternClick::Duplicate) < ENC + (1 << 25));
    }

    const A: Pos = [1, 65, 1];
    const B: Pos = [2, 65, 1];

    #[test]
    fn the_capability_runs_over_the_cores_in_order_and_takes_one_assembler_pattern_an_empty_slot() {
        let cores = [(A, 36), (B, 36)];
        assert_eq!(slot_at(&cores, 0), Some((A, 0)));
        assert_eq!(slot_at(&cores, 35), Some((A, 35)));
        assert_eq!(slot_at(&cores, 36), Some((B, 0)));
        assert_eq!(slot_at(&cores, 72), None);
        assert_eq!(slot_at(&[], 0), None);
        assert_eq!(insertable("ae2:crafting_pattern", false, 3), 1);
        assert_eq!(insertable("ae2:processing_pattern", false, 1), 0);
        assert_eq!(insertable("minecraft:stick", false, 1), 0);
        assert_eq!(insertable("ae2:crafting_pattern", true, 1), 0);
        assert_eq!(insertable("ae2:crafting_pattern", false, 0), 0);
    }

    #[test]
    fn nothing_registered_means_no_matrix_container_or_menu() {
        assert!(active("eae3c:unformed", A).is_none());
        assert!(container_of("ae2:crafting_unit").is_none());
        assert!(container_of("ae2:pattern_provider").is_none());
    }

    #[test]
    fn two_cores_stream_and_come_back() {
        let pattern = AeKey::item("ae2:crafting_pattern", "0a00", 0, 0);
        let core = |pos, first: Option<String>| {
            let mut slots = vec![None; 36];
            slots[0] = first;
            Core { pos, block: "extendedae:assembler_matrix_pattern".to_owned(), slots }
        };
        let (text, sent) = stream(3, true, [core(A, Some(key_to_string(&pattern))), core(B, None)].into_iter());
        let empty = "-\n".repeat(35);
        assert_eq!(
            text,
            format!(
                "#run 3\n#show 1\n@1 65 1 extendedae:assembler_matrix_pattern\n{}\n{empty}@2 65 1 extendedae:assembler_matrix_pattern\n-\n{empty}",
                key_to_string(&pattern)
            )
        );
        assert_eq!(sent, [A, B]);
        let view = parse(&text).unwrap();
        assert_eq!((view.running, view.shown, view.cores.len()), (3, true, 2));
        let first = &view.cores[0];
        assert_eq!((first.group.as_str(), first.pos, first.sort, first.side), ("extendedae:assembler_matrix_pattern", A, sort_value(A), None));
        assert_eq!(first.slots.len(), 36);
        assert_eq!(first.slots[0], Some(pattern));
        assert!(view.cores[1].slots.iter().all(Option::is_none));
    }

    #[test]
    fn a_view_past_the_payload_limit_drops_whole_cores() {
        let big = |pos| Core { pos, block: "t:pattern".to_owned(), slots: vec![Some("x".repeat(VIEW_LIMIT / 2))] };
        let (text, sent) = stream(0, false, [big(A), big(B)].into_iter());
        assert_eq!(sent, [A]);
        assert!(text.len() <= VIEW_LIMIT);
    }

    #[test]
    fn show_flips_every_core_to_what_the_first_one_does_not_show() {
        let mut cores = [Compound::new(), Compound::new()];
        toggle_shown(&mut cores);
        assert!(cores.iter().all(hidden));
        toggle_shown(&mut cores);
        assert!(!cores.iter().any(hidden));
        set_nbt_i64(&mut cores[1], "pat_hide", 1);
        toggle_shown(&mut cores);
        assert!(cores.iter().all(hidden), "a mixed pair follows the first core");
    }

    #[test]
    fn a_click_from_a_viewer_of_another_matrix_is_ignored() {
        let here = [(A, 36)];
        let other = [(B, 36)];
        assert_eq!(target(&[A], &here, 0, 35), Some(A));
        assert_eq!(target(&[A], &other, 0, 0), None);
        assert_eq!(target(&[A], &here, 1, 0), None);
        assert_eq!(target(&[A], &here, 0, 36), None);
    }

    #[test]
    fn a_shift_clicked_pattern_goes_to_the_first_empty_slot() {
        let cores = [(A, 2), (B, 2)];
        assert_eq!(first_empty(&cores, |_, _| false), Some((A, 0)));
        assert_eq!(first_empty(&cores, |core, _| core == A), Some((B, 0)));
        assert_eq!(first_empty(&cores, |_, _| true), None);
    }

    #[test]
    fn a_queued_shift_click_never_crosses_dimensions() {
        let mut s = Server::default();
        s.shifts.push((1, "minecraft:overworld", (A, B, 0)));
        s.shifts.push((1, "minecraft:the_nether", (A, B, 1)));
        s.shifts.push((2, "minecraft:overworld", (A, B, 2)));
        assert_eq!(take_shifts(&mut s.shifts, 1, "minecraft:the_nether"), [(A, B, 1)]);
        assert_eq!(take_shifts(&mut s.shifts, 1, "minecraft:overworld"), []);
        assert_eq!(take_shifts(&mut s.shifts, 2, "minecraft:overworld"), [(A, B, 2)]);
        assert!(s.shifts.is_empty());
    }

    /// The one test that touches the client's view.
    #[test]
    fn the_client_keeps_the_last_view_until_off_or_forgotten() {
        client_forget();
        assert!(client_view().is_none());
        from_server("#run 1\n#show 0\n");
        assert_eq!(client_view().map(|v| (v.running, v.shown)), Some((1, false)));
        from_server("#off");
        assert!(client_view().is_none());
        from_server("#run 0\n#show 1\n");
        client_forget();
        assert!(client_view().is_none());
    }
}
