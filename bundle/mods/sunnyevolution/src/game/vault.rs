//! The energy vault in the world (03): the controller, formed shell blocks, stabilizers (single and large), pylons.
//! The rules are `logic::vault` / `logic::pylon`; this file reads and changes the world.

use super::util::*;
use super::with_state;
use crate::logic::energy::BigStore;
use crate::logic::vault::{self as rules, Cell, Need, Stabilizer, VaultWorld};
use crate::logic::{pylon, Axis, Dir, Pos};
use mod_api::*;

pub(crate) const B_TIER_DOWN: i32 = 0;
pub(crate) const B_TIER_UP: i32 = 1;
pub(crate) const B_ACTIVATE: i32 = 2;
pub(crate) const B_DEACTIVATE: i32 = 3;
pub(crate) const B_BUILD_GUIDE: i32 = 4;
pub(crate) const B_ASSEMBLE: i32 = 5;
pub(crate) const B_LEGACY: i32 = 6;
pub(crate) const B_CUSTOM: i32 = 7;
pub(crate) const B_DIGIT: i32 = 10; // + 0..9
pub(crate) const B_BACKSPACE: i32 = 20;
pub(crate) const B_CLEAR_TARGET: i32 = 21;
/// Colours: B_COLOUR | which << 24 | rgb.
pub(crate) const B_COLOUR: i32 = 0x4000_0000;

// Menu data slots (synced shorts).
pub(crate) const D_TIER: usize = 0;
pub(crate) const D_FLAGS: usize = 1; // active, structure, stabilizers, needs large, guide, legacy, custom, unlimited
pub(crate) const D_STORED: usize = 2; // 4 slots
pub(crate) const D_CAP: usize = 6; // 4 slots
pub(crate) const D_IN: usize = 10; // 4 slots
pub(crate) const D_OUT: usize = 14; // 4 slots
pub(crate) const D_OVER: usize = 18; // stored beyond i64 (flag)
pub(crate) const DATA: usize = 20;

pub(crate) const FORMED: &str = "sunnyevolution:formed_block";
pub(crate) const CONTROLLER: &str = "sunnyevolution:energy_vault";
pub(crate) const STABILIZER: &str = "sunnyevolution:vault_stabilizer";
pub(crate) const PYLON: &str = "sunnyevolution:vault_pylon";

/// The block id at a position.
pub(crate) fn block_id(host: &dyn Host, level: LevelRef, p: Pos) -> Option<String> {
    level.block(host, arr(p)).and_then(|b| b.id(host).map(str::to_owned))
}

pub(crate) fn state_string(host: &dyn Host, level: LevelRef, p: Pos) -> Option<String> {
    let s = level.block_state(host, arr(p))?;
    host.block_state_string(s)
}

fn in_tag(host: &dyn Host, block: &str, tag: &str) -> bool {
    host.block_key(block).and_then(|k| block_in_tag(host, k, tag)).unwrap_or(false)
}

/// What a block id is to the vault shell.
pub(crate) fn classify(host: &dyn Host, block: &str) -> Cell {
    if block == "minecraft:air" || block == "minecraft:cave_air" || block == "minecraft:void_air" {
        return Cell::Air;
    }
    if block == CONTROLLER {
        return Cell::Controller;
    }
    if in_tag(host, block, "c:storage_blocks/solarium") {
        Cell::Block(Need::Solarium)
    } else if in_tag(host, block, "c:storage_blocks/redstone") {
        Cell::Block(Need::Redstone)
    } else if in_tag(host, block, "c:storage_blocks/radiant_solarium") {
        Cell::Block(Need::Radiant)
    } else {
        Cell::Other
    }
}

/// The first valid block of a tag (our own storage block first).
pub(crate) fn need_block(n: Need) -> &'static str {
    match n {
        Need::Solarium => "sunnyevolution:solarium_block",
        Need::Redstone => "minecraft:redstone_block",
        Need::Radiant => "sunnyevolution:radiant_solarium_block",
    }
}

pub(crate) fn need_tag(n: Need) -> &'static str {
    match n {
        Need::Solarium => "c:storage_blocks/solarium",
        Need::Redstone => "c:storage_blocks/redstone",
        Need::Radiant => "c:storage_blocks/radiant_solarium",
    }
}

fn data(host: &dyn Host, level: LevelRef, p: Pos) -> Option<Compound> {
    host.block_entity(level, arr(p))?.data(host)
}

fn merge(host: &mut dyn ServerHost, level: LevelRef, p: Pos, c: Compound) {
    if let Some(e) = host.block_entity(level, arr(p)) {
        let _ = e.merge_data(host, c);
    }
}

/// The world as the vault sees it.
pub(crate) struct World<'a> {
    pub host: &'a dyn Host,
    pub level: LevelRef,
}

