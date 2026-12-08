//! Modular items in the game (07): the module grid and energy saved on the stack, the energy capability, the energy
//! bar and tooltips, capacitors, energy links, upgrades through fusion, and the hooks for mining speed and damage.

use super::util::*;
use super::{green, red, tr, with_state};
use crate::logic::items as rules;
use crate::logic::modules::{self as m, Grid, Host as HostKind, Installed, Kind, ModuleState};
use crate::logic::{Pos, Tier};
use mod_api::*;

pub(crate) struct Modular;
pub(crate) struct Module;

/// Every modular host item: (item path, host kind, tier).
pub(crate) fn hosts() -> Vec<(String, HostKind, Tier)> {
    let mut v = Vec::new();
    for t in [Tier::Corona, Tier::Radiant, Tier::Eclipse] {
        for (name, h) in [("pickaxe", HostKind::Pickaxe), ("shovel", HostKind::Shovel), ("axe", HostKind::Axe), ("hoe", HostKind::Hoe),
                          ("sword", HostKind::Sword), ("bow", HostKind::Bow), ("chestpiece", HostKind::Chestpiece), ("capacitor", HostKind::Capacitor)] {
            v.push((format!("{}_{name}", t.name()), h, t));
        }
    }
    v.push(("radiant_staff".into(), HostKind::Staff, Tier::Radiant));
    v.push(("eclipse_staff".into(), HostKind::Staff, Tier::Eclipse));
    v.push(("creative_capacitor".into(), HostKind::CreativeCapacitor, Tier::Eclipse));
    v
}

pub(crate) fn host_of(path: &str) -> Option<(HostKind, Tier)> {
    hosts().into_iter().find(|(p, _, _)| p == path).map(|(_, h, t)| (h, t))
}

pub(crate) fn modules() -> Vec<String> {
    let mut v = Vec::new();
    for (k, name) in m::KINDS {
        for t in Tier::ALL {
            let id = format!("{}_{}_module", t.name(), name);
            if exists(k, t) {
                v.push(id);
            }
        }
    }
    v
}

/// The module items that exist (07 table, the same set the content generator registers).
fn exists(k: Kind, t: Tier) -> bool {
    use Kind::*;
    use Tier::*;
    match k {
        Energy | Speed | Damage | Area | Jump => true,
        EnergyLink | TreeHarvest | ProjVelocity | ProjAccuracy | ProjGravComp | ProjPenetration | ProjDamage | ShieldControl
        | ShieldCapacity | LargeShieldCapacity | ShieldRecovery | Flight | Undying => t != Solarium,
        MiningStability | JunkFilter | AutoFire | NightVision | HillStep | AquaAdept => t == Corona,
        EnderCollection => t == Corona || t == Radiant,
        ProjAntiImmune => t == Radiant,
        AutoFeed => t != Eclipse,
    }
}

/// Every modular host item's key (from registration): what the attribute hook compares `ItemStackView::item()` with.
static HOST_KEYS: std::sync::OnceLock<std::collections::HashMap<ItemKey, (HostKind, Tier)>> = std::sync::OnceLock::new();

pub(crate) fn register(r: &mut dyn Registrar) {
    let mut keys = std::collections::HashMap::new();
    for (path, h, t) in hosts() {
        let id = format!("sunnyevolution:{path}");
        let k = r.item_key(&id);
        keys.insert(k, (h, t));
        r.item_part(k, Modular);
        r.item_capability(&ITEM_ENERGY, &id, |_host, place| Some(Box::new(ItemEnergy(place.clone())) as Box<dyn EnergyHandler>));
    }
    for id in modules() {
        let k = r.item_key(&format!("sunnyevolution:{id}"));
        r.item_part(k, Module);
    }
    let _ = HOST_KEYS.set(keys);
}

/// Whether an item key is one of our modular hosts (tools, chestpieces, staffs, capacitors): our energy items.
pub(crate) fn is_host_key(key: ItemKey) -> bool {
    HOST_KEYS.get().is_some_and(|m| m.contains_key(&key))
}

// ---- The stack's saved state ---------------------------------------------------------------------------------------

pub(crate) fn energy(stack: &ItemStack) -> i64 {
    get_l(&custom_data(stack), "se_energy", 0)
}

fn state_to_nbt(s: &ModuleState) -> Compound {
    let mut c = Compound::new();
    if s.energy != 0 {
        set_l(&mut c, "energy", s.energy);
    }
    if s.charge != 0 {
        set_i(&mut c, "charge", s.charge as i32);
    }
    if s.food != 0.0 {
        set_f(&mut c, "food", s.food);
    }
    if let Some((x, y, z, dim, id)) = &s.link {
        set_ints(&mut c, "link", &[*x, *y, *z]);
        set_s(&mut c, "link_dim", dim);
        set_l(&mut c, "link_id", *id as i64);
    }
    if !s.filters.is_empty() {
        c.insert(j("filters"), Tag::List(s.filters.iter().map(|f| Tag::String(j(f))).collect::<Vec<_>>().into()));
    }
    for (k, v) in &s.settings {
        set_f(&mut c, &format!("s_{k}"), *v);
    }
    c
}

