//! The Pyrolyse Oven's rules, with no game in them.
//!
//! Everything the oven decides is here: the shell template (3 wide × 3 tall × 4 deep, 33
//! members, 17 casing positions that may hold a hatch and 16 coil positions), the coil-keyed
//! tier (batch size and EU cost multiplier), the recipe table (its own row plus the parent's
//! coke-oven rows it reads by type), the tick that spends EU out of the buffer and the
//! arithmetic that moves items and energy between a hatch and the controller. The glue in
//! `lib.rs` reads and writes the world; this file never touches it.

/// This mod's one block: the controller at the front-centre of the shell's lower layer.
pub const OVEN_ID: &str = "industrialization_overdrive:pyrolyse_oven";

/// The parent's casing block: the shell's front and back layers, and the hatch positions
/// (`SimpleMember.forBlock(bronze_plated_bricks)`).
pub const BRONZE_PLATED_BRICKS: &str = "modern_industrialization:bronze_plated_bricks";

/// The cupronickel coil: batch 8, EU cost x1.0 (`pyrolyse_oven_tier`'s first row).
pub const CUPRONICKEL_COIL: &str = "modern_industrialization:cupronickel_coil";

/// The kanthal coil: batch 32, EU cost x0.75.
pub const KANTHAL_COIL: &str = "modern_industrialization:kanthal_coil";

/// This port's energy unit: upstream's EU is 10 FE here, the ratio the parent port keeps
/// (`SteamHelper.consumeSteamEu` stores one millibucket of steam as one EU; the pin has no mod
/// fluid in a block-entity tank, so the same amount is stored as FE).
pub const FE_PER_EU: i32 = 10;

/// The controller's buffer in FE: the add-on's electric multiblock draws from energy hatches,
/// which at this pin are aggregated into one buffer — the LV tier's 3,200 EU = 32,000 FE, as
/// the parent's machines use.
pub const OVEN_CAPACITY_FE: i32 = 32_000;

/// One slot's stack, as the output slots size their room.
pub const STACK_SIZE: u32 = 64;

/// The recipe kind this package registers and ships its own recipe under
/// (`IOMachines.RecipeTypes.PYROLYSE_OVEN`).
pub const RECIPE_KIND: &str = "industrialization_overdrive:pyrolyse_oven";

/// The parent's coke-oven recipe kind, which the oven reads by type at run time: upstream's
/// `PyrolyseOvenRecipeType extends ProxyableMachineRecipeType` and serves every
/// `MIMachineRecipeTypes.COKE_OVEN` recipe beside its own.
pub const PROXIED_KIND: &str = "modern_industrialization:coke_oven";

/// The jar's own recipe, `data/industrialization_overdrive/recipe/pyrolyse_oven/charcoal_from_logs.json`.
pub const OWN_RECIPE_ID: &str = "industrialization_overdrive:pyrolyse_oven/charcoal_from_logs";

/// The tag the jar's own recipe takes: `ItemTags.LOGS_THAT_BURN`.
pub const LOG_TAG: &str = "minecraft:logs_that_burn";

/// The jar recipe's EU a tick (`"eu": 8`).
pub const BASE_EU: i32 = 8;

/// The jar recipe's duration (`"duration": 160`).
pub const BASE_DURATION: i32 = 160;

/// The shipped recipe file, pinned to [`builtin_recipes`] by a test so the two cannot drift.
pub const SHIPPED_RECIPE_JSON: &str = include_str!(
    "../data/industrialization_overdrive/recipe/pyrolyse_oven/charcoal_from_logs.json"
);

/// The coil a shell was built from: upstream's `pyrolyse_oven_tier` data map, one row per
/// coil block (`batch_size`, `eu_cost_multiplier`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum CoilTier {
    /// Cupronickel: batch 8 at x1.0.
    #[default]
    Cupronickel,
    /// Kanthal: batch 32 at x0.75.
    Kanthal,
}

impl CoilTier {
    /// Every tier the jar's data map declares, in `batch_size` order (upstream sorts the map
    /// that way, so the cupronickel template is index 0).
    pub const ALL: [Self; 2] = [Self::Cupronickel, Self::Kanthal];

    /// The coil block whose presence selects this tier.
    #[must_use]
    pub fn coil(self) -> &'static str {
        match self {
            Self::Cupronickel => CUPRONICKEL_COIL,
            Self::Kanthal => KANTHAL_COIL,
        }
    }

    /// `batch_size`: how many crafts one run may make at once.
    #[must_use]
    pub fn batch(self) -> u32 {
        match self {
            Self::Cupronickel => 8,
            Self::Kanthal => 32,
        }
    }

    /// `eu_cost_multiplier`, in thousandths: 1.0 is 1000, 0.75 is 750. Integer arithmetic keeps
    /// a 1.5 EU/t bill exact (2 EU/t x 0.75).
    #[must_use]
    pub fn cost_permille(self) -> u32 {
        match self {
            Self::Cupronickel => 1_000,
            Self::Kanthal => 750,
        }
    }

    /// The tier a coil block selects.
    #[must_use]
    pub fn from_coil(block: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tier| tier.coil() == block)
    }

    /// The name the readout prints (`cupronickel`, `kanthal`).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Cupronickel => "cupronickel",
            Self::Kanthal => "kanthal",
        }
    }

    /// The stable code this port saves in a controller's `coilTier`.
    #[must_use]
    pub fn code(self) -> i32 {
        match self {
            Self::Cupronickel => 0,
            Self::Kanthal => 1,
        }
    }

    /// The tier a saved code is.
    #[must_use]
    pub fn from_code(code: i32) -> Option<Self> {
        Self::ALL.into_iter().find(|tier| tier.code() == code)
    }
}

/// A cable tier, which decides an energy hatch's buffer: `CableTier.eu` is the EU a tick the
/// tier carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnergyTier {
    /// Low voltage: 32 EU/t.
    Lv,
    /// Medium voltage: 128 EU/t.
    Mv,
    /// High voltage: 1,024 EU/t.
    Hv,
    /// Extreme voltage: 8,192 EU/t.
    Ev,
    /// Superconductor: 128,000,000 EU/t.
    Superconductor,
}

impl EnergyTier {
    /// Every tier, in `CableTier`'s order.
    pub const ALL: [Self; 5] = [Self::Lv, Self::Mv, Self::Hv, Self::Ev, Self::Superconductor];

    /// The block-id prefix (`lv`, …, `superconductor`).
    #[must_use]
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Lv => "lv",
            Self::Mv => "mv",
            Self::Hv => "hv",
            Self::Ev => "ev",
            Self::Superconductor => "superconductor",
        }
    }

    /// `CableTier.eu`.
    #[must_use]
    pub fn eu(self) -> i64 {
        match self {
            Self::Lv => 32,
            Self::Mv => 128,
            Self::Hv => 1_024,
            Self::Ev => 8_192,
            Self::Superconductor => 128_000_000,
        }
    }

    /// The hatch's buffer: upstream's `EnergyHatch` holds `30 * 20 * tier.eu` EU, at this
    /// port's 10 FE per EU. The superconductor's 768 GFE do not fit an `i32`, so it keeps
    /// `i32::MAX` FE and `notes.md` records the difference.
    #[must_use]
    pub fn capacity_fe(self) -> i32 {
        let fe = 30 * 20 * self.eu() * i64::from(FE_PER_EU);
        i32::try_from(fe).unwrap_or(i32::MAX)
    }
}

/// A kind of hatch the oven's casing positions may hold: the jar's `HatchFlags` name
/// `FLUID_INPUT`, `FLUID_OUTPUT`, `ITEM_INPUT`, `ITEM_OUTPUT` and **`ENERGY_INPUT`** — an
/// energy *output* hatch is not one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hatch {
    /// A bronze item hatch the oven takes its inputs from.
    ItemInput,
    /// A bronze item hatch the oven puts its product into.
    ItemOutput,
    /// A bronze fluid hatch (declared; the oven has no fluid of its own to put in it).
    FluidInput,
    /// A bronze fluid hatch.
    FluidOutput,
    /// An energy hatch of one cable tier, which feeds the controller's buffer.
    EnergyInput(EnergyTier),
}

impl Hatch {
    /// Every kind the jar's `HatchFlags` allows, in the order the match records them.
    pub fn every() -> impl Iterator<Item = Self> {
        [
            Self::ItemInput,
            Self::ItemOutput,
            Self::FluidInput,
            Self::FluidOutput,
        ]
        .into_iter()
        .chain(EnergyTier::ALL.into_iter().map(Self::EnergyInput))
    }

    /// The block this kind is.
    #[must_use]
    pub fn block(self) -> &'static str {
        match self {
            Self::ItemInput => "modern_industrialization:bronze_item_input_hatch",
            Self::ItemOutput => "modern_industrialization:bronze_item_output_hatch",
            Self::FluidInput => "modern_industrialization:bronze_fluid_input_hatch",
            Self::FluidOutput => "modern_industrialization:bronze_fluid_output_hatch",
            Self::EnergyInput(EnergyTier::Lv) => "modern_industrialization:lv_energy_input_hatch",
            Self::EnergyInput(EnergyTier::Mv) => "modern_industrialization:mv_energy_input_hatch",
            Self::EnergyInput(EnergyTier::Hv) => "modern_industrialization:hv_energy_input_hatch",
            Self::EnergyInput(EnergyTier::Ev) => "modern_industrialization:ev_energy_input_hatch",
            Self::EnergyInput(EnergyTier::Superconductor) => {
                "modern_industrialization:superconductor_energy_input_hatch"
            }
        }
    }

    /// The kind a block id is, if the oven's `HatchFlags` allow it.
    #[must_use]
    pub fn from_block(block: &str) -> Option<Self> {
        Self::every().find(|kind| kind.block() == block)
    }

    /// The stable number this port saves in a controller's `hatchKinds`: 0–3 for the
    /// item/fluid kinds, 4–8 for the energy inputs, tier by tier.
    #[must_use]
    pub fn code(self) -> i32 {
        match self {
            Self::ItemInput => 0,
            Self::ItemOutput => 1,
            Self::FluidInput => 2,
            Self::FluidOutput => 3,
            Self::EnergyInput(tier) => 4 + i32::try_from(tier as usize).unwrap_or(0),
        }
    }

    /// The kind a saved code is.
    #[must_use]
    pub fn from_code(code: i32) -> Option<Self> {
        Self::every().find(|kind| kind.code() == code)
    }

    /// Whether the hatch feeds the oven rather than draining it.
    #[must_use]
    pub fn is_input(self) -> bool {
        matches!(
            self,
            Self::ItemInput | Self::FluidInput | Self::EnergyInput(_)
        )
    }

    /// Whether the hatch carries energy.
    #[must_use]
    pub fn is_energy(self) -> bool {
        matches!(self, Self::EnergyInput(_))
    }

    /// The hatch's own FE buffer: the tier's for an energy hatch, 0 for the item and fluid
    /// kinds.
    #[must_use]
    pub fn capacity_fe(self) -> i32 {
        match self {
            Self::EnergyInput(tier) => tier.capacity_fe(),
            Self::ItemInput | Self::ItemOutput | Self::FluidInput | Self::FluidOutput => 0,
        }
    }

    /// The name the readout prints, without the parent's namespace.
    #[must_use]
    pub fn name(self) -> &'static str {
        self.block().trim_start_matches("modern_industrialization:")
    }
}

