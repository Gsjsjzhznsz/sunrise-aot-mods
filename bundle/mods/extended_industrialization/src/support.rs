//! The canning machine's glue: the block entity Part, the block's container, tank and energy
//! declarations, the saved state, the slot and tank views and the `/extended_industrialization`
//! command.
//!
//! Every rule lives in [`crate::runtime`]; this file reads the game, calls it and writes the
//! result back. Its tests pin what it *declares* (two input slots, two output slots, an
//! input-only and an output-only tank, an insert-only buffer), that the state and the tanks
//! written to the saved compound read back, and the chunk of the info line that names a slot.
use std::array;

use mod_api::{
    self, BlockEntityEvent, BlockEntityPart, BlockEntityRef, BlockEntityTickEvent,
    BlockEntityTickReply, BlockEntityTicksEvent, BlockPart, Command, CommandArgumentValue,
    CommandInvocation, ComponentTypesEvent, Compound, Direction, ENERGY, FLUIDS, Flow,
    FluidIdentity, FluidResource, FluidStack, Host, HostTransaction, Identifier, InteractionResult,
    ItemKey, ItemStack, LevelSide, ModContainer, ModEnergyBuffer, ModFluidTanks,
    RegisterCommandsEvent, Registrar, RegistrationContext, RunModCommandEvent, ServerHost, Tag,
    Text, UseItemOnEvent,
};

use crate::runtime::{
    BOILERS, Boiler, BoilerPorts, BoilerSpec, BoilerTier, CAPACITY_FE, Calcification, Canning,
    CellInSlot, CellSpec, FE_PER_EU, INPUT_SLOTS, INPUT_TANK, ItemSpec, MACHINE_ID, OUTPUT_TANK,
    PANELS, POTION_CONTENTS, Panel, PanelSpec, PanelTier, Ports, SLOTS, STACK_SIZE, STEAM, Saved,
    Sky, Status, Sun, TANK_CAPACITY_MB, WATER, Water, Weather, boiler, panel, recipe,
};

/// The block entity type's name. It must not equal the block's path: a type whose id equals its
/// block's id makes the host skip the entity it should create, and every capability on the block
/// then answers "no container".
const ENTITY_TYPE: &str = "electric_canning_machine_block_entity";
/// The block's path, which its block entity type and its item share.
const BLOCK_PATH: &str = "electric_canning_machine";

/// The data component a photovoltaic cell's item carries (`EIComponents.PHOTOVOLTAIC_CELL`:
/// `tier`, `eu_per_tick`, `lifetime_ticks`, `minimum_efficiency`).
const CELL_COMPONENT: &str = "extended_industrialization:photovoltaic_cell";
/// The data component that records how many ticks of sunshine a cell has served
/// (`EIComponents.SOLAR_TICKS`), written on the stack so a cell carries its wear between panels.
const SOLAR_TICKS: &str = "extended_industrialization:solar_ticks";
/// The fluid the panel's tank is locked to (`EIFluids.DISTILLED_WATER`). This port's fluid
/// registry cannot register a tank-only fluid (see notes.md), so the tank names it and stays empty.
const DISTILLED_WATER: &str = "extended_industrialization:distilled_water";
/// One panel tank: `32 * FluidType.BUCKET_VOLUME`.
const PANEL_TANK_MB: i32 = 32_000;

/// The marker this port keeps in its first data slot — no menu shows it — meaning "the engine has
/// sized this entity's item slots". `data` is the one payload field nothing saves, so it is empty
/// on a fresh entity and after every reload, which is exactly when the slots have to be grown.
const SLOTS_READY: i32 = 1;

/// Declare the machine: its block entity type with the Part that answers for it, and the three
/// capabilities the block exposes (its slots, its two tanks and its buffer).
pub(crate) fn declare(r: &mut dyn Registrar, _context: &RegistrationContext) {
    // The steam a boiler makes, as a tank-only fluid key: the campaign's
    // modern_industrialization port keeps steam as an FE buffer rather than a fluid, and a
    // package may only declare a fluid in its own namespace, so this is EI's own key. A declared
    // key is what lets a block entity's tank hold it and the readout resolve it.
    let _ = r.declare_fluid("steam");
    let block = r.block_key(MACHINE_ID);
    let kind = r
        .block_entity_type(ENTITY_TYPE)
        .blocks(&[BLOCK_PATH])
        .build();
    // The type is this mod's own and the Part is attached once, so neither refusal (a vanilla
    // type, or the same Part twice) can happen here.
    let _ = r.block_entity_part(&kind, Machine);
    r.block_container(&block, container());
    r.block_fluids(&block, tanks());
    // Upstream's electric machine is insert-only (`EnergyComponent.buildInsertable`): any face
    // fills the buffer and nothing drains it through the capability.
    r.block_energy(&block, battery());
    for spec in PANELS {
        declare_panel(r, spec);
    }
    for spec in BOILERS {
        declare_boiler(r, spec);
    }
}

/// One solar panel: a block entity type of the panel's own (its Part carries the tier), one item
/// input slot for the cell, the distilled-water tank and the extract-only buffer.
fn declare_panel(r: &mut dyn Registrar, spec: &PanelSpec) {
    let path = spec.id.rsplit(':').next().unwrap_or(spec.id);
    let block = r.block_key(spec.id);
    let kind = r
        .block_entity_type(&format!("{path}_block_entity"))
        .blocks(&[path])
        .build();
    let _ = r.block_entity_part(&kind, PanelPart { tier: spec.tier });
    r.block_container(&block, panel_container());
    r.block_fluids(&block, panel_tanks());
    r.block_energy(&block, panel_battery(spec.tier));
}

/// Register the two data component types the cells carry, before the content root reads its item
/// declarations (`component_types`, NeoForge's `RegisterEvent`).
pub(crate) fn declare_component_types(event: &mut ComponentTypesEvent<'_>) {
    event
        .types
        .extend(component_type_ids().into_iter().map(str::to_owned));
}

/// The component types this package registers, in the order it registers them.
pub(crate) fn component_type_ids() -> [&'static str; 2] {
    [CELL_COMPONENT, SOLAR_TICKS]
}

/// `/extended_industrialization info|energy|fluid|drain|fluiddrain|calcify`: the readout and the
/// harness controls.
pub(crate) fn declare_commands(event: &mut RegisterCommandsEvent<'_>) {
    event.commands.push(Command::new(
        "extended_industrialization info <pos:block_pos>",
    ));
    event.commands.push(Command::op(
        "extended_industrialization energy <amount:integer> <pos:block_pos>",
        2,
    ));
    event.commands.push(Command::op(
        "extended_industrialization fluid <amount:integer> <pos:block_pos>",
        2,
    ));
    event.commands.push(Command::op(
        "extended_industrialization drain <amount:integer> <pos:block_pos> <face:word>",
        2,
    ));
    event.commands.push(Command::op(
        "extended_industrialization fluiddrain <amount:integer> <pos:block_pos> <face:word>",
        2,
    ));
    event.commands.push(Command::op(
        "extended_industrialization calcify <ticks:integer> <pos:block_pos>",
        2,
    ));
}

/// The `/extended_industrialization` command bodies (upstream registers no command of its own;
/// these are the readout and two harness controls, as `/modern_industrialization` has).
pub(crate) fn run_command(host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
    let literals = &event.command.literals;
    if literals.first().map(String::as_str) != Some("extended_industrialization") {
        return Flow::Continue;
    }
    match literals.get(1).map(String::as_str) {
        Some("info") => {
            report(host, event.command);
            Flow::Cancel
        }
        Some("energy") => {
            set_energy(host, event.command);
            Flow::Cancel
        }
        Some("fluid") => {
            fill_water(host, event.command);
            Flow::Cancel
        }
        Some("drain") => {
            drain_energy(host, event.command);
            Flow::Cancel
        }
        Some("fluiddrain") => {
            drain_fluid(host, event.command);
            Flow::Cancel
        }
        Some("calcify") => {
            set_calcification(host, event.command);
            Flow::Cancel
        }
        _ => Flow::Continue,
    }
}

/// The machine's container: two input slots and two output slots, every face reaching each, so a
/// hopper can feed the inputs and take from the outputs; `inputs`/`outputs` are the rules a hopper
/// follows (`MachineInventoryComponent`'s `canPlaceItem`/`canTakeItemThroughFace`).
pub(crate) fn container() -> ModContainer {
    let all: Vec<usize> = (0..SLOTS).collect();
    let inputs: Vec<usize> = (0..INPUT_SLOTS).collect();
    let outputs: Vec<usize> = (INPUT_SLOTS..SLOTS).collect();
    ModContainer {
        slots: SLOTS,
        faces: array::from_fn(|_| all.clone()),
        inputs,
        outputs,
        menu: None,
    }
}

/// The machine's two tanks: the one a recipe fills itself from, then the one it fills
/// (`ioBucketCapacity` 16 buckets each). Only the first takes a fill and only the second gives a
/// drain, as `MachineInventoryComponent` orders its fluid inputs before its fluid outputs.
pub(crate) fn tanks() -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![TANK_CAPACITY_MB, TANK_CAPACITY_MB];
    tanks.faces = array::from_fn(|_| vec![INPUT_TANK, OUTPUT_TANK]);
    tanks.inputs = vec![INPUT_TANK];
    tanks.outputs = vec![OUTPUT_TANK];
    tanks
}

/// The buffer: `registerMachineTiers` gives electric machines `3200` EU behind
/// `EnergyComponent.buildInsertable`, so 32,000 FE that any face fills and nothing drains.
pub(crate) fn battery() -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: CAPACITY_FE,
        max_insert: CAPACITY_FE,
        max_extract: 0,
        insert_faces: [true; 6],
        extract_faces: [false; 6],
    }
}

