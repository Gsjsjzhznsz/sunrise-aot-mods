//! Game-side glue for Gateways to Eternity: the open gateways, the world reads the
//! state machine needs, and the effects it asks for.
//!
//! [`crate::runtime`] is the pure truth (the wave state machine, the carried table,
//! the spawn placement); this module is the only place that reads the game and
//! writes it back. The retired `.hnmod` kept the same split (`support.rs` plus one
//! per-hook helper); the migration's mapping is in `notes.md` under
//! `## Migration to the SDK format`.
//!
//! Upstream keeps each gateway in a `NormalGatewayEntity` that ticks itself. An SDK
//! mod cannot give a content entity type a tick body, so an open gateway is a record
//! here ([`Live`]), driven once per level tick from `level_tick_post` and started by
//! the pearl's item Part (`use_on`) or by `/gateways open`. The record is memory
//! only: a world reload closes every gateway (a recorded gap in `notes.md`).

use std::sync::{Mutex, MutexGuard, PoisonError};

use mod_api::{
    Command, CommandArgument, CommandArgumentValue, Compound, Flow, Host, HostSide,
    HostTransaction, Identifier, InteractionResult, ItemPart, ItemPlace, ItemResource, ItemStack,
    LevelRef, LevelTickPostEvent, PermissionLevel, Registrar, RemovalReason, RunModCommandEvent,
    ServerHost, Tag, Text, UseOnEvent, WorldEpoch, WorldLifecycleEvent, WorldPhase,
};

use crate::runtime::{self, Effect, GATEWAY_KEY, Gate, Probe, Rng, TickView, XorShift};

/// The pearl item (`GatewayObjects.GATE_PEARL`); the Part is attached to it alone.
pub const PEARL: &str = "gateways:gate_pearl";

/// The component the pearl's recipe writes, and the key inside it that names the
/// gateway (upstream's `gateways:gateway` data component).
pub const CUSTOM_DATA: &str = "minecraft:custom_data";

/// The key a wave mob's name is written under, as `/summon` takes it.
pub const CUSTOM_NAME: &str = "CustomName";

/// A dropped reward waits this long before it may be picked up (`Wave`'s rewards are
/// ordinary item entities; upstream leaves the default 10-tick pickup delay).
pub const PICKUP_DELAY: u32 = 10;

/// `/gateways open <x> <y> <z> <type>` — upstream's `/open_gateway <pos> <type>`
/// (`command/GatewayCommand.java`) at its `GAMEMASTERS` level. The gateway is a resource
/// location (`id`): Brigadier's `word` rejects the `:` of a namespaced id, so a `word` here
/// refused every id at the dispatcher and the command could never open anything.
pub const OPEN_USAGE: &str = "gateways open <x:number> <y:number> <z:number> <gateway:id>";

/// `/gateways list`.
pub const LIST_USAGE: &str = "gateways list";

/// What a `/gateways` line asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sub {
    /// `/gateways list`
    List,
    /// `/gateways open <x> <y> <z> <gateway>`
    Open,
}

/// The line an unrecognised subcommand answers with (`GatewayCommand`'s usage).
pub const USAGE_LINE: &str = "Usage: /gateways open <x> <y> <z> <type> | /gateways list";

/// The line a command below the usages' level answers with.
pub const PERMISSION_LINE: &str = "You do not have permission to open a Gateway";

/// The line for a dimension this server has not loaded (the 0.1.0 read the game's
/// current dimension and could not meet this case).
pub const NO_LEVEL_LINE: &str = "This Gateway cannot open in that dimension";

/// Why a pearl or `/gateways open` did not open a gateway.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// Another gateway already occupies the box (`GatePearlItem.useOn`'s spacing
    /// check).
    Spacing,
    /// The gateway's box does not fit (`error.gateways.no_space`).
    NoSpace,
}

// ---------------------------------------------------------------------------
// The open gateways
// ---------------------------------------------------------------------------

/// An open gateway and the randomness its spawn placement draws from.
struct Live {
    /// The open of the world this gateway belongs to (`LevelRef::epoch`). A gate's tracked
    /// mobs are raw entity ids, and an id is only meaningful inside the world it was read
    /// from: after a save switch in the same process the same number names another world's
    /// entity, so a gate never outlives (or leaks into) the world it was opened in.
    world: WorldEpoch,
    gate: Gate,
    rng: XorShift,
}

