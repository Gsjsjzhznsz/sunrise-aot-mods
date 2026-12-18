//! The Infusion Altar and Infusion Pedestal block entities, their clicks and the wand (`ma-3-rust-altar`).
//!
//! The client copy of a block entity has no item slots, and `block_entity_update_tag` has no Host to encode a stack
//! with. So the server keeps the client fields (`display`, and `result` on the altar) as mod NBT, refreshed where a
//! Host is lent (each tick, and the pedestal's `contents_changed`), copies them into the update tag, and
//! strips them from saves: the saved payload stays `progress`, `active` and `recipe_id` beside the engine's `Items`.
use crate::altar_rules::{self, AltarState, Click, Step};
use crate::altar_wire::{
    KEY_ACTIVE, KEY_PROGRESS, KEY_RECIPE_ID, PEDESTAL_OFFSETS, SLOT_INPUT, SLOT_OUTPUT,
    TAG_DISPLAY, TAG_RESULT,
};
use crate::infusion_recipe::{self, Matched};
use crate::seam;
use mod_api::{
    AnalogOutputEvent, BlockClick, BlockEntityPart, BlockEntityRef, BlockEntitySaveAdditionalEvent,
    BlockEntityTickEvent, BlockEntityUpdateTagEvent, BlockKey, BlockPart, CanPlaceItemEvent,
    ClientHost, Compound, ContentsChangedEvent, HasAnalogOutputEvent, Host, HostSide,
    HostTransaction, InteractionResult, ItemKey, ItemPart, ItemStack, JavaString, LevelHost,
    LevelRandomHost, LevelRef, ModContainer, ModContainerInsertRule, ParticleKey, ParticleOptions,
    Registrar, ServerHost, SoundSource, Tag, Text, TooltipEvent, UseItemOnEvent, UseOnEvent,
    UseWithoutItemEvent, text::TextStyle,
};
use std::sync::OnceLock;

const PICKUP_SOUND: &str = "minecraft:entity.item.pickup";
const ACTIVATE_TOOLTIP: &str = "tooltip.mysticalagriculture.activate_with_redstone";
/// The engine-managed slot list in a block entity's data.
const ITEMS: &str = "Items";

/// The blocks, items and particles the Parts compare and send, resolved once in [`register`].
struct Keys {
    altar: BlockKey,
    pedestal: BlockKey,
    wand: ItemKey,
    item: ParticleKey,
    smoke: ParticleKey,
    happy_villager: ParticleKey,
}

static KEYS: OnceLock<Keys> = OnceLock::new();

/// Register both block entities, their containers and Parts, and the wand.
pub(crate) fn register(r: &mut dyn Registrar) {
    let altar = r.block_key(seam::INFUSION_ALTAR);
    let pedestal = r.block_key(seam::INFUSION_PEDESTAL);
    let wand = r.item_key(seam::WAND);
    let altar_item = r.item_key(seam::INFUSION_ALTAR);
    let keys = Keys {
        altar,
        pedestal,
        wand,
        item: r.particle_key("minecraft:item"),
        smoke: r.particle_key("minecraft:smoke"),
        happy_villager: r.particle_key("minecraft:happy_villager"),
    };
    let _ = KEYS.set(keys);
    let altar_type = r
        .block_entity_type(seam::INFUSION_ALTAR)
        .blocks(&[seam::INFUSION_ALTAR])
        .build();
    let pedestal_type = r
        .block_entity_type(seam::INFUSION_PEDESTAL)
        .blocks(&[seam::INFUSION_PEDESTAL])
        .build();
    let _ = r.block_entity_part(&altar_type, AltarEntity);
    let _ = r.block_entity_part(&pedestal_type, PedestalEntity);
    r.block_container(&altar, altar_container());
    r.block_container(&pedestal, pedestal_container());
    r.block_part(altar, AltarBlock);
    r.block_part(pedestal, PedestalBlock);
    r.item_part(wand, Wand);
    r.item_part(altar_item, AltarTooltip);
}

/// Slot 0 takes the input and slot 1 gives the output, through every face (`InfusionAltarTileEntity`).
fn altar_container() -> ModContainer {
    let slots = vec![SLOT_INPUT as usize, SLOT_OUTPUT as usize];
    ModContainer {
        slots: 2,
        faces: std::array::from_fn(|_| slots.clone()),
        inputs: vec![SLOT_INPUT as usize],
        outputs: vec![SLOT_OUTPUT as usize],
        insert_rules: vec![
            ModContainerInsertRule::OnlyWhenEmpty,
            ModContainerInsertRule::Any,
        ],
        menu: None,
    }
}