impl VaultWorld for World<'_> {
    fn cell(&self, p: Pos) -> Cell {
        let Some(id) = block_id(self.host, self.level, p) else { return Cell::Other };
        if id == FORMED {
            let orig = data(self.host, self.level, p).map(|d| get_s(&d, "orig")).unwrap_or_default();
            let block = orig.split('[').next().unwrap_or("").to_owned();
            return classify(self.host, &block);
        }
        classify(self.host, &id)
    }

    fn stabilizer(&self, p: Pos) -> Option<Stabilizer> {
        let id = block_id(self.host, self.level, p)?;
        let centre = if id == STABILIZER {
            p
        } else if id == FORMED {
            let d = data(self.host, self.level, p)?;
            if get_s(&d, "kind") != "stabilizer" {
                return None;
            }
            get_pos(&d, "owner")?
        } else {
            return None;
        };
        let large = self.level.block_property(self.host, arr(centre), "large").as_deref() == Some("true");
        let axis = self.level.block_property(self.host, arr(centre), "axis").and_then(|a| Axis::from_name(&a)).unwrap_or(Axis::Y);
        let owner = data(self.host, self.level, centre).and_then(|d| get_pos(&d, "vault"));
        Some(Stabilizer { at: centre, large, axis, owner })
    }
}

// ---- The controller's saved state ------------------------------------------------------------------------------

pub(crate) fn store_of(nbt: &Compound, cap: Option<i64>) -> BigStore {
    let mut s = BigStore::new(cap);
    let text = get_s(nbt, "E");
    if !text.is_empty() {
        s.set_decimal(&text);
    }
    s
}

pub(crate) fn tier_of(nbt: &Compound) -> u8 {
    get_i(nbt, "tier", 1).clamp(1, 8) as u8
}

pub(crate) fn settings_of(nbt: &Compound) -> rules::Settings {
    let mut s = rules::Settings { tier: tier_of(nbt), ..Default::default() };
    s.build_guide = get_b(nbt, "guide");
    s.legacy = get_b(nbt, "legacy");
    s.custom_colours = get_b(nbt, "custom");
    let (a, b, c) = rules::default_colours(s.tier);
    s.colours = [a, b, c];
    if s.custom_colours {
        let cs = get_ints(nbt, "colours");
        if cs.len() == 3 {
            s.colours = [cs[0] as u32, cs[1] as u32, cs[2] as u32];
        }
    }
    s.energy_target = get_s(nbt, "target");
    s
}

fn write_settings(nbt: &mut Compound, s: &rules::Settings) {
    set_i(nbt, "tier", s.tier as i32);
    set_b(nbt, "guide", s.build_guide);
    set_b(nbt, "legacy", s.legacy);
    set_b(nbt, "custom", s.custom_colours);
    set_ints(nbt, "colours", &[s.colours[0] as i32, s.colours[1] as i32, s.colours[2] as i32]);
    set_s(nbt, "target", &s.energy_target);
}

/// Add to (or take from) an active vault's store from outside its tick (pylons, energy links). Returns the amount.
pub(crate) fn vault_receive(host: &mut dyn ServerHost, level: LevelRef, vault: Pos, amount: i64, simulate: bool) -> i64 {
    vault_io(host, level, vault, amount, simulate, true)
}

pub(crate) fn vault_extract(host: &mut dyn ServerHost, level: LevelRef, vault: Pos, amount: i64, simulate: bool) -> i64 {
    vault_io(host, level, vault, amount, simulate, false)
}

fn vault_io(host: &mut dyn ServerHost, level: LevelRef, vault: Pos, amount: i64, simulate: bool, insert: bool) -> i64 {
    let Some(nbt) = data(&*host, level, vault) else { return 0 };
    if !get_b(&nbt, "active") {
        return 0;
    }
    let cap = super::config().vault_cap(tier_of(&nbt));
    let mut s = store_of(&nbt, cap);
    let n = if insert { s.receive(amount, simulate) } else { s.extract(amount, simulate) };
    if n > 0 && !simulate {
        let mut c = Compound::new();
        set_s(&mut c, "E", &s.to_decimal());
        merge(host, level, vault, c);
        with_state(|st| {
            let e = st.vault_io.entry((level, vault)).or_default();
            if insert { e.0 += n } else { e.1 += n }
        });
    }
    n
}

/// (stored as i64, available, free, capacity) of an active vault.
pub(crate) fn vault_view(host: &dyn Host, level: LevelRef, vault: Pos) -> Option<(BigStore, Compound)> {
    let nbt = data(host, level, vault)?;
    if !get_b(&nbt, "active") || block_id(host, level, vault).as_deref() != Some(CONTROLLER) {
        return None;
    }
    let cap = super::config().vault_cap(tier_of(&nbt));
    Some((store_of(&nbt, cap), nbt))
}