fn state_of(c: &Compound) -> ModuleState {
    let mut s = ModuleState { energy: get_l(c, "energy", 0), charge: get_i(c, "charge", 0) as u32, food: get_f(c, "food", 0.0), ..Default::default() };
    let l = get_ints(c, "link");
    if l.len() == 3 {
        s.link = Some((l[0], l[1], l[2], get_s(c, "link_dim"), get_l(c, "link_id", 0) as u64));
    }
    if let Some(Tag::List(list)) = c.get(&j("filters")) {
        s.filters = list.iter().filter_map(|t| match t { Tag::String(x) => Some(x.to_string_lossy()), _ => None }).collect();
    }
    for (k, v) in c.iter() {
        let k = k.to_string_lossy();
        if let (Some(name), Tag::Double(bits)) = (k.strip_prefix("s_"), v) {
            s.settings.push((name.to_owned(), f64::from_bits(*bits)));
        }
    }
    s
}

/// The grid saved on a host stack.
pub(crate) fn grid(host: &dyn Host, stack: &ItemStack) -> Option<Grid> {
    // A key check before any id text: most stacks are not our hosts (perf budget).
    let (h, t) = match HOST_KEYS.get() {
        Some(keys) => *keys.get(&stack.item())?,
        None => host_of(&our_path(host, stack)?)?,
    };
    let d = custom_data(stack);
    let drop = super::config().drop_unsupported_modules;
    let item = stack.item();
    if let Some(g) = GRIDS.with(|c| c.borrow().iter().find(|e| e.0 == item && e.2 == drop && e.1 == d).map(|e| e.3.clone())) {
        return Some(g);
    }
    let mut g = Grid::new(h, t);
    if let Some(Tag::List(list)) = d.get(&j("se_modules")) {
        for e in list.iter() {
            let Tag::Compound(c) = e else { continue };
            let Some((tier, kind)) = m::parse_id(&get_s(c, "id")) else { continue };
            // dropUnsupportedModules (12): a module the item no longer accepts is removed on load.
            if super::config().drop_unsupported_modules && !m::categories(kind).iter().any(|cat| h.accepts().contains(cat)) {
                continue;
            }
            let xy = get_ints(c, "at");
            if xy.len() != 2 {
                continue;
            }
            g.modules.push(Installed { kind, tier, x: xy[0] as u8, y: xy[1] as u8, state: state_of(&get_c(c, "state")) });
        }
    }
    GRIDS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= 16 {
            c.remove(0);
        }
        c.push((item, d, drop, g.clone()));
    });
    Some(g)
}