/// One slot, in and out through every face (`InfusionPedestalTileEntity`).
fn pedestal_container() -> ModContainer {
    ModContainer {
        slots: 1,
        faces: std::array::from_fn(|_| vec![0]),
        inputs: vec![0],
        outputs: vec![0],
        insert_rules: vec![ModContainerInsertRule::OnlyWhenEmpty],
        menu: None,
    }
}

fn key(name: &str) -> JavaString {
    JavaString::from(name)
}

/// The saved altar state; absent fields read as upstream's defaults.
fn read_state(nbt: &Compound) -> AltarState {
    let progress = match nbt.get(&key(KEY_PROGRESS)) {
        Some(Tag::Int(progress)) => *progress,
        _ => 0,
    };
    let active = matches!(nbt.get(&key(KEY_ACTIVE)), Some(Tag::Byte(active)) if *active != 0);
    let recipe_id = match nbt.get(&key(KEY_RECIPE_ID)) {
        Some(Tag::String(id)) => Some(id.to_string_lossy()),
        _ => None,
    };
    AltarState {
        progress,
        active,
        recipe_id,
    }
}

/// The saved fields of `state`, `recipe_id` removed when there is none.
fn state_fields(state: &AltarState) -> [(&'static str, Option<Tag>); 3] {
    [
        (KEY_PROGRESS, Some(Tag::Int(state.progress))),
        (KEY_ACTIVE, Some(Tag::Byte(i8::from(state.active)))),
        (
            KEY_RECIPE_ID,
            state
                .recipe_id
                .as_deref()
                .map(|id| Tag::String(JavaString::from(id))),
        ),
    ]
}

/// A client field: the stack's NBT, or an empty compound so a merge clears the client's copy.
fn stack_tag(host: &dyn Host, stack: Option<&ItemStack>) -> Tag {
    Tag::Compound(
        stack
            .and_then(|stack| stack.to_nbt(host))
            .unwrap_or_default(),
    )
}

/// The client fields a block entity's data holds, each defaulting to empty.
fn client_fields(nbt: &Compound, names: &[&str]) -> Compound {
    names
        .iter()
        .map(|name| {
            let value = nbt
                .get(&key(name))
                .cloned()
                .unwrap_or_else(|| Tag::Compound(Compound::new()));
            (key(name), value)
        })
        .collect()
}

/// Whether each engine-managed slot in a block entity's data holds a stack.
fn filled_slots(nbt: &Compound) -> Vec<bool> {
    match nbt.get(&key(ITEMS)) {
        Some(Tag::List(items)) => items.iter().map(|_| true).collect(),
        _ => Vec::new(),
    }
}

fn add(pos: [i32; 3], offset: [i32; 3]) -> [i32; 3] {
    [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]]
}

fn centre(pos: [i32; 3], y: f64) -> [f64; 3] {
    let [x, by, z] = pos.map(f64::from);
    [x + 0.5, by + y, z + 0.5]
}

/// `getPedestals`: the pedestal entities around the altar in offset order, none if any offset is unloaded.
fn pedestals(
    host: &dyn Host,
    keys: &Keys,
    level: LevelRef,
    altar: [i32; 3],
) -> Vec<(BlockEntityRef, [i32; 3])> {
    let positions = PEDESTAL_OFFSETS.map(|offset| add(altar, offset));
    let loaded = positions.map(|pos| level.is_loaded(host, pos));
    let entities = positions.map(|pos| {
        (level.block(host, pos) == Some(keys.pedestal))
            .then(|| host.block_entity(level, pos))
            .flatten()
    });
    let is_pedestal = entities.map(|entity| entity.is_some());
    altar_rules::present_pedestals(loaded, is_pedestal)
        .into_iter()
        .filter_map(|k| Some((entities[k]?, positions[k])))
        .collect()
}

fn send(
    host: &mut dyn ServerHost,
    level: LevelRef,
    options: &ParticleOptions,
    at: [f64; 3],
    spread: [f64; 3],
    speed: f64,
    count: i32,
) {
    let _ = level.send_particles(host, options, None, at, spread, speed, count);
}