/// A panel's container: the one input slot the cell goes in (`List.of(
/// ConfigurableItemStack.standardInputSlot())`). No output slot, no menu.
pub(crate) fn panel_container() -> ModContainer {
    ModContainer {
        slots: 1,
        faces: array::from_fn(|_| vec![0]),
        inputs: vec![0],
        outputs: Vec::new(),
        menu: None,
    }
}

/// A panel's tank: `ConfigurableFluidStack.lockedInputSlot(32 buckets, distilled water)`, an input
/// only, as `MachineInventoryComponent` orders its fluid inputs before its fluid outputs.
pub(crate) fn panel_tanks() -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![PANEL_TANK_MB];
    tanks.faces = array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = Vec::new();
    tanks
}

/// A panel's buffer: `new EnergyComponent(this, () -> tier.getEu() * 100)` behind
/// `buildExtractable`, so it gives FE to a drain on every face but the top
/// (`direction != Direction.UP ? extractable : null`) and takes none.
pub(crate) fn panel_battery(tier: PanelTier) -> ModEnergyBuffer {
    ModEnergyBuffer {
        capacity: tier.capacity_fe(),
        max_insert: 0,
        max_extract: tier.capacity_fe(),
        // Direction numbers: 0 down, 1 up, 2 north, 3 south, 4 west, 5 east.
        insert_faces: [false; 6],
        extract_faces: [true, false, true, true, true, true],
    }
}

/// The canning machine's block entity Part: the saved data a fresh machine starts with, that it
/// ticks, and one tick of `CrafterComponent`.
struct Machine;

#[mod_api::horizon_part]
impl BlockPart for Machine {}