thread_local! {
    /// Grids parsed lately, by item, saved data and the drop rule: modules are parsed again only when a stack's data
    /// changed (perf budget: HUD, bubble and inventory ticks read the same stacks every frame or tick).
    static GRIDS: std::cell::RefCell<Vec<(ItemKey, Compound, bool, Grid)>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(crate) fn write_grid(stack: &mut ItemStack, g: &Grid, stored: i64) {
    let mut d = custom_data(stack);
    let list: Vec<Tag> = g.modules.iter().map(|mo| {
        let mut c = Compound::new();
        set_s(&mut c, "id", &mo.id());
        set_ints(&mut c, "at", &[mo.x as i32, mo.y as i32]);
        set_c(&mut c, "state", state_to_nbt(&mo.state));
        Tag::Compound(c)
    }).collect();
    d.insert(j("se_modules"), Tag::List(list.into()));
    set_l(&mut d, "se_energy", stored.clamp(0, g.capacity()));
    set_custom_data(stack, d);
}

/// A module stack's own state (a removed energy module's kept energy, a link...).
pub(crate) fn module_state(stack: &ItemStack) -> ModuleState {
    state_of(&get_c(&custom_data(stack), "se_state"))
}

pub(crate) fn module_stack(host: &dyn Host, mo: &Installed) -> Option<ItemStack> {
    let mut s = stack_of(host, &format!("sunnyevolution:{}", mo.id()), 1)?;
    let st = state_to_nbt(&mo.state);
    if !st.is_empty() {
        let mut d = custom_data(&s);
        set_c(&mut d, "se_state", st);
        set_custom_data(&mut s, d);
    }
    Some(s)
}

/// Install a module stack into a host stack at a cell; Err with the install message.
pub(crate) fn install(host: &dyn Host, target: &mut ItemStack, module: &ItemStack, x: u8, y: u8) -> Result<(), m::InstallError> {
    let mut g = grid(host, target).ok_or(m::InstallError::NotSupported)?;
    let (tier, kind) = our_path(host, module).and_then(|p| m::parse_id(&p)).ok_or(m::InstallError::NotSupported)?;
    g.can_install(kind, tier, x, y)?;
    let stored = energy(target);
    let now = g.install(kind, tier, x, y, module_state(module), stored);
    write_grid(target, &g, now);
    Ok(())
}

/// Take the module covering a cell out of a host stack: the module stack.
pub(crate) fn uninstall(host: &dyn Host, target: &mut ItemStack, x: u8, y: u8) -> Option<ItemStack> {
    let mut g = grid(host, target)?;
    let i = g.at(x, y)?;
    let (mo, stored) = g.remove(i, energy(target));
    write_grid(target, &g, stored);
    module_stack(host, &mo)
}

/// Fusion upgrade (05 "Edge cases"): enchantments, modules at the same cells, energy capped at the new capacity.
pub(crate) fn upgrade_transfer(host: &dyn Host, catalyst: &ItemStack, result: &mut ItemStack) {
    let Some(mut new) = grid(host, result) else { return };
    // Enchantments of the catalyst (a vanilla diamond tool too).
    if let Some(ench) = catalyst.components().and_then(|c| c.as_nbt().get(&j("minecraft:enchantments")).cloned()) {
        let mut patch: Compound = result.components().map(Compound::from).unwrap_or_default();
        patch.insert(j("minecraft:enchantments"), ench);
        let _ = result.set_components(patch);
    }
    let Some(old) = grid(host, catalyst) else { return };
    new.take_from(&old);
    write_grid(result, &new, energy(catalyst));
}

pub(crate) fn has_silk_touch(tool: &ItemStack) -> bool {
    let Some(c) = tool.components() else { return false };
    match c.as_nbt().get(&j("minecraft:enchantments")) {
        Some(Tag::Compound(e)) => e.contains_key(&j("minecraft:silk_touch"))
            || matches!(e.get(&j("levels")), Some(Tag::Compound(l)) if l.contains_key(&j("minecraft:silk_touch"))),
        _ => false,
    }
}

/// Write `after` through an item editor (components only; the item and count must not change).
pub(crate) fn apply_stack(ed: &mut ItemComponentEditor<'_>, after: &ItemStack) -> bool {
    let Some(before) = ed.original().project() else { return false };
    if after.item() != before.item() || after.count() != before.count() {
        return false;
    }
    let old = before.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    let new = after.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    if old == new {
        return true;
    }
    for k in old.keys() {
        if !new.contains_key(k) {
            ed.remove(&RawComponent(k.to_string_lossy().trim_start_matches('!').to_owned()));
        }
    }
    let mut changed = Compound::new();
    for (k, v) in new.iter() {
        if old.get(k) != Some(v) {
            changed.insert(k.clone(), v.clone());
        }
    }
    ed.apply_components(&changed).is_ok()
}

/// Edit the stack at `place` in a transaction.
pub(crate) fn edit_at(host: &mut dyn ServerHost, place: &ItemPlace, f: impl FnOnce(&mut ItemStack)) -> bool {
    let mut ok = false;
    let r = host.transaction(|host, tx| {
        place.edit(host, tx, |ed| {
            let Some(mut s) = ed.original().project() else { return };
            f(&mut s);
            ok = apply_stack(ed, &s);
        }).map_err(|_| ())?;
        if ok { Ok(()) } else { Err(()) }
    });
    r.is_ok()
}

// ---- Energy capability ---------------------------------------------------------------------------------------------

struct ItemEnergy(ItemPlace);

impl EnergyHandler for ItemEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        let Some(s) = self.0.owned(host) else { return 0 };
        if our_path(&*host, &s).as_deref() == Some("creative_capacitor") {
            return i32::MAX as u32;
        }
        crate::logic::energy::report_edge(energy(&s)) as u32
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        let Some(s) = self.0.owned(host) else { return 0 };
        grid(&*host, &s).map_or(0, |g| crate::logic::energy::report_edge(g.capacity()) as u32)
    }
    fn insert(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some(s) = self.0.owned(host) else { return Ok(0) };
        let Some(g) = grid(&*host, &s) else { return Ok(0) };
        if g.host == HostKind::CreativeCapacitor {
            return Ok(amount);
        }
        let have = energy(&s);
        let n = (amount as i64).min(g.transfer()).min(g.capacity() - have).max(0);
        if n == 0 {
            return Ok(0);
        }
        Ok(if edit_at(host, &self.0, |st| write_grid(st, &g, have + n)) { n as u32 } else { 0 })
    }
    fn extract(&self, host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some(s) = self.0.owned(host) else { return Ok(0) };
        let Some(g) = grid(&*host, &s) else { return Ok(0) };
        if g.host == HostKind::CreativeCapacitor {
            return Ok(amount);
        }
        let have = energy(&s);
        let n = (amount as i64).min(g.transfer()).min(have).max(0);
        if n == 0 {
            return Ok(0);
        }
        Ok(if edit_at(host, &self.0, |st| write_grid(st, &g, have - n)) { n as u32 } else { 0 })
    }
}

// ---- Parts ---------------------------------------------------------------------------------------------------------

