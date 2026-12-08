//! Host registration (lane s0-seam-hosts; docs/addon-api.md, seam 4).
//!
//! An addon's own blocks and items that AE2 runs as variants of its own hosts: a pattern provider or interface with
//! N slots (ExtendedAE's extended ones, AdvancedAE's), a bus part that moves faster or takes other cards, a storage
//! cell AE2 doesn't make (an infinity cell), crafting CPU blocks (AdvancedAE's quantum computer parts), and a
//! processing pattern that carries more than AE2's (AdvancedAE's directional pattern). The addon registers its blocks
//! and items itself (models, loot, recipes, names); these calls, made from the addon's `register` hook with its own
//! `Registrar`, give them AE2's block entity Part, storage, capabilities and part placement, and tell AE2's code what
//! each one is a variant of. AE2's code then runs them as its own: the same network node, ticks, screens and saves.
//!
//! A variant's menu: with AE2's slot count (9) it opens AE2's own screen; with another count the addon names its own
//! menu and draws it with `menu`'s helpers (AE2's button ids and slot layout stay the same).
//!
//! Mirrors: `appeng.helpers.patternprovider.PatternProviderLogicHost` and `PatternProviderLogic(IManagedGridNode,
//! host, patternInventorySize)`, `appeng.helpers.InterfaceLogicHost`, `appeng.api.parts.PartModels` /
//! `appeng.items.parts.PartItem`, `appeng.api.upgrades.Upgrades.add`, `appeng.api.storage.cells.ICellHandler` /
//! `StorageCells.addCellHandler` / `StorageCell`, `appeng.blockentity.crafting.CraftingBlockEntity` /
//! `ICraftingUnitType` (getStorageBytes, getAcceleratorThreads), `appeng.me.cluster.implementations.CraftingCPUCalculator`
//! (the cluster rule), `appeng.api.crafting.PatternDetailsHelper.registerDecoder` / `IPatternDetailsDecoder`
//! (a pattern item AE2 decodes), `appeng.api.crafting.IPatternDetails.pushInputsToExternalInventory` (where inputs go).

use super::{Actionable, AeKey, ApiError, Pos};
use crate::core::{BasicCellInventory, CellState, CellType, KeyCounter};
use mod_api::{BlockClick, Direction, Host, ItemStack, Registrar, ServerHost};
use std::sync::Mutex;

static HOSTS: Mutex<Vec<HostSpec>> = Mutex::new(Vec::new());
static PART_USES: Mutex<Vec<(&'static str, PartUseFn)>> = Mutex::new(Vec::new());
static CPU_BLOCKS: Mutex<Vec<(&'static str, CpuRole)>> = Mutex::new(Vec::new());
static CELL_HANDLERS: Mutex<Vec<&'static dyn CellHandler>> = Mutex::new(Vec::new());
static CLUSTER_RULES: Mutex<Vec<&'static dyn ClusterRule>> = Mutex::new(Vec::new());
static PATTERN_EXTS: Mutex<Vec<&'static dyn PatternExtension>> = Mutex::new(Vec::new());
static BUS_LOGICS: Mutex<Vec<(&'static str, &'static dyn BusLogic)>> = Mutex::new(Vec::new());

const BUILTIN_CELLS: &[&str] = &[
    "ae2:item_storage_cell_1k",
    "ae2:item_storage_cell_4k",
    "ae2:item_storage_cell_16k",
    "ae2:item_storage_cell_64k",
    "ae2:item_storage_cell_256k",
    "ae2:fluid_storage_cell_1k",
    "ae2:fluid_storage_cell_4k",
    "ae2:fluid_storage_cell_16k",
    "ae2:fluid_storage_cell_64k",
    "ae2:fluid_storage_cell_256k",
    "ae2:creative_item_cell",
    "ae2:creative_fluid_cell",
    "ae2:portable_item_cell_1k",
    "ae2:portable_item_cell_4k",
    "ae2:portable_item_cell_16k",
    "ae2:portable_item_cell_64k",
    "ae2:portable_item_cell_256k",
    "ae2:portable_fluid_cell_1k",
    "ae2:portable_fluid_cell_4k",
    "ae2:portable_fluid_cell_16k",
    "ae2:portable_fluid_cell_64k",
    "ae2:portable_fluid_cell_256k",
    "ae2:matter_cannon",
    "ae2:color_applicator",
];

const BUILTIN_PATTERNS: &[&str] = &[
    "ae2:crafting_pattern",
    "ae2:processing_pattern",
    "ae2:smithing_table_pattern",
    "ae2:stonecutting_pattern",
];

impl HostKind {
    fn base_id(self) -> &'static str {
        match self {
            Self::PatternProvider { .. } => "ae2:pattern_provider",
            Self::PatternProviderPart { .. } => "ae2:cable_pattern_provider",
            Self::Interface { .. } => "ae2:interface",
            Self::InterfacePart { .. } => "ae2:cable_interface",
            Self::ImportBus => "ae2:import_bus",
            Self::ExportBus => "ae2:export_bus",
            Self::TerminalPart | Self::PatternAccessTerminal => "ae2:pattern_access_terminal",
            Self::StorageBus => "ae2:storage_bus",
            Self::LevelEmitter => "ae2:level_emitter",
            Self::FormationPlane => "ae2:formation_plane",
        }
    }

    fn base_menu(self) -> &'static str {
        match self {
            Self::PatternProvider { .. } | Self::PatternProviderPart { .. } => "ae2:pattern_provider",
            Self::Interface { .. } | Self::InterfacePart { .. } => "ae2:interface",
            Self::ImportBus => "ae2:import_bus",
            Self::ExportBus => "ae2:export_bus",
            Self::TerminalPart | Self::PatternAccessTerminal => "ae2:pattern_access_terminal",
            Self::StorageBus | Self::FormationPlane => "ae2:storage_bus",
            Self::LevelEmitter => "ae2:level_emitter",
        }
    }

    fn is_part(self) -> bool {
        matches!(
            self,
            Self::PatternProviderPart { .. } | Self::InterfacePart { .. } | Self::ImportBus
                | Self::ExportBus
                | Self::TerminalPart
                | Self::PatternAccessTerminal
                | Self::StorageBus
                | Self::LevelEmitter
                | Self::FormationPlane
        )
    }

    /// Whether it stands as a block of its own: a block variant, or a terminal part's flat form.
    fn has_block(self) -> bool {
        !self.is_part() || matches!(self, Self::TerminalPart | Self::PatternAccessTerminal)
    }

    fn slots(self) -> Option<usize> {
        match self {
            Self::PatternProvider { slots }
            | Self::PatternProviderPart { slots }
            | Self::Interface { slots }
            | Self::InterfacePart { slots } => Some(slots),
            Self::ImportBus
            | Self::ExportBus
            | Self::TerminalPart
            | Self::PatternAccessTerminal
            | Self::StorageBus
            | Self::LevelEmitter
            | Self::FormationPlane => None,
        }
    }
}