#[mod_api::horizon_part]
impl BlockEntityPart for Machine {
    /// A fresh machine starts empty, as `EnergyComponent` and `CrafterComponent` do. The machine
    /// keeps its run under upstream's own keys, so a reload resumes it (see [`Saved`]).
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// The machine ticks on the server (`EntityBlock.getTicker`). Asked for each of the block's
    /// states when a world opens.
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One tick of the machine: start a run if the buffer can pay for it, take its inputs, feed it,
    /// and finish it into the output slots and the output tank.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let fields = &mut *event.entity;
        if fields.items.len() < SLOTS {
            fields.items.resize(SLOTS, None);
        }
        // The engine sizes a mod block entity's own `items` to the declared container only on a
        // tick that answers `Changed`: `BlockEntityTickReply::Unchanged` discards the payload, and
        // a fresh or reloaded entity starts with an empty `items` (the save keeps only the
        // occupied slots). So the first tick of each has to write back, or the machine exposes no
        // slots at all and nothing can ever be hoppered into it.
        let slots_ready = !fields.data.is_empty();
        if !slots_ready {
            fields.data = vec![SLOTS_READY];
        }
        let before = state(&fields.nbt);
        let before_tanks = read_tanks(&fields.nbt);
        let mut after = before;
        let tanks = {
            let base: &dyn Host = host;
            let mut ports = PortsView {
                host: base,
                items: &mut fields.items,
                tanks: before_tanks.clone(),
            };
            after.tick(&mut ports);
            ports.tanks
        };
        if after != before || tanks != before_tanks {
            store(&mut fields.nbt, &after);
            write_tanks(&mut fields.nbt, &tanks);
        } else if slots_ready {
            // Nothing ran and nothing moved, and the slots are already there: no chunk dirty and
            // the original payload is kept.
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

// ---------------------------------------------------------------------------
// The solar panels
// ---------------------------------------------------------------------------

/// A solar panel's block entity Part. Upstream's `SolarPanelMachineBlockEntity` carries its tier
/// from the block it was registered for, and its `SolarGeneratorComponent` does the rest.
struct PanelPart {
    tier: PanelTier,
}

#[mod_api::horizon_part]
impl BlockPart for PanelPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for PanelPart {
    /// A fresh panel starts with an empty buffer, as `EnergyComponent` does.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// A panel ticks on the server (`EntityBlock.getTicker`).
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One tick: only in usable light, advance the phase, use the cell of this tier, generate its
    /// rate into the buffer and wear the cell.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let tier = self.tier;
        let pos = event.pos;
        let fields = &mut *event.entity;
        if fields.items.is_empty() {
            fields.items.resize(1, None);
        }
        // `data` is the one payload field nothing saves: `[0]` marks the slots as sized (the engine
        // grows a mod entity's items only on a tick that answers `Changed`), `[1]` is the panel's
        // 1-in-20 phase, which upstream does not save either.
        let slots_ready = !fields.data.is_empty();
        if !slots_ready {
            fields.data = vec![SLOTS_READY, 0];
        }
        let phase = fields.data.get(1).copied().unwrap_or(0);
        let before = Panel::from_energy(be_int(&fields.nbt, "energy"), tier);
        let mut tank = read_panel_tank(&fields.nbt);
        let water = panel_water(&tank);
        let base: &dyn Host = host;
        let Some(level) = in_place_level(host) else {
            // No level in place: nothing to read the sky from. A tick that answers `Changed` is
            // still needed while the slots are being sized.
            if !slots_ready {
                return;
            }
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let sun = sun_at(base, level, pos);
        let cell = fields
            .items
            .first()
            .and_then(Option::as_ref)
            .and_then(|stack| cell_in_slot(base, stack));
        let mut after = before;
        let tick = after.tick(cell, sun, water, tier, phase);

        let mut changed = !slots_ready;
        if after != before {
            set_be_int(&mut fields.nbt, "energy", after.energy);
            changed = true;
        }
        if tick.phase != phase {
            if fields.data.len() < 2 {
                fields.data.push(tick.phase);
            } else {
                fields.data[1] = tick.phase;
            }
            changed = true;
        }
        if tick.used && water == Water::Distilled && take_one_mb(&mut tank) {
            write_panel_tank(&mut fields.nbt, &tank);
            changed = true;
        }
        if tick.broke {
            fields.items[0] = None;
            changed = true;
        } else if let Some(worn) = tick.worn_ticks
            && let Some(stack) = fields.items.first_mut().and_then(Option::as_mut)
            && set_solar_ticks(stack, worn)
        {
            changed = true;
        }
        if !changed {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// The level being ticked: the one in place (`LevelRef::in_place`), as `actuallyadditions` reads it
/// for its generators.
fn in_place_level(host: &dyn ServerHost) -> Option<mod_api::LevelRef> {
    host.levels()
        .list_levels()
        .into_iter()
        .find(|level| level.in_place(host))
}

/// What the panel at `pos` can see of the sky now: `SolarSunlightComponent.hasSunlight`'s three
/// reads, with upstream's parabola left to [`Sun`].
fn sun_at(host: &dyn Host, level: mod_api::LevelRef, pos: [i32; 3]) -> Sun {
    let time = level.day_time(host).unwrap_or(0);
    let above = [pos[0], pos[1] + 1, pos[2]];
    let sun = Sun::at(time);
    let sun = if level.can_see_sky(host, above).unwrap_or(false) {
        sun
    } else {
        sun.blocked()
    };
    let weather = if level.is_thundering(host).unwrap_or(false) {
        Weather::Thundering
    } else if level.is_raining(host).unwrap_or(false) {
        Weather::Raining
    } else {
        Weather::Clear
    };
    sun.weather(weather)
}

/// What the panel's tank holds: upstream reads the one locked fluid slot.
fn panel_water(tank: &Tank) -> Water {
    match (tank.fluid.as_deref(), tank.amount) {
        (Some(DISTILLED_WATER), amount) if amount > 0 => Water::Distilled,
        _ => Water::None,
    }
}

/// Takes one millibucket of distilled water out of the tank, answering whether one was there
/// (`tryUseDistilledWater`'s 1 mB draw).
fn take_one_mb(tank: &mut Tank) -> bool {
    if panel_water(tank) != Water::Distilled || tank.amount < 1 {
        return false;
    }
    tank.amount -= 1;
    if tank.amount == 0 {
        tank.fluid = None;
    }
    true
}

/// The saved `fluids` list's one tank, in the engine's `{Fluid, Amount}` shape.
fn read_panel_tank(nbt: &Compound) -> Tank {
    let mut tank = Tank::default();
    let Some(Tag::List(entries)) = nbt.get(&"fluids".into()) else {
        return tank;
    };
    let Some(Tag::Compound(entry)) = entries.first() else {
        return tank;
    };
    if let Some(Tag::String(fluid)) = entry.get(&"Fluid".into())
        && fluid.to_string_lossy() != "minecraft:empty"
    {
        tank.fluid = Some(fluid.to_string_lossy());
    }
    if let Some(Tag::Int(amount)) = entry.get(&"Amount".into()) {
        tank.amount = (*amount).clamp(0, PANEL_TANK_MB);
    }
    tank
}

fn write_panel_tank(nbt: &mut Compound, tank: &Tank) {
    let mut entry = Compound::new();
    entry.insert(
        "Fluid".into(),
        Tag::String(tank.fluid.as_deref().unwrap_or("minecraft:empty").into()),
    );
    entry.insert(
        "Amount".into(),
        Tag::Int(tank.amount.clamp(0, PANEL_TANK_MB)),
    );
    nbt.insert("fluids".into(), Tag::List(vec![Tag::Compound(entry)]));
}

// ---------------------------------------------------------------------------
// The solar boilers (slice 3)
// ---------------------------------------------------------------------------

/// One solar boiler: a block entity type of the boiler's own (its Part carries the tier), and the
/// two tanks of `List.of(standardInputSlot(capacity), lockedOutputSlot(capacity, steam))`. It has no
/// item slots upstream, so it declares no container.
fn declare_boiler(r: &mut dyn Registrar, spec: &BoilerSpec) {
    let path = spec.id.rsplit(':').next().unwrap_or(spec.id);
    let block = r.block_key(spec.id);
    let kind = r
        .block_entity_type(&format!("{path}_block_entity"))
        .blocks(&[path])
        .build();
    // Two distinct Part types: the engine refuses one type attached to a block as both the block
    // Part and the block-entity Part ("is attached to … twice"), so the block's own behaviour (the
    // axe) and the entity's tick are two structs, as `integrateddynamics`' Cable/Altar split.
    r.block_part(block, BoilerBlock);
    let _ = r.block_entity_part(&kind, BoilerPart { tier: spec.tier });
    r.block_fluids(&block, boiler_tanks(spec.tier));
}

/// A boiler's two tanks: the water input and the steam output, both `8` buckets on a bronze
/// boiler and `16` on a steel one. Only the first takes a fill and only the second a drain.
fn boiler_tanks(tier: BoilerTier) -> ModFluidTanks {
    let mut tanks = ModFluidTanks::default();
    let capacity = tier.tank_capacity_mb();
    tanks.tanks = vec![capacity, capacity];
    tanks.faces = array::from_fn(|_| vec![INPUT_TANK, OUTPUT_TANK]);
    tanks.inputs = vec![INPUT_TANK];
    tanks.outputs = vec![OUTPUT_TANK];
    tanks
}

/// What the boiler's input tank holds: upstream's `waterTypes` are `minecraft:water` and
/// `extended_industrialization:distilled_water`.
fn boiler_water(tank: &Tank) -> Water {
    match (tank.fluid.as_deref(), tank.amount) {
        (Some(DISTILLED_WATER), amount) if amount > 0 => Water::Distilled,
        (Some(WATER), amount) if amount > 0 => Water::Plain,
        _ => Water::None,
    }
}

/// The boiler's two tanks as [`BoilerPorts`] sees them: the tick reads and writes them in memory
/// and the Part writes them back once.
struct BoilerView {
    tanks: [Tank; 2],
    capacity: i32,
}

impl BoilerPorts for BoilerView {
    fn water(&self) -> Water {
        boiler_water(&self.tanks[INPUT_TANK])
    }

    fn water_amount(&self) -> i32 {
        match self.water() {
            Water::None => 0,
            _ => self.tanks[INPUT_TANK].amount.max(0),
        }
    }

    fn take_water(&mut self, amount: i32) -> i32 {
        if self.water() == Water::None {
            return 0;
        }
        let tank = &mut self.tanks[INPUT_TANK];
        let taken = tank.amount.clamp(0, amount.max(0));
        tank.amount -= taken;
        if tank.amount == 0 {
            tank.fluid = None;
        }
        taken
    }

    fn steam(&self) -> i32 {
        match self.tanks[OUTPUT_TANK].fluid.as_deref() {
            Some(STEAM) => self.tanks[OUTPUT_TANK].amount.max(0),
            _ => 0,
        }
    }

    fn steam_room(&self) -> i32 {
        let tank = &self.tanks[OUTPUT_TANK];
        match tank.fluid.as_deref() {
            Some(fluid) if fluid != STEAM => 0,
            _ => (self.capacity - tank.amount).max(0),
        }
    }

    fn put_steam(&mut self, amount: i32) -> i32 {
        let room = self.steam_room();
        let fits = room.min(amount.max(0));
        if fits > 0 {
            let tank = &mut self.tanks[OUTPUT_TANK];
            tank.amount += fits;
            tank.fluid = Some(STEAM.to_owned());
        }
        fits
    }
}

/// The boiler's saved state: its calcification and the steam its water has earned but the tank had
/// no room for (`calcification_ticks` and `SteamProductionComponent`'s `steamBuffer`).
fn read_boiler_state(nbt: &Compound) -> Boiler {
    Boiler::from_saved(be_long(nbt, "calcification_ticks"), be_steam_buffer(nbt))
}

/// `steamBuffer` is a compound keyed by fluid id upstream; this port writes the same shape with
/// its one steam id, and tolerates a flat long from an older save.
fn be_steam_buffer(nbt: &Compound) -> i64 {
    match nbt.get(&"steamBuffer".into()) {
        Some(Tag::Compound(map)) => match map.get(&STEAM.into()) {
            Some(Tag::Long(value)) => (*value).max(0),
            _ => 0,
        },
        Some(Tag::Long(value)) => (*value).max(0),
        _ => 0,
    }
}

fn set_be_steam_buffer(nbt: &mut Compound, buffer: i64) {
    if buffer <= 0 {
        nbt.remove(&"steamBuffer".into());
        return;
    }
    let mut map = Compound::new();
    map.insert(STEAM.into(), Tag::Long(buffer));
    nbt.insert("steamBuffer".into(), Tag::Compound(map));
}

/// A solar boiler's block Part: the block's own right-click, `SolarBoilerMachineBlockEntity
/// .useItemOn`'s axe that scrapes the scale off. It is a separate type from [`BoilerPart`] because
/// the engine refuses one Part type attached to a block twice.
struct BoilerBlock;

#[mod_api::horizon_part]
impl BlockPart for BoilerBlock {
    /// `SolarBoilerMachineBlockEntity.useItemOn`: an axe on the boiler scrapes the scale off, so
    /// the calcification goes back to zero (the axe takes no damage here; see notes.md).
    fn use_item_on(
        &self,
        host: &mut dyn ServerHost,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        let base: &dyn Host = host;
        if !is_axe(base, stack.item()) {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let entity = host.block_entity(level, click.pos)?;
        let mut patch = Compound::new();
        set_be_long(&mut patch, "calcification_ticks", 0);
        entity.merge_data(host, patch).ok()?;
        Some(InteractionResult::Consume)
    }
}

/// A solar boiler's block-entity Part: the saved state a fresh boiler starts with, one tick of
/// `SteamProductionComponent`, and its tanks. Separate from [`BoilerBlock`] (see there).
struct BoilerPart {
    tier: BoilerTier,
}

// `BlockEntityPart` requires the `BlockPart` supertrait; this impl has no hook methods and the
// Part is attached only through `block_entity_part`, so it does not double-register a block hook.
#[mod_api::horizon_part]
impl BlockPart for BoilerPart {}

#[mod_api::horizon_part]
impl BlockEntityPart for BoilerPart {
    /// A fresh boiler starts with no calcification and no steam owed.
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::new())
    }

    /// A boiler ticks on the server (`EntityBlock.getTicker`).
    fn block_entity_ticks(&self, _host: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    /// One tick: in usable sunlight with water, make the day's and the calcification's rate into
    /// the output tank, spend the water, and calcify on plain water.
    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        let tier = self.tier;
        let pos = event.pos;
        let fields = &mut *event.entity;
        let capacity = tier.tank_capacity_mb();
        let before_tanks = read_tanks_capped(&fields.nbt, capacity);
        let before = read_boiler_state(&fields.nbt);
        let base: &dyn Host = host;
        let Some(level) = in_place_level(host) else {
            *event.reply = BlockEntityTickReply::Unchanged;
            return;
        };
        let sun = sun_at(base, level, pos);
        let mut after = before;
        let mut ports = BoilerView {
            tanks: before_tanks.clone(),
            capacity,
        };
        let _tick = after.tick(&mut ports, sun, tier);
        let tanks = ports.tanks;
        if after != before || tanks != before_tanks {
            set_be_long(
                &mut fields.nbt,
                "calcification_ticks",
                after.calcification_ticks,
            );
            set_be_steam_buffer(&mut fields.nbt, after.steam_buffer);
            write_tanks_capped(&mut fields.nbt, &tanks, capacity);
        } else {
            *event.reply = BlockEntityTickReply::Unchanged;
        }
    }
}

/// Whether `item` is an axe. Upstream tests `ItemTags.AXES`, NeoForge's `c:axes`; the 26.3 data
/// set this pin ships carries the vanilla `minecraft:axes` tag instead (measured: no `c:` item tag
/// namespace at all), so both spellings are accepted and an unknown tag answers false.
fn is_axe(host: &dyn Host, item: ItemKey) -> bool {
    item_in_tag(host, item, "minecraft:axes") || item_in_tag(host, item, "c:axes")
}

/// Whether `item` is in the merged item tag `tag`; an unknown tag answers false.
fn item_in_tag(host: &dyn Host, item: ItemKey, tag: &str) -> bool {
    let Ok(tag) = Identifier::parse(tag) else {
        return false;
    };
    let Some(key) = host.tags().key(&tag) else {
        return false;
    };
    host.tags().is_in_tag(item, key).unwrap_or(false)
}

/// The boiler at `pos`, when the block there is one of the two, and the block entity behind it.
fn boiler_at(
    host: &dyn Host,
    command: &CommandInvocation,
    pos: [i32; 3],
) -> Option<(&'static BoilerSpec, BlockEntityRef)> {
    let dimension = command.dimension.id(host)?;
    let level = host.level(&dimension)?;
    let id = level.block(host, pos)?.id(host);
    let spec = boiler(&id)?;
    let entity = host.block_entity(level, pos)?;
    Some((spec, entity))
}

/// A boiler's info line: its water, its steam and the tank's size, the sky and this light's rate,
/// and its calcification.
fn boiler_line(
    host: &dyn Host,
    spec: &BoilerSpec,
    entity: BlockEntityRef,
    pos: [i32; 3],
) -> Option<String> {
    let nbt = entity.data(host)?;
    let tanks = read_tanks_capped(&nbt, spec.tier.tank_capacity_mb());
    let boiler = read_boiler_state(&nbt);
    let water = boiler_water(&tanks[INPUT_TANK]);
    let level = entity.level(host);
    let sun = level.map_or_else(|| Sun::at(0).blocked(), |level| sun_at(host, level, pos));
    let now = level.and_then(|level| level.game_time(host)).unwrap_or(0);
    let status = boiler.status(
        sun,
        water,
        tanks[INPUT_TANK].amount,
        tanks[OUTPUT_TANK].amount,
        spec.tier,
    );
    let water_text = match status.water {
        Water::Plain => format!("{} mB of {WATER}", status.water_mb),
        Water::Distilled => format!("{} mB of {DISTILLED_WATER}", status.water_mb),
        Water::None => "empty".to_owned(),
    };
    let steam_mb = match tanks[OUTPUT_TANK].fluid.as_deref() {
        Some(STEAM) => status.steam_mb,
        _ => 0,
    };
    let weather = match status.sun.weather_now() {
        Weather::Clear => "no rain, no storm",
        Weather::Raining => "rain",
        Weather::Thundering => "storm",
    };
    let calcification = (status.calcification.ratio() * 100.0).round() as i32;
    let efficiency = (status.calcification.efficiency() * 100.0).round() as i32;
    Some(format!(
        "{} at {},{},{}: water {water_text}, steam {steam_mb}/{} mB of {STEAM}, sunlight {} sky {} {weather}, rate {} mB/t, calcification {calcification}% (efficiency {efficiency}%), active {}, t={now}",
        spec.id,
        pos[0],
        pos[1],
        pos[2],
        status.capacity_mb,
        status.sun.time(),
        yes_no(status.sun.sky() == Sky::Clear),
        status.rate_mb,
        yes_no(status.active),
    ))
}

// ---------------------------------------------------------------------------
// Items and components
// ---------------------------------------------------------------------------

/// A component of a stack: its own patch first (a `!id` entry removes the item's default), then the
/// item's prototype value (`Item.components().get`), as `PatchedDataComponentMap.fromPatch` reads it.
fn component_of(host: &dyn Host, stack: &ItemStack, id: &str) -> Option<Tag> {
    if let Some(patch) = stack.components().map(|components| components.as_nbt()) {
        let removed = format!("!{id}");
        if patch.contains_key(&removed.as_str().into()) {
            return None;
        }
        if let Some(value) = patch.get(&id.into()) {
            return Some(value.clone());
        }
    }
    host.item_default_component(stack.item(), id)
}

/// A whole number in any of NBT's integer widths (the item report writes a number as `Int`,
/// `Long` or `Double`).
fn integer_of(tag: &Tag) -> Option<i32> {
    match tag {
        Tag::Byte(value) => Some(i32::from(*value)),
        Tag::Short(value) => Some(i32::from(*value)),
        Tag::Int(value) => Some(*value),
        Tag::Long(value) => i32::try_from(*value).ok(),
        _ => None,
    }
}

/// A decimal in any of NBT's numeric widths.
fn decimal_of(tag: &Tag) -> Option<f32> {
    match tag {
        Tag::Float(bits) => Some(f32::from_bits(*bits)),
        Tag::Double(bits) => Some(f64::from_bits(*bits) as f32),
        other => integer_of(other).map(|value| value as f32),
    }
}

/// The record a `photovoltaic_cell` component holds, as `PhotovoltaicCell`'s codec reads it.
fn cell_from_tag(tag: &Tag) -> Option<CellSpec> {
    let Tag::Compound(compound) = tag else {
        return None;
    };
    let Some(Tag::String(tier)) = compound.get(&"tier".into()) else {
        return None;
    };
    let tier = PanelTier::from_id(&tier.to_string_lossy())?;
    let eu_per_tick = compound.get(&"eu_per_tick".into()).and_then(integer_of)?;
    let lifetime_ticks = compound
        .get(&"lifetime_ticks".into())
        .and_then(integer_of)?;
    let minimum_efficiency = compound
        .get(&"minimum_efficiency".into())
        .and_then(decimal_of)
        .unwrap_or(0.0);
    // `PhotovoltaicCell`'s own assertions: a positive rate, a non-negative lifetime and a floor in
    // 0..=1. A record that breaks them is no cell.
    if eu_per_tick <= 0 || lifetime_ticks < 0 || !(0.0..=1.0).contains(&minimum_efficiency) {
        return None;
    }
    Some(CellSpec {
        tier,
        eu_per_tick,
        lifetime_ticks,
        minimum_efficiency,
    })
}

/// The cell a stack is, with the `solar_ticks` it has already served.
fn cell_in_slot(host: &dyn Host, stack: &ItemStack) -> Option<CellInSlot> {
    let spec = component_of(host, stack, CELL_COMPONENT).and_then(|tag| cell_from_tag(&tag))?;
    let solar_ticks = component_of(host, stack, SOLAR_TICKS)
        .as_ref()
        .and_then(integer_of)
        .unwrap_or(0)
        .max(0);
    Some(CellInSlot { spec, solar_ticks })
}

/// Writes the cell's wear onto its stack (`stack.set(EIComponents.SOLAR_TICKS, solarTicks)`).
fn set_solar_ticks(stack: &mut ItemStack, ticks: i32) -> bool {
    let mut patch = Compound::new();
    patch.insert(SOLAR_TICKS.into(), Tag::Int(ticks));
    stack.apply_components(&patch).is_ok()
}

/// The `minecraft:potion_contents.potion` a stack carries, as its own patch says (a plain potion
/// keeps the default empty component and carries none).
fn potion_of(stack: &ItemStack) -> Option<String> {
    let patch = stack.components()?.as_nbt();
    let Some(Tag::Compound(contents)) = patch.get(&POTION_CONTENTS.into()) else {
        return None;
    };
    match contents.get(&"potion".into()) {
        Some(Tag::String(potion)) => Some(potion.to_string_lossy()),
        _ => None,
    }
}

/// Whether `stack` is `item`: its id, and the potion its component must name.
fn is_item(host: &dyn Host, stack: &ItemStack, item: &ItemSpec) -> bool {
    item.is(&stack.item().id(host), potion_of(stack).as_deref())
}

/// The key of an item id, or `None` for an id this world does not have.
fn item_key(host: &dyn Host, item: &str) -> Option<ItemKey> {
    host.item_key(&Identifier::parse(item).ok()?)
}

fn stack_size(host: &dyn Host, item: &str) -> u32 {
    item_key(host, item)
        .and_then(|key| host.max_stack_size(key))
        .unwrap_or(STACK_SIZE)
}

/// A stack of `item` x`count`, carrying the potion component a water bottle needs.
fn stack_of(host: &dyn Host, item: &ItemSpec, count: u32) -> Option<ItemStack> {
    let key = item_key(host, item.id)?;
    let mut stack = ItemStack::new(key, count)?;
    let Some(potion) = item.potion else {
        return Some(stack);
    };
    let mut contents = Compound::new();
    contents.insert("potion".into(), Tag::String(potion.into()));
    let mut patch = Compound::new();
    patch.insert(POTION_CONTENTS.into(), Tag::Compound(contents));
    stack.apply_components(&patch).ok()?;
    Some(stack)
}

/// One slot of the machine, as the info line names it: the item, its potion (if it carries one)
/// and its count, or `empty`.
fn slot_text(host: &dyn Host, stack: &ItemStack) -> String {
    let id = stack.item().id(host);
    match potion_of(stack) {
        Some(potion) => format!("{id}({potion}) x{}", stack.count()),
        None => format!("{id} x{}", stack.count()),
    }
}

/// The machine's slots and tanks seen through [`Ports`].
struct PortsView<'a> {
    host: &'a dyn Host,
    items: &'a mut Vec<Option<ItemStack>>,
    tanks: [Tank; 2],
}

impl PortsView<'_> {
    fn slot(&self, index: usize) -> Option<&ItemStack> {
        self.items.get(index).and_then(Option::as_ref)
    }
}

impl Ports for PortsView<'_> {
    fn count(&self, item: &ItemSpec) -> u32 {
        (0..INPUT_SLOTS)
            .filter_map(|index| self.slot(index))
            .filter(|stack| is_item(self.host, stack, item))
            .map(ItemStack::count)
            .sum()
    }

    fn take(&mut self, item: &ItemSpec, amount: u32) -> u32 {
        let host = self.host;
        let mut left = amount;
        let mut taken = 0;
        for index in 0..INPUT_SLOTS {
            if left == 0 {
                break;
            }
            let Some(stack) = self.items.get(index).and_then(Option::as_ref) else {
                continue;
            };
            if !is_item(host, stack, item) {
                continue;
            }
            let held = stack.count();
            let moved = held.min(left);
            left -= moved;
            taken += moved;
            self.items[index] = ItemStack::new(stack.item(), held - moved);
        }
        taken
    }

    fn room(&self, item: &ItemSpec, amount: u32) -> u32 {
        let mut room = 0;
        for index in INPUT_SLOTS..SLOTS {
            match self.slot(index) {
                Some(stack) if is_item(self.host, stack, item) => {
                    room += stack_size(self.host, item.id).saturating_sub(stack.count());
                }
                Some(_) => {}
                None => room += stack_size(self.host, item.id),
            }
        }
        room.min(amount)
    }

    fn put(&mut self, item: &ItemSpec, amount: u32) -> u32 {
        let host = self.host;
        let Some(unit) = stack_of(host, item, 1) else {
            return amount;
        };
        let limit = stack_size(host, item.id);
        let mut left = amount;
        for index in INPUT_SLOTS..SLOTS {
            if left == 0 {
                break;
            }
            match self.items.get_mut(index).and_then(Option::as_mut) {
                Some(stack) if is_item(host, stack, item) => {
                    let held = stack.count();
                    let fits = limit.saturating_sub(held).min(left);
                    if fits > 0
                        && let Ok(()) = stack.grow(fits)
                    {
                        left -= fits;
                    }
                }
                Some(_) => {}
                None => {
                    let fits = limit.min(left);
                    let mut stack = unit.clone();
                    if stack.set_count(fits).is_ok() {
                        self.items[index] = Some(stack);
                        left -= fits;
                    }
                }
            }
        }
        left
    }

    fn fluid(&self, tank: usize, fluid: &str) -> i32 {
        match self.tanks.get(tank) {
            Some(held) if held.fluid.as_deref() == Some(fluid) => held.amount,
            _ => 0,
        }
    }

    fn take_fluid(&mut self, tank: usize, fluid: &str, amount: i32) -> i32 {
        let Some(held) = self.tanks.get_mut(tank) else {
            return 0;
        };
        if held.fluid.as_deref() != Some(fluid) {
            return 0;
        }
        let taken = held.amount.min(amount);
        held.amount -= taken;
        if held.amount == 0 {
            held.fluid = None;
        }
        taken
    }

    fn fluid_room(&self, tank: usize, fluid: &str, amount: i32) -> i32 {
        match self.tanks.get(tank) {
            Some(held) if held.fluid.is_some() && held.fluid.as_deref() != Some(fluid) => 0,
            Some(held) => (TANK_CAPACITY_MB - held.amount).min(amount),
            None => 0,
        }
    }

    fn put_fluid(&mut self, tank: usize, fluid: &str, amount: i32) -> i32 {
        let Some(held) = self.tanks.get_mut(tank) else {
            return amount;
        };
        if held.fluid.is_some() && held.fluid.as_deref() != Some(fluid) {
            return amount;
        }
        let fits = (TANK_CAPACITY_MB - held.amount).min(amount);
        if fits > 0 {
            held.amount += fits;
            held.fluid = Some(fluid.to_owned());
        }
        amount - fits
    }
}

/// One saved tank: its fluid (`None` for an empty one) and its amount.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Tank {
    fluid: Option<String>,
    amount: i32,
}