/// The gateways open in this process. `Hooks` is `Send + Sync` and the record is
/// process-wide, so the list is a `Mutex`: a `RefCell` would not compile. A poisoned
/// lock is recovered rather than re-raised — the world has already seen the panic
/// that poisoned it, and aborting the game's tick is worse than carrying on with
/// the records that are still there.
fn live() -> MutexGuard<'static, Vec<Live>> {
    static LIVE: Mutex<Vec<Live>> = Mutex::new(Vec::new());
    LIVE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The open gateways a tick of `world`'s `dimension` may act on: the world's epoch first,
/// then the dimension name. A gate of another world is never selected, however its
/// dimension is called.
fn open_in<'a>(
    live: &'a [Live],
    world: WorldEpoch,
    dimension: &'a str,
) -> impl Iterator<Item = &'a Live> + 'a {
    live.iter()
        .filter(move |open| open.world == world && open.gate.dimension() == dimension)
}

/// Drop every open gateway and answer how many went: the world closed, so no handle it
/// handed out may be resolved in the next world's epoch.
fn close_all(live: &mut Vec<Live>) -> usize {
    let dropped = live.len();
    live.clear();
    dropped
}

/// A world closed (or failed to open): forget every gateway. Nothing persists, so this is
/// also the end of the slice's memory-only record, and the next open starts from zero.
pub fn world_lifecycle(_host: &mut dyn ServerHost, event: &mut WorldLifecycleEvent<'_>) {
    match event.phase {
        WorldPhase::WorldCloseFinal
        | WorldPhase::WorldCloseFailed
        | WorldPhase::WorldOpenFailed => {
            let _ = close_all(&mut live());
        }
        // `WorldPhase` is non-exhaustive: a phase this pin adds later needs no handling here.
        _ => {}
    }
}

/// The level as the spawn placement sees it: collision shapes and the world's
/// lowest `y`.
struct LevelProbe<'a> {
    host: &'a dyn Host,
    level: LevelRef,
}

impl Probe for LevelProbe<'_> {
    fn empty(&self, pos: [i32; 3]) -> bool {
        let (x, y, z) = (f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2]));
        // A read that fails (a stale level, a column this side does not hold) counts
        // as blocked, so a spawn is refused rather than placed inside a wall.
        !self
            .level
            .has_collisions(self.host, [x, y, z, x + 1.0, y + 1.0, z + 1.0])
            .unwrap_or(true)
    }

    fn min_y(&self) -> i32 {
        self.level.height(self.host).map_or(-64, |(min, _)| min)
    }
}

// ---------------------------------------------------------------------------
// The item Part: a gate pearl opens its gateway on the clicked block
// ---------------------------------------------------------------------------

/// The pearl's Part (`GatePearlItem`): attached to `gateways:gate_pearl` alone, so no
/// hook has to test the item id.
pub struct Pearl;

#[mod_api::horizon_part]
impl ItemPart for Pearl {
    /// `ItemStack.useOn` → `GatePearlItem.useOn`: once the clicked block let the click
    /// through, open the gateway the pearl names.
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        pearl_use_on(host, event)
    }
}

/// A bound pearl names its gateway; an unbound one is the errored pearl upstream
/// refuses (`text.gateways.errored_gate_pearl`).
fn gateway_of(stack: &ItemStack) -> Option<String> {
    let Some(Tag::Compound(custom)) = stack
        .components()
        .and_then(|data| tag(data.as_nbt(), CUSTOM_DATA))
    else {
        return None;
    };
    match tag(custom, GATEWAY_KEY) {
        Some(Tag::String(id)) => Some(id.to_string_lossy()),
        _ => None,
    }
}