fn validate_host_spec(spec: &HostSpec) -> Result<(), ApiError> {
    if spec.id.is_empty() {
        return Err(ApiError::Invalid("host id must not be empty".to_owned()));
    }
    if spec.speed == 0 {
        return Err(ApiError::Invalid(format!("host {} speed must be at least 1", spec.id)));
    }
    if let Some(p) = spec.idle_power
        && (!p.is_finite() || p < 0.0)
    {
        return Err(ApiError::Invalid(format!("host {} idle_power must be finite and non-negative", spec.id)));
    }
    match spec.kind {
        HostKind::PatternProviderPart { slots } | HostKind::InterfacePart { slots } => {
            if slots == 0 || slots > 9 {
                return Err(ApiError::Invalid(format!("part host {} slots must be in 1..=9", spec.id)));
            }
            if slots != 9 && spec.menu.is_none() {
                return Err(ApiError::Invalid(format!("host {} with {slots} slots requires a custom menu", spec.id)));
            }
        }
        HostKind::PatternProvider { slots } | HostKind::Interface { slots } => {
            if slots == 0 {
                return Err(ApiError::Invalid(format!("host {} slots must be at least 1", spec.id)));
            }
            if slots != 9 && spec.menu.is_none() {
                return Err(ApiError::Invalid(format!("host {} with {slots} slots requires a custom menu", spec.id)));
            }
        }
        HostKind::ImportBus | HostKind::ExportBus | HostKind::StorageBus | HostKind::LevelEmitter | HostKind::FormationPlane => {}
        HostKind::TerminalPart => {
            if spec.menu.is_some() {
                return Err(ApiError::Invalid(format!("terminal part {} opens its own menu through register_part_use", spec.id)));
            }
        }
        HostKind::PatternAccessTerminal => {
            if spec.menu.is_none() {
                return Err(ApiError::Invalid(format!("pattern access terminal {} requires a custom menu", spec.id)));
            }
        }
    }
    Ok(())
}

pub(crate) fn record_host(spec: HostSpec) -> Result<bool, ApiError> {
    validate_host_spec(&spec)?;
    if CPU_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(id, _)| *id == spec.id) {
        return Err(ApiError::AlreadyRegistered(spec.id.to_owned()));
    }
    let mut hosts = HOSTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = hosts.iter().find(|h| h.id == spec.id) {
        if *existing == spec {
            return Ok(false);
        }
        return Err(ApiError::AlreadyRegistered(spec.id.to_owned()));
    }
    hosts.push(spec);
    Ok(true)
}

fn record_cpu_block(block: &'static str, role: CpuRole) -> Result<bool, ApiError> {
    if block.is_empty() {
        return Err(ApiError::Invalid("cpu block id must not be empty".to_owned()));
    }
    match role {
        CpuRole::Storage { bytes } if bytes <= 0 => {
            return Err(ApiError::Invalid(format!("cpu storage block {block} bytes must be positive")));
        }
        CpuRole::Accelerator { threads } if threads <= 0 => {
            return Err(ApiError::Invalid(format!("cpu accelerator block {block} threads must be positive")));
        }
        _ => {}
    }
    if HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|h| h.id == block) {
        return Err(ApiError::AlreadyRegistered(block.to_owned()));
    }
    let mut cpus = CPU_BLOCKS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, existing)) = cpus.iter().find(|(id, _)| *id == block) {
        if *existing == role {
            return Ok(false);
        }
        return Err(ApiError::AlreadyRegistered(block.to_owned()));
    }
    cpus.push((block, role));
    Ok(true)
}

struct BasicCellAdapter {
    inv: BasicCellInventory,
    idle_drain: f64,
}

impl CellInventory for BasicCellAdapter {
    fn insert(&mut self, key: &AeKey, amount: i64, mode: Actionable) -> i64 {
        self.inv.insert(key, amount, mode)
    }

    fn extract(&mut self, key: &AeKey, amount: i64, mode: Actionable) -> i64 {
        self.inv.extract(key, amount, mode)
    }

    fn list(&self) -> Vec<(AeKey, i64)> {
        let mut out = KeyCounter::new();
        self.inv.available_stacks(&mut out);
        out.iter().map(|(k, a)| (k.clone(), a)).collect()
    }

    fn status(&self) -> CellStatus {
        match self.inv.status() {
            CellState::Absent | CellState::Empty => CellStatus::Empty,
            CellState::NotEmpty => CellStatus::NotEmpty,
            CellState::TypesFull => CellStatus::TypesFull,
            CellState::Full => CellStatus::Full,
        }
    }

    fn idle_drain(&self) -> f64 {
        self.idle_drain
    }

    fn persist(&mut self, stack: &mut ItemStack) -> bool {
        if let Some(contents) = self.inv.persist() {
            crate::cells::write_cell(stack, &contents);
            true
        } else {
            false
        }
    }
}

/// What an addon block or part item is a variant of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum HostKind {
    /// A pattern provider block (`ae2:pattern_provider`) with `slots` pattern slots (9 in AE2; any count).
    PatternProvider { slots: usize },
    /// A pattern provider part (`ae2:cable_pattern_provider`): at most 9 slots (a cable bus side holds 18: nine
    /// patterns and nine returns; see docs/addon-api.md, the cable bus limit).
    PatternProviderPart { slots: usize },
    /// An interface block (`ae2:interface`) with `slots` config and storage slots (9 in AE2).
    Interface { slots: usize },
    /// An interface part (`ae2:cable_interface`): at most 9 slots, as the provider part.
    InterfacePart { slots: usize },
    /// An import bus part (`ae2:import_bus`).
    ImportBus,
    /// An export bus part (`ae2:export_bus`).
    ExportBus,
    /// A display part (`ae2:pattern_access_terminal`'s node) with no AE2 menu: it opens through `register_part_use`.
    TerminalPart,
    /// A pattern access terminal part (`ae2:pattern_access_terminal`) with a menu of its own; AE2's server side
    /// serves it (its flat block form and cable bus placement, as `TerminalPart`).
    PatternAccessTerminal,
    /// A storage bus part (`ae2:storage_bus`): AE2's mount, container cache, priority and menu data.
    StorageBus,
    /// A storage level emitter part (`ae2:level_emitter`).
    LevelEmitter,
    /// A formation plane part (`ae2:formation_plane`); with a `BusLogic` it works from its own tick, not as storage.
    FormationPlane,
}

/// An addon block or part item and what it is.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct HostSpec {
    /// The addon's block id (a block variant) or part item id (a part variant).
    pub id: &'static str,
    pub kind: HostKind,
    /// The menu it opens; None: AE2's own (only with AE2's slot count).
    pub menu: Option<&'static str>,
    /// AE per tick it draws on its grid; None: as AE2's host.
    pub idle_power: Option<f64>,
    /// A bus's items (or buckets) a run, times AE2's for the same cards (ImportBusPart/ExportBusPart's
    /// getOperationsPerTick); 1 for AE2's pace. Buses only.
    pub speed: u32,
    /// Cards it takes beyond AE2's host's, and how many of each (Upgrades.add).
    pub extra_cards: &'static [(&'static str, usize)],
}

impl HostSpec {
    /// `id` as a `kind`, with AE2's menu (only valid with 9 slots), idle power and pace, and no extra cards.
    pub fn new(id: &'static str, kind: HostKind) -> Self {
        Self { id, kind, menu: None, idle_power: None, speed: 1, extra_cards: &[] }
    }

    pub fn with_menu(self, menu: &'static str) -> Self {
        Self { menu: Some(menu), ..self }
    }

    pub fn with_idle_power(self, ae: f64) -> Self {
        Self { idle_power: Some(ae), ..self }
    }

    pub fn with_speed(self, speed: u32) -> Self {
        Self { speed, ..self }
    }

    pub fn with_extra_cards(self, cards: &'static [(&'static str, usize)]) -> Self {
        Self { extra_cards: cards, ..self }
    }
}

/// Makes `spec.id` an AE2 host of its kind: for a block, AE2's block entity Part, storage (container, tanks, FE) and
/// capabilities on a block entity type of the addon's (`r`); for a part item, AE2's cable bus placement; for a
/// terminal part, both its flat block's Part and cable bus placement. Call it from the addon's `register` hook, after
/// registering the block or item. Refused for a taken id, a part with more than 9 slots, a slot count other than 9
/// without a menu, a terminal part with a menu, or a speed of 0.
pub fn register_host(r: &mut dyn Registrar, spec: HostSpec) -> Result<(), ApiError> {
    if !record_host(spec)? {
        return Ok(());
    }
    if spec.kind.has_block() {
        let kind = spec.id.split_once(':').map_or(spec.id, |(_, path)| path);
        crate::devices::register_device_blocks(r, kind, &[spec.id]);
    }
    if spec.kind.is_part() {
        crate::devices::register_part_items(r, &[spec.id]);
    }
    if !spec.kind.is_part() || spec.kind == HostKind::PatternAccessTerminal {
        crate::declare_storage_for(r, spec.id);
    }
    if let Some(menu) = spec.menu {
        crate::devices::register_menu(r, menu);
    }
    Ok(())
}

