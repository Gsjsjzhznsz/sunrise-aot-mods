//! Idle block entities sleep (perf budget): a block whose tick would change nothing sets its `sleep` block-state
//! property, and the type's ticker selector (`BlockEntityTypeBuilder::ticker_when`) gives `sleep=true` states no
//! server ticker, so the engine does not call us at all for them.
//!
//! What can end the idle wakes the block (`sleep=false`) before its next tick could have seen it:
//! - its saved data or slots change (`BlockEntity.setChanged`: `merge_data`, `replace_data`, menus, hoppers, our own
//!   writes): `contents_changed`;
//! - a neighbour changes (redstone, a block placed or broken beside it): `neighbor_changed`, for blocks that read
//!   their neighbours;
//! - one of its own properties is set through `util::set_prop`;
//! - a screen button, a window opened (the chest's lid), explicit calls at those places;
//! - a load (the menu's data slots are not saved, nor are the in-memory records some ticks keep): `block_entity_on_load`
//!   queues a wake that the next server tick applies.
//!
//! The property is written with no neighbour, shape or client update (`flags`): nothing else sees the change, and
//! the models ignore it (every blockstate variant maps both values to the same model). The block entity stays
//! (`set_block_property` preserves it).

use super::util::*;
use mod_api::*;
use std::cell::Cell;
use std::sync::Mutex;

/// The block-state property (boolean, default `false`: an old world's blocks wake as they always ticked).
pub(crate) const PROP: &str = "sleep";

/// No neighbour updates, no client update, no shape updates, no `on_place`: only the state changes.
fn flags() -> BlockUpdateFlags {
    BlockUpdateFlags::KNOWN_SHAPE | BlockUpdateFlags::SKIP_ON_PLACE
}

/// Wakes that could not be written at once (a load, a refused write): applied by `server_tick`.
static QUEUE: Mutex<Vec<(LevelRef, [i32; 3])>> = Mutex::new(Vec::new());

thread_local! {
    /// Set while `doze` writes the property: a `contents_changed` the write itself might raise must not wake it.
    static DOZING: Cell<bool> = const { Cell::new(false) };
}

/// The ticker selector of a sleeping type: no server ticker for `sleep=true`; every client ticker stays.
pub(crate) fn ticks(meta: &dyn BlockMetadata, state: BlockState, side: LogicalSide) -> bool {
    side == LogicalSide::Client || !matches!(meta.property(state, PROP), Ok(Some("true")))
}

/// Whether a block state's text (`ns:block[a=b,sleep=true]`) says it sleeps; no allocation.
fn says_asleep(text: &str) -> bool {
    text.split_once('[').is_some_and(|(_, inner)| inner.trim_end_matches(']').split(',').any(|kv| kv == "sleep=true"))
}

/// Whether `state` sleeps (its text is cached per state).
pub(crate) fn sleeping(host: &dyn Host, state: BlockState) -> bool {
    state_text(host, state).is_some_and(|t| says_asleep(&t))
}

/// From a tick that found nothing to do: stop ticking until something wakes the block.
pub(crate) fn doze(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3]) {
    DOZING.with(|d| d.set(true));
    let _ = level.set_block_property(host, at, PROP, "true", flags());
    DOZING.with(|d| d.set(false));
}

/// Wake the block at `at` if it sleeps; a write that cannot be made now is made by the next server tick.
pub(crate) fn wake(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3]) {
    if level.block_property(&*host, at, PROP) != Some("true") {
        return;
    }
    if !matches!(level.set_block_property(host, at, PROP, "false", flags()), Ok(true)) {
        QUEUE.lock().unwrap_or_else(|e| e.into_inner()).push((level, at));
    }
}

/// `BlockPart::contents_changed` of a sleeping type: its own data changed (not a watched block's).
pub(crate) fn contents_changed(host: &mut dyn ServerHost, event: &ContentsChangedEvent) {
    if event.observer.is_some() || DOZING.with(Cell::get) || !sleeping(&*host, event.state) {
        return;
    }
    wake(host, event.level, [event.pos.x, event.pos.y, event.pos.z]);
}

/// `BlockPart::neighbor_changed` of a sleeping type that reads its neighbours (signal, capabilities).
pub(crate) fn neighbor_changed(level: &mut dyn LevelWriteHost, event: &NeighborChangedEvent) {
    if !level.state_string(event.state).is_some_and(|t| says_asleep(&t)) {
        return;
    }
    let _ = level.set_block_property([event.pos.x, event.pos.y, event.pos.z], PROP, "false", flags());
}

/// `BlockEntityPart::block_entity_on_load` of a sleeping type: a block saved asleep ticks once after the load (its
/// menu data and the tick's in-memory notes are rebuilt), then sleeps again if it is still idle.
pub(crate) fn on_load(event: &mut BlockEntityOnLoadEvent<'_>) {
    let BlockEntitySideScope::Server(scope) = &mut event.subject else { return };
    let Some((level, at, state)) = scope.with_view(|v| (v.level(), v.position(), v.state())) else { return };
    if sleeping(&*scope.host(), state) {
        QUEUE.lock().unwrap_or_else(|e| e.into_inner()).push((level, at));
    }
}

/// Every server tick (before the levels tick): the queued wakes.
pub(crate) fn server_tick(host: &mut dyn ServerHost) {
    let queued = std::mem::take(&mut *QUEUE.lock().unwrap_or_else(|e| e.into_inner()));
    for (level, at) in queued {
        if level.block_property(&*host, at, PROP) == Some("true") {
            let _ = level.set_block_property(host, at, PROP, "false", flags());
        }
    }
}