/// The saved `fluids` list, as the engine's own `read_tanks`/`write_tanks` shape it: one compound
/// per tank with `Fluid` (or `minecraft:empty`) and `Amount`.
fn read_tanks(nbt: &Compound) -> [Tank; 2] {
    read_tanks_capped(nbt, TANK_CAPACITY_MB)
}

/// The same list, its amounts clamped to a tier's tank size (a boiler's two tanks share it).
fn read_tanks_capped(nbt: &Compound, capacity: i32) -> [Tank; 2] {
    let mut tanks: [Tank; 2] = [Tank::default(), Tank::default()];
    let Some(Tag::List(entries)) = nbt.get(&"fluids".into()) else {
        return tanks;
    };
    for (tank, entry) in tanks.iter_mut().zip(entries) {
        let Tag::Compound(entry) = entry else {
            continue;
        };
        if let Some(Tag::String(fluid)) = entry.get(&"Fluid".into())
            && fluid.to_string_lossy() != "minecraft:empty"
        {
            tank.fluid = Some(fluid.to_string_lossy());
        }
        if let Some(Tag::Int(amount)) = entry.get(&"Amount".into()) {
            tank.amount = (*amount).clamp(0, capacity);
        }
    }
    tanks
}

/// Writes the tanks back in the same shape, an empty tank as `minecraft:empty` so the tank
/// numbers stay in place.
fn write_tanks(nbt: &mut Compound, tanks: &[Tank; 2]) {
    write_tanks_capped(nbt, tanks, TANK_CAPACITY_MB);
}