// ---- Validation, activation --------------------------------------------------------------------------------------

/// Re-check the structure; release stabilizers that are no longer used and claim the new ones.
pub(crate) fn revalidate(host: &mut dyn ServerHost, level: LevelRef, c: Pos, nbt: &mut Compound) -> rules::Check {
    let tier = tier_of(nbt);
    let check = rules::check(&World { host: &*host, level }, c, tier);
    let old = get_positions(nbt, "stabs");
    let new = if check.stabilizers_ok { check.stabilizers.clone() } else { Vec::new() };
    for p in old.iter().filter(|p| !new.contains(p)) {
        set_stabilizer_owner(host, level, *p, None);
    }
    for p in &new {
        set_stabilizer_owner(host, level, *p, Some(c));
    }
    set_positions(nbt, "stabs", &new);
    set_b(nbt, "ok_structure", check.structure_ok);
    set_b(nbt, "ok_stabs", check.stabilizers_ok);
    set_b(nbt, "needs_large", check.needs_large);
    if get_b(nbt, "active") && !check.valid() {
        deactivate(host, level, c, nbt);
    }
    check
}

fn set_stabilizer_owner(host: &mut dyn ServerHost, level: LevelRef, p: Pos, owner: Option<Pos>) {
    if block_id(&*host, level, p).as_deref() != Some(STABILIZER) {
        return;
    }
    let mut d = Compound::new();
    match owner {
        Some(o) => set_pos(&mut d, "vault", Some(o)),
        None => {
            if let Some(e) = host.block_entity(level, arr(p))
                && let Some(mut all) = e.data(&*host)
            {
                remove(&mut all, "vault");
                let _ = e.replace_data(host, all);
            }
            return;
        }
    }
    merge(host, level, p, d);
}

/// Replace a block by a formed block remembering it.
pub(crate) fn form(host: &mut dyn ServerHost, level: LevelRef, p: Pos, owner: Pos, kind: &str) -> bool {
    let Some(orig) = state_string(&*host, level, p) else { return false };
    let Some(formed) = host.block_state_id(FORMED) else { return false };
    with_state(|s| s.quiet.insert(p));
    let _ = level.set_block(host, arr(p), formed, BlockUpdateFlags::CLIENTS);
    let orig_item = host.block_key(orig.split('[').next().unwrap_or(""))
        .and_then(|b| host.block_item(b))
        .and_then(|i| i.id(&*host).map(str::to_owned))
        .unwrap_or_default();
    let mut d = Compound::new();
    set_s(&mut d, "orig", &orig);
    set_s(&mut d, "orig_item", &orig_item);
    set_pos(&mut d, "owner", Some(owner));
    set_s(&mut d, "kind", kind);
    merge(host, level, p, d);
    with_state(|s| s.quiet.remove(&p));
    true
}