/// The pattern slots of a provider (AE2's or a variant's), the config slots of an interface; None for anything else.
pub fn host_slots(block: &str) -> Option<usize> {
    if let Some(spec) = HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.id == block) {
        return spec.kind.slots();
    }
    match block {
        "ae2:pattern_provider" | "ae2:cable_pattern_provider" | "ae2:interface" | "ae2:cable_interface" => Some(9),
        _ => None,
    }
}

// ---- Part use (IPart.onUseWithoutItem)

/// A terminal part's use: `node` is its grid node, `anchor` the block used; true takes the use, false passes it.
pub type PartUseFn = fn(host: &mut dyn ServerHost, player: u128, node: Pos, anchor: Pos) -> bool;

/// Lets a registered `TerminalPart` take a player's use: one function an id, registering it again is a no-op.
pub fn register_part_use(id: &'static str, f: PartUseFn) -> Result<(), ApiError> {
    if !HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|h| h.id == id && h.kind == HostKind::TerminalPart) {
        return Err(ApiError::Invalid(format!("{id} is not registered as a terminal part")));
    }
    let mut uses = PART_USES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, existing)) = uses.iter().find(|(i, _)| *i == id) {
        if *existing as usize == f as usize {
            return Ok(());
        }
        return Err(ApiError::AlreadyRegistered(id.to_owned()));
    }
    uses.push((id, f));
    Ok(())
}

// ---- Specialized buses (API 1.3; docs/addon-api.md §11)

/// A part's state as its tick sees it, read only.
pub struct PartView<'a> {
    pub(crate) block: &'a str,
    pub(crate) fields: &'a crate::util::Fields,
}

impl PartView<'_> {
    pub fn block(&self) -> &str {
        self.block
    }

    /// A declared setting (`BusLogic::settings`) as last written; None when never set.
    pub fn setting(&self, key: &str) -> Option<String> {
        match self.fields.nbt.get(&crate::util::java(&format!("x:{key}"))) {
            Some(mod_api::Tag::String(s)) => Some(s.to_string_lossy()),
            _ => None,
        }
    }

    /// The open config cells (capacity cards counted): key and amount.
    pub fn config(&self) -> Vec<Option<(AeKey, i64)>> {
        let (cells, open) = crate::parts::config_cells(self.block, self.fields);
        crate::parts::ghosts(&self.fields.nbt, cells).into_iter().take(open).collect()
    }

    /// The cards of `card` that count: installed, up to what the part takes.
    pub fn cards(&self, card: &str) -> usize {
        let (from, n) = crate::parts::upgrade_slots(self.block);
        let have: usize =
            self.fields.items.iter().skip(from).take(n).flatten().filter(|s| crate::cells::sid(s) == card).map(|s| s.count() as usize).sum();
        have.min(crate::parts::card_limit(self.block, card))
    }

    /// An AE2 part setting by its NBT name ("redstone", "schedule", "fuzzy", "access", "below", "drop_items", ...); 0 when unset.
    pub fn flag(&self, key: &str) -> i64 {
        crate::util::nbt_i64(&self.fields.nbt, key)
    }
}

/// One step of a specialized export run (ExportBusPart.doBusWork), taken in order until the run's operations are spent.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum ExportStep {
    /// AE2's move of `key`: up to the run's remaining operations of `amount_per_operation` units each, no fuzzy.
    Key(AeKey),
    /// PartPreciseExportBus: whole multiples of `batch` only, one batch or with `many` as many as the run, network and
    /// target allow; with a Crafting Card, a batch that did not move is requested.
    Batch { key: AeKey, batch: i64, many: bool },
}

/// A storage bus's compiled filter (IPartitionList and PreciseInventory), rebuilt from its settings each tick.
pub trait KeyRule: Send + Sync {
    /// IPartitionList.isEmpty: an empty rule passes every key, as AE2's empty config does.
    fn is_empty(&self) -> bool;
    /// IPartitionList.isListed; AE2's code applies the inverter card, not the rule.
    fn allows(&self, host: &dyn Host, key: &AeKey) -> bool;
    /// MEInventoryHandler.isPreferredStorageFor.
    fn prefers(&self, _host: &dyn Host, _key: &AeKey) -> bool {
        false
    }
    /// PreciseInventory.insert: the most of `key` it takes while the container holds `stored`.
    fn insert_cap(&self, _key: &AeKey, _stored: i64) -> i64 {
        i64::MAX
    }
    /// PreciseInventory.extract and getAvailableStacks: whether `key` is extractable and listed while `stored` is held.
    fn shows(&self, _key: &AeKey, _stored: i64) -> bool {
        true
    }
}

/// What a specialized part does differently from its AE2 base; every default is AE2's behaviour.
pub trait BusLogic: Send + Sync {
    /// The setting names `menu::send_part_setting` may write.
    fn settings(&self) -> &'static [&'static str] {
        &[]
    }
    /// The (total, open) config cells for `capacity` capacity cards; None: AE2's.
    fn config_cells(&self, _capacity: usize) -> Option<(usize, usize)> {
        None
    }
    /// Whether config cells keep amounts as an interface's do.
    fn config_amounts(&self) -> bool {
        false
    }
    /// Storage bus: the rule replacing AE2's config filter; the inverter, void card, access and filter-on-extract still apply.
    fn storage_rule(&self, _host: &dyn Host, _part: &PartView<'_>) -> Option<std::sync::Arc<dyn KeyRule>> {
        None
    }
    /// Whether `export_steps` needs the network's contents, built only then.
    fn wants_network(&self) -> bool {
        false
    }
    /// Export bus and active formation plane: the run's steps from the part and the network's contents; None: AE2's run.
    fn export_steps(&self, _host: &dyn Host, _part: &PartView<'_>, _network: &[(AeKey, i64)]) -> Option<Vec<ExportStep>> {
        None
    }
    /// Level emitter: whether it emits, from what the network holds and whether it emitted last; None: AE2's level rule.
    fn emits(&self, _part: &PartView<'_>, _held: i64, _was_on: bool) -> Option<bool> {
        None
    }
}

/// Gives a registered host of kind StorageBus, ExportBus, LevelEmitter or FormationPlane its logic. Refused for any
/// other id or kind, and for a second, different logic; the same logic again is Ok.
pub fn register_bus_logic(id: &'static str, logic: &'static dyn BusLogic) -> Result<(), ApiError> {
    let kind = HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.id == id).map(|h| h.kind);
    match kind {
        Some(HostKind::StorageBus | HostKind::ExportBus | HostKind::LevelEmitter | HostKind::FormationPlane) => {}
        Some(_) => return Err(ApiError::Invalid(format!("host {id} is not a storage bus, export bus, level emitter or formation plane"))),
        None => return Err(ApiError::Invalid(format!("{id} is not a registered host"))),
    }
    let mut logics = BUS_LOGICS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, existing)) = logics.iter().find(|(i, _)| *i == id) {
        if std::ptr::addr_eq(*existing, logic) {
            return Ok(());
        }
        return Err(ApiError::AlreadyRegistered(id.to_owned()));
    }
    logics.push((id, logic));
    Ok(())
}

// ---- Storage cells (ICellHandler)

/// How full a cell is, for a drive's light (CellState).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CellStatus {
    Empty,
    NotEmpty,
    TypesFull,
    Full,
}