#[mod_api::sunrise_part]
impl ItemPart for Modular {
    /// Axe and staff with a tree harvest module: tree mode on a block; the hoe tills an area.
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let g = grid(&*host, event.stack)?;
        let p = pos(event.pos);
        if matches!(g.host, HostKind::Axe | HostKind::Staff) && g.has(Kind::TreeHarvest) {
            let face = face_dir(event.face).unwrap_or(crate::logic::Dir::Up);
            if super::tooluse::start(host, event.player, event.hand, Some((p, face))) {
                return Some(InteractionResult::SuccessServer);
            }
        }
        if matches!(g.host, HostKind::Hoe | HostKind::Staff) && super::tooluse::till(host, event.player, p) {
            return Some(InteractionResult::SuccessServer);
        }
        None
    }

    /// Forest mode: use in the air.
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let g = grid(&*host, event.stack)?;
        if g.host == HostKind::Bow {
            return Some(if super::combat::bow_use(host, event.player, event.hand) { InteractionResult::Consume } else { InteractionResult::Fail });
        }
        if matches!(g.host, HostKind::Axe | HostKind::Staff) && g.has(Kind::TreeHarvest)
            && super::tooluse::start(host, event.player, event.hand, None)
        {
            return Some(InteractionResult::SuccessServer);
        }
        None
    }

    fn use_duration(&self, host: &dyn Host, event: &mut UseDurationEvent<'_>) {
        if grid(host, event.stack).is_some_and(|g| g.has(Kind::TreeHarvest) || g.host == HostKind::Bow) {
            event.duration = 72_000;
        }
    }

    fn use_animation(&self, host: &dyn Host, event: &mut UseAnimationEvent<'_>) {
        if grid(host, event.stack).is_some_and(|g| g.host == HostKind::Bow) {
            *event.animation = UseAnimation::Bow;
        }
    }

    fn on_use_tick(&self, host: HostSide, event: &mut OnUseTickEvent<'_>) {
        let HostSide::Server(host) = host else { return };
        let Some(e) = event.entity.and_then(|id| host.entity(id as u32)) else { return };
        if let Some(uuid) = e.uuid(host) {
            super::tooluse::tick(host, uuid);
        }
    }

    fn release_using(&self, host: HostSide, event: &mut ReleaseUsingEvent<'_>) {
        let HostSide::Server(host) = host else { return };
        let Some(e) = event.entity.and_then(|id| host.entity(id as u32)) else { return };
        if let Some(uuid) = e.uuid(host) {
            super::tooluse::stop(uuid);
            if grid(&*host, event.stack).is_some_and(|g| g.host == HostKind::Bow) {
                super::combat::bow_release(host, uuid, 72_000 - event.time_left);
            }
        }
    }

    /// Sword and staff hits cost 1024 E per point of damage (07).
    fn hurt_enemy(&self, host: &mut dyn ServerHost, event: &mut HurtEnemyEvent<'_>) {
        if let Some(p) = host.players().acting_player()
            && let Some(uuid) = p.entity().uuid(host)
        {
            hit_paid(host, uuid);
            super::combat::sweep(host, uuid, event.entity);
        }
    }

    fn item_bar(&self, host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        let Some(g) = grid(host, event.stack) else { return };
        if g.host == HostKind::CreativeCapacitor {
            return;
        }
        if let Some((w, rgb)) = rules::energy_bar(energy(event.stack), g.capacity()) {
            *event.bar = Some((w as i32, rgb));
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let Some(g) = grid(host, event.stack) else { return };
        let e = crate::logic::energy::grouped(&energy(event.stack).to_string());
        let c = crate::logic::energy::grouped(&g.capacity().to_string());
        let _ = event.lines.push((Text::translate("tooltip.sunnyevolution.energy", vec![Text::literal(e), Text::literal(c)]), 0xAAAAAA));
        let _ = event.lines.push((Text::translate("tooltip.sunnyevolution.modules", vec![Text::literal(g.modules.len().to_string())]), 0xAAAAAA));
    }

    fn inventory_tick(&self, host: &mut dyn ServerHost, event: &mut InventoryTickEvent<'_>) {
        let Some(stack) = event.place.with_stack(host, |v| v.project()).flatten() else { return };
        let stack = &stack;
        let Some(player) = host.players().acting_player() else { return };
        let Some(uuid) = player.entity().uuid(host) else { return };
        let Some(g) = grid(&*host, stack) else { return };
        let place = ItemPlace::PlayerSlot { player: uuid, slot: event.slot };
        let t = player.level(&*host).and_then(|l| l.game_time(&*host)).unwrap_or(0);
        if g.host == HostKind::Capacitor || g.host == HostKind::CreativeCapacitor {
            capacitor_tick(host, uuid, event.slot, stack, &g);
        }
        energy_link_tick(host, &place, stack, &g, t);
        if g.host == HostKind::Chestpiece && event.slot == 102 {
            super::screens::chestpiece_tick(host, player, &place, stack, &g, t);
        }
    }
}