/// Whether a block id is a block a shell match cares about: the controller, a casing, a coil or
/// any hatch the oven accepts. A world full of leaf decay must not make the glue read 33 blocks
/// per block change.
#[must_use]
pub fn shell_relevant(block: &str) -> bool {
    block == OVEN_ID
        || block == BRONZE_PLATED_BRICKS
        || CoilTier::from_coil(block).is_some()
        || Hatch::from_block(block).is_some()
}

/// One position of the shell and what must be there (upstream's `ShapeTemplate.simpleMembers`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Member {
    /// The position relative to the controller.
    pub offset: [i32; 3],
    /// The block the position must hold when it holds no hatch.
    pub block: &'static str,
    /// Whether the position may hold a hatch instead of `block` — upstream's `HatchFlags`.
    pub hatchable: bool,
}

/// The oven's shell for one coil tier, exactly as `PyrolyseOvenBlockEntity.initTiers` builds it:
///
/// ```java
/// ShapeTemplate.Builder builder = new ShapeTemplate.Builder(BRONZE_PLATED_BRICKS);
/// for (int z = 0; z < 4; z++) {
///     boolean isFront = z == 0, isBack = z == 3;
///     for (int x = -1; x <= 1; x++)
///         for (int y = -1; y <= 1; y++) {
///             boolean isCenter = x == 0 && y == 0;
///             if (isFront || isBack) builder.add(x, y, z, casing, hatches);
///             else if (!isCenter) builder.add(x, y, z, coil);
///         }
/// }
/// ```
///
/// `build()` then removes the controller's own position `(0,0,0)`: 3 wide × 3 tall × 4 deep,
/// 33 members — 17 casing positions on the two end layers (every one of them hatchable) and 16
/// coil positions on the two middle layers, whose centres `(0,0,1)` and `(0,0,2)` are not part
/// of the shape at all.
#[must_use]
pub fn shell(coil: CoilTier) -> Vec<Member> {
    let mut members = Vec::with_capacity(33);
    for z in 0..4 {
        let end = z == 0 || z == 3;
        for x in -1..=1 {
            for y in -1..=1 {
                let center = x == 0 && y == 0;
                if end {
                    if z == 0 && center {
                        continue; // the controller's own position
                    }
                    members.push(Member {
                        offset: [x, y, z],
                        block: BRONZE_PLATED_BRICKS,
                        hatchable: true,
                    });
                } else if !center {
                    members.push(Member {
                        offset: [x, y, z],
                        block: coil.coil(),
                        hatchable: false,
                    });
                }
            }
        }
    }
    members
}

/// The world as a shell match sees it: the block id at an absolute position.
pub trait Shell {
    /// The block at `pos`, or `None` where the level has none.
    fn block_at(&self, pos: [i32; 3]) -> Option<String>;
}

/// What a match found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ShapeMatch {
    /// Whether every member holds its declared block or an allowed hatch.
    pub formed: bool,
    /// How many members are wrong or missing.
    pub missing: u8,
    /// Every hatchable position that holds a hatch, and the kind it holds.
    pub hatches: Vec<([i32; 3], Hatch)>,
    /// The coil tier whose template matched, `None` when none did.
    pub coil: Option<CoilTier>,
}

/// Matches the oven's shell around `origin`, answering the first tier's template that is whole
/// (upstream keeps one template per tier and picks the one that matched), or — when none is —
/// the candidate with the fewest missing members, so the readout is about the closest shell.
#[must_use]
pub fn match_shape(reader: &dyn Shell, origin: [i32; 3]) -> ShapeMatch {
    let mut best: Option<ShapeMatch> = None;
    for coil in CoilTier::ALL {
        let matched = match_shell(reader, origin, &shell(coil));
        if matched.formed {
            return ShapeMatch {
                coil: Some(coil),
                ..matched
            };
        }
        if best
            .as_ref()
            .is_none_or(|seen| matched.missing < seen.missing)
        {
            best = Some(matched);
        }
    }
    best.unwrap_or_default()
}

/// Matches one tier's members around `origin`.
#[must_use]
pub fn match_shell(reader: &dyn Shell, origin: [i32; 3], members: &[Member]) -> ShapeMatch {
    let mut missing = 0_u8;
    let mut hatches = Vec::new();
    for member in members {
        let pos = [
            origin[0] + member.offset[0],
            origin[1] + member.offset[1],
            origin[2] + member.offset[2],
        ];
        let block = reader.block_at(pos);
        match block.as_deref() {
            Some(id) if id == member.block => {}
            Some(id) => match Hatch::from_block(id) {
                Some(kind) if member.hatchable => hatches.push((member.offset, kind)),
                _ => missing = missing.saturating_add(1),
            },
            None => missing = missing.saturating_add(1),
        }
    }
    ShapeMatch {
        formed: missing == 0,
        missing,
        hatches,
        coil: None,
    }
}

/// The controller's hatchable positions, in the order the controller saves their kinds.
#[must_use]
pub fn hatch_offsets() -> Vec<[i32; 3]> {
    shell(CoilTier::Cupronickel)
        .into_iter()
        .filter(|member| member.hatchable)
        .map(|member| member.offset)
        .collect()
}

/// An ingredient of a machine recipe: an item id or a tag (`#minecraft:logs_that_burn`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecipeInput {
    /// An item id.
    Id(String),
    /// A tag id, matched through the world's item tags.
    Tag(String),
}

impl RecipeInput {
    /// An item ingredient.
    #[must_use]
    pub fn item(id: impl Into<String>) -> Self {
        Self::Id(id.into())
    }

    /// A tag ingredient.
    #[must_use]
    pub fn tag(id: impl Into<String>) -> Self {
        Self::Tag(id.into())
    }
}

/// The oven's slots, as the tick sees them: its input slots and its output slots.
///
/// The glue implements this over the controller's own two item slots (0 in, 1 out); the tests
/// implement it over a bag. Tag matching is behind the trait because only the game knows the
/// world's tags.
pub trait Slots {
    /// How many of `ing` the input slots hold.
    fn count(&self, ing: &RecipeInput) -> u32;
    /// Takes up to `amount` of `ing` out of the input slots, answering how many it took.
    fn take(&mut self, ing: &RecipeInput, amount: u32) -> u32;
    /// How many of `item` the output slots can still take.
    fn room(&self, item: &str, amount: u32) -> u32;
    /// Puts up to `amount` of `item` into the output slots, answering what did not fit.
    fn put(&mut self, item: &str, amount: u32) -> u32;
    /// Whether the output slots can take **every** entry of `totals` at once.
    ///
    /// The whole result, not each item on its own: a slot holds one item, so asking
    /// [`Slots::room`] once per entry counts a single free slot once per distinct item and starts
    /// a craft whose second result can never be stored. An implementation simulates
    /// [`Slots::put`] over its own output slots and refuses when any of the result is left over.
    fn room_all(&self, totals: &[(&str, u32)]) -> bool;
}

/// Whether the `slots` can take every one of `totals`, all at once — the simulation behind
/// [`Slots::room_all`].
///
/// Each slot holds at most `stack_size` of one item, and a result that another item already
/// occupies gets nothing from that slot: this is exactly what [`Slots::put`] does, so a refusal
/// here means a real put would have left items behind.
#[must_use]
pub fn stores_all<K: Copy + PartialEq>(
    slots: &[Option<(K, u32)>],
    totals: &[(K, u32)],
    stack_size: impl Fn(K) -> u32,
) -> bool {
    let mut taken: Vec<Option<(K, u32)>> = slots.to_vec();
    for (item, amount) in totals {
        let limit = stack_size(*item);
        let mut left = *amount;
        for slot in &mut taken {
            if left == 0 {
                break;
            }
            match slot {
                Some((held, count)) if held == item => {
                    let fits = limit.saturating_sub(*count).min(left);
                    *count += fits;
                    left -= fits;
                }
                Some(_) => {}
                None => {
                    let fits = limit.min(left);
                    *slot = Some((*item, fits));
                    left -= fits;
                }
            }
        }
        if left > 0 {
            return false;
        }
    }
    true
}

/// One machine recipe, in the shape the oven runs it: what it takes, what it makes, its EU a
/// tick and its duration. Upstream's `MachineRecipe` holds the same numbers, plus the fluid
/// outputs this port records as a gap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OvenRecipe {
    /// The recipe's id, as the data file names it.
    pub id: String,
    /// What it takes, each with its amount.
    pub inputs: Vec<(RecipeInput, u32)>,
    /// What it makes, each with its amount.
    pub outputs: Vec<(String, u32)>,
    /// EU a tick, before the tier's cost multiplier.
    pub eu: i32,
    /// Ticks one craft takes.
    pub duration: i32,
}

impl OvenRecipe {
    /// How many crafts the slots can supply at once, at most `max` (the tier's batch size).
    #[must_use]
    pub fn batches_for(&self, slots: &dyn Slots, max: u32) -> u32 {
        self.inputs.iter().fold(max, |batches, (ing, amount)| {
            if *amount == 0 {
                batches
            } else {
                batches.min(slots.count(ing) / amount)
            }
        })
    }

    /// What one `batches` run makes of each output item, one entry per distinct item.
    #[must_use]
    pub fn output_totals(&self, batches: u32) -> Vec<(&str, u32)> {
        let mut totals: Vec<(&str, u32)> = Vec::with_capacity(self.outputs.len());
        for (item, amount) in &self.outputs {
            let made = amount.saturating_mul(batches);
            match totals.iter_mut().find(|(held, _)| held == item) {
                Some((_, total)) => *total = total.saturating_add(made),
                None => totals.push((item.as_str(), made)),
            }
        }
        totals
    }