/// A mounted cell's contents (StorageCell): what a drive or ME chest slot is to the network while mounted. AE2 asks
/// `persist` when the network closes it after a change and writes the stack back into the slot.
pub trait CellInventory: Send {
    fn insert(&mut self, key: &AeKey, amount: i64, mode: Actionable) -> i64;
    fn extract(&mut self, key: &AeKey, amount: i64, mode: Actionable) -> i64;
    /// Everything it holds (an infinity cell: its key at i32::MAX, as AE2's creative cell).
    fn list(&self) -> Vec<(AeKey, i64)>;
    fn status(&self) -> CellStatus;
    /// AE per tick it draws while mounted (StorageCell.getIdleDrain).
    fn idle_drain(&self) -> f64;
    /// Writes its changes into its item (StorageCell.persist); whether the stack changed.
    fn persist(&mut self, stack: &mut ItemStack) -> bool;
    /// MEStorage.isPreferredStorageFor: whether the network fills this cell before the others for `key`.
    fn is_preferred_for(&self, _key: &AeKey) -> bool {
        false
    }
}

/// A kind of cell item AE2 doesn't make (ICellHandler).
pub trait CellHandler: Send + Sync {
    /// Whether `item` (an item id) is one of its cells (ICellHandler.isCell).
    fn is_cell(&self, item: &str) -> bool;
    /// The mounted contents of a stack of its cell (ICellHandler.getCellInventory); None: not mountable now.
    fn open(&self, host: &dyn Host, stack: &ItemStack) -> Option<Box<dyn CellInventory>>;
    /// The cell's status read from its item alone, for a drive's light while unmounted.
    fn status(&self, stack: &ItemStack) -> CellStatus;
    /// Its idle drain read from its item alone.
    fn idle_drain(&self, stack: &ItemStack) -> f64;
    /// StorageCellModels.registerModel: the block-atlas sprite drawn for this cell in a drive or ME chest slot (a
    /// 16×16 texture in AE2's drive-cell layout). Default None: AE2's `default_cell`.
    fn drive_sprite(&self, _stack: &ItemStack) -> Option<&'static str> {
        None
    }
}

/// A basic storage cell of any key type, saved on its item as AE2's own cells are (BasicCellInventory over a
/// BasicStorageCell of `kind`): what an addon's handler opens for a cell that is AE2's cell for another key type
/// (Applied Mekanistics' chemical cells). `total_types` at most 63, as AE2's.
pub fn basic_cell(host: &dyn Host, stack: &ItemStack, kind: super::KeyType, total_bytes: i64, total_types: i32, idle_drain: f64) -> Box<dyn CellInventory> {
    let _ = crate::cells::ids(host);
    let cell = CellType {
        key_type: kind,
        total_bytes,
        bytes_per_type: (total_bytes / 128).max(1),
        total_types: total_types.clamp(1, 63),
        idle_drain,
        storable_in_storage_cell: false,
    };
    let inv = crate::cells::cell_inventory(stack, cell);
    Box::new(BasicCellAdapter { inv, idle_drain })
}

/// StorageCells.addCellHandler: drives and ME chests take this handler's cells. A handler claiming an AE2 cell id is
/// refused (AE2's cells stay AE2's).
pub fn register_cell_handler(handler: &'static dyn CellHandler) -> Result<(), ApiError> {
    for &builtin in BUILTIN_CELLS {
        if handler.is_cell(builtin) {
            return Err(ApiError::Invalid(format!("cell handler claims AE2 cell {builtin}")));
        }
    }
    let mut handlers = CELL_HANDLERS.lock().unwrap_or_else(|e| e.into_inner());
    if handlers.iter().any(|h| std::ptr::eq(*h, handler)) {
        return Ok(());
    }
    handlers.push(handler);
    Ok(())
}

// ---- Upgrading a host in place (ItemUpgrade.useOn)

/// Replaces the AE2 host (or registered variant) at `pos` with `to`, keeping its data: the block, or with `side` the
/// cable bus part on that side (0 down, 1 up, 2 north, 3 south, 4 west, 5 east). The block entity data, item slots,
/// block-state properties `to` also has, part nbt and part slots, network node and owner stay. Refused (false, world
/// untouched) unless `to` is registered with `register_host`, `base_of(current) == base_of(to)`, and `current != to`.
/// Drops nothing and updates no neighbour beyond the swap.
pub fn upgrade_host(host: &mut dyn ServerHost, pos: Pos, side: Option<usize>, to: &'static str) -> bool {
    let Some(level) = crate::util::here(&*host) else { return false };
    let current = match side {
        Some(s) if s < 6 => crate::bus::part_at(&*host, level, crate::util::hosted(pos, s)),
        Some(_) => None,
        None => level.block(&*host, pos).and_then(|b| b.id(&*host).map(str::to_owned)),
    };
    let Some(current) = current else { return false };
    if !upgrade_allowed(&current, to, side) {
        return false;
    }
    match side {
        Some(s) => crate::bus::swap_part(host, level, pos, s, to),
        None => crate::devices::swap_block(host, level, pos, to),
    }
}

fn upgrade_allowed(current: &str, to: &str, side: Option<usize>) -> bool {
    if current == to || base_of(current) != base_of(to) {
        return false;
    }
    let hosts = HOSTS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(target) = hosts.iter().find(|h| h.id == to) else { return false };
    let form_ok = match side {
        Some(_) => target.kind.is_part(),
        None => target.kind.has_block(),
    };
    if !form_ok {
        return false;
    }
    let cur_is_term = hosts.iter().any(|h| h.id == current && h.kind == HostKind::TerminalPart);
    let dst_is_term = target.kind == HostKind::TerminalPart;
    cur_is_term == dst_is_term
}

/// IPartHost.selectPartLocal: the cable bus side and id of the part a click is on, else None and the clicked block's id.
pub fn aimed_host(host: &dyn Host, click: &BlockClick<'_>) -> Option<(Option<usize>, String)> {
    let level = crate::util::here(host)?;
    if let Some(node) = crate::bus::aimed_node(host, level, click) {
        return Some((Some(crate::util::host_cell(node).1), crate::bus::part_at(host, level, node)?));
    }
    let block = level.block(host, click.pos)?.id(host)?;
    Some((None, block.to_owned()))
}

// ---- Crafting CPU blocks

/// What a crafting CPU block is to its cluster (ICraftingUnitType).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CpuRole {
    /// A plain unit (ae2:crafting_unit).
    Unit,
    /// Storage: bytes it adds (ICraftingUnitType.getStorageBytes).
    Storage { bytes: i64 },
    /// A co-processor: threads it adds (ICraftingUnitType.getAcceleratorThreads).
    Accelerator { threads: i32 },
    /// A monitor (shows the job's output).
    Monitor,
}

/// A cluster rule an addon's multiblock follows instead of AE2's (CraftingCPUCalculator: a full cuboid with at least
/// one storage block). Asked for every cluster with a block it `owns`.
pub trait ClusterRule: Send + Sync {
    /// Whether `block` is one of this rule's blocks (a cluster with one of them is judged by this rule).
    fn owns(&self, block: &str) -> bool;
    /// Whether the connected blocks form a working CPU.
    fn valid(&self, blocks: &[(Pos, &str)]) -> bool;
}

/// Makes the addon block `block` a crafting CPU block with `role` (AE2's block entity Part on the addon's type, as
/// `register_host`). Call it from the addon's `register` hook.
pub fn register_cpu_block(r: &mut dyn Registrar, block: &'static str, role: CpuRole) -> Result<(), ApiError> {
    if !record_cpu_block(block, role)? {
        return Ok(());
    }
    let kind = block.split_once(':').map_or(block, |(_, path)| path);
    crate::devices::register_device_blocks(r, kind, &[block]);
    Ok(())
}