fn pearl_use_on(host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
    let Some(id) = gateway_of(event.stack) else {
        return Some(InteractionResult::Fail);
    };
    let HostSide::Server(host) = host else {
        // Upstream answers SUCCESS on the client for a bound pearl; only the server
        // decides whether the gateway opens.
        return Some(InteractionResult::Success);
    };
    let player = host.player(event.player)?;
    let level = player.level(&*host)?;
    let dimension = level.dimension().id(&*host)?;
    let Some(def) = runtime::gateway(&id) else {
        say(host, event.player, format!("Unknown Gateway: {id}"));
        return Some(InteractionResult::Fail);
    };
    // `GatePearlItem.useOn` places the entity on the clicked block's collision shape,
    // then lifts it while the box collides.
    let top = block_top(&*host, level, event.pos);
    let placed = {
        let probe = LevelProbe {
            host: &*host,
            level,
        };
        runtime::placement(event.pos, top, def.size, &probe)
    };
    let Some(at) = placed else {
        say(host, event.player, open_error_line(OpenError::NoSpace));
        return Some(InteractionResult::Fail);
    };
    match open_at(&*host, level, &dimension, at, def, event.player) {
        Ok(()) => {
            consume(host, event);
            Some(InteractionResult::Success)
        }
        // Upstream's spacing answer is FAIL: nothing opens, nothing is spent.
        Err(error) => {
            if error == OpenError::NoSpace {
                say(host, event.player, open_error_line(error));
            }
            Some(InteractionResult::Fail)
        }
    }
}

/// Take one pearl from the clicking hand (`stack.shrink(1)`, unless the player is
/// creative — `ItemPlace::extract` gives without losing any for a creative player).
fn consume(host: &mut dyn ServerHost, event: &UseOnEvent<'_>) {
    let place = ItemPlace::PlayerHand {
        player: event.player,
        hand: event.hand,
    };
    let resource = ItemResource::of(event.stack);
    let _ = host.transaction(|host, tx| {
        place.extract(host, tx, &resource, 1);
        Ok::<(), ()>(())
    });
}

/// The height of the clicked block's collision shapes above its own `y`.
fn block_top(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> f64 {
    let (x, y, z) = (f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2]));
    let floor = f64::from(pos[1]);
    level
        .collision_boxes(host, [x, y, z, x + 1.0, y + 1.0, z + 1.0])
        .unwrap_or_default()
        .iter()
        .map(|box_| box_[4])
        .fold(floor, f64::max)
        - floor
}

/// Open the gateway `def` at `pos` (its feet) for `summoner`.
fn open_at(
    host: &dyn Host,
    level: LevelRef,
    dimension: &str,
    pos: [f64; 3],
    def: runtime::Gateway,
    summoner: u128,
) -> Result<(), OpenError> {
    {
        let guard = live();
        let clashes = open_in(&guard, level.epoch(), dimension).any(|open| {
            runtime::overlaps(
                pos,
                def.size,
                open.gate.pos(),
                open.gate.def().size,
                def.rules.spacing,
            )
        });
        if clashes {
            return Err(OpenError::Spacing);
        }
    }
    let clear = {
        let probe = LevelProbe { host, level };
        runtime::box_is_clear(&probe, pos, def.size)
    };
    if !clear {
        return Err(OpenError::NoSpace);
    }
    let seed = pos[0].to_bits() ^ (pos[2].to_bits() << 32) ^ summoner as u64;
    live().push(Live {
        world: level.epoch(),
        gate: Gate::new(def, dimension, pos, summoner),
        rng: XorShift::seeded(seed),
    });
    Ok(())
}

// ---------------------------------------------------------------------------
// The level tick: every open gateway in that level
// ---------------------------------------------------------------------------

/// After a level's tick, with the level in place: advance every gateway open in it.
pub fn level_tick(host: HostSide<'_>, event: &mut LevelTickPostEvent) {
    let HostSide::Server(host) = host else {
        return;
    };
    tick_level(host, event.level);
}