/// Capacitor: charge energy items in the chosen groups (never itself).
fn capacitor_tick(host: &mut dyn ServerHost, player: u128, own: i32, stack: &ItemStack, g: &Grid) {
    let cfg = |k: &str| crate::game::screens::setting(stack, k, 0.0) != 0.0;
    let groups = rules::ChargeGroups { held: cfg("charge_held"), armour: cfg("charge_armour"), hotbar: cfg("charge_hotbar"), main: cfg("charge_main") };
    if !(groups.held || groups.armour || groups.hotbar || groups.main) {
        return;
    }
    let selected = host.player(player).and_then(|p| p.selected_slot(&*host)).unwrap_or(0);
    let own_index = match own { 100..=103 => 36 + (own - 100) as usize, -106 => 40, s => s as usize };
    for slot in rules::charge_slots(groups, selected, own_index) {
        let have = if g.host == HostKind::CreativeCapacitor { i64::MAX } else {
            ItemPlace::PlayerSlot { player, slot: own }.owned(host).map_or(0, |s| energy(&s))
        };
        if have <= 0 {
            break;
        }
        let real = match slot { 36..=39 => 100 + (slot - 36) as i32, 40 => -106, s => s as i32 };
        let other = ItemPlace::PlayerSlot { player, slot: real };
        let Some(cap) = other.capability(host, &ITEM_ENERGY) else { continue };
        let offer = crate::logic::energy::clamp_edge(have.min(g.transfer())) as u32;
        let took = host.transaction(|host, tx| cap.insert(host, tx, offer)).unwrap_or(0) as i64;
        if took > 0 && g.host != HostKind::CreativeCapacitor {
            let me = ItemPlace::PlayerSlot { player, slot: own };
            if let Some(now) = me.owned(host)
                && let Some(gg) = grid(&*host, &now)
            {
                let e = energy(&now);
                edit_at(host, &me, |s| write_grid(s, &gg, e - took));
            }
        }
    }
    let _ = stack;
}

/// Energy link modules installed in a carried item (07 Q18).
fn energy_link_tick(host: &mut dyn ServerHost, place: &ItemPlace, stack: &ItemStack, g: &Grid, t: i64) {
    let Some((activation, upkeep, transfer, any_dim)) = g.energy_link() else { return };
    let Some(link_mod) = g.of(Kind::EnergyLink).next() else { return };
    let Some((x, y, z, dim, id)) = link_mod.state.link.clone() else { return };
    let vault = Pos::new(x, y, z);
    let Some(level) = host.level(&dim) else { return };
    let here = host.players().acting_player().and_then(|p| p.level(&*host));
    let enabled = link_mod.state.settings.iter().find(|(k, _)| k == "enabled").is_none_or(|(_, v)| *v != 0.0);
    let mut charge = link_mod.state.settings.iter().find(|(k, _)| k == "link_charge").map_or(0.0, |(_, v)| *v) as i64;
    let mut flow = link_mod.state.settings.iter().find(|(k, _)| k == "link_flow").map_or(0.0, |(_, v)| *v);
    let mut forget = false;
    if !level.is_loaded(&*host, arr(vault)) {
        return; // an unloaded vault pauses the link
    }
    let view = super::vault::vault_view(&*host, level, vault);
    let mut moved = 0;
    let mut from_item = 0;
    match view {
        None => {
            if t % 20 == 0 {
                forget = true;
            }
        }
        Some((store, nbt)) => {
            if get_l(&nbt, "link_id", 0) as u64 != id {
                if t % 20 == 0 {
                    forget = true;
                }
            } else if !enabled || (!any_dim && here != Some(level)) {
                charge = 0;
                flow = 0.0;
            } else {
                let mut l = rules::Link { charge, flow };
                let stored = energy(stack);
                match rules::link_tick(&mut l, activation, upkeep, transfer, store.stored_i64(), stored, g.capacity() - stored) {
                    None => {
                        charge = 0;
                        flow = 0.0;
                    }
                    Some((mv, fi, up)) => {
                        if up > 0 {
                            super::vault::vault_extract(host, level, vault, up, false);
                        }
                        if mv > 0 {
                            moved = super::vault::vault_extract(host, level, vault, mv, false);
                        }
                        from_item = fi;
                        charge = l.charge;
                        flow = l.flow;
                    }
                }
            }
        }
    }
    let gg = g.clone();
    edit_at(host, place, |s| {
        let mut g2 = gg;
        if let Some(mo) = g2.modules.iter_mut().find(|mo| mo.kind == Kind::EnergyLink) {
            if forget {
                mo.state.link = None;
            }
            mo.state.settings.retain(|(k, _)| k != "link_charge" && k != "link_flow");
            mo.state.settings.push(("link_charge".into(), charge as f64));
            mo.state.settings.push(("link_flow".into(), flow));
        }
        let e = energy(s) + moved - from_item;
        write_grid(s, &g2, e);
    });
}