fn write_tanks_capped(nbt: &mut Compound, tanks: &[Tank; 2], capacity: i32) {
    let list = tanks
        .iter()
        .map(|tank| {
            let mut entry = Compound::new();
            entry.insert(
                "Fluid".into(),
                Tag::String(tank.fluid.as_deref().unwrap_or("minecraft:empty").into()),
            );
            entry.insert("Amount".into(), Tag::Int(tank.amount.clamp(0, capacity)));
            Tag::Compound(entry)
        })
        .collect();
    nbt.insert("fluids".into(), Tag::List(list));
}

/// A saved int of the block entity's compound, 0 when absent.
fn be_int(nbt: &Compound, key: &str) -> i32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(value)) => *value,
        _ => 0,
    }
}

fn set_be_int(nbt: &mut Compound, key: &str, value: i32) {
    nbt.insert(key.into(), Tag::Int(value));
}

/// A saved long of the block entity's compound, 0 when absent.
fn be_long(nbt: &Compound, key: &str) -> i64 {
    match nbt.get(&key.into()) {
        Some(Tag::Long(value)) => *value,
        _ => 0,
    }
}

fn set_be_long(nbt: &mut Compound, key: &str, value: i64) {
    nbt.insert(key.into(), Tag::Long(value));
}

/// The saved active recipe id (`CrafterComponent.readNbt` writes it as a string and looks it up
/// again on load); a recipe the table no longer holds is no run.
fn be_recipe(nbt: &Compound) -> Option<&'static str> {
    match nbt.get(&"activeRecipe".into()) {
        Some(Tag::String(value)) => {
            let id = value.to_string_lossy();
            recipe(&id).map(|found| found.id)
        }
        _ => None,
    }
}

fn set_be_recipe(nbt: &mut Compound, id: Option<&str>) {
    match id {
        Some(id) => {
            nbt.insert("activeRecipe".into(), Tag::String(id.into()));
        }
        None => {
            nbt.remove(&"activeRecipe".into());
        }
    }
}

/// The saved machine; a fresh compound is a fresh machine.
fn state(nbt: &Compound) -> Canning {
    Canning::from_saved(&Saved {
        energy: be_int(nbt, "energy"),
        used_eu: be_long(nbt, "usedEnergy"),
        recipe_energy: be_long(nbt, "recipeEnergy"),
        recipe_max_eu: be_long(nbt, "recipeMaxEu"),
        efficiency: be_int(nbt, "efficiencyTicks"),
        max_efficiency: be_int(nbt, "maxEfficiencyTicks"),
        active: be_recipe(nbt),
    })
}

/// Writes the machine back under upstream's own keys, so a reload resumes the run.
fn store(nbt: &mut Compound, machine: &Canning) {
    let saved = machine.saved();
    set_be_int(nbt, "energy", saved.energy);
    set_be_long(nbt, "usedEnergy", saved.used_eu);
    set_be_long(nbt, "recipeEnergy", saved.recipe_energy);
    set_be_long(nbt, "recipeMaxEu", saved.recipe_max_eu);
    set_be_int(nbt, "efficiencyTicks", saved.efficiency);
    set_be_int(nbt, "maxEfficiencyTicks", saved.max_efficiency);
    set_be_recipe(nbt, saved.active);
}

// ---------------------------------------------------------------------------
// The command
// ---------------------------------------------------------------------------

/// Answers the command's source, as vanilla's success feedback does.
fn say(host: &mut dyn ServerHost, line: impl Into<String>) {
    let _ = host.commands().feedback(Text::literal(line.into()));
}

/// The block position argument.
fn block_pos(command: &CommandInvocation, name: &str) -> Option<[i32; 3]> {
    match command.argument(name)? {
        CommandArgumentValue::BlockPos(pos) => Some(*pos),
        _ => None,
    }
}

/// The integer argument of a usage whose parser already validated it.
fn integer(command: &CommandInvocation, name: &str) -> Option<i32> {
    match command.argument(name)? {
        CommandArgumentValue::Integer(value) => Some(*value),
        _ => None,
    }
}

/// The block entity the command's `pos` names, when the block there is this mod's machine, in the
/// command's own execution level. The block's id decides, not the block entity type's (which is
/// `…_block_entity`, so the host does not skip the entity it creates).
fn machine_at(
    host: &dyn Host,
    command: &CommandInvocation,
    pos: [i32; 3],
) -> Option<BlockEntityRef> {
    let dimension = command.dimension.id(host)?;
    let level = host.level(&dimension)?;
    let block = host.block_key(MACHINE_ID)?;
    if level.block(host, pos) != Some(block) {
        return None;
    }
    host.block_entity(level, pos)
}

/// The machine's info line: its buffer, its two tanks, its four slots, its run and its overclock.
fn info_line(host: &dyn Host, entity: BlockEntityRef, pos: [i32; 3]) -> Option<String> {
    let nbt = entity.data(host)?;
    let status: Status = state(&nbt).status();
    let tanks = read_tanks(&nbt);
    let now = entity
        .level(host)
        .and_then(|level| level.game_time(host))
        .unwrap_or(0);
    let active = status.active.unwrap_or("none");
    let eu = status.energy / FE_PER_EU;
    let fe_per_tick = status.recipe_max_eu * i64::from(FE_PER_EU);
    let tank = |index: usize| match (tanks[index].fluid.as_deref(), tanks[index].amount) {
        (Some(fluid), amount) => format!("{amount} mB of {fluid}"),
        (None, _) => "empty".to_owned(),
    };
    let slots: Vec<String> = (0..SLOTS)
        .map(
            |index| match entity.item_slot(host, index as u32).ok().flatten() {
                Some(stack) => format!("{index}={}", slot_text(host, &stack)),
                None => format!("{index}=empty"),
            },
        )
        .collect();
    Some(format!(
        "{MACHINE_ID} at {},{},{}: {}/{} FE ({} EU), in: {}, out: {}, slots [{}], progress {}/1000, {fe_per_tick} FE/t, efficiency {}/{}, active {active}, t={now}",
        pos[0],
        pos[1],
        pos[2],
        status.energy,
        CAPACITY_FE,
        eu,
        tank(INPUT_TANK),
        tank(OUTPUT_TANK),
        slots.join(", "),
        status.progress_permille,
        status.efficiency,
        status.max_efficiency,
    ))
}