fn tick_level(host: &mut dyn ServerHost, level: LevelRef) {
    let Some(dimension) = level.dimension().id(&*host) else {
        return;
    };
    let world = level.epoch();
    let dimension = dimension.as_str();
    let mut guard = live();
    if guard.is_empty() {
        return;
    }
    // Only the gates this world opened: an entity id from another world's epoch is never
    // looked up (it would name an unrelated entity here).
    let selected: Vec<usize> = guard
        .iter()
        .enumerate()
        .filter(|(_, open)| open.world == world && open.gate.dimension() == dimension)
        .map(|(index, _)| index)
        .collect();
    let mut closed = Vec::new();
    for index in selected {
        let gate_pos = guard[index].gate.pos();
        let leash_sq = guard[index].gate.def().rules.leash_range_sq();
        let nearby = level.online_players(host).is_some_and(|players| {
            players.iter().any(|player| {
                player
                    .entity()
                    .position(host)
                    .is_some_and(|pos| distance_sq(pos, gate_pos) <= leash_sq)
            })
        });
        let effects = {
            let distance = |id: u32| {
                host.entity(id)
                    .and_then(|entity| entity.position(host))
                    .map(|pos| distance_sq(pos, gate_pos))
            };
            let view = TickView {
                nearby_player: nearby,
                distance_sq: &distance,
            };
            let probe = LevelProbe {
                host: &*host,
                level,
            };
            let open = &mut guard[index];
            open.gate.tick(&view, &mut open.rng, &probe)
        };
        let mut spawned = Vec::new();
        for effect in effects {
            apply(
                host,
                level,
                dimension,
                &mut guard[index],
                effect,
                &mut spawned,
            );
        }
        if !spawned.is_empty() {
            guard[index].gate.add_spawned(spawned);
        }
        if guard[index].gate.is_finished() {
            closed.push(index);
        }
    }
    for index in closed.into_iter().rev() {
        guard.remove(index);
    }
}

/// Do one effect. `spawned` collects the ids the wave now tracks.
fn apply(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dimension: &str,
    open: &mut Live,
    effect: Effect,
    spawned: &mut Vec<u32>,
) {
    let pos = open.gate.pos();
    let summoner = open.gate.summoner();
    match effect {
        Effect::Spawn {
            kind,
            name,
            pos: at,
        } => match host.summon(dimension, kind, at, name_nbt(name)) {
            Some(id) => spawned.push(id),
            None => {
                if open.gate.spawn_failed() {
                    say(host, summoner, runtime::FailureReason::SpawnFailed.text());
                }
            }
        },
        Effect::Drop { item, count } => {
            let Some(stack) = item_stack(host, item, count) else {
                return;
            };
            // A typed item entity, not `/summon minecraft:item` with an NBT compound: the
            // compound shape the 0.2.0 glue built spawned no item in game (the wave paid
            // nothing in the first in-game run this package ever had).
            let at = drop_position(pos, &mut open.rng);
            let _ = level.spawn_item(host, at[0], at[1], at[2], stack, PICKUP_DELAY);
        }
        Effect::Summon { kind, pos } => {
            host.summon(dimension, kind, pos, Compound::new());
        }
        Effect::Move { id, pos } => {
            if let Some(entity) = host.entity(id) {
                entity.teleport_to(host, pos, None);
            }
        }
        Effect::Failed(reason) => {
            say(host, summoner, reason.text());
            if open.gate.def().rules.remove_on_failure {
                for id in open.gate.tracked().to_vec() {
                    if let Some(entity) = host.entity(id) {
                        entity.remove(host, RemovalReason::Discarded);
                    }
                }
            }
        }
        Effect::Completed => {}
    }
}

fn distance_sq(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    dx * dx + dy * dy + dz * dz
}

/// One line to a player; `tell`'s `bool` is not interesting here.
fn say(host: &mut dyn ServerHost, player: u128, line: impl Into<String>) {
    let Some(target) = host.player(player) else {
        return;
    };
    let _ = target.tell(host, Text::literal(line.into()));
}

/// A command's answer, in the source's feedback (what `/gateways list` prints to the
/// player or the console that ran it).
fn note(host: &mut dyn ServerHost, line: impl Into<String>) {
    let _ = host.commands().feedback(Text::literal(line.into()));
}

// ---------------------------------------------------------------------------
// The commands
// ---------------------------------------------------------------------------

/// `/gateways …` in the server's command tree, at upstream's `GAMEMASTERS` level.
pub fn declare_commands(commands: &mut Vec<Command>) {
    commands.push(Command::op(OPEN_USAGE, 2));
    commands.push(Command::op(LIST_USAGE, 2));
}