#[mod_api::sunrise_part]
impl ItemPart for Module {
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let Some((tier, kind)) = our_path(host, event.stack).and_then(|p| m::parse_id(&p)) else { return };
        let (w, h) = m::size(kind, tier);
        let _ = event.lines.push((Text::translate("tooltip.sunnyevolution.module.size", vec![Text::literal(w.to_string()), Text::literal(h.to_string())]), 0xAAAAAA));
        if kind == Kind::EnergyLink {
            match module_state(event.stack).link {
                Some((x, y, z, dim, _)) => { let _ = event.lines.push((Text::translate("tooltip.sunnyevolution.link.linked",
                    vec![Text::literal(x.to_string()), Text::literal(y.to_string()), Text::literal(z.to_string()), Text::literal(dim)]), 0x55FF55)); }
                None => { let _ = event.lines.push((tr("tooltip.sunnyevolution.link.unlinked"), 0xAAAAAA)); }
            }
        }
        let st = module_state(event.stack);
        if st.energy > 0 {
            let _ = event.lines.push((Text::literal(format!("{} E", crate::logic::energy::grouped(&st.energy.to_string()))), 0xAAAAAA));
        }
    }

    /// Sneak + use an energy link module on a vault (controller, formed shell, linked pylon or its stabilizer).
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else { return None };
        let (_, kind) = our_path(&*host, event.stack).and_then(|p| m::parse_id(&p))?;
        if kind != Kind::EnergyLink {
            return None;
        }
        let player = host.player(event.player)?;
        if !sneaking(&*host, player) {
            return None;
        }
        let level = player.level(&*host)?;
        let p = pos(event.pos);
        let vault = vault_for_click(&*host, level, p);
        let Some((v, nbt)) = vault.and_then(|v| super::vault::vault_view(&*host, level, v).map(|(_, n)| (v, n))) else {
            let _ = player.tell(host, red(tr("msg.sunnyevolution.vault.not_active")));
            return Some(InteractionResult::SuccessServer);
        };
        let dim = host.dimension().to_owned();
        let id = get_l(&nbt, "link_id", 0) as u64;
        let slot = match event.hand { Hand::Off => -106, _ => player.selected_slot(&*host).unwrap_or(0) as i32 };
        let place = ItemPlace::PlayerSlot { player: event.player, slot };
        edit_at(host, &place, |s| {
            let mut st = module_state(s);
            st.link = Some((v.x, v.y, v.z, dim, id));
            let mut d = custom_data(s);
            set_c(&mut d, "se_state", state_to_nbt(&st));
            set_custom_data(s, d);
        });
        let _ = player.tell(host, green(tr("msg.sunnyevolution.module.linked")));
        Some(InteractionResult::SuccessServer)
    }
}

fn vault_for_click(host: &dyn Host, level: LevelRef, p: Pos) -> Option<Pos> {
    let id = super::vault::block_id(host, level, p)?;
    let d = host.block_entity(level, arr(p)).and_then(|e| e.data(host));
    match id.as_str() {
        super::vault::CONTROLLER => Some(p),
        super::vault::FORMED => {
            let d = d?;
            let owner = get_pos(&d, "owner")?;
            match get_s(&d, "kind").as_str() {
                "vault" => Some(owner),
                "pylon" => host.block_entity(level, arr(owner)).and_then(|e| e.data(host)).and_then(|x| get_pos(&x, "vault")),
                "stabilizer" => host.block_entity(level, arr(owner)).and_then(|e| e.data(host)).and_then(|x| get_pos(&x, "vault")),
                _ => None,
            }
        }
        super::vault::PYLON | super::vault::STABILIZER => get_pos(&d?, "vault"),
        _ => None,
    }
}

// ---- Hooks the mod root hands here ---------------------------------------------------------------------------------

/// Mining speed (07 "Mining speed") for a modular tool in the main hand.
pub(crate) fn break_speed(host: &dyn Host, stack: &ItemStack, original: f32, correct: bool) -> Option<f32> {
    let g = grid(host, stack)?;
    if !g.host.is_mining() {
        return None;
    }
    let c = super::config();
    let e = rules::efficiency(c, g.host, g.tier);
    let setting = super::screens::setting(stack, "mining_speed", 1.0);
    let aoe = super::screens::setting(stack, "mining_aoe", g.aoe() as f64) as i32;
    let (mult, q) = rules::speed_multiplier(c, g.speed(), setting, aoe.min(g.aoe()), energy(stack));
    let _ = original;
    Some(rules::break_speed(e, mult, q, correct) as f32)
}

/// Energy per broken block: 256 (creative excepted).
pub(crate) fn block_broken(host: &mut dyn ServerHost, player: u128) {
    let Some(pl) = host.player(player) else { return };
    if pl.is_creative(&*host).unwrap_or(false) {
        return;
    }
    let slot = pl.selected_slot(&*host).unwrap_or(0) as i32;
    let place = ItemPlace::PlayerSlot { player, slot };
    let Some(stack) = place.owned(host) else { return };
    let Some(g) = grid(&*host, &stack) else { return };
    if !g.host.is_mining() && g.host != HostKind::Hoe {
        return;
    }
    let cost = super::config().energy_per_block;
    let e = energy(&stack);
    edit_at(host, &place, |s| write_grid(s, &g, (e - cost).max(0)));
}