    /// Whether the output slots can take everything a `batches` run makes — the **complete**
    /// result, checked atomically.
    ///
    /// The tick spends the inputs and the energy only for a batch that passes this, so a batch
    /// whose product the output slot cannot hold is never started (and a run that finished while
    /// the output filled waits rather than dropping its product). A craft with two distinct
    /// results needs two slots: the oven's output is one, so such a row is refused here and never
    /// takes an input or a unit of energy it could not turn into a stored product.
    #[must_use]
    pub fn outputs_fit(&self, slots: &dyn Slots, batches: u32) -> bool {
        slots.room_all(&self.output_totals(batches))
    }

    /// The most crafts whose inputs the slots can supply *and* whose whole product they can hold,
    /// at most `max`. A row whose complete result cannot be stored at any batch size is `0`, so
    /// the tick skips it instead of starting a craft it would have to drop.
    #[must_use]
    pub fn batches_that_fit(&self, slots: &dyn Slots, max: u32) -> u32 {
        let mut batches = self.batches_for(slots, max);
        while batches > 0 && !self.outputs_fit(slots, batches) {
            batches -= 1;
        }
        batches
    }

    /// Takes `batches` crafts' worth of every input.
    pub fn take_inputs(&self, slots: &mut dyn Slots, batches: u32) {
        for (ing, amount) in &self.inputs {
            slots.take(ing, amount.saturating_mul(batches));
        }
    }

    /// One craft's EU a tick at `coil`, in thousandths of an EU: `eu * cost_permille`.
    #[must_use]
    pub fn per_tick_milli_eu(&self, coil: CoilTier) -> i64 {
        i64::from(self.eu) * i64::from(coil.cost_permille())
    }

    /// One craft's cost a tick in thousandths of an FE, which is what the buffer stores.
    #[must_use]
    pub fn per_tick_milli_fe(&self, coil: CoilTier) -> i64 {
        self.per_tick_milli_eu(coil) * i64::from(FE_PER_EU)
    }

    /// One craft's whole cost in thousandths of an FE.
    #[must_use]
    pub fn run_milli_fe(&self, coil: CoilTier) -> i64 {
        self.per_tick_milli_fe(coil) * i64::from(self.duration)
    }
}

/// The jar's own recipe, the rule the mod adds to its parent's coke oven.
#[must_use]
pub fn builtin_recipes() -> Vec<OvenRecipe> {
    vec![OvenRecipe {
        id: OWN_RECIPE_ID.to_owned(),
        inputs: vec![(RecipeInput::tag(LOG_TAG), 4)],
        outputs: vec![("minecraft:charcoal".to_owned(), 5)],
        eu: BASE_EU,
        duration: BASE_DURATION,
    }]
}

/// The shipped recipe file, read through the same reader the parent's recipes go through.
#[must_use]
pub fn shipped_recipe() -> Option<OvenRecipe> {
    recipe_from_json(OWN_RECIPE_ID, SHIPPED_RECIPE_JSON)
}

/// The table with the read rows applied: a read recipe replaces a builtin row of the same id
/// (a data pack's override), and new ids are appended in read order.
#[must_use]
pub fn merge_recipes(builtin: Vec<OvenRecipe>, read: Vec<OvenRecipe>) -> Vec<OvenRecipe> {
    let mut table = builtin;
    for recipe in read {
        table.retain(|held| held.id != recipe.id);
        table.push(recipe);
    }
    table
}

/// The recipes of `kind` as the host hands them over, kept as the pair a caller joins: each
/// recipe's id and its file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadRecipe {
    /// The recipe's id (`<namespace>:<path under data/…/recipe/>`).
    pub id: String,
    /// The recipe's file, as text.
    pub json: String,
}

/// Every readable recipe of the list, parsed: rows this oven cannot run are skipped, never
/// guessed.
#[must_use]
pub fn recipes_from(read: &[ReadRecipe]) -> Vec<OvenRecipe> {
    read.iter()
        .filter_map(|recipe| recipe_from_json(&recipe.id, &recipe.json))
        .collect()
}

/// One machine recipe from its data file, or `None` when the file is not one this oven can run:
/// malformed JSON, no `eu`/`duration`, no item input, no item output, an ingredient that is
/// neither `item` nor `tag`, or a fluid input (the oven has no fluid tank).
///
/// Both list forms MI's data uses are accepted: an array of entries, and the single object the
/// parent's own carried files write. `fluid_outputs` are ignored — this port has no fluid
/// storage for them (the creosote gap in `notes.md`).
#[must_use]
pub fn recipe_from_json(id: &str, json: &str) -> Option<OvenRecipe> {
    let Json::Object(fields) = parse_json(json)? else {
        return None;
    };
    let eu = number(&fields, "eu")?;
    let duration = number(&fields, "duration")?;
    let eu = whole(eu).filter(|eu| *eu > 0)?;
    let duration = whole(duration).filter(|d| *d > 0)?;
    if fields
        .iter()
        .any(|(name, value)| name == "fluid_inputs" && !is_empty(value))
    {
        return None;
    }
    let inputs = ingredient_entries(&fields, "item_inputs")?;
    let outputs = output_entries(&fields, "item_outputs")?;
    if inputs.is_empty() || outputs.is_empty() {
        return None;
    }
    Some(OvenRecipe {
        id: id.to_owned(),
        inputs,
        outputs,
        eu,
        duration,
    })
}

/// A parsed JSON value: the subset the recipe files use.
#[derive(Debug, Clone, PartialEq)]
enum Json {
    Word(String),
    Number(f64),
    Bool(bool),
    Null,
    Array(Vec<Self>),
    Object(Vec<(String, Self)>),
}

/// Parses one JSON document, `None` for anything malformed or followed by other text.
fn parse_json(text: &str) -> Option<Json> {
    let mut cursor = Cursor { text, at: 0 };
    let value = cursor.value()?;
    cursor.space();
    (cursor.at == text.len()).then_some(value)
}

/// A byte cursor over one document.
struct Cursor<'a> {
    text: &'a str,
    at: usize,
}

impl Cursor<'_> {
    fn space(&mut self) {
        let rest = &self.text[self.at..];
        self.at += rest.len() - rest.trim_start().len();
    }

    fn peek(&self) -> Option<char> {
        self.text[self.at..].chars().next()
    }

    fn take(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn value(&mut self) -> Option<Json> {
        self.space();
        match self.peek()? {
            '"' => self.string().map(Json::Word),
            '{' => {
                self.take();
                let mut fields = Vec::new();
                self.space();
                if self.peek() == Some('}') {
                    self.take();
                    return Some(Json::Object(fields));
                }
                loop {
                    self.space();
                    let name = self.string()?;
                    self.space();
                    if self.take()? != ':' {
                        return None;
                    }
                    fields.push((name, self.value()?));
                    self.space();
                    match self.take()? {
                        ',' => continue,
                        '}' => return Some(Json::Object(fields)),
                        _ => return None,
                    }
                }
            }
            '[' => {
                self.take();
                let mut items = Vec::new();
                self.space();
                if self.peek() == Some(']') {
                    self.take();
                    return Some(Json::Array(items));
                }
                loop {
                    items.push(self.value()?);
                    self.space();
                    match self.take()? {
                        ',' => continue,
                        ']' => return Some(Json::Array(items)),
                        _ => return None,
                    }
                }
            }
            't' => self.word("true", Json::Bool(true)),
            'f' => self.word("false", Json::Bool(false)),
            'n' => self.word("null", Json::Null),
            c if c.is_ascii_digit() || c == '-' => self.number().map(Json::Number),
            _ => None,
        }
    }

    fn word(&mut self, want: &str, value: Json) -> Option<Json> {
        if self.text[self.at..].starts_with(want) {
            self.at += want.len();
            Some(value)
        } else {
            None
        }
    }

    fn string(&mut self) -> Option<String> {
        if self.take()? != '"' {
            return None;
        }
        let mut out = String::new();
        loop {
            match self.take()? {
                '"' => return Some(out),
                '\\' => match self.take()? {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'b' => out.push('\u{8}'),
                    'f' => out.push('\u{c}'),
                    'u' => {
                        let mut code = 0_u32;
                        for _ in 0..4 {
                            code = code * 16 + self.take()?.to_digit(16)?;
                        }
                        out.push(char::from_u32(code)?);
                    }
                    other => out.push(other),
                },
                c => out.push(c),
            }
        }
    }

    fn number(&mut self) -> Option<f64> {
        let start = self.at;
        while self
            .peek()
            .is_some_and(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'))
        {
            self.at += 1;
        }
        self.text[start..self.at].parse().ok()
    }
}

/// A JSON number as an `i32`, `None` when it is not a whole number this type holds.
fn whole(value: f64) -> Option<i32> {
    (value.is_finite()
        && value.fract() == 0.0
        && value >= f64::from(i32::MIN)
        && value <= f64::from(i32::MAX))
    .then_some(value as i32)
}

/// The `name` field of an object, if it holds a number.
fn number(fields: &[(String, Json)], name: &str) -> Option<f64> {
    match fields
        .iter()
        .find(|(field, _)| field == name)
        .map(|(_, v)| v)
    {
        Some(Json::Number(value)) => Some(*value),
        _ => None,
    }
}

/// Whether a value is an empty list or an empty object.
fn is_empty(value: &Json) -> bool {
    match value {
        Json::Array(items) => items.is_empty(),
        Json::Object(fields) => fields.is_empty(),
        _ => false,
    }
}

/// The entries of a list field, in either form: one object, or an array of objects.
fn entries<'a>(fields: &'a [(String, Json)], name: &str) -> Option<Vec<&'a [(String, Json)]>> {
    let value = fields
        .iter()
        .find(|(field, _)| field == name)
        .map(|(_, value)| value)?;
    match value {
        Json::Object(entry) => Some(vec![entry.as_slice()]),
        Json::Array(items) => items
            .iter()
            .map(|item| match item {
                Json::Object(entry) => Some(entry.as_slice()),
                _ => None,
            })
            .collect(),
        _ => None,
    }
}

/// The `item_inputs` entries: each an `item` or a `tag`, with an `amount`.
fn ingredient_entries(fields: &[(String, Json)], name: &str) -> Option<Vec<(RecipeInput, u32)>> {
    entries(fields, name)?
        .into_iter()
        .map(|entry| {
            let amount = u32::try_from(number(entry, "amount")? as i64).ok()?;
            if amount == 0 {
                return None;
            }
            let text = |key: &str| match entry.iter().find(|(field, _)| field == key) {
                Some((_, Json::Word(value))) => Some(value.clone()),
                _ => None,
            };
            // Exactly one of `item`/`tag`, never a guess between them.
            let ingredient = match (text("item"), text("tag")) {
                (Some(item), None) => RecipeInput::Id(item),
                (None, Some(tag)) => RecipeInput::Tag(tag),
                _ => return None,
            };
            Some((ingredient, amount))
        })
        .collect()
}