/// Run a parsed `/gateways` line, or leave it alone.
pub fn run_command(host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
    let Some(sub) = subcommand(&event.command.literals) else {
        return Flow::Continue;
    };
    if event.source.permission() < PermissionLevel::Gamemasters {
        note(host, PERMISSION_LINE);
        return Flow::Cancel;
    }
    match sub {
        Sub::List => note(host, list_line()),
        Sub::Open => open_command(host, event),
    }
    Flow::Cancel
}

/// `/gateways open <x> <y> <z> <type>` — upstream's `/open_gateway <pos> <type>`.
fn open_command(host: &mut dyn ServerHost, event: &RunModCommandEvent<'_>) {
    let Some((at, id)) = open_arguments(&event.command.arguments) else {
        note(host, USAGE_LINE);
        return;
    };
    let Some(def) = runtime::gateway(&id) else {
        note(host, format!("Unknown Gateway: {id}"));
        return;
    };
    let summoner = match &event.source {
        mod_api::CommandSource::Player { player, .. } => player.uuid(),
        _ => 0,
    };
    let Some(dimension) = event.command.dimension.id(&*host) else {
        note(host, NO_LEVEL_LINE);
        return;
    };
    let Some(level) = host.level(&dimension) else {
        note(host, NO_LEVEL_LINE);
        return;
    };
    if let Err(error) = open_at(&*host, level, &dimension, at, def, summoner) {
        note(host, open_error_line(error));
    }
}

/// The subcommand a parsed literal path names, or `None` for another command.
pub fn subcommand(literals: &[String]) -> Option<Sub> {
    if literals.first().map(String::as_str) != Some("gateways") {
        return None;
    }
    match literals.get(1).map(String::as_str) {
        Some("open") => Some(Sub::Open),
        Some("list") => Some(Sub::List),
        _ => None,
    }
}

/// The position and the gateway id of `/gateways open`'s arguments, or `None` when
/// one is missing or mistyped. The declared kind is `id`, delivered as a resource location;
/// a plain word is accepted too, so a tree that still spells it `word` says the same thing.
pub fn open_arguments(arguments: &[CommandArgument]) -> Option<([f64; 3], String)> {
    let number = |name: &str| match argument(arguments, name) {
        Some(CommandArgumentValue::Number(value)) => Some(*value),
        _ => None,
    };
    let gateway = match argument(arguments, "gateway")? {
        CommandArgumentValue::Id(id) => id.to_string(),
        CommandArgumentValue::String(text) => text.clone(),
        _ => return None,
    };
    Some(([number("x")?, number("y")?, number("z")?], gateway))
}

fn argument<'a>(arguments: &'a [CommandArgument], name: &str) -> Option<&'a CommandArgumentValue> {
    arguments
        .iter()
        .find(|argument| argument.name == name)
        .map(|argument| &argument.value)
}

/// What `/gateways list` prints (`Carried gateways: …`).
pub fn list_line() -> String {
    format!("Carried gateways: {}", runtime::EMERALD_GROVE)
}

/// The summon compound for one wave mob: its name when it has one, else nothing.
pub fn name_nbt(name: Option<&str>) -> Compound {
    let mut nbt = Compound::new();
    if let Some(name) = name {
        nbt.insert(CUSTOM_NAME.into(), Tag::String(name.into()));
    }
    nbt
}

/// Where one dropped reward lands: the gateway's own feet, one and a half blocks up, scattered
/// by up to half a block either way on x and z (`GatewayEntity.dropRewards`).
fn drop_position(pos: [f64; 3], rng: &mut XorShift) -> [f64; 3] {
    [
        pos[0] + (rng.next_f64() - 0.5),
        pos[1] + 1.5,
        pos[2] + (rng.next_f64() - 0.5),
    ]
}

/// The line an [`OpenError`] answers with (`error.gateways.*`).
pub fn open_error_line(error: OpenError) -> &'static str {
    match error {
        OpenError::Spacing => "Another Gateway is too close",
        OpenError::NoSpace => "There's not enough space to open this Gateway",
    }
}