/// Put a formed block's original block back.
pub(crate) fn unform(host: &mut dyn ServerHost, level: LevelRef, p: Pos) -> bool {
    if block_id(&*host, level, p).as_deref() != Some(FORMED) {
        return false;
    }
    let orig = data(&*host, level, p).map(|d| get_s(&d, "orig")).unwrap_or_default();
    let Some(state) = host.block_state_id(&orig) else { return false };
    with_state(|s| s.quiet.insert(p));
    let _ = level.set_block(host, arr(p), state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    with_state(|s| s.quiet.remove(&p));
    true
}

pub(crate) fn activate(host: &mut dyn ServerHost, level: LevelRef, c: Pos, nbt: &mut Compound) -> bool {
    if get_b(nbt, "active") {
        return false;
    }
    let check = revalidate(host, level, c, nbt);
    if !check.valid() {
        return false;
    }
    let tier = tier_of(nbt);
    for &(off, _) in &rules::layout(tier).cells {
        form(host, level, c + off, c, "vault");
    }
    set_b(nbt, "active", true);
    set_b(nbt, "guide", false);
    // A new link id on every activation (07 Energy link).
    let id = (level.game_time(&*host).unwrap_or(0) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ ((c.x as u64) << 20 ^ c.z as u64);
    set_l(nbt, "link_id", id as i64);
    set_prop(host, arr(c), "active", "true");
    true
}

pub(crate) fn deactivate(host: &mut dyn ServerHost, level: LevelRef, c: Pos, nbt: &mut Compound) {
    if !get_b(nbt, "active") {
        return;
    }
    set_b(nbt, "active", false);
    let tier = tier_of(nbt);
    for &(off, _) in &rules::layout(tier).cells {
        let p = c + off;
        let owner = data(&*host, level, p).and_then(|d| get_pos(&d, "owner"));
        if owner == Some(c) {
            unform(host, level, p);
        }
    }
    if block_id(&*host, level, c).as_deref() == Some(CONTROLLER) {
        set_prop(host, arr(c), "active", "false");
    }
}

/// From outside the controller's tick (a broken formed block or stabilizer): re-check on the next server tick.
pub(crate) fn deactivate_later(c: Pos) {
    with_state(|s| s.deactivate.push(c));
}

/// Removal hooks don't name their level: what they queued is checked in every loaded level.
pub(crate) fn run_pending(host: &mut dyn ServerHost) {
    let (vaults, large, glass) = with_state(|s| {
        (std::mem::take(&mut s.deactivate), std::mem::take(&mut s.unform_large), std::mem::take(&mut s.glass_revert))
    });
    if vaults.is_empty() && large.is_empty() && glass.is_empty() {
        return;
    }
    let levels = all_levels(&*host);
    for level in levels {
        for &c in &vaults {
            if block_id(&*host, level, c).as_deref() != Some(CONTROLLER) {
                continue;
            }
            let Some(e) = host.block_entity(level, arr(c)) else { continue };
            let Some(mut nbt) = e.data(&*host) else { continue };
            revalidate(host, level, c, &mut nbt);
            let _ = e.replace_data(host, nbt);
            sync_at(host, arr(c));
        }
        for &centre in &large {
            check_large(host, level, centre);
        }
        for &g in &glass {
            if block_id(&*host, level, g).as_deref() != Some(FORMED) {
                continue;
            }
            let owner = data(&*host, level, g).and_then(|d| get_pos(&d, "owner"));
            if owner.is_none_or(|o| block_id(&*host, level, o).as_deref() != Some(PYLON)) {
                unform(host, level, g);
            }
        }
    }
}

// ---- The controller's tick ---------------------------------------------------------------------------------------

pub(crate) fn controller_tick(host: &mut dyn ServerHost, level: LevelRef, c: Pos, nbt: &mut Compound, data: &mut Vec<i32>) {
    if data.len() < DATA {
        data.resize(DATA, 0);
    }
    // The builder: one position per tick.
    if let Some(mut job) = with_state(|s| s.builders.remove(&(level, c))) {
        if builder_step(host, level, c, &mut job) {
            with_state(|s| s.builders.insert((level, c), job));
        } else {
            revalidate(host, level, c, nbt);
            sync_at(host, arr(c));
        }
    }
    let t = level.game_time(&*host).unwrap_or(0);
    if t % 20 == 0 && get_b(nbt, "active") {
        revalidate(host, level, c, nbt);
    }
    // The IO meter: this tick's pylon traffic.
    let (i, o) = with_state(|s| s.vault_io.remove(&(level, c))).unwrap_or((0, 0));
    let mut meter = with_state(|s| s.meters.remove(&(level, c))).unwrap_or_default();
    meter.push(i, o);
    let (ai, ao) = meter.average();
    with_state(|s| s.meters.insert((level, c), meter));
    let tier = tier_of(nbt);
    let cap = super::config().vault_cap(tier);
    let store = store_of(nbt, cap);
    let flags = [get_b(nbt, "active"), get_b(nbt, "ok_structure"), get_b(nbt, "ok_stabs"), get_b(nbt, "needs_large"),
        get_b(nbt, "guide"), get_b(nbt, "legacy"), get_b(nbt, "custom"), cap.is_none()];
    data[D_TIER] = tier as i32;
    data[D_FLAGS] = flags.iter().enumerate().map(|(k, b)| (*b as i32) << k).sum();
    put_i64(data, D_STORED, store.stored_i64());
    put_i64(data, D_CAP, cap.unwrap_or(-1));
    put_i64(data, D_IN, ai as i64);
    put_i64(data, D_OUT, ao as i64);
    data[D_OVER] = (store.overflow > 0 || store.low > i64::MAX as u128) as i32;
    // The sphere's fill for the client renderer (synced every 10 ticks when it moved).
    let fill = (store.fraction() * 1000.0) as i32;
    if t % 10 == 0 && get_i(nbt, "fill", -1) != fill {
        set_i(nbt, "fill", fill);
        sync_at(host, arr(c));
    }
}

/// A running builder (Q7).
#[derive(Clone, Debug)]
pub(crate) struct Build {
    pub player: u128,
    pub job: rules::Builder,
}

/// One builder tick; false when it ended.
fn builder_step(host: &mut dyn ServerHost, level: LevelRef, _c: Pos, job: &mut Build) -> bool {
    let Some(player) = host.player(job.player) else { return false };
    if !host.living(player.entity()).and_then(|l| l.alive(&*host)).unwrap_or(false) || player.level(&*host) != Some(level) {
        return false;
    }
    let step = job.job.step(&World { host: &*host, level });
    match step {
        rules::Step::Done => false,
        rules::Step::Skip => true,
        rules::Step::Invalid(p) => {
            let name = block_id(&*host, level, p).unwrap_or_default();
            let _ = player.tell(host, super::red(super::tr_args("msg.sunnyevolution.vault.found_invalid",
                &[&name, &p.x.to_string(), &p.y.to_string(), &p.z.to_string()])));
            false
        }
        rules::Step::Place(p, need) => {
            let creative = player.is_creative(&*host).unwrap_or(false);
            let block = if creative {
                Some(need_block(need).to_owned())
            } else {
                take_block_item(host, job.player, need_tag(need))
            };
            let Some(block) = block else {
                let _ = player.tell(host, super::red(super::tr_args("msg.sunnyevolution.vault.missing", &[need_block(need)])));
                return false;
            };
            let Some(state) = host.block_key(&block).and_then(|k| host.block_state_default(k)) else { return false };
            let _ = level.set_block(host, arr(p), state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            let sound = host.block_states().sound(state);
            if let Some(s) = sound {
                let _ = level.play_sound(host, s.place.as_str(), centre(p), SoundSource::Blocks, (s.volume + 1.0) / 2.0, s.pitch * 0.8, None);
            }
            true
        }
    }
}

/// Take one block item whose block is in `tag` from the player's inventory (hotbar, main, armour, offhand order).
fn take_block_item(host: &mut dyn ServerHost, player: u128, tag: &str) -> Option<String> {
    let slots: Vec<i32> = (0..36).chain([100, 101, 102, 103, -106]).collect();
    for slot in slots {
        let place = ItemPlace::PlayerSlot { player, slot };
        let Some(stack) = place.owned(host) else { continue };
        let Some(block) = host.item_block(stack.item()) else { continue };
        if !block_in_tag(&*host, block, tag).unwrap_or(false) {
            continue;
        }
        let id = block.id(&*host).map(str::to_owned)?;
        let res = ItemResource::of(&stack);
        let ok = host.transaction(|host, tx| if place.extract(host, tx, &res, 1) == Ok(1) { Ok(()) } else { Err(()) }).is_ok();
        if ok {
            return Some(id);
        }
    }
    None
}

/// Assemble (server): plan and start the builder.
pub(crate) fn assemble(host: &mut dyn ServerHost, level: LevelRef, c: Pos, nbt: &Compound, player: PlayerRef, uuid: u128) {
    if with_state(|s| s.builders.contains_key(&(level, c))) {
        let _ = player.tell(host, super::red(super::tr_args("msg.sunnyevolution.vault.already_building", &[])));
        return;
    }
    let plan = rules::plan(&World { host: &*host, level }, c, tier_of(nbt));
    match plan {
        rules::Plan::Invalid(p) => {
            let name = block_id(&*host, level, p).unwrap_or_default();
            let _ = player.tell(host, super::red(super::tr_args("msg.sunnyevolution.vault.found_invalid",
                &[&name, &p.x.to_string(), &p.y.to_string(), &p.z.to_string()])));
        }
        rules::Plan::Build(q) => {
            with_state(|s| s.builders.insert((level, c), Build { player: uuid, job: rules::Builder::new(q) }));
        }
    }
}

/// The server's half of the vault screen's buttons, after the checks of Q26.
pub(crate) fn menu_button(host: &mut dyn ServerHost, uuid: u128, level: LevelRef, c: Pos, id: i32, nbt: &mut Compound) {
    let Some(player) = host.player(uuid) else { return };
    let ppos = player.entity().position(&*host).unwrap_or([0.0; 3]);
    let d = [ppos[0] - (c.x as f64 + 0.5), ppos[1] - (c.y as f64 + 0.5), ppos[2] - (c.z as f64 + 0.5)];
    let sender = rules::Sender {
        has_screen_open: true,
        same_dimension: player.level(&*host) == Some(level),
        alive: host.living(player.entity()).and_then(|l| l.alive(&*host)).unwrap_or(false),
        distance_sq: d[0] * d[0] + d[1] * d[1] + d[2] * d[2],
    };
    let tick = level.game_time(&*host).unwrap_or(0) as u64;
    if !with_state(|s| s.rate.admit(uuid, c, tick)) {
        return;
    }
    let active = get_b(nbt, "active");
    let mut settings = settings_of(nbt);
    let action = match id {
        B_TIER_DOWN => rules::VaultAction::SetTier(settings.tier as i32 - 1),
        B_TIER_UP => rules::VaultAction::SetTier(settings.tier as i32 + 1),
        B_ACTIVATE => rules::VaultAction::Activate,
        B_DEACTIVATE => rules::VaultAction::Deactivate,
        B_BUILD_GUIDE => rules::VaultAction::BuildGuide(!settings.build_guide),
        B_ASSEMBLE => rules::VaultAction::Assemble,
        B_LEGACY => rules::VaultAction::LegacyLook(!settings.legacy),
        B_CUSTOM => rules::VaultAction::CustomColours(!settings.custom_colours),
        _ if (B_DIGIT..B_DIGIT + 10).contains(&id) => {
            let mut t = settings.energy_target.clone();
            t.push(char::from(b'0' + (id - B_DIGIT) as u8));
            rules::VaultAction::EnergyTarget(t)
        }
        B_BACKSPACE => {
            let mut t = settings.energy_target.clone();
            t.pop();
            rules::VaultAction::EnergyTarget(t)
        }
        B_CLEAR_TARGET => rules::VaultAction::EnergyTarget(String::new()),
        _ if id & B_COLOUR != 0 => rules::VaultAction::Colour { which: ((id >> 24) & 0xF) as u8 & 0x3, rgb: (id & 0xFF_FFFF) as u32 },
        _ => return,
    };
    if !rules::allowed(&action, &sender, active) {
        return;
    }
    match action {
        rules::VaultAction::Activate => {
            activate(host, level, c, nbt);
        }
        rules::VaultAction::Deactivate => deactivate(host, level, c, nbt),
        rules::VaultAction::Assemble => assemble(host, level, c, nbt, player, uuid),
        ref a => {
            if settings.apply(a) {
                // A new tier: stabilizers are released and searched again.
                write_settings(nbt, &settings);
                revalidate(host, level, c, nbt);
            } else {
                write_settings(nbt, &settings);
            }
        }
    }
    sync_at(host, arr(c));
}

// ---- Breaking ---------------------------------------------------------------------------------------------------

/// A formed block is going away (broken by a player, an explosion...): its structure comes apart.
pub(crate) fn formed_removed(p: Pos, nbt: &Compound) {
    if with_state(|s| s.quiet.contains(&p)) {
        return;
    }
    let Some(owner) = get_pos(nbt, "owner") else { return };
    match get_s(nbt, "kind").as_str() {
        "vault" => deactivate_later(owner),
        "stabilizer" => with_state(|s| s.unform_large.push(owner)),
        _ => {} // a pylon notices its glass is gone in its own tick
    }
}

/// The original block a formed block drops when broken (from a level view).
pub(crate) fn formed_drop_level(_level: &dyn LevelHost, nbt: &Compound) -> Option<ItemStack> {
    let item = get_s(nbt, "orig_item");
    ItemStack::new(cached_item_key(&item)?, 1)
}

/// The controller is going away: release stabilizers, revert formed blocks.
pub(crate) fn controller_removed(host: &mut dyn ServerHost, level: LevelRef, c: Pos, nbt: &Compound) {
    let tier = tier_of(nbt);
    for &(off, _) in &rules::layout(tier).cells {
        let p = c + off;
        if data(&*host, level, p).and_then(|d| get_pos(&d, "owner")) == Some(c) {
            unform(host, level, p);
        }
    }
    for p in get_positions(nbt, "stabs") {
        set_stabilizer_owner(host, level, p, None);
    }
    with_state(|s| {
        s.builders.remove(&(level, c));
        s.meters.remove(&(level, c));
    });
}

// ---- Large stabilizers --------------------------------------------------------------------------------------------

/// A stabilizer was placed: form a large one if this completes a 3x3.
pub(crate) fn stabilizer_placed(host: &mut dyn ServerHost, level: LevelRef, p: Pos) {
    let free = |q: Pos| {
        block_id(&*host, level, q).as_deref() == Some(STABILIZER)
            && level.block_property(&*host, arr(q), "large").as_deref() != Some("true")
            && data(&*host, level, q).and_then(|d| get_pos(&d, "vault")).is_none_or(|v| {
                !data(&*host, level, v).is_some_and(|d| get_b(&d, "active"))
            })
    };
    let Some((centre, axis)) = rules::find_large(p, &free) else { return };
    for q in rules::large_parts(centre, axis) {
        form(host, level, q, centre, "stabilizer");
    }
    set_prop(host, arr(centre), "axis", axis.name());
    set_prop(host, arr(centre), "large", "true");
}

/// A large stabilizer lost a block (any of its 9): the centre back to single, the parts back to stabilizers, and its
/// vault re-checked (so deactivated).
pub(crate) fn check_large(host: &mut dyn ServerHost, level: LevelRef, centre: Pos) {
    let is_stab = block_id(&*host, level, centre).as_deref() == Some(STABILIZER);
    let axis = if is_stab {
        level.block_property(&*host, arr(centre), "axis").and_then(|a| Axis::from_name(&a)).unwrap_or(Axis::Y)
    } else {
        // The centre itself is gone: find its parts in any plane.
        [Axis::X, Axis::Y, Axis::Z].into_iter().find(|a| {
            rules::large_parts(centre, *a).iter().any(|q| data(&*host, level, *q).and_then(|d| get_pos(&d, "owner")) == Some(centre))
        }).unwrap_or(Axis::Y)
    };
    let parts = rules::large_parts(centre, axis);
    let whole = is_stab && parts.iter().all(|q| {
        block_id(&*host, level, *q).as_deref() == Some(FORMED) && data(&*host, level, *q).and_then(|d| get_pos(&d, "owner")) == Some(centre)
    });
    if whole {
        return;
    }
    for q in parts {
        if data(&*host, level, q).and_then(|d| get_pos(&d, "owner")) == Some(centre) {
            unform(host, level, q);
        }
    }
    if is_stab {
        set_prop(host, arr(centre), "large", "false");
        if let Some(v) = data(&*host, level, centre).and_then(|d| get_pos(&d, "vault")) {
            deactivate_later(v);
        }
    }
}

/// A stabilizer block is going away.
pub(crate) fn stabilizer_removed(p: Pos, nbt: &Compound, large: bool) {
    if let Some(v) = get_pos(nbt, "vault") {
        deactivate_later(v);
    }
    if large {
        with_state(|s| s.unform_large.push(p));
    }
}

/// Right-click on a stabilizer: its vault, else an inactive vault on the 6 lines, else "no vault found".
pub(crate) fn stabilizer_vault(host: &dyn Host, level: LevelRef, p: Pos) -> Option<Pos> {
    if let Some(v) = data(host, level, p).and_then(|d| get_pos(&d, "vault"))
        && block_id(host, level, v).as_deref() == Some(CONTROLLER)
    {
        return Some(v);
    }
    rules::search_lines(p).find(|q| {
        block_id(host, level, *q).as_deref() == Some(CONTROLLER) && !data(host, level, *q).is_some_and(|d| get_b(&d, "active"))
    })
}

// ---- Pylons -------------------------------------------------------------------------------------------------------

/// Validate a pylon: find its glass (forming it) and a vault in the region in front of the glass.
pub(crate) fn pylon_validate(host: &mut dyn ServerHost, level: LevelRef, p: Pos, nbt: &mut Compound, cycle: bool) {
    // The glass: already formed, or the first adjacent glass block.
    let mut dir = Dir::from_name(&get_s(nbt, "glass"));
    if let Some(d) = dir {
        let q = p.offset(d);
        let ok = block_id(&*host, level, q).as_deref() == Some(FORMED)
            && data(&*host, level, q).and_then(|x| get_pos(&x, "owner")) == Some(p);
        if !ok {
            dir = None;
        }
    }
    if dir.is_none() {
        for d in pylon::GLASS_ORDER {
            let q = p.offset(d);
            let Some(id) = block_id(&*host, level, q) else { continue };
            if in_tag(&*host, &id, "c:glass_blocks") {
                let dye = id.strip_prefix("minecraft:").and_then(|s| s.strip_suffix("_stained_glass")).map(str::to_owned);
                if form(host, level, q, p, "pylon") {
                    set_i(nbt, "beam", pylon::beam_colour(dye.as_deref()) as i32);
                    dir = Some(d);
                    break;
                }
            }
        }
    }
    let Some(d) = dir else {
        remove(nbt, "glass");
        remove(nbt, "vault");
        if level.block_property(&*host, arr(p), "facing").as_deref() != Some("none") {
            set_prop(host, arr(p), "facing", "none");
        }
        return;
    };
    set_s(nbt, "glass", d.name());
    if level.block_property(&*host, arr(p), "facing").as_deref() != Some(d.name()) {
        set_prop(host, arr(p), "facing", d.name());
    }
    // Active vaults in the 37-cube in front of the glass.
    let region = pylon::search_region(p, d);
    let mut found = Vec::new();
    let (a, b) = region;
    for x in a.x..=b.x {
        for y in a.y..=b.y {
            for z in a.z..=b.z {
                let q = Pos::new(x, y, z);
                if block_id(&*host, level, q).as_deref() == Some(CONTROLLER)
                    && data(&*host, level, q).is_some_and(|dd| get_b(&dd, "active"))
                {
                    found.push(q);
                }
            }
        }
    }
    let current = get_pos(nbt, "vault");
    let next = if cycle {
        match current.and_then(|c| found.iter().position(|q| *q == c)) {
            Some(i) => found.get((i + 1) % found.len().max(1)).copied(),
            None => found.first().copied(),
        }
    } else if current.is_some_and(|c| found.contains(&c)) {
        current
    } else {
        found.first().copied()
    };
    set_pos(nbt, "vault", next);
}

/// A pylon's tick: output pushes into every adjacent acceptor (down, up, north, south, west, east).
pub(crate) fn pylon_tick(host: &mut dyn ServerHost, level: LevelRef, p: Pos, nbt: &mut Compound) {
    let t = level.game_time(&*host).unwrap_or(0);
    if t % 40 == 0 || !nbt.contains_key(&j("checked")) {
        set_b(nbt, "checked", true);
        pylon_validate(host, level, p, nbt, false);
    }
    // Its glass was broken: look again.
    if let Some(d) = Dir::from_name(&get_s(nbt, "glass"))
        && block_id(&*host, level, p.offset(d)).as_deref() != Some(FORMED)
    {
        pylon_validate(host, level, p, nbt, false);
    }
    let Some(vault) = get_pos(nbt, "vault") else { return };
    let glass = Dir::from_name(&get_s(nbt, "glass"));
    let mut moved = with_state(|s| s.pylon_moved.remove(&(level, p)).unwrap_or(0));
    if level.block_property(&*host, arr(p), "mode").as_deref() == Some("output") {
        for d in Dir::ALL {
            if Some(d) == glass {
                continue;
            }
            let Some((store, _)) = vault_view(&*host, level, vault) else { return };
            let available = store.available();
            if available <= 0 {
                break;
            }
            let q = p.offset(d);
            let Some(other) = level.capability(host, &ENERGY, arr(q), Some(direction(d.opposite()))) else { continue };
            let mut total = 0i64;
            let _ = host.transaction(|host, tx| {
                total = pylon::push_edge(available, |n| other.insert(host, tx, n as u32).unwrap_or(0).min(n as u32) as i32);
                Ok::<(), ()>(())
            });
            if total > 0 {
                vault_extract(host, level, vault, total, false);
                moved += total;
            }
        }
    }
    // The transfer particle rate for the client (synced when it starts, stops, or every 5 ticks while it changes).
    let old = get_i(nbt, "rate", 0);
    let rate = pylon::transfer_rate(old, moved);
    if rate != old {
        set_i(nbt, "rate", rate);
        if rate == 0 || old == 0 || t % 5 == 0 {
            sync_at(host, arr(p));
        }
    }
    // Comparator every 10 ticks.
    if t % 10 == 0 {
        let level_now = vault_view(&*host, level, vault)
            .map(|(s, _)| rules::comparator(s.exact().unwrap_or(u128::MAX), s.capacity) as i32)
            .unwrap_or(0);
        if get_i(nbt, "cmp", 0) != level_now {
            set_i(nbt, "cmp", level_now);
            with_state(|s| s.comparator.insert((level, p), level_now));
            if let Some(state) = level.block_state(&*host, arr(p)) {
                let _ = level.update_neighbors(host, arr(p), state, NeighbourUpdate::Neighbours);
            }
        }
    }
}

/// The pylon's own ENERGY answer (input mode: straight into the vault, no rate limit).
pub(crate) struct PylonEnergy(pub BlockSide);

impl PylonEnergy {
    fn vault(&self, host: &dyn Host) -> Option<(LevelRef, Pos, bool)> {
        let p = pos(self.0.pos);
        let level = self.0.level;
        let nbt = data(host, level, p)?;
        let v = get_pos(&nbt, "vault")?;
        let input = level.block_property(host, self.0.pos, "mode").as_deref() == Some("input");
        Some((level, v, input))
    }
}

impl EnergyHandler for PylonEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        let Some((level, v, _)) = self.vault(&*host) else { return 0 };
        vault_view(&*host, level, v).map_or(0, |(s, _)| crate::logic::energy::report_edge(s.stored_i64()) as u32)
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        let Some((level, v, _)) = self.vault(&*host) else { return 0 };
        vault_view(&*host, level, v).map_or(0, |(s, _)| crate::logic::energy::report_edge(s.capacity.unwrap_or(i64::MAX)) as u32)
    }
    fn insert(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some((level, v, input)) = self.vault(&*host) else { return Ok(0) };
        if !input {
            return Ok(0);
        }
        let n = crate::logic::energy::clamp_edge(amount as i64) as i64;
        let got = vault_receive(host, level, v, n, false);
        if got > 0 {
            let at = pos(self.0.pos);
            with_state(|s| *s.pylon_moved.entry((level, at)).or_default() += got as i64);
        }
        Ok(got as u32)
    }
    fn extract(&self, _host: &mut dyn ServerHost, _tx: &TransactionContext, _amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(0)
    }
}