/// The `item_outputs` entries: each an `item` with an `amount`.
fn output_entries(fields: &[(String, Json)], name: &str) -> Option<Vec<(String, u32)>> {
    entries(fields, name)?
        .into_iter()
        .map(|entry| {
            let amount = u32::try_from(number(entry, "amount")? as i64).ok()?;
            if amount == 0 {
                return None;
            }
            let item = match entry.iter().find(|(field, _)| field == "item") {
                Some((_, Json::Word(value))) => value.clone(),
                _ => return None,
            };
            Some((item, amount))
        })
        .collect()
}

/// What the controller saves, so a reload resumes its run and its shell.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saved {
    /// Stored FE (the saved `energy` key).
    pub energy: i32,
    /// The run's spent cost, in thousandths of an FE.
    pub used_milli_fe: i64,
    /// The run's whole cost, in thousandths of an FE.
    pub run_milli_fe: i64,
    /// The run's cost a tick, in thousandths of an FE.
    pub per_tick_milli_fe: i64,
    /// How many crafts the run makes at once.
    pub batches: u32,
    /// The active recipe's id.
    pub active: Option<String>,
    /// Whether the shell matched at the last check.
    pub formed: bool,
    /// The members that were wrong or missing at the last check.
    pub missing: u8,
    /// How many hatches the last match found.
    pub hatches: u32,
    /// The coil tier the last match resolved.
    pub coil: CoilTier,
}

/// What the readout prints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    /// Stored FE.
    pub energy: i32,
    /// The run's cost a tick, in FE.
    pub fe_per_tick: i64,
    /// Progress through the run, in thousandths.
    pub progress_permille: u16,
    /// The active recipe's id.
    pub active: Option<String>,
    /// Whether the shell matched.
    pub formed: bool,
    /// How many members were wrong or missing.
    pub missing: u8,
    /// The coil tier the shell resolved.
    pub coil: CoilTier,
    /// How many crafts the run makes at once.
    pub batches: u32,
    /// How many hatches the shell holds.
    pub hatches: u32,
}

/// What one tick did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tick {
    /// Whether the run is spending energy.
    pub active: bool,
    /// The recipe a run completed this tick, if any.
    pub crafted: Option<String>,
    /// The FE taken out of the buffer this tick.
    pub energy_used_fe: i32,
    /// The crafts the run started (or completed) at once.
    pub batches: u32,
}

/// The oven's state: its buffer, its run, its shell and its tier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Oven {
    /// Stored FE.
    pub energy: i32,
    /// The run's spent cost, in thousandths of an FE.
    pub used_milli_fe: i64,
    /// The run's whole cost, in thousandths of an FE.
    pub run_milli_fe: i64,
    /// The run's cost a tick, in thousandths of an FE.
    pub per_tick_milli_fe: i64,
    /// How many crafts the run makes at once.
    pub batches: u32,
    /// The active recipe's id.
    pub active: Option<String>,
    /// Whether the shell matched.
    pub formed: bool,
    /// How many members were wrong or missing.
    pub missing: u8,
    /// How many hatches the shell holds.
    pub hatches: u32,
    /// The coil tier the shell resolved.
    pub coil: CoilTier,
}

impl Default for Oven {
    fn default() -> Self {
        Self::new()
    }
}

impl Oven {
    /// A fresh controller: empty, unformed, and cupronickel until a match says otherwise.
    #[must_use]
    pub fn new() -> Self {
        Self {
            energy: 0,
            used_milli_fe: 0,
            run_milli_fe: 0,
            per_tick_milli_fe: 0,
            batches: 0,
            active: None,
            formed: false,
            missing: 0,
            hatches: 0,
            coil: CoilTier::Cupronickel,
        }
    }

    /// The oven a saved compound describes.
    #[must_use]
    pub fn from_saved(saved: &Saved) -> Self {
        // A run with no cost (an older save, or a table that lost its row) is no run: keeping it
        // would either complete for free or never complete.
        let active = saved
            .active
            .clone()
            .filter(|_| saved.run_milli_fe > 0 && saved.per_tick_milli_fe > 0);
        let running = active.is_some();
        Self {
            energy: saved.energy.clamp(0, OVEN_CAPACITY_FE),
            used_milli_fe: if running {
                saved.used_milli_fe.max(0)
            } else {
                0
            },
            run_milli_fe: if running {
                saved.run_milli_fe.max(0)
            } else {
                0
            },
            per_tick_milli_fe: if running {
                saved.per_tick_milli_fe.max(0)
            } else {
                0
            },
            batches: if running { saved.batches.max(1) } else { 0 },
            active,
            formed: saved.formed,
            missing: saved.missing.min(33),
            hatches: saved.hatches,
            coil: saved.coil,
        }
    }

    /// What to save.
    #[must_use]
    pub fn saved(&self) -> Saved {
        Saved {
            energy: self.energy,
            used_milli_fe: self.used_milli_fe,
            run_milli_fe: self.run_milli_fe,
            per_tick_milli_fe: self.per_tick_milli_fe,
            batches: self.batches,
            active: self.active.clone(),
            formed: self.formed,
            missing: self.missing,
            hatches: self.hatches,
            coil: self.coil,
        }
    }

    /// Takes up to `amount` FE into the buffer, answering how many it took.
    pub fn insert_fe(&mut self, amount: i32) -> i32 {
        let taken = amount.clamp(0, OVEN_CAPACITY_FE - self.energy);
        self.energy += taken;
        taken
    }

    /// What the readout prints.
    #[must_use]
    pub fn status(&self) -> Status {
        let progress = if self.run_milli_fe > 0 {
            (self.used_milli_fe * 1_000 / self.run_milli_fe).clamp(0, 1_000)
        } else {
            0
        };
        Status {
            energy: self.energy,
            fe_per_tick: self.per_tick_milli_fe / 1_000,
            progress_permille: u16::try_from(progress).unwrap_or(0),
            active: self.active.clone(),
            formed: self.formed,
            missing: self.missing,
            coil: self.coil,
            batches: self.batches,
            hatches: self.hatches,
        }
    }

    /// One server tick: start a run if the shell is whole and the inputs *and* the output room
    /// allow it, spend the run's EU out of the buffer, and finish it into the output slots.
    ///
    /// The cost is taken a whole FE at a time (a tick never spends a fraction of one), so a
    /// buffer that is short by less than a tick's bill stalls instead of overdrawing: 12,780 FE
    /// pays 159 ticks of an 8 EU/t run and leaves 2 EU unpaid.
    ///
    /// The batch is limited by the output room **before** the inputs are taken, and a run whose
    /// product no longer fits when it finishes stays finished-but-waiting: the inputs and the
    /// energy were already spent, so discarding the product would lose them for nothing.
    pub fn tick(&mut self, slots: &mut dyn Slots, recipes: &[OvenRecipe]) -> Tick {
        if !self.formed {
            return Tick::default();
        }
        // A run whose recipe the table no longer holds is dropped, as upstream resets a
        // crafter whose recipe went away with a data pack.
        if self
            .active
            .as_ref()
            .is_some_and(|id| !recipes.iter().any(|held| &held.id == id))
        {
            self.active = None;
            self.used_milli_fe = 0;
            self.run_milli_fe = 0;
            self.per_tick_milli_fe = 0;
            self.batches = 0;
            return Tick::default();
        }
        let mut started = None;
        if self.active.is_none()
            && self.energy > 0
            && let Some(found) = recipes.iter().find_map(|recipe| {
                // A row whose whole product cannot fit is skipped, so it cannot block a later row
                // that would fit; `batches_that_fit` also covers the input supply (`can_start`).
                let batches = recipe.batches_that_fit(slots, self.coil.batch());
                (batches > 0).then_some((recipe, batches))
            })
        {
            let (recipe, batches) = found;
            recipe.take_inputs(slots, batches);
            self.active = Some(recipe.id.clone());
            self.batches = batches;
            self.used_milli_fe = 0;
            self.run_milli_fe = recipe.run_milli_fe(self.coil) * i64::from(batches);
            self.per_tick_milli_fe = recipe.per_tick_milli_fe(self.coil) * i64::from(batches);
            started = Some(batches);
        }
        let Some(active) = self.active.clone() else {
            return Tick::default();
        };
        let remaining = (self.run_milli_fe - self.used_milli_fe).max(0);
        let need_now = remaining.min(self.per_tick_milli_fe.max(1));
        let need_fe = (need_now + 999) / 1_000;
        let taken = i32::try_from(need_fe)
            .unwrap_or(i32::MAX)
            .min(self.energy)
            .max(0);
        if taken > 0 {
            self.energy -= taken;
            self.used_milli_fe =
                (self.used_milli_fe + i64::from(taken) * 1_000).min(self.run_milli_fe);
        }
        let mut crafted = None;
        let mut completed_at = 0;
        if self.run_milli_fe > 0 && self.used_milli_fe >= self.run_milli_fe {
            let batches = self.batches.max(1);
            if let Some(recipe) = recipes.iter().find(|held| held.id == active)
                && recipe.outputs_fit(slots, batches)
            {
                for (item, amount) in recipe.output_totals(batches) {
                    let left = slots.put(item, amount);
                    // The room check above precedes this write, so everything fits: a leftover
                    // here would be a `Slots` implementation disagreeing with its own `room`.
                    debug_assert_eq!(left, 0, "the output room check precedes the put");
                }
                crafted = Some(active);
                completed_at = batches;
                self.active = None;
                self.used_milli_fe = 0;
                self.run_milli_fe = 0;
                self.per_tick_milli_fe = 0;
                self.batches = 0;
            }
        }
        Tick {
            active: taken > 0 || started.is_some(),
            crafted,
            energy_used_fe: taken,
            batches: started
                .or((completed_at > 0).then_some(completed_at))
                .unwrap_or(0),
        }
    }
}

/// How many items a move lifts out of `count`: a whole stack into an empty slot, the free room
/// into a stack that can merge, nothing into another item or one whose components differ.
///
/// The decision is separate from the move so it can be tested without a game: only the glue knows
/// an [`ItemStack`]'s components, and it reports what the target holds through [`Target`].
#[must_use]
pub fn transfer_count(count: u32, target: Target, stack_size: u32) -> u32 {
    match target {
        Target::Empty => count.min(stack_size),
        Target::Mergeable(held) => stack_size.saturating_sub(held).min(count),
        Target::Mismatched => 0,
    }
}