/// `/extended_industrialization info <pos>`: what the machine holds, its run and its overclock.
fn report(host: &mut dyn ServerHost, command: &CommandInvocation) {
    let Some(pos) = block_pos(command, "pos") else {
        say(host, "Usage: /extended_industrialization info <x> <y> <z>");
        return;
    };
    if let Some(entity) = machine_at(host, command, pos) {
        let base: &dyn Host = host;
        let line = info_line(base, entity, pos).unwrap_or_else(|| "No block entity there.".into());
        say(host, line);
        return;
    }
    if let Some((spec, entity)) = panel_at(host, command, pos) {
        let base: &dyn Host = host;
        match panel_line(base, spec, entity, pos) {
            Some(line) => say(host, line),
            None => say(host, "No block entity there."),
        }
        return;
    }
    if let Some((spec, entity)) = boiler_at(host, command, pos) {
        let base: &dyn Host = host;
        match boiler_line(base, spec, entity, pos) {
            Some(line) => say(host, line),
            None => say(host, "No block entity there."),
        }
        return;
    }
    say(
        host,
        "That block entity is not one of this mod's machines (an electric canning machine, a solar panel or a solar boiler).",
    );
}

/// `/extended_industrialization energy <amount> <x> <y> <z>`: the harness control. It refuses a
/// block entity that is not this machine, so another mod's data is never touched.
fn set_energy(host: &mut dyn ServerHost, command: &CommandInvocation) {
    let (Some(pos), Some(amount)) = (block_pos(command, "pos"), integer(command, "amount")) else {
        say(
            host,
            "Usage: /extended_industrialization energy <amount> <x> <y> <z>",
        );
        return;
    };
    let Some(entity) = machine_at(host, command, pos) else {
        say(
            host,
            "That block entity is not an electric canning machine; nothing was changed.",
        );
        return;
    };
    let base: &dyn Host = host;
    let Some(nbt) = entity.data(base) else {
        say(host, "No block entity there.");
        return;
    };
    let mut machine = state(&nbt);
    machine.energy = 0;
    let after = machine.insert_fe(amount.max(0));
    let mut patch = Compound::new();
    set_be_int(&mut patch, "energy", after);
    if entity.merge_data(host, patch).is_err() {
        say(host, "No block entity there.");
        return;
    }
    say(host, format!("Energy set to {after} FE."));
}

/// `/extended_industrialization fluid <amount> <x> <y> <z>`: fills the input tank with water
/// **through the declared fluid capability**, as a pipe would, so the command fails if the block
/// does not publish its tank.
fn fill_water(host: &mut dyn ServerHost, command: &CommandInvocation) {
    let (Some(pos), Some(amount)) = (block_pos(command, "pos"), integer(command, "amount")) else {
        say(
            host,
            "Usage: /extended_industrialization fluid <amount> <x> <y> <z>",
        );
        return;
    };
    let want = u32::try_from(amount.max(0)).unwrap_or(0);
    if want == 0 {
        say(host, "Nothing was inserted.");
        return;
    }
    let base: &dyn Host = host;
    if machine_at(base, command, pos).is_none() && boiler_at(base, command, pos).is_none() {
        say(
            host,
            "That block entity is not one of this mod's water machines; nothing was changed.",
        );
        return;
    }
    let Some(key) = host.fluid_key(WATER) else {
        say(host, "This game has no water.");
        return;
    };
    let Some(level) = host.level(host.dimension()) else {
        say(host, "No level here.");
        return;
    };
    let Some(tanks) = level.capability(host, &FLUIDS, pos, Some(Direction::Up)) else {
        say(host, "That block has no fluid tank.");
        return;
    };
    let resource = FluidResource::of(&FluidStack::new(key, 1));
    let inserted = host
        .transaction(|host, tx| Ok::<u32, ()>(tanks.insert(host, tx, INPUT_TANK, &resource, want)))
        .unwrap_or(0);
    say(
        host,
        format!("Inserted {inserted} mB of {WATER} into tank {INPUT_TANK}."),
    );
}

/// A `word` argument, as the dispatcher parsed it.
fn word<'a>(command: &'a CommandInvocation, name: &str) -> Option<&'a str> {
    match command.argument(name)? {
        CommandArgumentValue::String(value) => Some(value.as_str()),
        _ => None,
    }
}

/// The side a drain is asked for, as `/extended_industrialization drain` names it.
fn face_of(name: &str) -> Option<Direction> {
    match name {
        "down" => Some(Direction::Down),
        "up" => Some(Direction::Up),
        "north" => Some(Direction::North),
        "south" => Some(Direction::South),
        "west" => Some(Direction::West),
        "east" => Some(Direction::East),
        _ => None,
    }
}

/// The panel at `pos`, when the block there is one of the three solar panels, and the block
/// entity behind it.
fn panel_at(
    host: &dyn Host,
    command: &CommandInvocation,
    pos: [i32; 3],
) -> Option<(&'static PanelSpec, BlockEntityRef)> {
    let dimension = command.dimension.id(host)?;
    let level = host.level(&dimension)?;
    let id = level.block(host, pos)?.id(host);
    let spec = panel(&id)?;
    let entity = host.block_entity(level, pos)?;
    Some((spec, entity))
}