/// Adds a cluster rule (the quantum computer's shape). Without one an addon's CPU blocks join AE2's cuboid rule.
pub fn register_cluster_rule(rule: &'static dyn ClusterRule) -> Result<(), ApiError> {
    let mut rules = CLUSTER_RULES.lock().unwrap_or_else(|e| e.into_inner());
    if rules.iter().any(|r| std::ptr::eq(*r, rule)) {
        return Ok(());
    }
    rules.push(rule);
    Ok(())
}

// ---- Processing-pattern extensions

/// A pattern item AE2 decodes as one of its own, with data of its own (AdvancedAE's directional processing pattern:
/// each input's side). IPatternDetailsDecoder plus IPatternDetails.pushInputsToExternalInventory's targeting.
pub trait PatternExtension: Send + Sync {
    /// The pattern item it serves (`advanced_ae:advanced_processing_pattern`).
    fn item(&self) -> &'static str;
    /// Whether its patterns are processing patterns (pushed to machines) rather than crafting ones (assemblers).
    fn processing(&self) -> bool;
    /// The face of the machine input `input` (its index in the pattern; `key` what goes) goes into; `default` is the
    /// face AE2 would use. `definition` is the pattern's key: its components carry the extension's data.
    fn input_face(&self, definition: &AeKey, input: usize, key: &AeKey, default: Direction) -> Direction;
}

/// PatternDetailsHelper.registerDecoder: providers take and push this extension's pattern items.
pub fn register_pattern_extension(ext: &'static dyn PatternExtension) -> Result<(), ApiError> {
    let item = ext.item();
    if item.is_empty() || BUILTIN_PATTERNS.contains(&item) {
        return Err(ApiError::Invalid(format!("invalid pattern extension item {item}")));
    }
    let mut exts = PATTERN_EXTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = exts.iter().find(|e| e.item() == item) {
        if std::ptr::eq(*existing, ext) {
            return Ok(());
        }
        return Err(ApiError::AlreadyRegistered(item.to_owned()));
    }
    exts.push(ext);
    Ok(())
}

// ---- Hooks: AE2's own code calls these (s0-seam-hooks puts the calls in). With nothing registered each answers
// exactly what AE2's code answers today.

/// The AE2 id an addon block or part item stands in for (`extendedae:ex_pattern_provider` → `ae2:pattern_provider`);
/// `id` itself for anything not registered.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn base_of(id: &str) -> &str {
    if let Some(spec) = HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.id == id) {
        return spec.kind.base_id();
    }
    if CPU_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(b, _)| *b == id) {
        return "ae2:crafting_unit";
    }
    id
}

/// The menu a registered host opens (bus::menu_name); None: AE2's answer stands.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn menu_of(id: &str) -> Option<&'static str> {
    HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.id == id).and_then(|h| h.menu)
}

/// The AE2 menu and slot count a registered host's custom menu stands in for.
pub(crate) fn menu_base_of(menu: &str) -> Option<(&'static str, usize)> {
    HOSTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|h| h.menu == Some(menu))
        .map(|h| (h.kind.base_menu(), h.kind.slots().unwrap_or(0)))
}

/// The block a registered host's own menu opens for, so its variant's card limits apply; None for any other menu.
pub(crate) fn block_for_menu(menu_id: &str) -> Option<&'static str> {
    HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.menu == Some(menu_id)).map(|h| h.id)
}

/// A registered terminal part's use (bus and devices' uses and predictions); None: AE2's answer stands.
pub(crate) fn part_use(id: &str) -> Option<PartUseFn> {
    PART_USES.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(i, _)| *i == id).map(|(_, f)| *f)
}

/// A provider's pattern slots (9 for AE2's).
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn provider_slots(block: &str) -> usize {
    HOSTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|h| h.id == block)
        .and_then(|h| match h.kind {
            HostKind::PatternProvider { slots } | HostKind::PatternProviderPart { slots } => Some(slots),
            _ => None,
        })
        .unwrap_or(9)
}

/// An interface's config slots (9 for AE2's).
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn interface_slots(block: &str) -> usize {
    HOSTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|h| h.id == block)
        .and_then(|h| match h.kind {
            HostKind::Interface { slots } | HostKind::InterfacePart { slots } => Some(slots),
            _ => None,
        })
        .unwrap_or(9)
}

/// A bus's moves a run for AE2's `base` (its speed cards'): `base` for AE2's buses.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn bus_per_run(block: &str, base: i64) -> i64 {
    HOSTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|h| h.id == block)
        .and_then(|h| match h.kind {
            HostKind::ImportBus | HostKind::ExportBus => Some(base.saturating_mul(i64::from(h.speed))),
            _ => None,
        })
        .unwrap_or(base)
}

/// A registered host's limit for `card` beyond AE2's (parts::card_limit); None: AE2's answer stands.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn extra_card_limit(block: &str, card: &str) -> Option<usize> {
    HOSTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|h| h.id == block)
        .and_then(|h| h.extra_cards.iter().find(|(c, _)| *c == card).map(|(_, n)| *n))
}

/// A registered host's idle power (net::node_kind); None: AE2's answer stands.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn idle_power(block: &str) -> Option<f64> {
    HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.id == block).and_then(|h| h.idle_power)
}

/// Whether a registered handler takes `item` as a cell (cells::is_cell_item).
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn is_addon_cell(item: &str) -> bool {
    let handlers = CELL_HANDLERS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    handlers.iter().any(|h| h.is_cell(item))
}

/// A registered handler's mounted cell (storage::open's mount); None with nothing registered.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn open_cell(host: &dyn Host, stack: &ItemStack) -> Option<Box<dyn CellInventory>> {
    let item = crate::cells::sid(stack);
    let handlers = CELL_HANDLERS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    handlers.iter().find(|h| h.is_cell(item)).and_then(|h| h.open(host, stack))
}

/// A registered handler's cell's status and idle drain read from its item (cells::cell_status, cells::idle_drain).
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn cell_item_state(stack: &ItemStack) -> Option<(CellStatus, f64)> {
    let item = crate::cells::sid(stack);
    let handlers = CELL_HANDLERS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    handlers.iter().find(|h| h.is_cell(item)).map(|h| (h.status(stack), h.idle_drain(stack)))
}

/// A registered handler's drive sprite for `stack` (cells::cell_look); None with nothing registered.
pub(crate) fn drive_sprite_of(stack: &ItemStack) -> Option<&'static str> {
    let item = crate::cells::sid(stack);
    let handlers = CELL_HANDLERS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    handlers.iter().find(|h| h.is_cell(item)).and_then(|h| h.drive_sprite(stack))
}

/// What a registered CPU block is (net::is_crafting, autocraft's storage bytes and accelerator count).
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn cpu_role(block: &str) -> Option<CpuRole> {
    CPU_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(b, _)| *b == block).map(|(_, role)| *role)
}

/// A registered rule's verdict on a cluster (net::crafting_clusters); None: AE2's cuboid rule judges it.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn cluster_valid(blocks: &[(Pos, &str)]) -> Option<bool> {
    let rules = CLUSTER_RULES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    rules.iter().find(|r| blocks.iter().any(|(_, b)| r.owns(b))).map(|r| r.valid(blocks))
}

/// A registered pattern item: whether it is processing (autocraft::is_pattern, autocraft::decode).
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn pattern_item(item: &str) -> Option<bool> {
    let exts = PATTERN_EXTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    exts.iter().find(|e| e.item() == item).map(|e| e.processing())
}

/// The face a processing pattern's input goes into (autocraft's push): `default` for AE2's patterns.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn input_face(definition: &AeKey, input: usize, key: &AeKey, default: Direction) -> Direction {
    let exts = PATTERN_EXTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    exts.iter()
        .find(|e| e.item() == definition.id())
        .map_or(default, |e| e.input_face(definition, input, key, default))
}