/// What a move's destination slot holds, as the merge decision needs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// Nothing: a whole stack fits, up to the item's stack size.
    Empty,
    /// A stack of the same item whose component patch matches, holding this many.
    Mergeable(u32),
    /// Another item, or the same one with a different component patch: nothing merges.
    Mismatched,
}

/// What reading one slot answered.
///
/// A refusal is **not** an empty slot: the pump cannot know what the slot holds, so it must abort
/// rather than act on an answer it did not get. Collapsing the two is how a stack is taken out of
/// a slot that was never read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SlotRead<T> {
    /// The slot holds this.
    Holds(T),
    /// The slot is empty.
    Empty,
    /// The read was refused: a stale handle, a slot the entity does not declare, or a read the
    /// host will not serve.
    Failed,
}

impl<T> SlotRead<T> {
    /// What a `Result<Option<T>, _>` read answered.
    #[must_use]
    pub fn of<E>(read: Result<Option<T>, E>) -> Self {
        match read {
            Ok(Some(value)) => Self::Holds(value),
            Ok(None) => Self::Empty,
            Err(_) => Self::Failed,
        }
    }
}

/// What one of a move's two writes reported.
///
/// The pump writes both sides inside one transaction, so keeping one side of a pair whose other
/// side was denied either duplicates the items or destroys them: only two real changes commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteOutcome {
    /// The write changed the slot.
    Changed,
    /// The write reported no change: the value was already there, or the holder would not take it.
    Unchanged,
    /// The write was denied: a stale handle, an invalid stack or a count over the slot's limit.
    Denied,
}

impl WriteOutcome {
    /// What a write's `Result<bool, _>` answered.
    #[must_use]
    pub fn of<E>(write: Result<bool, E>) -> Self {
        match write {
            Ok(true) => Self::Changed,
            Ok(false) => Self::Unchanged,
            Err(_) => Self::Denied,
        }
    }

    /// Whether both halves of a move may be kept.
    #[must_use]
    pub fn both(self, other: Self) -> bool {
        self == Self::Changed && other == Self::Changed
    }
}