/// After a hit: the sword and staff pay energy per hit.
pub(crate) fn hit_paid(host: &mut dyn ServerHost, player: u128) {
    let Some(pl) = host.player(player) else { return };
    if pl.is_creative(&*host).unwrap_or(false) {
        return;
    }
    let slot = pl.selected_slot(&*host).unwrap_or(0) as i32;
    let place = ItemPlace::PlayerSlot { player, slot };
    let Some(stack) = place.owned(host) else { return };
    let Some(g) = grid(&*host, &stack) else { return };
    let c = super::config();
    let dmg = rules::attack_damage(c, g.host, g.tier, g.damage(), energy(&stack));
    let cost = rules::energy_per_hit(c, g.host, dmg);
    if cost > 0 {
        let e = energy(&stack);
        edit_at(host, &place, |s| write_grid(s, &g, (e - cost).max(0)));
    }
    let _ = with_state(|_| ());
}

/// `modify_default_components`: a modular item's `minecraft:enchantable` takes the config's tier enchantability
/// (12-config `enchantability`) over the spec default the item data carries. Runs at data load, before the server
/// starts, so the config file is read here (its parse errors are reported again by `load_config`).
pub(crate) fn default_components(item: &str, components: &mut mod_api::serde_json::Map<String, mod_api::serde_json::Value>) {
    use mod_api::serde_json::{Map, Value};
    let Some((_, tier)) = item.strip_prefix("sunnyevolution:").and_then(host_of) else { return };
    if !components.contains_key("minecraft:enchantable") {
        return;
    }
    let file = super::util::known_config_dir().join("sunnyevolution.toml");
    let cfg = std::fs::read_to_string(file).map(|t| crate::logic::config::Config::parse(&t).0).unwrap_or_default();
    let value = cfg.enchantability[tier as usize].max(1);
    let mut e = Map::new();
    e.insert("value".to_owned(), Value::from(value));
    components.insert("minecraft:enchantable".to_owned(), Value::Object(e));
}

/// The grid of a stack where no host is at hand (the attribute hook): host and tier from the registered item keys.
pub(crate) fn grid_cached(stack: &ItemStack) -> Option<Grid> {
    let (h, t) = *HOST_KEYS.get()?.get(&stack.item())?;
    let mut g = Grid::new(h, t);
    let d = custom_data(stack);
    if let Some(Tag::List(list)) = d.get(&j("se_modules")) {
        for e in list.iter() {
            let Tag::Compound(c) = e else { continue };
            let Some((tier, kind)) = m::parse_id(&get_s(c, "id")) else { continue };
            let xy = get_ints(c, "at");
            if xy.len() == 2 {
                g.modules.push(Installed { kind, tier, x: xy[0] as u8, y: xy[1] as u8, state: state_of(&get_c(c, "state")) });
            }
        }
    }
    Some(g)
}

/// `item_attribute_modifier`: attack damage and speed on the main hand.
pub(crate) fn attribute_modifiers(event: &mut ItemAttributeModifierEvent<'_>) {
    // Only our modular items' components are copied out of the lent stack.
    if !HOST_KEYS.get().is_some_and(|k| k.contains_key(&event.stack.item())) {
        return;
    }
    let Some(stack) = event.stack.project() else { return };
    let Some(g) = grid_cached(&stack) else { return };
    if rules::type_index(g.host).is_none() {
        return;
    }
    let c = super::config();
    let dmg = rules::attack_damage(c, g.host, g.tier, g.damage(), energy(&stack));
    let spd = rules::attack_speed(c, g.host, g.tier, g.speed());
    event.modifiers.replace(ident("minecraft:attack_damage"),
        AttributeModifier::new(ident("minecraft:base_attack_damage"), dmg - 1.0, AttributeOperation::AddValue),
        EquipmentSlotGroup::MainHand);
    event.modifiers.replace(ident("minecraft:attack_speed"),
        AttributeModifier::new(ident("minecraft:base_attack_speed"), spd - 4.0, AttributeOperation::AddValue),
        EquipmentSlotGroup::MainHand);
}

/// `player_break_speed`: a modular mining tool in the main hand sets the speed.
pub(crate) fn break_speed_event(host: &dyn Host, player: PlayerRef, event: &PlayerBreakSpeedEvent) -> Option<f32> {
    let stack = main_hand(host, player)?;
    let g = grid(host, &stack)?;
    let level = host.level(host.dimension())?;
    let block = level.block(host, event.pos)?;
    let tag = |t: &str| block_in_tag(host, block, t).unwrap_or(false);
    let mineable = match g.host {
        HostKind::Pickaxe => tag("minecraft:mineable/pickaxe"),
        HostKind::Shovel => tag("minecraft:mineable/shovel"),
        HostKind::Axe => tag("minecraft:mineable/axe"),
        HostKind::Staff => tag("sunnyevolution:mineable_with_staff"),
        _ => false,
    };
    // Mining level (02): corona can't do needs_radiant (nor what netherite can't), radiant can't do needs_eclipse.
    let level_ok = match g.tier {
        Tier::Corona => !tag("sunnyevolution:needs_radiant_tool") && !tag("sunnyevolution:needs_eclipse_tool"),
        Tier::Radiant => !tag("sunnyevolution:needs_eclipse_tool"),
        _ => true,
    };
    let base = break_speed(host, &stack, event.original_speed, mineable && level_ok)?;
    Some(base * chest_mining_bonus(host, player))
}