/// One item particle per filled pedestal, flying at the altar (`spawnItemParticles`).
fn item_particles(
    host: &mut dyn ServerHost,
    keys: &Keys,
    level: LevelRef,
    altar: [i32; 3],
    filled: &[([i32; 3], ItemStack)],
) {
    for (pos, stack) in filled {
        let Some(r) = level.with_random(host, |random| {
            [
                random.next_double(),
                random.next_double(),
                random.next_double(),
            ]
        }) else {
            return;
        };
        let (at, velocity) = altar_rules::item_particle(*pos, altar, r);
        let mut options = ParticleOptions::simple(keys.item);
        options.item_stack = Some(stack.clone());
        send(host, level, &options, at, velocity, 0.18, 0);
    }
}

/// The craft's writes in one transaction (D-MA3-B: each present pedestal takes its own cell's remainder).
fn craft(
    event: &mut BlockEntityTickEvent<'_>,
    pedestals: &[(BlockEntityRef, [i32; 3])],
    matched: Matched,
) -> bool {
    let Matched {
        result,
        mut remainders,
        ..
    } = matched;
    let written = event.subject.transaction(|scope, tx| {
        for (k, (pedestal, _)) in pedestals.iter().enumerate() {
            let remainder = remainders[1 + k].take();
            pedestal
                .set_item_slot(scope.host(), tx, 0, remainder)
                .map_err(|_| ())?;
        }
        let input = remainders[0].take();
        match scope.with_view(|mut view| {
            view.set_item_slot(SLOT_OUTPUT, Some(result))?;
            view.set_item_slot(SLOT_INPUT, input)
        }) {
            Some(Ok(_)) => Ok(()),
            _ => Err(()),
        }
    });
    written.is_ok()
}

/// The altar: the tick, the client fields and the hopper rules.
struct AltarEntity;

#[mod_api::sunrise_part]
impl BlockPart for AltarEntity {}

#[mod_api::sunrise_part]
impl BlockEntityPart for AltarEntity {
    /// `InfusionAltarTileEntity.tick`.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some(keys) = KEYS.get() else {
            return;
        };
        let Some((level, pos, handle, input, before)) = event.subject.with_view(|view| {
            (
                view.level(),
                view.position(),
                view.handle(),
                view.item_slot(SLOT_INPUT)
                    .and_then(|stack| stack.to_owned()),
                read_state(view.nbt()),
            )
        }) else {
            return;
        };
        let host = event.subject.host();
        let mut pedestals = Vec::new();
        let mut filled = Vec::new();
        let mut matched = None;
        let mut powered = false;
        if let Some(input) = &input {
            pedestals = self::pedestals(&*host, keys, level, pos);
            let slots: Vec<Option<ItemStack>> = pedestals
                .iter()
                .map(|(pedestal, _)| pedestal.item_slot(&*host, 0).ok().flatten())
                .collect();
            filled = pedestals
                .iter()
                .zip(&slots)
                .filter_map(|((_, at), slot)| Some((*at, slot.clone()?)))
                .collect();
            let cells = altar_rules::cells(Some(input.clone()), slots);
            matched = infusion_recipe::find(&*host, &cells);
            powered = level.has_neighbor_signal(&*host, pos);
        }
        let matched_id = matched.as_ref().map(|found| found.id.clone());
        let result = matched.as_ref().map(|found| found.result.clone());
        let (after, step) = altar_rules::step(
            before.clone(),
            input.is_some(),
            powered,
            matched_id.as_deref(),
        );
        let mut written = Vec::new();
        match step {
            Step::Advance => item_particles(host, keys, level, pos, &filled),
            Step::Craft => {
                let Some(found) = matched else {
                    return;
                };
                if !craft(event, &pedestals, found) {
                    return;
                }
                let host = event.subject.host();
                for (pedestal, at) in &pedestals {
                    let smoke = ParticleOptions::simple(keys.smoke);
                    send(host, level, &smoke, centre(*at, 1.2), [0.0; 3], 0.1, 20);
                    written.push(*pedestal);
                }
                let happy = ParticleOptions::simple(keys.happy_villager);
                send(host, level, &happy, centre(pos, 1.0), [0.0; 3], 0.1, 10);
            }
            Step::Reset | Step::Idle => {}
        }
        let Some((output, input)) = event.subject.with_view(|view| {
            (
                view.item_slot(SLOT_OUTPUT)
                    .and_then(|stack| stack.to_owned()),
                view.item_slot(SLOT_INPUT)
                    .and_then(|stack| stack.to_owned()),
            )
        }) else {
            return;
        };
        let host = event.subject.host();
        let display = stack_tag(&*host, output.as_ref().or(input.as_ref()));
        let shown = after.recipe_id.as_ref().and(result.as_ref());
        let result = stack_tag(&*host, shown);
        let Some((saved, client)) = event.subject.with_view(|mut view| {
            let mut saved = false;
            for (name, value) in state_fields(&after) {
                saved |= view.set_nbt(key(name), value);
            }
            let mut client = view.set_nbt(key(TAG_DISPLAY), Some(display));
            client |= view.set_nbt(key(TAG_RESULT), Some(result));
            (saved, client)
        }) else {
            return;
        };
        let host = event.subject.host();
        if saved || step == Step::Craft {
            let _ = handle.set_changed(host);
        }
        for pedestal in written {
            let _ = pedestal.set_changed(host);
        }
        if client {
            let _ = handle.sync(host);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(client_fields(
            event.entity.nbt(),
            &[TAG_DISPLAY, TAG_RESULT],
        ))
    }

    fn block_entity_save_additional(
        &self,
        _: &dyn LevelHost,
        event: &mut BlockEntitySaveAdditionalEvent<'_>,
    ) {
        event.tag.remove(&key(TAG_DISPLAY));
        event.tag.remove(&key(TAG_RESULT));
    }

    /// The input only while the output is empty, one at a time (D-MA3-C); never the output.
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let empty = |slot: u32| {
            event
                .entity
                .items
                .get(slot as usize)
                .is_none_or(Option::is_none)
        };
        Some(
            event.slot == SLOT_INPUT as usize
                && empty(SLOT_INPUT)
                && empty(SLOT_OUTPUT)
                && event.stack.count() == 1,
        )
    }
}