/// One field of a compound. `Compound` is a `BTreeMap<JavaString, Tag>` and
/// `JavaString` is not part of the mod surface, so a lookup by `&str` goes through the
/// UTF-16 keys (what `Tag::get` does).
fn tag<'a>(compound: &'a Compound, key: &str) -> Option<&'a Tag> {
    compound
        .iter()
        .find(|(name, _)| name.to_string_lossy() == key)
        .map(|(_, value)| value)
}

/// The item `id` names as a stack of `count`, or `None` for an id this build does not
/// know or a count outside a stack.
fn item_stack(host: &dyn Host, id: &str, count: u32) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(id).ok()?)?;
    ItemStack::new(key, count)
}

// ---------------------------------------------------------------------------
// Registration
// ---------------------------------------------------------------------------

/// Attach the pearl's Part. The key is bound first: `r.item_part(r.item_key(..), ..)`
/// borrows the registrar twice.
pub fn declare(r: &mut dyn Registrar) {
    let pearl = r.item_key(PEARL);
    r.item_part(pearl, Pearl);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A live record for a world, opened in `dimension` by `summoner` (the fields the tick
    /// selects on; nothing here asks the game).
    fn live_in(world: u64, dimension: &str, summoner: u128) -> Live {
        let def =
            runtime::gateway(runtime::EMERALD_GROVE).expect("the carried gateway is in runtime");
        Live {
            world: WorldEpoch::new(world),
            gate: Gate::new(def, dimension, [0.5, 100.0, 0.5], summoner),
            rng: XorShift::seeded(1),
        }
    }

    /// The review finding: a gate used to be keyed by the dimension name alone, so a raw entity
    /// id recorded before a save switch could be resolved against the new world's epoch and
    /// resume, teleport or discard an unrelated entity. A gate is ticked only in the world it was
    /// opened in, even when the dimension name is the same.
    #[test]
    fn gates_of_another_world_are_never_ticked() {
        let live = vec![
            live_in(1, "minecraft:overworld", 11),
            live_in(2, "minecraft:overworld", 22),
        ];
        let second: Vec<u128> = open_in(&live, WorldEpoch::new(2), "minecraft:overworld")
            .map(|open| open.gate.summoner())
            .collect();
        assert_eq!(second, vec![22], "world 2's tick saw another world's gate");
        let none: Vec<u128> = open_in(&live, WorldEpoch::new(3), "minecraft:overworld")
            .map(|open| open.gate.summoner())
            .collect();
        assert!(
            none.is_empty(),
            "a world with no gates ticked someone else's"
        );
        let first_dim: Vec<u128> = open_in(&live, WorldEpoch::new(1), "minecraft:the_nether")
            .map(|open| open.gate.summoner())
            .collect();
        assert!(
            first_dim.is_empty(),
            "the dimension name alone selected a gate"
        );
    }

    /// The other half: closing a world drops every record, so no surviving handle is ever
    /// resolved in the next world's epoch.
    #[test]
    fn closing_a_world_drops_its_gates() {
        let mut live = vec![
            live_in(1, "minecraft:overworld", 11),
            live_in(2, "minecraft:the_nether", 22),
        ];
        let dropped = close_all(&mut live);
        assert_eq!(dropped, 2, "a close kept a stale gate");
        assert!(live.is_empty());
        assert_eq!(close_all(&mut live), 0);
    }

    fn argument(name: &str, value: CommandArgumentValue) -> CommandArgument {
        CommandArgument::new(name.to_owned(), value)
    }

    fn path(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn the_literal_path_names_its_subcommand() {
        assert_eq!(subcommand(&path(&["gateways", "list"])), Some(Sub::List));
        assert_eq!(subcommand(&path(&["gateways", "open"])), Some(Sub::Open));
        assert_eq!(subcommand(&path(&["gateways"])), None);
        assert_eq!(subcommand(&path(&["other", "open"])), None);
        assert_eq!(subcommand(&path(&["gateways", "frobnicate"])), None);
    }

    #[test]
    fn the_open_arguments_are_three_numbers_and_a_gateway() {
        let arguments = vec![
            argument("x", CommandArgumentValue::Number(0.5)),
            argument("y", CommandArgumentValue::Number(100.0)),
            argument("z", CommandArgumentValue::Number(6.5)),
            argument(
                "gateway",
                CommandArgumentValue::String(runtime::EMERALD_GROVE.to_owned()),
            ),
        ];
        assert_eq!(
            open_arguments(&arguments),
            Some(([0.5, 100.0, 6.5], runtime::EMERALD_GROVE.to_owned()))
        );
    }

    /// The review fix: `gateway:word` could never carry `gateways:emerald_grove` — Brigadier's
    /// `word` rejects `:`, so `/gateways open …` answered "Expected whitespace to end one
    /// argument" in game and no gateway opened. The declared kind is `id` (vanilla's
    /// resource location), which accepts a namespace and is delivered as `Id`.
    #[test]
    fn the_open_arguments_take_a_namespaced_gateway_id() {
        assert!(
            OPEN_USAGE.contains("<gateway:id>"),
            "the usage must declare a resource-location argument: {OPEN_USAGE}"
        );
        let id = Identifier::parse(runtime::EMERALD_GROVE).expect("the carried id parses");
        let arguments = vec![
            argument("x", CommandArgumentValue::Number(0.5)),
            argument("y", CommandArgumentValue::Number(100.0)),
            argument("z", CommandArgumentValue::Number(6.5)),
            argument("gateway", CommandArgumentValue::Id(id)),
        ];
        assert_eq!(
            open_arguments(&arguments),
            Some(([0.5, 100.0, 6.5], runtime::EMERALD_GROVE.to_owned()))
        );
    }

    #[test]
    fn a_missing_or_mistyped_open_argument_is_refused() {
        let two = vec![
            argument("x", CommandArgumentValue::Number(1.0)),
            argument("y", CommandArgumentValue::Number(2.0)),
        ];
        assert_eq!(open_arguments(&two), None);
        let mistyped = vec![
            argument("x", CommandArgumentValue::Integer(1)),
            argument("y", CommandArgumentValue::Number(2.0)),
            argument("z", CommandArgumentValue::Number(3.0)),
            argument("gateway", CommandArgumentValue::Number(4.0)),
        ];
        assert_eq!(open_arguments(&mistyped), None);
    }

    #[test]
    fn the_list_line_names_the_carried_gateway() {
        assert_eq!(
            list_line(),
            format!("Carried gateways: {}", runtime::EMERALD_GROVE)
        );
    }

    #[test]
    fn a_named_wave_mob_carries_its_name_and_an_unnamed_one_nothing() {
        let named = name_nbt(Some("Necrotic Farmer"));
        assert_eq!(
            tag(&named, CUSTOM_NAME),
            Some(&Tag::String("Necrotic Farmer".into()))
        );
        assert_eq!(tag(&name_nbt(None), CUSTOM_NAME), None);
    }

    /// The reward drop is a *typed* item entity (`LevelRef::spawn_item`), not a
    /// `/summon minecraft:item` with a compound: the 0.2.0 glue built that compound and the
    /// engine spawned no item at all, which this port's first in-game run found (the wave paid
    /// nothing). The position is the source's `pos.y + 1.5`, scattered by up to half a block on
    /// x and z (`GatewayEntity.dropRewards`).
    #[test]
    fn a_reward_drop_lands_at_the_gateways_feet_and_scatters() {
        let mut rng = XorShift::seeded(7);
        let pos = [10.0, 100.0, -3.0];
        for _ in 0..64 {
            let at = drop_position(pos, &mut rng);
            assert!(
                (at[0] - pos[0]).abs() < 0.5,
                "x spread {} is not within half a block",
                at[0] - pos[0]
            );
            assert!(
                (at[2] - pos[2]).abs() < 0.5,
                "z spread {} is not within half a block",
                at[2] - pos[2]
            );
            assert_eq!(at[1], pos[1] + 1.5);
        }
        assert_eq!(PICKUP_DELAY, 10, "vanilla's block-drop delay");
    }

    #[test]
    fn an_open_refusal_has_the_sources_line() {
        assert_eq!(
            open_error_line(OpenError::NoSpace),
            "There's not enough space to open this Gateway"
        );
        assert_eq!(
            open_error_line(OpenError::Spacing),
            "Another Gateway is too close"
        );
    }
}