/// The worn chestpiece's mining modules: x5 while airborne (mining stability), x5 under water and not sneaking
/// (aqua adept). They cancel the vanilla penalties, applied to our tools' speed.
pub(crate) fn chest_mining_bonus(host: &dyn Host, player: PlayerRef) -> f32 {
    let Some(chest) = player.with_inventory(host, |inv| inv.get(38).and_then(|s| s.project())).flatten() else { return 1.0 };
    let Some(g) = grid(host, &chest) else { return 1.0 };
    let e = player.entity();
    let mut f = 1.0;
    if g.has(Kind::MiningStability) && !e.on_ground(host).unwrap_or(true) {
        f *= 5.0;
    }
    if g.has(Kind::AquaAdept) && e.is_under_water(host).unwrap_or(false) && !sneaking(host, player) {
        f *= 5.0;
    }
    f
}

static AOE_RUNNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Area mining (07 "Area mining"): after the clicked block breaks, the rest of the (2a+1)^2 square on its face.
pub(crate) fn area_mine(host: &mut dyn ServerHost, uuid: u128, clicked: [i32; 3], clicked_state: BlockState) {
    use std::sync::atomic::Ordering;
    if AOE_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    area_mine_inner(host, uuid, clicked, clicked_state);
    AOE_RUNNING.store(false, Ordering::SeqCst);
}

fn area_mine_inner(host: &mut dyn ServerHost, uuid: u128, clicked: [i32; 3], clicked_state: BlockState) {
    let Some(player) = host.player(uuid) else { return };
    let Some(level) = player.level(&*host) else { return };
    let Some(stack) = main_hand(&*host, player) else { return };
    let Some(g) = grid(&*host, &stack) else { return };
    if !g.host.is_mining() || g.aoe() == 0 {
        return;
    }
    let a = (super::screens::setting(&stack, "mining_aoe", g.aoe() as f64) as i32).clamp(0, g.aoe());
    if a == 0 || sneaking(&*host, player) && false {
        return;
    }
    // The face: from the block towards the player's eyes.
    let eye = player.entity().eye_position(&*host).unwrap_or([0.0; 3]);
    let c = [clicked[0] as f64 + 0.5, clicked[1] as f64 + 0.5, clicked[2] as f64 + 0.5];
    let face = crate::logic::Dir::nearest((eye[0] - c[0], eye[1] - c[1], eye[2] - c[2]));
    let area = rules::aoe_area(pos(clicked), face, a);
    let safe = super::screens::setting(&stack, "aoe_safe", 0.0) != 0.0;
    if safe && area.iter().any(|q| level.block_state(&*host, arr(*q)).and_then(|s| host.block_states().has_block_entity(s)).unwrap_or(false)) {
        let _ = player.tell(host, red(tr("msg.sunnyevolution.aoe.blocked")));
        return;
    }
    let clicked_hardness = host.block_states().destroy_speed(clicked_state).unwrap_or(1.0);
    let creative = player.is_creative(&*host).unwrap_or(false);
    for q in area {
        if arr(q) == clicked {
            continue;
        }
        let Some(state) = level.block_state(&*host, arr(q)) else { continue };
        if host.block_states().replaceable(state).unwrap_or(true) {
            continue;
        }
        let hardness = host.block_states().destroy_speed(state).unwrap_or(-1.0);
        let correct = level.block(&*host, arr(q)).is_some_and(|b| {
            let t = |tag: &str| block_in_tag(&*host, b, tag).unwrap_or(false);
            match g.host {
                HostKind::Pickaxe => t("minecraft:mineable/pickaxe"),
                HostKind::Shovel => t("minecraft:mineable/shovel"),
                HostKind::Axe => t("minecraft:mineable/axe"),
                HostKind::Staff => t("sunnyevolution:mineable_with_staff"),
                _ => false,
            }
        });
        if !correct || rules::aoe_skip(clicked_hardness, hardness, 1.0, correct, true) {
            continue;
        }
        let have = owned_main(host, uuid).map_or(0, |s| energy(&s));
        if !creative && have < super::config().energy_per_block {
            break;
        }
        if player.destroy_block(host, arr(q), false) && !creative {
            block_broken(host, uuid);
        }
    }
}

fn owned_main(host: &mut dyn ServerHost, uuid: u128) -> Option<ItemStack> {
    let slot = host.player(uuid)?.selected_slot(&*host)? as i32;
    ItemPlace::PlayerSlot { player: uuid, slot }.owned(host)
}