/// The pedestal: the client field, kept current by its tick and on every contents change.
struct PedestalEntity;

#[mod_api::sunrise_part]
impl BlockPart for PedestalEntity {}

#[mod_api::sunrise_part]
impl BlockEntityPart for PedestalEntity {
    /// Saves strip `display`, and a chunk load attaches the slot after `block_entity_on_load`, so the tick rewrites it.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((handle, stack)) = event.subject.with_view(|view| {
            (
                view.handle(),
                view.item_slot(0).and_then(|stack| stack.to_owned()),
            )
        }) else {
            return;
        };
        let display = stack_tag(&*event.subject.host(), stack.as_ref());
        let changed = event
            .subject
            .with_view(|mut view| view.set_nbt(key(TAG_DISPLAY), Some(display)));
        if changed == Some(true) {
            let _ = handle.sync(event.subject.host());
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(client_fields(event.entity.nbt(), &[TAG_DISPLAY]))
    }

    fn block_entity_save_additional(
        &self,
        _: &dyn LevelHost,
        event: &mut BlockEntitySaveAdditionalEvent<'_>,
    ) {
        event.tag.remove(&key(TAG_DISPLAY));
    }

    /// One item into the empty slot (D-MA3-C: a larger offer is refused whole).
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let empty = event.entity.items.first().is_none_or(Option::is_none);
        Some(event.slot == 0 && empty && event.stack.count() == 1)
    }
}

/// The comparator over a block entity's slots (NeoForge's fill average over filled slots, capacity 1).
fn analog(level: &dyn LevelRandomHost, event: &AnalogOutputEvent) -> i32 {
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let filled = level
        .block_entity(pos)
        .and_then(|entity| level.block_entity_data(entity))
        .map(|nbt| filled_slots(&nbt))
        .unwrap_or_default();
    altar_rules::comparator(&filled)
}

/// Which block a click is on.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Altar,
    Pedestal,
}