/// A panel's info line: its buffer, the cell and its wear, the water, the sky and the rate this
/// light gives.
fn panel_line(
    host: &dyn Host,
    spec: &PanelSpec,
    entity: BlockEntityRef,
    pos: [i32; 3],
) -> Option<String> {
    let nbt = entity.data(host)?;
    let panel = Panel::from_energy(be_int(&nbt, "energy"), spec.tier);
    let tank = read_panel_tank(&nbt);
    let water = panel_water(&tank);
    let stack = entity.item_slot(host, 0).ok().flatten();
    let cell = stack.as_ref().and_then(|stack| cell_in_slot(host, stack));
    let cell_id = stack.as_ref().map(|stack| stack.item().id(host));
    let level = entity.level(host);
    let sun = level.map_or_else(|| Sun::at(0).blocked(), |level| sun_at(host, level, pos));
    let now = level.and_then(|level| level.game_time(host)).unwrap_or(0);
    let status = panel.status(cell, sun, water, spec.tier);
    let cell_text = match (cell_id, status.cell) {
        (Some(id), Some(held)) => format!(
            "{id} ({}) {}/{} left, {} EU/t, match {}",
            held.spec.tier.id(),
            held.remaining(),
            held.spec.lifetime_ticks,
            held.spec.eu_per_tick,
            yes_no(status.cell_matches),
        ),
        _ => "none".to_owned(),
    };
    let water_text = match water {
        Water::Distilled => format!("distilled water {} mB", tank.amount),
        // The panel's tank is locked to distilled water, so plain water is not a state the panel
        // reaches; if a pipe puts some in anyway the readout says so rather than lying.
        Water::Plain => format!(
            "plain water {} mB (the panel wants distilled water)",
            tank.amount
        ),
        Water::None => "empty (distilled water is not a fluid in this pack)".to_owned(),
    };
    let weather = match status.sun.weather_now() {
        Weather::Clear => "no rain, no storm",
        Weather::Raining => "rain",
        Weather::Thundering => "storm",
    };
    Some(format!(
        "{} at {},{},{}: {}/{} FE ({} EU), cell {cell_text}, water {water_text}, sunlight {} sky {} {weather}, rate {} FE/t, t={now}",
        spec.id,
        pos[0],
        pos[1],
        pos[2],
        status.energy,
        status.capacity_fe,
        status.eu,
        status.sun.time(),
        yes_no(status.sun.sky() == Sky::Clear),
        status.rate_fe,
    ))
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

/// `/extended_industrialization drain <amount> <x> <y> <z> <face>`: the harness control that drains
/// a machine's FE **through the declared energy capability**, from the named side, as a cable
/// would. It refuses a side the block does not offer, so the capability's own face rules are
/// visible: a canning machine takes no drain on any side, and a solar panel offers every side but
/// the top.
fn drain_energy(host: &mut dyn ServerHost, command: &CommandInvocation) {
    let (Some(pos), Some(amount), Some(face)) = (
        block_pos(command, "pos"),
        integer(command, "amount"),
        word(command, "face"),
    ) else {
        say(
            host,
            "Usage: /extended_industrialization drain <amount> <x> <y> <z> <face>",
        );
        return;
    };
    let Some(direction) = face_of(face) else {
        say(
            host,
            format!("Unknown face '{face}': down, up, north, south, west or east."),
        );
        return;
    };
    let base: &dyn Host = host;
    if machine_at(base, command, pos).is_none()
        && panel_at(base, command, pos).is_none()
        && boiler_at(base, command, pos).is_none()
    {
        say(
            host,
            "That block entity is not one of this mod's machines; nothing was changed.",
        );
        return;
    }
    let want = u32::try_from(amount.max(0)).unwrap_or(0);
    if want == 0 {
        say(host, "Nothing was extracted.");
        return;
    }
    if host.level(host.dimension()).is_none() {
        say(host, "No level here.");
        return;
    }
    let Some(level) = host.level(host.dimension()) else {
        say(host, "No level here.");
        return;
    };
    let Some(battery) = level.capability(host, &ENERGY, pos, Some(direction)) else {
        say(
            host,
            format!("That block has no energy on its {face} face; nothing was extracted."),
        );
        return;
    };
    let got = host
        .transaction(|host, tx| Ok::<u32, ()>(battery.extract(host, tx, want)))
        .unwrap_or(0);
    say(host, format!("Extracted {got} FE."));
}

/// `/extended_industrialization fluiddrain <amount> <x> <y> <z> <face>`: the harness control that
/// drains a machine's output tank **through the declared fluid capability**, from the named side,
/// as a pipe would. It is the boiler's assertion path: the steam must be readable by a capability
/// client, not only by this mod's own counter.
fn drain_fluid(host: &mut dyn ServerHost, command: &CommandInvocation) {
    let (Some(pos), Some(amount), Some(face)) = (
        block_pos(command, "pos"),
        integer(command, "amount"),
        word(command, "face"),
    ) else {
        say(
            host,
            "Usage: /extended_industrialization fluiddrain <amount> <x> <y> <z> <face>",
        );
        return;
    };
    let Some(direction) = face_of(face) else {
        say(
            host,
            format!("Unknown face '{face}': down, up, north, south, west or east."),
        );
        return;
    };
    let ours = {
        let base: &dyn Host = host;
        machine_at(base, command, pos).is_some()
            || panel_at(base, command, pos).is_some()
            || boiler_at(base, command, pos).is_some()
    };
    if !ours {
        say(
            host,
            "That block entity is not one of this mod's machines; nothing was changed.",
        );
        return;
    }
    let Some(level) = host.level(host.dimension()) else {
        say(host, "No level here.");
        return;
    };
    let Some(tanks) = level.capability(host, &FLUIDS, pos, Some(direction)) else {
        say(
            host,
            format!("That block has no fluid tank on its {face} face; nothing was extracted."),
        );
        return;
    };
    let Some(resource) = tanks.resource(host, OUTPUT_TANK) else {
        say(host, "The output tank is empty; nothing was extracted.");
        return;
    };
    let name = fluid_name(&*host, &resource);
    let want = u32::try_from(amount.max(0)).unwrap_or(0);
    let available = tanks.amount(host, OUTPUT_TANK);
    let asked = want.min(available);
    let got = host
        .transaction(|host, tx| {
            Ok::<u32, ()>(tanks.extract(host, tx, OUTPUT_TANK, &resource, asked))
        })
        .unwrap_or(0);
    say(
        host,
        format!("Extracted {got} mB of {name} from tank {OUTPUT_TANK}."),
    );
}

/// The fluid a capability resource names, for the reply.
fn fluid_name(host: &dyn Host, resource: &FluidResource) -> String {
    match *resource.fluid() {
        FluidIdentity::Resolved(key) => key.id(host),
        FluidIdentity::Unresolved(unresolved) => unresolved.id(host),
        _ => "unknown fluid".to_owned(),
    }
}

/// `/extended_industrialization calcify <ticks> <x> <y> <z>`: the harness control that sets a
/// boiler's calcification so the three-hour curve can be asked about in one command. The axe's
/// reset is the gameplay path and is proven in the same run.
fn set_calcification(host: &mut dyn ServerHost, command: &CommandInvocation) {
    let (Some(pos), Some(ticks)) = (block_pos(command, "pos"), integer(command, "ticks")) else {
        say(
            host,
            "Usage: /extended_industrialization calcify <ticks> <x> <y> <z>",
        );
        return;
    };
    let base: &dyn Host = host;
    let Some((_, entity)) = boiler_at(base, command, pos) else {
        say(
            host,
            "That block entity is not a solar boiler; nothing was changed.",
        );
        return;
    };
    let ticks = Calcification::from_ticks(i64::from(ticks)).ticks();
    let mut patch = Compound::new();
    set_be_long(&mut patch, "calcification_ticks", ticks);
    if entity.merge_data(host, patch).is_err() {
        say(host, "No block entity there.");
        return;
    }
    say(host, format!("Calcification set to {ticks} ticks."));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::BASE_EU;

    #[test]
    fn the_container_is_the_jars_two_inputs_and_two_outputs() {
        let container = container();
        assert_eq!(container.slots, 4);
        assert_eq!(container.inputs, vec![0, 1]);
        assert_eq!(container.outputs, vec![2, 3]);
        assert!(container.menu.is_none(), "no GUI in this slice");
        assert_eq!(container.faces.len(), 6);
        for face in &container.faces {
            assert_eq!(*face, vec![0, 1, 2, 3], "every face reaches every slot");
        }
    }

    #[test]
    fn the_tanks_are_16_buckets_each_and_only_the_first_takes_a_fill() {
        let tanks = tanks();
        assert_eq!(tanks.tanks, vec![16_000, 16_000]);
        assert_eq!(tanks.inputs, vec![0]);
        assert_eq!(tanks.outputs, vec![1]);
        assert_eq!(tanks.faces.len(), 6);
        for face in &tanks.faces {
            assert_eq!(*face, vec![0, 1]);
        }
    }

    #[test]
    fn the_buffer_is_insert_only_and_32_000_fe() {
        let battery = battery();
        assert_eq!(battery.capacity, 32_000);
        assert_eq!(battery.max_insert, 32_000);
        assert_eq!(battery.max_extract, 0);
        assert_eq!(battery.insert_faces, [true; 6]);
        assert_eq!(battery.extract_faces, [false; 6]);
        assert_eq!(
            i64::from(BASE_EU) * i64::from(FE_PER_EU),
            80,
            "the LV base rate in FE"
        );
    }

    #[test]
    fn the_tanks_round_trip_through_the_saved_compound() {
        let mut nbt = Compound::new();
        let tanks = [
            Tank {
                fluid: Some(WATER.to_owned()),
                amount: 650,
            },
            Tank::default(),
        ];
        write_tanks(&mut nbt, &tanks);
        assert_eq!(read_tanks(&nbt), tanks);
        // The empty tank is saved as `minecraft:empty`, so the list keeps its two entries.
        let Some(Tag::List(entries)) = nbt.get(&"fluids".into()) else {
            panic!("no fluids list");
        };
        assert_eq!(entries.len(), 2);
        let Some(Tag::Compound(second)) = entries.get(1) else {
            panic!("no second tank");
        };
        assert_eq!(
            second.get(&"Fluid".into()),
            Some(&Tag::String("minecraft:empty".into()))
        );
    }

    #[test]
    fn the_saved_machine_round_trips_under_upstreams_keys() {
        let machine = Canning {
            energy: 12_340,
            used_eu: 16,
            recipe_energy: 200,
            recipe_max_eu: 8,
            efficiency: 3,
            max_efficiency: 72,
            active: Some(
                "extended_industrialization:canning_machine/filling/minecraft/water_bottle",
            ),
        };
        let mut nbt = Compound::new();
        store(&mut nbt, &machine);
        assert_eq!(state(&nbt), machine);
        assert_eq!(be_int(&nbt, "energy"), 12_340);
        assert_eq!(be_long(&nbt, "usedEnergy"), 16);
    }

    #[test]
    fn a_saved_machine_whose_recipe_is_gone_starts_cold() {
        let mut nbt = Compound::new();
        set_be_int(&mut nbt, "energy", 5_000);
        set_be_long(&mut nbt, "usedEnergy", 100);
        set_be_long(&mut nbt, "recipeEnergy", 200);
        nbt.insert(
            "activeRecipe".into(),
            Tag::String("extended_industrialization:canning_machine/gone".into()),
        );
        let machine = state(&nbt);
        assert_eq!(machine.active, None);
        assert_eq!(machine.used_eu, 0);
        assert_eq!(machine.energy, 5_000);
    }

    #[test]
    fn a_plain_potion_carries_no_potion_component_and_a_water_one_names_it() {
        // Without a game there is no item key, so the component reader is exercised through the
        // stack's own patch: a plain stack has none, a water bottle's patch names the potion.
        let mut patch = Compound::new();
        let mut contents = Compound::new();
        contents.insert("potion".into(), Tag::String("minecraft:water".into()));
        patch.insert(POTION_CONTENTS.into(), Tag::Compound(contents));
        assert_eq!(
            patch
                .get(&POTION_CONTENTS.into())
                .and_then(|tag| match tag {
                    Tag::Compound(contents) => contents.get(&"potion".into()).cloned(),
                    _ => None,
                }),
            Some(Tag::String("minecraft:water".into()))
        );
    }

    // -----------------------------------------------------------------------
    // The solar panels (slice 2)
    // -----------------------------------------------------------------------

    /// The component the LV cell's item declaration carries.
    fn lv_cell_tag() -> Tag {
        let mut cell = Compound::new();
        cell.insert("tier".into(), Tag::String("lv".into()));
        cell.insert("eu_per_tick".into(), Tag::Int(32));
        cell.insert("lifetime_ticks".into(), Tag::Int(12_000));
        cell.insert("minimum_efficiency".into(), Tag::Double(0.0f64.to_bits()));
        Tag::Compound(cell)
    }

    #[test]
    fn the_component_types_the_content_needs_are_registered() {
        assert_eq!(
            component_type_ids(),
            [CELL_COMPONENT, SOLAR_TICKS],
            "a content item can only set a type a native mod registered"
        );
        assert_eq!(
            CELL_COMPONENT,
            "extended_industrialization:photovoltaic_cell"
        );
        assert_eq!(SOLAR_TICKS, "extended_industrialization:solar_ticks");
    }

    #[test]
    fn a_cells_component_decodes_the_jars_numbers() {
        let spec = cell_from_tag(&lv_cell_tag()).expect("the LV cell");
        assert_eq!(spec.tier, PanelTier::Lv);
        assert_eq!(spec.eu_per_tick, 32);
        assert_eq!(spec.lifetime_ticks, 12_000);
        assert_eq!(spec.minimum_efficiency, 0.0);

        // The item report writes a number as Int, Long or Double: all three read.
        let mut long = Compound::new();
        long.insert("tier".into(), Tag::String("hv".into()));
        long.insert("eu_per_tick".into(), Tag::Long(512));
        long.insert("lifetime_ticks".into(), Tag::Long(12_000));
        long.insert("minimum_efficiency".into(), Tag::Float(0.25f32.to_bits()));
        let hv = cell_from_tag(&Tag::Compound(long)).expect("the HV cell");
        assert_eq!(hv.tier, PanelTier::Hv);
        assert_eq!((hv.eu_per_tick, hv.minimum_efficiency), (512, 0.25));
    }

    #[test]
    fn a_component_that_is_no_cell_is_refused() {
        let mut no_tier = Compound::new();
        no_tier.insert("eu_per_tick".into(), Tag::Int(32));
        assert!(cell_from_tag(&Tag::Compound(no_tier)).is_none());

        let mut unknown_tier = Compound::new();
        unknown_tier.insert("tier".into(), Tag::String("sv".into()));
        unknown_tier.insert("eu_per_tick".into(), Tag::Int(32));
        unknown_tier.insert("lifetime_ticks".into(), Tag::Int(1));
        assert!(cell_from_tag(&Tag::Compound(unknown_tier)).is_none());

        let mut no_rate = Compound::new();
        no_rate.insert("tier".into(), Tag::String("lv".into()));
        no_rate.insert("eu_per_tick".into(), Tag::Int(0));
        no_rate.insert("lifetime_ticks".into(), Tag::Int(1));
        assert!(
            cell_from_tag(&Tag::Compound(no_rate)).is_none(),
            "a rate must be > 0"
        );

        let mut bad_floor = Compound::new();
        bad_floor.insert("tier".into(), Tag::String("lv".into()));
        bad_floor.insert("eu_per_tick".into(), Tag::Int(32));
        bad_floor.insert("lifetime_ticks".into(), Tag::Int(1));
        bad_floor.insert("minimum_efficiency".into(), Tag::Double(1.5f64.to_bits()));
        assert!(
            cell_from_tag(&Tag::Compound(bad_floor)).is_none(),
            "the floor is 0..=1"
        );

        assert!(
            cell_from_tag(&Tag::String("lv".into())).is_none(),
            "not a compound"
        );
    }

    #[test]
    fn a_panels_container_is_one_input_slot_and_no_output() {
        let container = panel_container();
        assert_eq!(container.slots, 1, "one cell at a time");
        assert_eq!(container.inputs, vec![0]);
        assert!(container.outputs.is_empty(), "a panel gives no items back");
        assert!(container.menu.is_none());
        assert_eq!(container.faces.len(), 6);
        for face in &container.faces {
            assert_eq!(*face, vec![0], "every face reaches the cell slot");
        }
    }

    #[test]
    fn a_panels_tank_is_32_buckets_and_only_takes_a_fill() {
        let tanks = panel_tanks();
        assert_eq!(tanks.tanks, vec![32_000], "32 * FluidType.BUCKET_VOLUME");
        assert_eq!(tanks.inputs, vec![0]);
        assert!(tanks.outputs.is_empty(), "nothing drains the water");
        assert_eq!(tanks.faces.len(), 6);
        for face in &tanks.faces {
            assert_eq!(*face, vec![0]);
        }
    }

    #[test]
    fn a_panels_buffer_gives_but_takes_nothing_and_never_from_the_top() {
        for tier in PanelTier::ALL {
            let battery = panel_battery(tier);
            assert_eq!(battery.capacity, tier.capacity_fe());
            assert_eq!(battery.max_insert, 0, "a generator takes no FE in");
            assert_eq!(battery.max_extract, tier.capacity_fe());
            assert_eq!(battery.insert_faces, [false; 6]);
            assert_eq!(
                battery.extract_faces,
                [true, false, true, true, true, true],
                "every face but the top gives, as direction != UP ? extractable : null"
            );
            assert!(!battery.extract_faces[Direction::Up as usize]);
        }
        assert_eq!(panel_battery(PanelTier::Lv).capacity, 32_000);
        assert_eq!(panel_battery(PanelTier::Mv).capacity, 128_000);
        assert_eq!(panel_battery(PanelTier::Hv).capacity, 512_000);
    }

    #[test]
    fn the_panels_one_saved_tank_round_trips() {
        let mut nbt = Compound::new();
        write_panel_tank(
            &mut nbt,
            &Tank {
                fluid: Some(DISTILLED_WATER.to_owned()),
                amount: 31_999,
            },
        );
        assert_eq!(
            read_panel_tank(&nbt),
            Tank {
                fluid: Some(DISTILLED_WATER.to_owned()),
                amount: 31_999
            }
        );
        let mut empty = Compound::new();
        write_panel_tank(&mut empty, &Tank::default());
        assert_eq!(read_panel_tank(&empty), Tank::default());
        assert_eq!(panel_water(&Tank::default()), Water::None);
    }

    #[test]
    fn one_millibucket_of_distilled_water_is_the_watered_tick() {
        let mut tank = Tank {
            fluid: Some(DISTILLED_WATER.to_owned()),
            amount: 1,
        };
        assert_eq!(panel_water(&tank), Water::Distilled);
        assert!(take_one_mb(&mut tank), "one millibucket was there");
        assert_eq!(tank.amount, 0);
        assert_eq!(tank.fluid, None, "a spent tank keeps no fluid label");
        assert!(!take_one_mb(&mut tank), "nothing left to draw");
        assert_eq!(panel_water(&tank), Water::None);
    }

    #[test]
    fn a_boiler_declares_two_tanks_of_its_tier_and_only_the_second_drains() {
        for tier in BoilerTier::ALL {
            let tanks = boiler_tanks(tier);
            assert_eq!(tanks.tanks, vec![tier.tank_capacity_mb(); 2], "{tier:?}");
            assert_eq!(tanks.inputs, vec![INPUT_TANK]);
            assert_eq!(tanks.outputs, vec![OUTPUT_TANK]);
            for faces in &tanks.faces {
                assert_eq!(faces, &vec![INPUT_TANK, OUTPUT_TANK]);
            }
        }
        assert_eq!(boiler_tanks(BoilerTier::Bronze).tanks[0], 8_000);
        assert_eq!(boiler_tanks(BoilerTier::Steel).tanks[0], 16_000);
    }

    #[test]
    fn a_boilers_tanks_round_trip_at_its_own_size() {
        let mut nbt = Compound::new();
        let tanks = [
            Tank {
                fluid: Some(WATER.to_owned()),
                amount: 7_999,
            },
            Tank {
                fluid: Some(STEAM.to_owned()),
                amount: 8_002,
            },
        ];
        write_tanks_capped(&mut nbt, &tanks, 8_000);
        let read = read_tanks_capped(&nbt, 8_000);
        assert_eq!(read[INPUT_TANK].amount, 7_999);
        assert_eq!(read[INPUT_TANK].fluid.as_deref(), Some(WATER));
        assert_eq!(
            read[OUTPUT_TANK].amount, 8_000,
            "a steel-sized amount is clamped on a bronze boiler"
        );
        assert_eq!(read[OUTPUT_TANK].fluid.as_deref(), Some(STEAM));
        let mut empty = Compound::new();
        write_tanks_capped(&mut empty, &[Tank::default(), Tank::default()], 8_000);
        assert_eq!(
            read_tanks_capped(&empty, 8_000),
            [Tank::default(), Tank::default()]
        );
    }

    #[test]
    fn the_boiler_reads_its_two_water_types_and_nothing_else() {
        let water = |fluid: &str, amount| Tank {
            fluid: Some(fluid.to_owned()),
            amount,
        };
        assert_eq!(boiler_water(&water(WATER, 5)), Water::Plain);
        assert_eq!(boiler_water(&water(DISTILLED_WATER, 5)), Water::Distilled);
        assert_eq!(boiler_water(&water(WATER, 0)), Water::None);
        assert_eq!(boiler_water(&water("minecraft:lava", 5)), Water::None);
        assert_eq!(boiler_water(&Tank::default()), Water::None);
    }

    #[test]
    fn the_boilers_steam_tank_holds_the_declared_steam_and_refuses_another_fluid() {
        let mut view = BoilerView {
            tanks: [Tank::default(), Tank::default()],
            capacity: 8_000,
        };
        assert_eq!(view.water(), Water::None);
        assert_eq!(view.water_amount(), 0);
        assert_eq!(view.take_water(1), 0, "nothing to take");
        assert_eq!(view.steam_room(), 8_000);
        assert_eq!(view.put_steam(4), 4);
        assert_eq!(view.steam(), 4);
        assert_eq!(view.steam_room(), 7_996);
        // Another fluid in the output tank: the boiler's own steam has no room.
        view.tanks[OUTPUT_TANK] = Tank {
            fluid: Some("minecraft:water".to_owned()),
            amount: 10,
        };
        assert_eq!(view.steam_room(), 0);
        assert_eq!(view.put_steam(4), 0);
        assert_eq!(view.steam(), 0, "water is not this boiler's steam");
    }

    #[test]
    fn the_boilers_saved_steam_buffer_is_the_jars_fluid_keyed_compound() {
        let mut nbt = Compound::new();
        set_be_steam_buffer(&mut nbt, 11);
        let Some(Tag::Compound(map)) = nbt.get(&"steamBuffer".into()) else {
            panic!("steamBuffer is a compound keyed by fluid id");
        };
        assert!(match map.get(&STEAM.into()) {
            Some(Tag::Long(value)) => *value == 11,
            _ => false,
        });
        assert_eq!(be_steam_buffer(&nbt), 11);
        set_be_steam_buffer(&mut nbt, 0);
        assert_eq!(be_steam_buffer(&nbt), 0);
        assert!(
            !nbt.contains_key(&"steamBuffer".into()),
            "zero is not saved"
        );
    }

    #[test]
    fn the_faces_a_drain_may_name_are_the_six_sides() {
        assert_eq!(face_of("up"), Some(Direction::Up));
        assert_eq!(face_of("down"), Some(Direction::Down));
        assert_eq!(face_of("north"), Some(Direction::North));
        assert_eq!(face_of("east"), Some(Direction::East));
        assert_eq!(face_of("sideways"), None);
    }
}