/// A registered part's logic; None for AE2's own parts.
#[allow(dead_code)] // Called once the core bus lanes land.
pub(crate) fn bus_logic(block: &str) -> Option<&'static dyn BusLogic> {
    BUS_LOGICS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(i, _)| *i == block).map(|(_, l)| *l)
}

#[allow(dead_code)] // Called once the core bus lanes land.
pub(crate) fn part_view<'a>(block: &'a str, fields: &'a crate::util::Fields) -> PartView<'a> {
    PartView { block, fields }
}

/// Whether `block`'s logic declares setting `key` (the server's check before it writes a setting).
#[allow(dead_code)] // Called once the core bus lanes land.
pub(crate) fn setting_declared(block: &str, key: &str) -> bool {
    bus_logic(block).is_some_and(|l| l.settings().contains(&key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_registry_returns_builtin_answers() {
        assert_eq!(base_of("ae2:pattern_provider"), "ae2:pattern_provider");
        assert_eq!(base_of("unreg:block"), "unreg:block");
        assert_eq!(menu_of("ae2:pattern_provider"), None);
        assert_eq!(menu_of("unreg:block"), None);
        assert_eq!(provider_slots("ae2:pattern_provider"), 9);
        assert_eq!(provider_slots("unreg:block"), 9);
        assert_eq!(interface_slots("ae2:interface"), 9);
        assert_eq!(interface_slots("unreg:block"), 9);
        assert_eq!(bus_per_run("ae2:import_bus", 32), 32);
        assert_eq!(bus_per_run("unreg:bus", 32), 32);
        assert_eq!(extra_card_limit("ae2:import_bus", "ae2:speed_card"), None);
        assert_eq!(idle_power("ae2:pattern_provider"), None);
        assert!(!is_addon_cell("ae2:item_storage_cell_1k"));
        assert!(!is_addon_cell("unreg:cell"));
        assert_eq!(cpu_role("ae2:crafting_unit"), None);
        assert_eq!(cpu_role("unreg:cpu"), None);
        assert_eq!(cluster_valid(&[([0, 0, 0], "ae2:crafting_unit")]), None);
        assert_eq!(pattern_item("ae2:processing_pattern"), None);
        assert_eq!(pattern_item("unreg:pattern"), None);
        let def = AeKey::item("ae2:processing_pattern", "", 0, 0);
        let ing = AeKey::item("minecraft:iron_ingot", "", 0, 0);
        assert_eq!(input_face(&def, 0, &ing, Direction::Up), Direction::Up);
        assert_eq!(host_slots("ae2:pattern_provider"), Some(9));
        assert_eq!(host_slots("ae2:cable_pattern_provider"), Some(9));
        assert_eq!(host_slots("ae2:interface"), Some(9));
        assert_eq!(host_slots("ae2:cable_interface"), Some(9));
        assert_eq!(host_slots("ae2:drive"), None);
        assert!(part_use("ae2:pattern_access_terminal").is_none());
        assert!(part_use("unreg:terminal").is_none());
    }

    #[test]
    fn terminal_part_is_a_display_part_in_both_forms() {
        let spec = HostSpec::new("thost:terminal", HostKind::TerminalPart);
        assert!(matches!(validate_host_spec(&spec.with_menu("thost:m")), Err(ApiError::Invalid(_))));
        assert_eq!(record_host(spec), Ok(true));
        assert_eq!(base_of("thost:terminal"), "ae2:pattern_access_terminal");
        assert!(spec.kind.is_part() && spec.kind.has_block());
        assert!(!HostKind::ImportBus.has_block() && HostKind::Interface { slots: 9 }.has_block());
        assert_eq!(host_slots("thost:terminal"), None);
        assert_eq!(menu_of("thost:terminal"), None);
        assert!(crate::net::is_part("thost:terminal"));
        assert!(!crate::devices::has_screen("thost:terminal"));
    }

    #[test]
    fn pattern_access_terminal_needs_a_menu_and_has_a_flat_block() {
        let spec = HostSpec::new("thost:ex_terminal", HostKind::PatternAccessTerminal);
        assert!(matches!(validate_host_spec(&spec), Err(ApiError::Invalid(_))));
        let spec = spec.with_menu("thost:ex_terminal_menu");
        assert!(validate_host_spec(&spec).is_ok());
        assert_eq!(record_host(spec), Ok(true));
        assert_eq!(base_of("thost:ex_terminal"), "ae2:pattern_access_terminal");
        assert_eq!(menu_of("thost:ex_terminal"), Some("thost:ex_terminal_menu"));
        assert_eq!(menu_base_of("thost:ex_terminal_menu"), Some(("ae2:pattern_access_terminal", 0)));
        assert!(spec.kind.is_part() && spec.kind.has_block());
        assert_eq!(host_slots("thost:ex_terminal"), None);
        assert!(matches!(register_part_use("thost:ex_terminal", |_, _, _, _| true), Err(ApiError::Invalid(_))));
    }

    #[test]
    fn upgrades_are_refused_unless_a_registered_variant_of_the_same_base() {
        assert_eq!(record_host(HostSpec::new("thost:up_provider", HostKind::PatternProvider { slots: 9 })), Ok(true));
        assert_eq!(record_host(HostSpec::new("thost:up_interface", HostKind::Interface { slots: 9 })), Ok(true));
        assert_eq!(record_host(HostSpec::new("thost:up_bus", HostKind::ImportBus)), Ok(true));
        assert_eq!(record_host(HostSpec::new("thost:up_req_term", HostKind::TerminalPart)), Ok(true));
        assert_eq!(
            record_host(HostSpec::new("thost:up_pat_term", HostKind::PatternAccessTerminal).with_menu("thost:up_pat_menu")),
            Ok(true)
        );
        assert!(upgrade_allowed("ae2:pattern_provider", "thost:up_provider", None));
        assert!(upgrade_allowed("ae2:import_bus", "thost:up_bus", Some(4)));
        assert!(upgrade_allowed("ae2:pattern_access_terminal", "thost:up_pat_term", None));
        assert!(upgrade_allowed("ae2:pattern_access_terminal", "thost:up_pat_term", Some(1)));
        // Form mismatch (block host on a cable-bus side, or part-only host on a block).
        assert!(!upgrade_allowed("ae2:pattern_provider", "thost:up_provider", Some(1)));
        assert!(!upgrade_allowed("ae2:import_bus", "thost:up_bus", None));
        // TerminalPart and PatternAccessTerminal share base_id but must not cross-upgrade.
        assert!(!upgrade_allowed("thost:up_req_term", "thost:up_pat_term", Some(1)));
        assert!(!upgrade_allowed("thost:up_req_term", "thost:up_pat_term", None));
        assert!(!upgrade_allowed("ae2:pattern_access_terminal", "thost:up_req_term", Some(1)));
        // `to` not registered.
        assert!(!upgrade_allowed("ae2:pattern_provider", "thost:unregistered", None));
        assert!(!upgrade_allowed("ae2:pattern_provider", "ae2:pattern_provider", None));
        // A different base.
        assert!(!upgrade_allowed("ae2:interface", "thost:up_provider", None));
        assert!(!upgrade_allowed("ae2:pattern_provider", "thost:up_interface", None));
        assert!(!upgrade_allowed("ae2:export_bus", "thost:up_bus", Some(4)));
        // Already `to`.
        assert!(!upgrade_allowed("thost:up_provider", "thost:up_provider", None));
    }

    #[test]
    fn part_use_registration() {
        fn first(_: &mut dyn ServerHost, _: u128, _: Pos, _: Pos) -> bool {
            true
        }
        fn second(_: &mut dyn ServerHost, _: u128, _: Pos, _: Pos) -> bool {
            false
        }
        assert!(matches!(register_part_use("thost:unknown_terminal", first), Err(ApiError::Invalid(_))));
        assert_eq!(record_host(HostSpec::new("thost:not_a_terminal", HostKind::ImportBus)), Ok(true));
        assert!(matches!(register_part_use("thost:not_a_terminal", first), Err(ApiError::Invalid(_))));

        assert_eq!(record_host(HostSpec::new("thost:used_terminal", HostKind::TerminalPart)), Ok(true));
        assert!(part_use("thost:used_terminal").is_none());
        assert_eq!(register_part_use("thost:used_terminal", first), Ok(()));
        assert_eq!(register_part_use("thost:used_terminal", first), Ok(()));
        assert!(matches!(register_part_use("thost:used_terminal", second), Err(ApiError::AlreadyRegistered(_))));
        assert_eq!(part_use("thost:used_terminal").map(|f| f as usize), Some(first as PartUseFn as usize));
        assert_eq!(PART_USES.lock().unwrap().iter().filter(|(i, _)| *i == "thost:used_terminal").count(), 1);
    }

    #[test]
    fn host_spec_validation_enforces_limits() {
        assert!(matches!(validate_host_spec(&HostSpec::new("", HostKind::ImportBus)), Err(ApiError::Invalid(_))));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:bus", HostKind::ExportBus).with_speed(0)),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:p", HostKind::PatternProvider { slots: 9 }).with_idle_power(-1.0)),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:p", HostKind::PatternProviderPart { slots: 10 }).with_menu("t:m")),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:i", HostKind::InterfacePart { slots: 36 }).with_menu("t:m")),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:p", HostKind::PatternProvider { slots: 36 })),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:p", HostKind::PatternProvider { slots: 0 }).with_menu("t:m")),
            Err(ApiError::Invalid(_))
        ));
        assert!(validate_host_spec(&HostSpec::new("t:p", HostKind::PatternProvider { slots: 9 })).is_ok());
        assert!(validate_host_spec(&HostSpec::new("t:p", HostKind::PatternProvider { slots: 36 }).with_menu("t:m")).is_ok());
        assert!(validate_host_spec(&HostSpec::new("t:p", HostKind::PatternProviderPart { slots: 9 })).is_ok());
    }

    #[test]
    fn host_registration_idempotent_and_hooks() {
        static CARDS: &[(&str, usize)] = &[("ae2:speed_card", 6)];
        let spec = HostSpec::new("thost:ex_provider", HostKind::PatternProvider { slots: 36 })
            .with_menu("thost:ex_provider_menu")
            .with_idle_power(2.5)
            .with_extra_cards(CARDS);
        assert_eq!(record_host(spec), Ok(true));
        assert_eq!(record_host(spec), Ok(false));
        let conflict = HostSpec::new("thost:ex_provider", HostKind::PatternProvider { slots: 18 }).with_menu("thost:m2");
        assert!(matches!(record_host(conflict), Err(ApiError::AlreadyRegistered(_))));

        assert_eq!(base_of("thost:ex_provider"), "ae2:pattern_provider");
        assert_eq!(menu_of("thost:ex_provider"), Some("thost:ex_provider_menu"));
        assert_eq!(menu_base_of("thost:ex_provider_menu"), Some(("ae2:pattern_provider", 36)));
        assert_eq!(provider_slots("thost:ex_provider"), 36);
        assert_eq!(host_slots("thost:ex_provider"), Some(36));
        assert_eq!(idle_power("thost:ex_provider"), Some(2.5));
        assert_eq!(extra_card_limit("thost:ex_provider", "ae2:speed_card"), Some(6));
        assert_eq!(extra_card_limit("thost:ex_provider", "ae2:fuzzy_card"), None);
    }

    #[test]
    fn bus_speed_and_interface_variants() {
        let bus = HostSpec::new("thost:fast_export", HostKind::ExportBus).with_speed(4);
        assert_eq!(record_host(bus), Ok(true));
        assert_eq!(base_of("thost:fast_export"), "ae2:export_bus");
        assert_eq!(bus_per_run("thost:fast_export", 8), 32);
        assert_eq!(host_slots("thost:fast_export"), None);

        let iface = HostSpec::new("thost:ex_interface", HostKind::Interface { slots: 18 }).with_menu("thost:ex_iface_menu");
        assert_eq!(record_host(iface), Ok(true));
        assert_eq!(base_of("thost:ex_interface"), "ae2:interface");
        assert_eq!(interface_slots("thost:ex_interface"), 18);
        assert_eq!(host_slots("thost:ex_interface"), Some(18));
    }

    #[test]
    fn cell_handler_registration_and_builtin_guard() {
        struct BadHandler;
        impl CellHandler for BadHandler {
            fn is_cell(&self, item: &str) -> bool {
                item == "ae2:item_storage_cell_1k"
            }
            fn open(&self, _: &dyn Host, _: &ItemStack) -> Option<Box<dyn CellInventory>> {
                None
            }
            fn status(&self, _: &ItemStack) -> CellStatus {
                CellStatus::Empty
            }
            fn idle_drain(&self, _: &ItemStack) -> f64 {
                0.0
            }
        }
        static BAD: BadHandler = BadHandler;
        assert!(matches!(register_cell_handler(&BAD), Err(ApiError::Invalid(_))));

        struct GoodHandler;
        impl CellHandler for GoodHandler {
            fn is_cell(&self, item: &str) -> bool {
                item == "thost:infinity_cell"
            }
            fn open(&self, _: &dyn Host, _: &ItemStack) -> Option<Box<dyn CellInventory>> {
                None
            }
            fn status(&self, _: &ItemStack) -> CellStatus {
                CellStatus::NotEmpty
            }
            fn idle_drain(&self, _: &ItemStack) -> f64 {
                8.0
            }
        }
        static GOOD: GoodHandler = GoodHandler;
        assert_eq!(register_cell_handler(&GOOD), Ok(()));
        assert_eq!(register_cell_handler(&GOOD), Ok(()));
        assert!(is_addon_cell("thost:infinity_cell"));
        assert!(!is_addon_cell("thost:other_cell"));
    }

    #[test]
    fn cpu_block_and_cluster_rule_hooks() {
        assert!(matches!(record_cpu_block("thost:bad_cpu", CpuRole::Storage { bytes: 0 }), Err(ApiError::Invalid(_))));
        assert!(matches!(record_cpu_block("thost:bad_acc", CpuRole::Accelerator { threads: 0 }), Err(ApiError::Invalid(_))));

        assert_eq!(record_cpu_block("thost:qc_storage", CpuRole::Storage { bytes: 1_048_576 }), Ok(true));
        assert_eq!(record_cpu_block("thost:qc_storage", CpuRole::Storage { bytes: 1_048_576 }), Ok(false));
        assert!(matches!(record_cpu_block("thost:qc_storage", CpuRole::Unit), Err(ApiError::AlreadyRegistered(_))));
        assert_eq!(base_of("thost:qc_storage"), "ae2:crafting_unit");
        assert_eq!(cpu_role("thost:qc_storage"), Some(CpuRole::Storage { bytes: 1_048_576 }));

        struct TestRule;
        impl ClusterRule for TestRule {
            fn owns(&self, block: &str) -> bool {
                block == "thost:qc_storage"
            }
            fn valid(&self, blocks: &[(Pos, &str)]) -> bool {
                blocks.len() >= 2
            }
        }
        static RULE: TestRule = TestRule;
        assert_eq!(register_cluster_rule(&RULE), Ok(()));
        assert_eq!(register_cluster_rule(&RULE), Ok(()));
        assert_eq!(cluster_valid(&[([0, 0, 0], "thost:qc_storage")]), Some(false));
        assert_eq!(cluster_valid(&[([0, 0, 0], "thost:qc_storage"), ([1, 0, 0], "ae2:crafting_unit")]), Some(true));
    }

    #[test]
    fn pattern_extension_hooks() {
        struct BadExt;
        impl PatternExtension for BadExt {
            fn item(&self) -> &'static str {
                "ae2:processing_pattern"
            }
            fn processing(&self) -> bool {
                true
            }
            fn input_face(&self, _: &AeKey, _: usize, _: &AeKey, default: Direction) -> Direction {
                default
            }
        }
        static BAD: BadExt = BadExt;
        assert!(matches!(register_pattern_extension(&BAD), Err(ApiError::Invalid(_))));

        struct DirExt;
        impl PatternExtension for DirExt {
            fn item(&self) -> &'static str {
                "thost:dir_pattern"
            }
            fn processing(&self) -> bool {
                true
            }
            fn input_face(&self, _: &AeKey, input: usize, _: &AeKey, default: Direction) -> Direction {
                if input == 0 { Direction::North } else { default }
            }
        }
        struct DupExt;
        impl PatternExtension for DupExt {
            fn item(&self) -> &'static str {
                "thost:dir_pattern"
            }
            fn processing(&self) -> bool {
                true
            }
            fn input_face(&self, _: &AeKey, _: usize, _: &AeKey, default: Direction) -> Direction {
                default
            }
        }
        static DIR: DirExt = DirExt;
        static DUP: DupExt = DupExt;
        assert_eq!(register_pattern_extension(&DIR), Ok(()));
        assert_eq!(register_pattern_extension(&DIR), Ok(()));
        assert!(matches!(register_pattern_extension(&DUP), Err(ApiError::AlreadyRegistered(_))));
        assert_eq!(pattern_item("thost:dir_pattern"), Some(true));

        let def = AeKey::item("thost:dir_pattern", "", 0, 0);
        let ing = AeKey::item("minecraft:iron_ingot", "", 0, 0);
        assert_eq!(input_face(&def, 0, &ing, Direction::Up), Direction::North);
        assert_eq!(input_face(&def, 1, &ing, Direction::Up), Direction::Up);
    }

    struct TestLogic(&'static [&'static str]);
    impl BusLogic for TestLogic {
        fn settings(&self) -> &'static [&'static str] {
            self.0
        }
    }

    #[test]
    fn empty_registry_has_no_bus_logic() {
        assert!(bus_logic("ae2:storage_bus").is_none());
        assert!(bus_logic("unreg:bus").is_none());
        assert!(!setting_declared("ae2:storage_bus", "oreExp"));
        assert!(!setting_declared("unreg:bus", "oreExp"));
    }

    #[test]
    fn bus_kinds_stand_in_for_their_ae2_parts() {
        let cases = [
            (HostKind::StorageBus, "ae2:storage_bus", "ae2:storage_bus"),
            (HostKind::LevelEmitter, "ae2:level_emitter", "ae2:level_emitter"),
            (HostKind::FormationPlane, "ae2:formation_plane", "ae2:storage_bus"),
        ];
        for (i, (kind, base, menu_base)) in cases.into_iter().enumerate() {
            let id: &'static str = ["thost:kind_storage", "thost:kind_emitter", "thost:kind_plane"][i];
            let menu: &'static str = ["thost:kind_storage_menu", "thost:kind_emitter_menu", "thost:kind_plane_menu"][i];
            assert!(kind.is_part() && !kind.has_block());
            assert_eq!(kind.slots(), None);
            let spec = HostSpec::new(id, kind).with_menu(menu);
            assert!(validate_host_spec(&spec).is_ok());
            assert_eq!(record_host(spec), Ok(true));
            assert_eq!(base_of(id), base);
            assert_eq!(menu_of(id), Some(menu));
            assert_eq!(menu_base_of(menu), Some((menu_base, 0)));
            assert_eq!(host_slots(id), None);
            assert_eq!(bus_per_run(id, 32), 32);
        }
        assert_eq!(crate::parts::kind("thost:kind_storage"), Some(crate::parts::Kind::StorageBus));
        assert_eq!(crate::parts::kind("thost:kind_emitter"), Some(crate::parts::Kind::LevelEmitter));
        assert_eq!(crate::parts::kind("thost:kind_plane"), Some(crate::parts::Kind::StorageBus));
    }

    #[test]
    fn register_bus_logic_refuses_what_it_cannot_serve() {
        static LOGIC: TestLogic = TestLogic(&["oreExp"]);
        static OTHER: TestLogic = TestLogic(&["modid"]);
        assert!(matches!(register_bus_logic("thost:logic_unregistered", &LOGIC), Err(ApiError::Invalid(_))));
        assert!(record_host(HostSpec::new("thost:logic_import", HostKind::ImportBus)).is_ok());
        assert!(matches!(register_bus_logic("thost:logic_import", &LOGIC), Err(ApiError::Invalid(_))));
        assert!(matches!(register_bus_logic("ae2:storage_bus", &LOGIC), Err(ApiError::Invalid(_))));

        assert!(record_host(HostSpec::new("thost:logic_bus", HostKind::StorageBus)).is_ok());
        assert_eq!(register_bus_logic("thost:logic_bus", &LOGIC), Ok(()));
        assert_eq!(register_bus_logic("thost:logic_bus", &LOGIC), Ok(()));
        assert!(matches!(register_bus_logic("thost:logic_bus", &OTHER), Err(ApiError::AlreadyRegistered(_))));
        assert!(bus_logic("thost:logic_bus").is_some_and(|l| std::ptr::addr_eq(l, &LOGIC)));
        assert!(setting_declared("thost:logic_bus", "oreExp"));
        assert!(!setting_declared("thost:logic_bus", "modid"));
        assert!(!setting_declared("thost:logic_import", "oreExp"));
    }

    #[test]
    fn bus_logic_defaults_are_ae2s_answers() {
        let logic = TestLogic(&[]);
        let fields = crate::util::Fields::default();
        let view = part_view("ae2:storage_bus", &fields);
        assert!(logic.settings().is_empty());
        assert_eq!(logic.config_cells(2), None);
        assert!(!logic.config_amounts());
        assert!(!logic.wants_network());
        assert!(logic.emits(&view, 5, false).is_none());
        struct Rule;
        impl KeyRule for Rule {
            fn is_empty(&self) -> bool {
                true
            }
            fn allows(&self, _: &dyn Host, _: &AeKey) -> bool {
                true
            }
        }
        let key = AeKey::item("minecraft:stick", "", 0, 0);
        assert_eq!(Rule.insert_cap(&key, 7), i64::MAX);
        assert!(Rule.shows(&key, 7));
    }

    #[test]
    fn part_view_reads_settings_ghosts_and_flags() {
        use crate::util::{java, set_nbt_i64};
        let mut fields = crate::util::Fields::default();
        let iron = AeKey::item("minecraft:iron_ingot", "", 0, 0);
        let mut cells = vec![None; 63];
        cells[1] = Some((iron.clone(), 10));
        crate::parts::set_ghosts(&mut fields.nbt, &cells);
        fields.nbt.insert(java("x:oreExp"), mod_api::Tag::String(java("c:ingots")));
        fields.nbt.insert(java("x:wrongType"), mod_api::Tag::Long(3));
        set_nbt_i64(&mut fields.nbt, "schedule", 2);

        let view = part_view("ae2:storage_bus", &fields);
        assert_eq!(view.block(), "ae2:storage_bus");
        assert_eq!(view.setting("oreExp").as_deref(), Some("c:ingots"));
        assert_eq!(view.setting("oreExp2"), None);
        assert_eq!(view.setting("wrongType"), None);
        assert_eq!(view.flag("schedule"), 2);
        assert_eq!(view.flag("fuzzy"), 0);
        let config = view.config();
        assert_eq!(config.len(), 18);
        assert_eq!(config[1], Some((iron, 10)));
        assert_eq!(config[0], None);
        assert_eq!(view.cards("ae2:capacity_card"), 0);
        assert_eq!(part_view("ae2:import_bus", &fields).config().len(), 1);
    }
}