/// The click from what this side can read: the server's slots, or the client's synced `display`.
fn plan(
    host: &dyn Host,
    keys: &Keys,
    kind: Kind,
    click: &BlockClick<'_>,
    server: bool,
) -> Option<Click> {
    let level = host.player(click.player)?.level(host)?;
    let entity = host.block_entity(level, click.pos)?;
    let (output_full, input_full) = if server {
        let full = |slot| entity.item_slot(host, slot).ok().flatten().is_some();
        match kind {
            Kind::Altar => (full(SLOT_OUTPUT), full(SLOT_INPUT)),
            Kind::Pedestal => (false, full(0)),
        }
    } else {
        let shown = entity
            .data(host)
            .and_then(|nbt| match nbt.get(&key(TAG_DISPLAY)) {
                Some(Tag::Compound(stack)) => Some(!stack.is_empty()),
                _ => None,
            })
            .unwrap_or(false);
        (false, shown)
    };
    let hand_empty = click.stack.is_none();
    let wand = click.stack.is_some_and(|stack| stack.item() == keys.wand);
    Some(match kind {
        Kind::Altar => altar_rules::altar_click(output_full, input_full, hand_empty, wand),
        Kind::Pedestal => altar_rules::pedestal_click(input_full, hand_empty),
    })
}

/// The server half of a click: one item in from the hand, or the slot out at the player.
fn apply(
    host: &mut dyn ServerHost,
    kind: Kind,
    click: &BlockClick<'_>,
    action: Click,
) -> Option<()> {
    let player = host.player(click.player)?;
    let level = player.level(&*host)?;
    let entity = host.block_entity(level, click.pos)?;
    match action {
        Click::Insert => {
            let held = click.stack?;
            let mut one = held.clone();
            one.set_count(1).ok()?;
            let slot = if kind == Kind::Altar { SLOT_INPUT } else { 0 };
            let written =
                host.transaction(|host, tx| entity.set_item_slot(host, tx, slot, Some(one)));
            if !matches!(written, Ok(true)) {
                return None;
            }
            let living = host.living(player.entity())?;
            let _ = living.set_hand_item(host, click.hand, held.clone().shrink(1));
            let at = centre(click.pos, 0.5);
            level.play_sound(host, PICKUP_SOUND, at, SoundSource::Blocks, 1.0, 1.0, None);
        }
        Click::Extract(slot) => {
            let stack = entity.item_slot(&*host, slot).ok()??;
            let [x, y, z] = player.entity().position(&*host)?;
            if !matches!(level.spawn_item(host, x, y, z, stack, 0), Ok(Some(_))) {
                return None;
            }
            let cleared = host.transaction(|host, tx| entity.set_item_slot(host, tx, slot, None));
            if !matches!(cleared, Ok(true)) {
                return None;
            }
        }
        Click::Pass | Click::Nothing => return Some(()),
    }
    let _ = entity.set_changed(host);
    let _ = entity.sync(host);
    Some(())
}

/// `useItemOn` for both blocks: `Success` on both sides, except the altar's wand `Pass`.
fn interact(mut host: HostSide<'_>, kind: Kind, click: &BlockClick<'_>) -> InteractionResult {
    let Some(keys) = KEYS.get() else {
        return InteractionResult::Pass;
    };
    let action = match &host {
        HostSide::Server(host) => plan(&**host, keys, kind, click, true),
        HostSide::Client(host) => plan(&**host, keys, kind, click, false),
    };
    let Some(action) = action else {
        return InteractionResult::Pass;
    };
    if action == Click::Pass {
        return InteractionResult::Pass;
    }
    if let HostSide::Server(host) = &mut host {
        apply(&mut **host, kind, click, action);
    }
    InteractionResult::Success
}

/// The altar block's clicks and comparator.
struct AltarBlock;

#[mod_api::sunrise_part]
impl BlockPart for AltarBlock {
    fn has_analog_output(&self, _: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        event.output = analog(level, event);
    }

    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        Some(interact(host, Kind::Altar, event.click))
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        Some(interact(host, Kind::Altar, event.click))
    }
}

/// The pedestal block's clicks, comparator and client field.
struct PedestalBlock;

#[mod_api::sunrise_part]
impl BlockPart for PedestalBlock {
    fn has_analog_output(&self, _: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        event.output = analog(level, event);
    }

    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        Some(interact(host, Kind::Pedestal, event.click))
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        Some(interact(host, Kind::Pedestal, event.click))
    }

    /// Clicks, crafts and hoppers all notify here, so the client's `display` follows the slot.
    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        if event.observer.is_some() {
            return;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(entity) = host.block_entity(event.level, pos) else {
            return;
        };
        let stack = entity.item_slot(&*host, 0).ok().flatten();
        let display = stack_tag(&*host, stack.as_ref());
        let current = entity
            .data(&*host)
            .and_then(|nbt| nbt.get(&key(TAG_DISPLAY)).cloned());
        if current.as_ref() != Some(&display) {
            let _ = entity.merge_data(host, Compound::from([(key(TAG_DISPLAY), display)]));
        }
    }
}