/// How much energy a move lifts from one buffer into another: what the source holds, what the
/// target's room allows and the move's own limit, whichever is smallest, never negative.
#[must_use]
pub fn move_energy_count(from: i32, to: i32, to_capacity: i32, max: i32) -> i32 {
    let room = to_capacity.saturating_sub(to).max(0);
    from.max(0).min(max.max(0)).min(room)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    /// The one tag the tests use, and the items the fake world holds in it.
    const LOGS: &str = "minecraft:logs_that_burn";
    const LOG_ITEMS: [&str; 2] = ["minecraft:oak_log", "minecraft:birch_log"];

    /// The parent's own carried coke file, in the object form the parent ships.
    const COKE_JSON: &str = r#"{
      "type": "modern_industrialization:coke_oven",
      "eu": 2,
      "duration": 600,
      "item_inputs": { "item": "minecraft:coal", "amount": 1 },
      "fluid_outputs": { "fluid": "modern_industrialization:creosote", "amount": 500, "probability": 0.5 },
      "item_outputs": { "item": "modern_industrialization:coke", "amount": 1 }
    }"#;

    /// The jar's own recipe, in the array form the add-on ships.
    const LOGS_JSON: &str = r#"{
      "type": "industrialization_overdrive:pyrolyse_oven",
      "duration": 160,
      "eu": 8,
      "fluid_outputs": [ { "amount": 1000, "fluid": "modern_industrialization:creosote" } ],
      "item_inputs": [ { "amount": 4, "tag": "minecraft:logs_that_burn" } ],
      "item_outputs": [ { "amount": 5, "item": "minecraft:charcoal" } ]
    }"#;

    /// A level seen by the matcher: absolute position to block id.
    struct TestShell(HashMap<[i32; 3], String>);

    impl Shell for TestShell {
        fn block_at(&self, pos: [i32; 3]) -> Option<String> {
            self.0.get(&pos).cloned()
        }
    }

    impl TestShell {
        /// Every member of `coil`'s shell, then `hatches` written over it.
        fn full(coil: CoilTier, hatches: &[([i32; 3], &str)]) -> Self {
            let mut map = HashMap::new();
            for member in shell(coil) {
                map.insert(member.offset, member.block.to_owned());
            }
            for (offset, id) in hatches {
                map.insert(*offset, (*id).to_owned());
            }
            Self(map)
        }

        /// Writes one block over the shell.
        fn with(&mut self, offset: [i32; 3], id: &str) {
            self.0.insert(offset, id.to_owned());
        }
    }

    /// One item in and one item out, with the log tag the recipes use: what the
    /// controller's own two slots are.
    struct Bag {
        input: Option<(String, u32)>,
        output: Option<(String, u32)>,
    }

    impl Bag {
        fn with_input(item: &str, count: u32) -> Self {
            Self {
                input: Some((item.to_owned(), count)),
                output: None,
            }
        }

        fn with_output(input: &str, count: u32, output: &str, made: u32) -> Self {
            Self {
                input: Some((input.to_owned(), count)),
                output: Some((output.to_owned(), made)),
            }
        }

        fn has(&self, item: &str) -> u32 {
            match &self.output {
                Some((held, count)) if held == item => *count,
                _ => 0,
            }
        }

        /// Fills the output slot with `made` of `item`, as a hopper or a player would.
        fn fill_output(&mut self, item: &str, made: u32) {
            self.output = Some((item.to_owned(), made));
        }

        /// Empties the output slot, as the output hatch does when it drains it.
        fn drain_output(&mut self) {
            self.output = None;
        }
    }

    /// Whether `item` is what `ing` names.
    fn matches(item: &str, ing: &RecipeInput) -> bool {
        match ing {
            RecipeInput::Id(id) => item == id,
            RecipeInput::Tag(tag) => *tag == LOGS && LOG_ITEMS.contains(&item),
        }
    }

    impl Slots for Bag {
        fn count(&self, ing: &RecipeInput) -> u32 {
            match &self.input {
                Some((item, count)) if matches(item, ing) => *count,
                _ => 0,
            }
        }

        fn take(&mut self, ing: &RecipeInput, amount: u32) -> u32 {
            let taken = self.count(ing).min(amount);
            if let Some((item, count)) = self.input.as_mut()
                && matches(item, ing)
            {
                *count -= taken;
            }
            taken
        }

        fn room(&self, item: &str, amount: u32) -> u32 {
            match &self.output {
                Some((held, count)) if held == item => {
                    STACK_SIZE.saturating_sub(*count).min(amount)
                }
                Some(_) => 0,
                None => STACK_SIZE.min(amount),
            }
        }

        fn put(&mut self, item: &str, amount: u32) -> u32 {
            let fits = self.room(item, amount);
            match &mut self.output {
                Some((held, count)) if held == item => *count += fits,
                Some(_) => return amount,
                None => self.output = Some((item.to_owned(), fits)),
            }
            amount - fits
        }

        fn room_all(&self, totals: &[(&str, u32)]) -> bool {
            let slots = [self
                .output
                .as_ref()
                .map(|(item, count)| (item.as_str(), *count))];
            stores_all(&slots, totals, |_| STACK_SIZE)
        }
    }

    // -----------------------------------------------------------------------
    // The shell template
    // -----------------------------------------------------------------------

    #[test]
    fn the_shell_is_33_members_17_casing_and_16_coil() {
        for coil in [CoilTier::Cupronickel, CoilTier::Kanthal] {
            let members = shell(coil);
            assert_eq!(members.len(), 33, "{coil:?}");
            assert_eq!(
                members
                    .iter()
                    .filter(|member| member.block == BRONZE_PLATED_BRICKS)
                    .count(),
                17,
                "{coil:?}: the front and back layers are 9 casing positions each, less the controller"
            );
            assert_eq!(
                members
                    .iter()
                    .filter(|member| member.block == coil.coil())
                    .count(),
                16,
                "{coil:?}: the two middle layers are 8 coil positions each"
            );
        }
    }

    #[test]
    fn the_controller_and_its_two_interior_centres_are_not_members() {
        let members = shell(CoilTier::Cupronickel);
        for absent in [[0, 0, 0], [0, 0, 1], [0, 0, 2]] {
            assert!(
                members.iter().all(|member| member.offset != absent),
                "{absent:?} is not part of the shape"
            );
        }
        // 3 wide (x), 3 tall (y), 4 deep (z), and the controller layer is z = 0.
        assert!(members.iter().all(|member| {
            (-1..=1).contains(&member.offset[0])
                && (-1..=1).contains(&member.offset[1])
                && (0..=3).contains(&member.offset[2])
        }));
        assert_eq!(
            members
                .iter()
                .filter(|member| member.offset[2] == 0 || member.offset[2] == 3)
                .count(),
            17,
            "the end layers are 9 positions each; the controller's own (0,0,0) is one of \
             those 18 and is not a member"
        );
    }

    #[test]
    fn the_coil_block_decides_the_tier_and_the_batch() {
        assert_eq!(CoilTier::Cupronickel.batch(), 8);
        assert_eq!(CoilTier::Cupronickel.cost_permille(), 1000);
        assert_eq!(CoilTier::Kanthal.batch(), 32);
        assert_eq!(CoilTier::Kanthal.cost_permille(), 750);
        assert_eq!(
            CoilTier::from_coil(CUPRONICKEL_COIL),
            Some(CoilTier::Cupronickel)
        );
        assert_eq!(CoilTier::from_coil(KANTHAL_COIL), Some(CoilTier::Kanthal));
        assert_eq!(CoilTier::from_coil(BRONZE_PLATED_BRICKS), None);

        let kanthal = TestShell::full(CoilTier::Kanthal, &[]);
        let matched = match_shape(&kanthal, [0, 0, 0]);
        assert!(matched.formed, "missing {}", matched.missing);
        assert_eq!(matched.coil, Some(CoilTier::Kanthal));
    }

    #[test]
    fn a_full_shell_of_casing_and_coil_forms_and_records_its_hatches() {
        let built = TestShell::full(
            CoilTier::Cupronickel,
            &[
                (
                    [-1, -1, 0],
                    "modern_industrialization:bronze_item_input_hatch",
                ),
                (
                    [1, 1, 3],
                    "modern_industrialization:bronze_item_output_hatch",
                ),
                ([1, -1, 0], "modern_industrialization:lv_energy_input_hatch"),
            ],
        );
        let matched = match_shape(&built, [0, 0, 0]);
        assert!(matched.formed, "missing {}", matched.missing);
        assert_eq!(matched.missing, 0);
        assert_eq!(matched.hatches.len(), 3);
        assert_eq!(matched.coil, Some(CoilTier::Cupronickel));
        let kinds: Vec<Hatch> = matched.hatches.iter().map(|(_, kind)| *kind).collect();
        assert!(kinds.contains(&Hatch::ItemInput));
        assert!(kinds.contains(&Hatch::ItemOutput));
        assert!(kinds.contains(&Hatch::EnergyInput(EnergyTier::Lv)));
    }

    #[test]
    fn a_brick_where_a_coil_belongs_is_not_the_kanthal_shell() {
        let mut built = TestShell::full(CoilTier::Kanthal, &[]);
        assert!(match_shape(&built, [0, 0, 0]).formed);
        built.with([1, 0, 1], BRONZE_PLATED_BRICKS);
        let matched = match_shape(&built, [0, 0, 0]);
        assert!(
            !matched.formed,
            "a brick in a coil position must not form the shell"
        );
        assert_eq!(matched.missing, 1);
        assert_eq!(matched.coil, None, "no tier's template matched");
    }

    #[test]
    fn a_coil_where_a_casing_belongs_is_not_the_shell_either() {
        let mut built = TestShell::full(CoilTier::Cupronickel, &[]);
        built.with([1, 1, 3], CUPRONICKEL_COIL);
        let matched = match_shape(&built, [0, 0, 0]);
        assert!(!matched.formed);
        assert_eq!(matched.missing, 1);
    }

    #[test]
    fn an_energy_input_hatch_may_hold_a_casing_position_but_an_energy_output_may_not() {
        for offset in [
            [-1, -1, 0],
            [0, -1, 0],
            [1, -1, 0],
            [-1, 0, 0],
            [1, 0, 0],
            [-1, 1, 0],
            [0, 1, 0],
            [1, 1, 0],
            [-1, -1, 3],
            [1, 1, 3],
        ] {
            let built = TestShell::full(
                CoilTier::Cupronickel,
                &[(offset, "modern_industrialization:hv_energy_input_hatch")],
            );
            let matched = match_shape(&built, [0, 0, 0]);
            assert!(matched.formed, "{offset:?}: missing {}", matched.missing);
        }
        let output = TestShell::full(
            CoilTier::Cupronickel,
            &[([1, 1, 3], "modern_industrialization:hv_energy_output_hatch")],
        );
        let matched = match_shape(&output, [0, 0, 0]);
        assert!(
            !matched.formed,
            "the jar's HatchFlags name ENERGY_INPUT, not ENERGY_OUTPUT"
        );
        assert_eq!(matched.missing, 1);
        // The item and fluid hatches the add-on's own HatchFlags name are allowed.
        for id in [
            "modern_industrialization:bronze_fluid_output_hatch",
            "modern_industrialization:bronze_fluid_input_hatch",
            "modern_industrialization:bronze_item_input_hatch",
        ] {
            let built = TestShell::full(CoilTier::Cupronickel, &[([1, 1, 3], id)]);
            assert!(match_shape(&built, [0, 0, 0]).formed, "{id}");
        }
        // A middle-layer position is coil only.
        let mut built = TestShell::full(CoilTier::Cupronickel, &[]);
        built.with(
            [1, 0, 1],
            "modern_industrialization:bronze_item_input_hatch",
        );
        assert!(!match_shape(&built, [0, 0, 0]).formed);
    }

    #[test]
    fn the_oven_takes_energy_input_hatches_and_never_an_output_one() {
        assert_eq!(
            Hatch::from_block("modern_industrialization:lv_energy_input_hatch"),
            Some(Hatch::EnergyInput(EnergyTier::Lv))
        );
        assert_eq!(
            Hatch::from_block("modern_industrialization:superconductor_energy_input_hatch"),
            Some(Hatch::EnergyInput(EnergyTier::Superconductor))
        );
        assert_eq!(
            Hatch::from_block("modern_industrialization:lv_energy_output_hatch"),
            None
        );
        assert_eq!(
            Hatch::from_block("modern_industrialization:bronze_item_output_hatch"),
            Some(Hatch::ItemOutput)
        );
        assert_eq!(Hatch::from_block(KANTHAL_COIL), None);
        assert_eq!(Hatch::from_block("minecraft:stone"), None);
        // The energy hatch's own buffer, at the tier's `30 * 20 * eu` EU.
        assert_eq!(
            Hatch::EnergyInput(EnergyTier::Lv).capacity_fe(),
            30 * 20 * 32 * FE_PER_EU
        );
    }

    // -----------------------------------------------------------------------
    // The recipe table
    // -----------------------------------------------------------------------

    #[test]
    fn the_shipped_recipe_file_is_the_builtin_row() {
        let shipped = shipped_recipe().expect("the shipped file parses");
        let builtin = builtin_recipes()
            .into_iter()
            .find(|recipe| recipe.id == shipped.id)
            .expect("the builtin table holds the shipped recipe's id");
        assert_eq!(
            shipped, builtin,
            "data/…/charcoal_from_logs.json and the builtin row cannot drift"
        );
    }

    #[test]
    fn the_jar_recipe_is_four_logs_to_five_charcoal_at_eight_eu_for_160_ticks() {
        let recipes = builtin_recipes();
        let recipe = recipes.first().expect("one own recipe");
        assert_eq!(
            recipe.id,
            "industrialization_overdrive:pyrolyse_oven/charcoal_from_logs"
        );
        assert_eq!(recipe.eu, 8);
        assert_eq!(recipe.duration, 160);
        assert_eq!(
            recipe.inputs,
            vec![(RecipeInput::tag(LOGS), 4)],
            "4 x #minecraft:logs_that_burn"
        );
        assert_eq!(
            recipe.outputs,
            vec![("minecraft:charcoal".to_owned(), 5)],
            "5 x minecraft:charcoal"
        );
    }

    #[test]
    fn an_object_form_list_reads_as_one_entry() {
        let recipe = recipe_from_json("modern_industrialization:coke_oven/coke", COKE_JSON)
            .expect("the object form the parent carries parses");
        assert_eq!(recipe.eu, 2);
        assert_eq!(recipe.duration, 600);
        assert_eq!(
            recipe.inputs,
            vec![(RecipeInput::item("minecraft:coal"), 1)]
        );
        assert_eq!(
            recipe.outputs,
            vec![("modern_industrialization:coke".to_owned(), 1)]
        );
    }

    #[test]
    fn an_array_form_list_reads_every_entry() {
        let recipe = recipe_from_json(
            "industrialization_overdrive:pyrolyse_oven/charcoal_from_logs",
            LOGS_JSON,
        )
        .expect("the array form the add-on ships parses");
        assert_eq!(recipe.inputs, vec![(RecipeInput::tag(LOGS), 4)]);
        assert_eq!(recipe.outputs, vec![("minecraft:charcoal".to_owned(), 5)]);
        let two = recipe_from_json(
            "probe:two",
            r#"{"eu":8,"duration":160,
                "item_inputs":[{"amount":4,"tag":"minecraft:logs_that_burn"},{"amount":1,"item":"minecraft:oak_log"}],
                "item_outputs":[{"amount":5,"item":"minecraft:charcoal"}]}"#,
        )
        .expect("two inputs parse");
        assert_eq!(two.inputs.len(), 2);
        assert_eq!(two.inputs[1], (RecipeInput::item("minecraft:oak_log"), 1));
    }

    #[test]
    fn a_malformed_file_is_none_not_a_panic() {
        assert!(recipe_from_json("probe", "not json").is_none());
        assert!(recipe_from_json("probe", "").is_none());
        assert!(
            recipe_from_json("probe", r#"{"eu":8}"#).is_none(),
            "no duration"
        );
        assert!(
            recipe_from_json(
                "probe",
                r#"{"duration":160,"item_inputs":[{"amount":1,"item":"minecraft:oak_log"}],"item_outputs":[{"amount":1,"item":"minecraft:charcoal"}]}"#
            )
            .is_none(),
            "no eu"
        );
        assert!(
            recipe_from_json(
                "probe",
                r#"{"eu":8,"duration":160,"item_inputs":[{"amount":1,"items":["a","b"]}],"item_outputs":[{"amount":1,"item":"c"}]}"#
            )
            .is_none(),
            "an alternative list is not an ingredient this oven can match"
        );
        assert!(
            recipe_from_json(
                "probe",
                r#"{"eu":8,"duration":160,"item_inputs":[{"amount":1,"item":"a"}],"item_outputs":[]}"#
            )
            .is_none(),
            "no item output"
        );
        assert!(
            recipe_from_json(
                "probe",
                r#"{"eu":8,"duration":160,"fluid_inputs":[{"fluid":"minecraft:water","amount":10}],"item_inputs":[{"amount":1,"item":"a"}],"item_outputs":[{"amount":1,"item":"c"}]}"#
            )
            .is_none(),
            "a fluid input cannot be satisfied: the oven has no fluid tank"
        );
    }

    #[test]
    fn a_read_recipe_replaces_the_builtin_with_its_id() {
        let builtin = builtin_recipes();
        let id = builtin[0].id.clone();
        let read = recipe_from_json(
            &id,
            r#"{"eu":9,"duration":100,"item_inputs":[{"amount":1,"item":"minecraft:oak_log"}],"item_outputs":[{"amount":2,"item":"minecraft:charcoal"}]}"#,
        )
        .expect("the override parses");
        let merged = merge_recipes(builtin, vec![read]);
        assert_eq!(
            merged.len(),
            1,
            "the same id replaces, it does not duplicate"
        );
        assert_eq!(merged[0].eu, 9);
        assert_eq!(
            merged[0].outputs,
            vec![("minecraft:charcoal".to_owned(), 2)]
        );
    }

    // -----------------------------------------------------------------------
    // The tick
    // -----------------------------------------------------------------------

    #[test]
    fn four_logs_at_cupronickel_cost_exactly_12800_fe_and_make_five_charcoal() {
        let recipes = builtin_recipes();
        let mut oven = Oven::new();
        oven.formed = true;
        oven.energy = 12_800;
        let mut bag = Bag::with_input("minecraft:oak_log", 4);
        for _ in 0..159 {
            oven.tick(&mut bag, &recipes);
        }
        assert_eq!(bag.has("minecraft:charcoal"), 0, "the run is not over");
        assert_eq!(oven.energy, 80, "159 ticks of 80 FE leave the 160th unpaid");
        assert_eq!(
            bag.count(&RecipeInput::tag(LOGS)),
            0,
            "the 4 logs are taken when the run starts"
        );
        let ticked = oven.tick(&mut bag, &recipes);
        assert_eq!(
            ticked.crafted.as_deref(),
            Some("industrialization_overdrive:pyrolyse_oven/charcoal_from_logs")
        );
        assert_eq!(ticked.batches, 1);
        assert_eq!(bag.has("minecraft:charcoal"), 5);
        assert_eq!(
            oven.energy, 0,
            "8 EU/t x 160 t at 10 FE/EU is exactly 12,800 FE"
        );
        assert_eq!(oven.active, None);
    }

    #[test]
    fn a_short_fill_of_12780_fe_makes_nothing() {
        let recipes = builtin_recipes();
        let mut oven = Oven::new();
        oven.formed = true;
        oven.energy = 12_780;
        let mut bag = Bag::with_input("minecraft:oak_log", 4);
        for _ in 0..200 {
            oven.tick(&mut bag, &recipes);
        }
        assert_eq!(
            bag.has("minecraft:charcoal"),
            0,
            "2 EU short must not finish the run"
        );
        assert_eq!(oven.energy, 0, "the buffer is drained by the attempt");
        assert!(oven.status().progress_permille < 1000);
    }

    #[test]
    fn an_unformed_oven_ticks_nothing() {
        let recipes = builtin_recipes();
        let mut oven = Oven::new();
        oven.energy = 12_800;
        let mut bag = Bag::with_input("minecraft:oak_log", 4);
        for _ in 0..200 {
            let ticked = oven.tick(&mut bag, &recipes);
            assert!(!ticked.active);
        }
        assert_eq!(bag.count(&RecipeInput::tag(LOGS)), 4, "no input is taken");
        assert_eq!(oven.energy, 12_800, "no energy is spent");
        assert_eq!(bag.has("minecraft:charcoal"), 0);
    }

    #[test]
    fn a_proxied_coke_recipe_runs_at_the_tier_multiplier() {
        let coke = recipe_from_json("modern_industrialization:coke_oven/coke", COKE_JSON)
            .expect("the parent's recipe parses");
        let mut oven = Oven::new();
        oven.formed = true;
        oven.coil = CoilTier::Kanthal;
        oven.energy = 9_000;
        let mut bag = Bag::with_input("minecraft:coal", 1);
        let recipes = vec![coke.clone()];
        for _ in 0..600 {
            oven.tick(&mut bag, &recipes);
        }
        assert_eq!(bag.has("modern_industrialization:coke"), 1);
        assert_eq!(
            oven.energy, 0,
            "2 EU/t x 0.75 = 1.5 EU/t = 15 FE/t, 600 ticks = 9,000 FE"
        );

        let mut short = Oven::new();
        short.formed = true;
        short.coil = CoilTier::Kanthal;
        short.energy = 8_985;
        let mut bag = Bag::with_input("minecraft:coal", 1);
        for _ in 0..700 {
            short.tick(&mut bag, &recipes);
        }
        assert_eq!(bag.has("modern_industrialization:coke"), 0, "15 FE short");
    }

    #[test]
    fn a_batch_of_eight_takes_eight_runs_of_logs_and_makes_forty_charcoal() {
        let recipes = builtin_recipes();
        let mut oven = Oven::new();
        oven.formed = true;
        oven.energy = 32_000;
        let mut bag = Bag::with_input("minecraft:oak_log", 32);
        let started = oven.tick(&mut bag, &recipes);
        assert_eq!(started.batches, 8, "cupronickel batches 8");
        assert_eq!(
            bag.count(&RecipeInput::tag(LOGS)),
            0,
            "8 batches x 4 logs are taken at once"
        );
        let mut ticks = 1;
        let mut crafted = None;
        for _ in 0..400 {
            // The energy hatch tops the controller up every tick, as the pump does.
            oven.energy = 32_000;
            let ticked = oven.tick(&mut bag, &recipes);
            ticks += 1;
            if ticked.crafted.is_some() {
                crafted = ticked.crafted;
                break;
            }
        }
        assert_eq!(
            crafted.as_deref(),
            Some("industrialization_overdrive:pyrolyse_oven/charcoal_from_logs")
        );
        assert_eq!(ticks, 160, "a batch runs the recipe's own 160 ticks");
        assert_eq!(bag.has("minecraft:charcoal"), 40, "8 x 5 charcoal");
    }

    #[test]
    fn a_run_whose_output_cannot_hold_the_batch_starts_nothing_and_spends_nothing() {
        let recipes = builtin_recipes();
        let mut oven = Oven::new();
        oven.formed = true;
        oven.energy = 32_000;
        // The output slot holds 60 charcoal: room for 4, while one craft makes 5.
        let mut bag = Bag::with_output("minecraft:oak_log", 32, "minecraft:charcoal", 60);
        let started = oven.tick(&mut bag, &recipes);
        assert_eq!(
            started.batches, 0,
            "a craft whose whole product cannot fit must not start"
        );
        assert_eq!(
            bag.count(&RecipeInput::tag(LOGS)),
            32,
            "the inputs stay in the slot: the batch is limited before anything is spent"
        );
        assert_eq!(bag.has("minecraft:charcoal"), 60, "the output is untouched");
        assert_eq!(oven.energy, 32_000, "no energy is spent");
        assert_eq!(oven.active, None);
    }

    #[test]
    fn a_batch_is_limited_by_the_output_room_before_the_inputs_are_spent() {
        let recipes = builtin_recipes();
        let mut oven = Oven::new();
        oven.formed = true;
        oven.energy = 32_000;
        // Room for 14 charcoal: two of the eight cupronickel batches fit, three do not.
        let mut bag = Bag::with_output("minecraft:oak_log", 32, "minecraft:charcoal", 50);
        let started = oven.tick(&mut bag, &recipes);
        assert_eq!(
            started.batches, 2,
            "only the crafts whose product fits start"
        );
        assert_eq!(
            bag.count(&RecipeInput::tag(LOGS)),
            24,
            "2 batches x 4 logs are taken, the other 24 logs stay"
        );
        for _ in 0..200 {
            oven.tick(&mut bag, &recipes);
        }
        assert_eq!(
            bag.has("minecraft:charcoal"),
            60,
            "2 x 5 charcoal, all of it"
        );
        assert_eq!(
            oven.energy,
            32_000 - 25_600,
            "2 x 12,800 FE were spent, not the 8-batch 102,400"
        );
        assert_eq!(oven.active, None);
    }

    #[test]
    fn a_run_whose_output_filled_mid_craft_waits_rather_than_losing_its_product() {
        let recipes = builtin_recipes();
        let mut oven = Oven::new();
        oven.formed = true;
        oven.energy = 12_800;
        let mut bag = Bag::with_input("minecraft:oak_log", 4);
        for _ in 0..100 {
            oven.tick(&mut bag, &recipes);
        }
        // Something filled the output slot while the run was spending: 62 charcoal leave room
        // for 2, and this run makes 5.
        bag.fill_output("minecraft:charcoal", 62);
        let mut ticked = Tick::default();
        for _ in 0..100 {
            ticked = oven.tick(&mut bag, &recipes);
        }
        assert_eq!(bag.has("minecraft:charcoal"), 62, "nothing is forced in");
        assert_eq!(ticked.crafted, None, "the product is not reported as made");
        assert_eq!(
            oven.active.as_deref(),
            Some(OWN_RECIPE_ID),
            "the finished run waits for room instead of being discarded"
        );
        assert_eq!(
            oven.energy, 0,
            "a finished run spends nothing more while it waits"
        );
        // The output hatch drains it; the next tick completes the run.
        bag.drain_output();
        let done = oven.tick(&mut bag, &recipes);
        assert_eq!(done.crafted.as_deref(), Some(OWN_RECIPE_ID));
        assert_eq!(
            bag.has("minecraft:charcoal"),
            5,
            "the product is made in full"
        );
        assert_eq!(oven.active, None);
    }

    #[test]
    fn a_recipe_with_two_distinct_results_is_refused_even_into_an_empty_output_slot() {
        // Each result fits the one empty slot when asked on its own; together they cannot, because
        // a slot holds one item. The check must be on the complete result.
        let two = OvenRecipe {
            id: "test:two".to_owned(),
            inputs: vec![(RecipeInput::tag(LOGS), 4)],
            outputs: vec![
                ("minecraft:charcoal".to_owned(), 5),
                ("modern_industrialization:coke".to_owned(), 1),
            ],
            eu: 8,
            duration: 160,
        };
        let bag = Bag::with_input("minecraft:oak_log", 4);
        assert_eq!(
            bag.room("minecraft:charcoal", 5),
            5,
            "the first result alone fits the empty slot"
        );
        assert_eq!(
            bag.room("modern_industrialization:coke", 1),
            1,
            "and the second result alone fits it too"
        );
        assert!(
            !two.outputs_fit(&bag, 1),
            "the two results cannot both be stored in one slot"
        );
        assert_eq!(
            two.batches_that_fit(&bag, 8),
            0,
            "a craft whose whole result cannot be stored is never sized"
        );
    }

    #[test]
    fn a_two_result_recipe_takes_nothing_and_spends_nothing() {
        let two = OvenRecipe {
            id: "test:two".to_owned(),
            inputs: vec![(RecipeInput::tag(LOGS), 4)],
            outputs: vec![
                ("minecraft:charcoal".to_owned(), 1),
                ("modern_industrialization:coke".to_owned(), 1),
            ],
            eu: 8,
            duration: 160,
        };
        let recipes = vec![two];
        let mut oven = Oven::new();
        oven.formed = true;
        oven.energy = OVEN_CAPACITY_FE;
        let mut bag = Bag::with_input("minecraft:oak_log", 4);
        let started = oven.tick(&mut bag, &recipes);
        assert_eq!(
            started.batches, 0,
            "no run may start for an unstorable result"
        );
        assert_eq!(started.energy_used_fe, 0, "no energy may be spent");
        assert_eq!(
            bag.count(&RecipeInput::tag(LOGS)),
            4,
            "the inputs stay in the slot"
        );
        assert_eq!(oven.active, None);
        for _ in 0..200 {
            oven.tick(&mut bag, &recipes);
        }
        assert_eq!(
            bag.has("minecraft:charcoal"),
            0,
            "nothing may be made, so nothing is dropped"
        );
        assert_eq!(
            oven.energy, OVEN_CAPACITY_FE,
            "the buffer is untouched by a craft that is refused"
        );
    }

    #[test]
    fn a_two_result_row_does_not_block_a_single_result_row_that_fits() {
        let two = OvenRecipe {
            id: "test:two".to_owned(),
            inputs: vec![(RecipeInput::tag(LOGS), 4)],
            outputs: vec![
                ("minecraft:charcoal".to_owned(), 1),
                ("modern_industrialization:coke".to_owned(), 1),
            ],
            eu: 8,
            duration: 160,
        };
        let one = OvenRecipe {
            id: "test:one".to_owned(),
            inputs: vec![(RecipeInput::tag(LOGS), 4)],
            outputs: vec![("minecraft:charcoal".to_owned(), 5)],
            eu: 8,
            duration: 160,
        };
        let recipes = vec![two, one];
        let mut oven = Oven::new();
        oven.formed = true;
        oven.energy = 12_800;
        let mut bag = Bag::with_input("minecraft:oak_log", 4);
        let started = oven.tick(&mut bag, &recipes);
        assert_eq!(
            started.batches, 1,
            "the row whose single result fits must start, not the two-result row before it"
        );
        assert_eq!(oven.active.as_deref(), Some("test:one"));
    }

    #[test]
    fn a_recipe_whose_product_cannot_fit_does_not_block_one_that_can() {
        // The output holds 62 charcoal: room for 2. The first row makes 5 a craft, the second 1.
        let big = OvenRecipe {
            id: "test:big".to_owned(),
            inputs: vec![(RecipeInput::tag(LOGS), 4)],
            outputs: vec![("minecraft:charcoal".to_owned(), 5)],
            eu: 8,
            duration: 160,
        };
        let small = OvenRecipe {
            id: "test:small".to_owned(),
            inputs: vec![(RecipeInput::tag(LOGS), 4)],
            outputs: vec![("minecraft:charcoal".to_owned(), 1)],
            eu: 8,
            duration: 160,
        };
        let recipes = vec![big, small];
        let mut oven = Oven::new();
        oven.formed = true;
        oven.energy = 12_800;
        let mut bag = Bag::with_output("minecraft:oak_log", 4, "minecraft:charcoal", 62);
        let started = oven.tick(&mut bag, &recipes);
        assert_eq!(
            started.batches, 1,
            "the row whose product fits starts, not the first row that merely has inputs"
        );
        assert_eq!(oven.active.as_deref(), Some("test:small"));
    }

    #[test]
    fn a_half_finished_run_resumes_from_the_saved_state() {
        let recipes = builtin_recipes();
        let mut oven = Oven::new();
        oven.formed = true;
        oven.energy = 12_800;
        let mut bag = Bag::with_input("minecraft:oak_log", 4);
        for _ in 0..100 {
            oven.tick(&mut bag, &recipes);
        }
        let mut resumed = Oven::from_saved(&oven.saved());
        for _ in 0..60 {
            resumed.tick(&mut bag, &recipes);
        }
        assert_eq!(bag.has("minecraft:charcoal"), 5, "the product is made once");
        assert_eq!(
            bag.count(&RecipeInput::tag(LOGS)),
            0,
            "the reload does not take the logs a second time"
        );
        assert_eq!(resumed.energy, 0);
    }

    #[test]
    fn a_saved_run_whose_recipe_is_gone_is_dropped() {
        let recipes = builtin_recipes();
        let mut oven = Oven::new();
        oven.formed = true;
        oven.energy = 12_800;
        let mut bag = Bag::with_input("minecraft:oak_log", 4);
        for _ in 0..10 {
            oven.tick(&mut bag, &recipes);
        }
        let saved = oven.saved();
        let mut gone = Oven::from_saved(&saved);
        let ticked = gone.tick(&mut bag, &[]);
        assert!(!ticked.active);
        assert_eq!(gone.active, None);
        assert_eq!(gone.used_milli_fe, 0);
    }

    #[test]
    fn the_status_names_the_tier_the_hatches_and_the_progress() {
        let recipes = builtin_recipes();
        let mut oven = Oven::new();
        oven.formed = true;
        oven.missing = 0;
        oven.hatches = 3;
        oven.energy = 12_800;
        let mut bag = Bag::with_input("minecraft:oak_log", 4);
        for _ in 0..80 {
            oven.tick(&mut bag, &recipes);
        }
        let status = oven.status();
        assert_eq!(status.fe_per_tick, 80, "8 EU/t at 10 FE/EU");
        assert_eq!(status.progress_permille, 500, "80 of 160 ticks");
        assert_eq!(status.coil, CoilTier::Cupronickel);
        assert_eq!(status.batches, 1);
        assert_eq!(status.hatches, 3);
        assert!(status.formed);
    }

    #[test]
    fn a_saved_run_with_no_cost_is_dropped_rather_than_completing_for_free() {
        let recipes = builtin_recipes();
        let mut oven = Oven::from_saved(&Saved {
            energy: 1_000,
            active: Some("industrialization_overdrive:pyrolyse_oven/charcoal_from_logs".to_owned()),
            run_milli_fe: 0,
            per_tick_milli_fe: 0,
            batches: 1,
            formed: true,
            ..Saved::default()
        });
        let mut bag = Bag::with_input("minecraft:oak_log", 4);
        let ticked = oven.tick(&mut bag, &recipes);
        assert!(
            ticked.crafted.is_none(),
            "a saved run with no cost is no run, not a free craft"
        );
        assert_eq!(bag.has("minecraft:charcoal"), 0);
        // The dead run is dropped, and a real one starts from the inputs it found.
        let status = oven.status();
        assert_eq!(status.active.as_deref(), Some(OWN_RECIPE_ID));
        assert_eq!(
            status.fe_per_tick, 80,
            "a real run, at the cupronickel rate"
        );
        assert_eq!(
            status.progress_permille, 6,
            "one tick of 160: 80,000 of 12,800,000 milli-FE"
        );
    }

    #[test]
    fn the_buffer_takes_what_its_capacity_allows() {
        let mut oven = Oven::new();
        assert_eq!(oven.insert_fe(40_000), OVEN_CAPACITY_FE);
        assert_eq!(oven.energy, OVEN_CAPACITY_FE);
        assert_eq!(oven.insert_fe(1), 0);
        assert_eq!(
            Oven::from_saved(&Saved {
                energy: -5,
                ..Saved::default()
            })
            .energy,
            0
        );
    }

    // -----------------------------------------------------------------------
    // The pump's arithmetic
    // -----------------------------------------------------------------------

    #[test]
    fn a_move_lifts_a_whole_stack_into_an_empty_slot_and_only_merges_matching_components() {
        assert_eq!(transfer_count(64, Target::Empty, 64), 64);
        assert_eq!(transfer_count(10, Target::Empty, 64), 10);
        assert_eq!(
            transfer_count(64, Target::Mergeable(60), 64),
            4,
            "the free room of a stack that can take it"
        );
        assert_eq!(
            transfer_count(64, Target::Mismatched, 64),
            0,
            "another item, or one whose components differ, takes nothing"
        );
        assert_eq!(transfer_count(64, Target::Mergeable(64), 64), 0);
    }

    #[test]
    fn an_energy_move_takes_the_smallest_of_what_is_held_the_room_and_the_limit() {
        assert_eq!(move_energy_count(1_000, 0, 32_000, i32::MAX), 1_000);
        assert_eq!(move_energy_count(1_000, 31_900, 32_000, i32::MAX), 100);
        assert_eq!(move_energy_count(1_000, 0, 32_000, 250), 250);
        assert_eq!(move_energy_count(0, 0, 32_000, i32::MAX), 0);
        assert_eq!(move_energy_count(-5, 0, 32_000, i32::MAX), 0);
        assert_eq!(move_energy_count(1_000, 40_000, 32_000, i32::MAX), 0);
    }

    #[test]
    fn a_failed_slot_read_is_not_an_empty_slot() {
        // The pump's three answers must stay apart: acting on a failed read as "empty" is how a
        // slot nobody read is written with a plan built on nothing.
        assert_eq!(
            SlotRead::<u8>::of::<()>(Ok(Some(4))),
            SlotRead::Holds(4),
            "a read that answered a stack"
        );
        assert_eq!(
            SlotRead::<u8>::of::<()>(Ok(None)),
            SlotRead::Empty,
            "an empty slot"
        );
        assert_eq!(
            SlotRead::<u8>::of::<()>(Err(())),
            SlotRead::Failed,
            "a refused read is its own answer"
        );
        assert_ne!(
            SlotRead::<u8>::Failed,
            SlotRead::Empty,
            "a failed read must never be taken for an empty slot"
        );
    }

    #[test]
    fn a_move_is_kept_only_when_both_of_its_writes_changed() {
        fn outcome(write: Result<bool, ()>) -> WriteOutcome {
            WriteOutcome::of(write)
        }
        assert!(outcome(Ok(true)).both(outcome(Ok(true))));
        for refused in [outcome(Ok(false)), outcome(Err(()))] {
            assert!(
                !outcome(Ok(true)).both(refused),
                "a commitment with {refused:?} on the other side"
            );
            assert!(
                !refused.both(outcome(Ok(true))),
                "{refused:?} on the source side"
            );
        }
        assert!(
            !outcome(Ok(false)).both(outcome(Ok(false))),
            "two writes that changed nothing did not move anything"
        );
    }

    #[test]
    fn two_distinct_results_never_share_one_slot_but_take_two() {
        // One empty slot: the first result takes it, the second has nowhere to go.
        assert!(!stores_all(&[None], &[("a", 5), ("b", 1)], |_| STACK_SIZE));
        // Two slots: one each, all of it stored.
        assert!(stores_all(&[None, None], &[("a", 5), ("b", 1)], |_| {
            STACK_SIZE
        }));
        // One item that fits, and the same item twice in the result list, merging into one stack.
        assert!(stores_all(&[None], &[("a", 30), ("a", 20)], |_| STACK_SIZE));
        // A stack that is already there leaves room only for the difference.
        assert!(stores_all(&[Some(("a", 60))], &[("a", 4)], |_| STACK_SIZE));
        assert!(!stores_all(&[Some(("a", 60))], &[("a", 5)], |_| STACK_SIZE));
        // A full slot of another item takes nothing.
        assert!(!stores_all(&[Some(("b", 1))], &[("a", 1)], |_| STACK_SIZE));
        // The stack's own limit is what a slot holds, not the constant.
        assert!(!stores_all(&[None], &[("a", 17)], |_| 16));
    }
}