/// `WandItem.useOn`: latch an altar active; nothing is spent.
struct Wand;

#[mod_api::sunrise_part]
impl ItemPart for Wand {
    fn use_on(&self, mut host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let keys = KEYS.get()?;
        let on_altar = |host: &dyn Host| {
            let level = host.player(event.player)?.level(host)?;
            Some((level, level.block(host, event.pos)? == keys.altar))
        };
        let (level, found) = match &host {
            HostSide::Server(host) => on_altar(&**host),
            HostSide::Client(host) => on_altar(&**host),
        }?;
        if !found {
            return None;
        }
        if let HostSide::Server(host) = &mut host {
            let entity = host.block_entity(level, event.pos)?;
            let active = Compound::from([(key(KEY_ACTIVE), Tag::Byte(1))]);
            let _ = entity.merge_data_quiet(&mut **host, active);
        }
        Some(InteractionResult::Success)
    }
}

/// `InfusionAltarBlock.appendHoverText` on the altar's block item.
struct AltarTooltip;

#[mod_api::sunrise_part]
impl ItemPart for AltarTooltip {
    fn tooltip(&self, _: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut gray = TextStyle::default();
        gray.color = Some("gray".into());
        let line = Text::translate(ACTIVATE_TOOLTIP, vec![]).with_style(gray);
        let _ = event.lines.push((line, u32::MAX));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saved_state_round_trips_under_the_upstream_keys() {
        let state = AltarState {
            progress: 42,
            active: true,
            recipe_id: Some("ma3probe:seedlike".into()),
        };
        let nbt: Compound = state_fields(&state)
            .into_iter()
            .filter_map(|(name, value)| Some((key(name), value?)))
            .collect();
        assert_eq!(nbt.get(&key("progress")), Some(&Tag::Int(42)));
        assert_eq!(nbt.get(&key("active")), Some(&Tag::Byte(1)));
        assert_eq!(read_state(&nbt), state);
        assert_eq!(read_state(&Compound::new()), AltarState::default());
        let idle = state_fields(&AltarState::default());
        assert_eq!(idle[1].1, Some(Tag::Byte(0)));
        assert_eq!(idle[2].1, None);
    }

    #[test]
    fn the_containers_follow_the_upstream_slot_rules() {
        let altar = altar_container();
        assert_eq!(altar.slots, 2);
        assert!(altar.faces.iter().all(|face| face == &[0, 1]));
        assert_eq!((altar.inputs, altar.outputs), (vec![0], vec![1]));
        let pedestal = pedestal_container();
        assert_eq!(pedestal.slots, 1);
        assert!(pedestal.faces.iter().all(|face| face == &[0]));
        assert_eq!((pedestal.inputs, pedestal.outputs), (vec![0], vec![0]));
        assert_eq!(
            pedestal.insert_rules,
            [ModContainerInsertRule::OnlyWhenEmpty]
        );
    }

    #[test]
    fn the_client_fields_default_to_empty_so_a_merge_clears_the_client() {
        let nbt = Compound::from([(
            key(TAG_DISPLAY),
            Tag::compound([("id", Tag::String("minecraft:dirt".into()))]),
        )]);
        let fields = client_fields(&nbt, &[TAG_DISPLAY, TAG_RESULT]);
        assert_eq!(fields.get(&key(TAG_DISPLAY)), nbt.get(&key(TAG_DISPLAY)));
        assert_eq!(
            fields.get(&key(TAG_RESULT)),
            Some(&Tag::Compound(Compound::new()))
        );
    }

    #[test]
    fn the_comparator_counts_the_saved_slots() {
        assert!(filled_slots(&Compound::new()).is_empty());
        let one = Compound::from([(
            key(ITEMS),
            Tag::List(vec![Tag::compound([("Slot", Tag::Byte(1))])]),
        )]);
        assert_eq!(altar_rules::comparator(&filled_slots(&one)), 15);
        let none = Compound::from([(key(ITEMS), Tag::List(Vec::new()))]);
        assert_eq!(altar_rules::comparator(&filled_slots(&none)), 0);
    }
}
