//! Backpack (Eydamos; GT: New Horizons' fork, LGPL-3.0) for Sunrise's mod API, 1:1: backpacks in three sizes and
//! sixteen colours, the workbench backpacks that craft from what they hold (the intelligent one keeps nine recipes),
//! the ender backpack, the worn backpack slot with its auto-pickup filters, the key and the inventory tabs, the
//! rename window, the worn model, and the recipes.
//!
//! Where things run:
//! - items open their windows on the server (`use_item`); sneaking opens the rename window on the client;
//! - each window is a mod menu whose slots are its own (`data/backpack/sunrise/menu`), filled from the backpack's
//!   save on open and written back on close (`backpack.rs`); the saves are files in the world (`store.rs`);
//! - the key and the tabs send `backpack:command`; the server broadcasts who wears what (`sync.rs`), which the
//!   tabs and the worn model read (`client.rs`).

mod backpack;
mod client;
mod kinds;
mod meter;
mod nbtio;
mod recipes;
mod screens;
mod store;
mod sync;
mod util;

use backpack::{MenuKind, Source};
use kinds::*;
use mod_api::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Default)]
struct Mod;

/// ItemBackpackBase (ItemBackpack, ItemWorkbenchBackpack).
struct BackpackItem;
/// ContainerAdvanced and its kinds.
struct BackpackMenu;

static TICKS: AtomicU64 = AtomicU64::new(0);
/// The key, tab and rename commands waiting for their player's tick.
static INBOX: std::sync::Mutex<Vec<(u128, sync::Command)>> = std::sync::Mutex::new(Vec::new());

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        for kind in Kind::all() {
            let key = r.item_key(&kind.id());
            r.item_part(key, BackpackItem);
        }
        let watched: Vec<(String, ItemKey)> = recipes::watched_ids().into_iter().map(|id| {
            let k = r.item_key(&id);
            (id, k)
        }).collect();
        recipes::remember(watched);
        for (id, kind) in backpack::menus() {
            r.menu_part(&id, BackpackMenu);
            let _ = r.register_menu_screen(&id, Arc::new(move |host: &dyn ClientHost, open: MenuScreenOpen<'_>| screen(host, open, kind)));
        }
        r.register_key_mapping(
            KeyRegistration::new(client::KEY, "key.keyboard.unknown")
                .label("key.backpack.personal_backpack")
                .category("key.categories.backpack")
                .context(KeyConflictContext::InGame),
        );
        r.register_crafting_recipe_serializer("backpack:enhance", recipes::Special::Enhance);
        r.register_crafting_recipe_serializer("backpack:recolor", recipes::Special::Recolor);
        r.register_crafting_recipe_serializer("backpack:intelligent", recipes::Special::Intelligent);

        let mut payloads = r.payload_handlers();
        let mut reg = payloads.registrar("1");
        let command = reg.play_to_server_typed::<sync::Command>(PayloadId("backpack:command".into()), |value, cx| {
            let uuid = cx.player().map_err(|e| format!("{e:?}"))?.uuid();
            // A payload handler can only stage a menu opening: run it on the player's next tick.
            let mut inbox = INBOX.lock().unwrap_or_else(|e| e.into_inner());
            if inbox.iter().filter(|(p, _)| *p == uuid).count() < 8 {
                inbox.push((uuid, value));
            }
            Ok(())
        });
        let _ = sync::COMMAND.set(command);
        let ask = reg.play_to_server_typed::<sync::UsageRequest>(PayloadId("backpack:usage_request".into()), |value, cx| {
            let uuid = cx.player().map_err(|e| format!("{e:?}"))?.uuid();
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            sync::usage_request(host, uuid, &value.uuid);
            Ok(())
        });
        let _ = sync::ASK_USAGE.set(ask);
        let worn = reg.play_to_client_typed::<sync::WornState>(PayloadId("backpack:worn".into()), |value, _cx| {
            sync::on_worn(value);
            Ok(())
        });
        let _ = sync::WORN.set(worn);
        let usage = reg.play_to_client_typed::<sync::UsageInfo>(PayloadId("backpack:usage".into()), |value, _cx| {
            sync::on_usage(value);
            Ok(())
        });
        let _ = sync::USAGE.set(usage);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        meter::time(false, || client::client_tick(host));
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            let t = TICKS.fetch_add(1, Ordering::Relaxed);
            meter::time(true, || sync::server_tick(host, t));
            meter::boundary(true);
        }
    }

    fn level_save(&self, host: &mut dyn ServerHost, event: &mut LevelSaveEvent<'_>) {
        if event.dimension == "minecraft:overworld" {
            store::flush(host);
        }
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        store::flush(host);
    }

    fn player_logged_in(&self, _host: &mut dyn ServerHost, _event: &mut PlayerLoggedInEvent<'_>) {
        sync::dirty();
    }

    fn item_picked_up(&self, host: &mut dyn ServerHost, event: &mut ItemPickedUpEvent<'_>) {
        meter::time(true, || backpack::pickup(host, event.player, event.item));
    }

    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        if event.kind == "minecraft:player"
            && let Some(uuid) = event.player
        {
            let at = host.player(uuid).and_then(|p| p.entity().position(&*host)).unwrap_or([0.0; 3]);
            backpack::drops(host, uuid, event.drops, at);
        }
        Flow::Continue
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        // ContainerAdvanced.canInteractWith: the window closes once its backpack has left the inventory.
        if let HostSide::Server(host) = host {
            meter::time(true, || player_tick(host, event.player.uuid()));
        }
    }

    fn render_frame_post(&self, _host: &mut dyn ClientHost, _event: &mut RenderFramePostEvent) {
        meter::boundary(false);
    }

    fn player_container_close(&self, host: &mut dyn ServerHost, event: &mut PlayerContainerCloseEvent<'_>) {
        backpack::container_closed(host, event.player.uuid());
        sync::forget_usage();
    }

    fn screen_init_post(&self, host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
        client::screen_init(host, event);
        client::rename_init(host, event);
    }

    fn screen_render_background(&self, host: &dyn ClientHost, event: &mut ScreenRenderBackgroundEvent<'_>) {
        client::rename_background(host, event);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        client::rename_render(host, event);
    }

    fn screen_char_typed_pre(&self, _host: &mut dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if client::workbench_key(event.screen.menu, event.c) { Flow::Cancel } else { Flow::Continue }
    }

    fn register_entity_layers(&self, _context: &RegistrationContext, event: &mut RegisterEntityLayersEvent<'_>) {
        client::register_layers(event);
    }

    fn build_creative_mode_tab_contents(&self, _host: HostSide, event: &mut BuildCreativeModeTabContentsEvent<'_>) {
        // ItemLeather: CreativeTabs.tabMaterials.
        if event.tab == "minecraft:ingredients" {
            for id in [BOUND_LEATHER, TANNED_LEATHER] {
                if let Some(stack) = recipes::key(id).and_then(|k| ItemStack::new(k, 1)) {
                    let _ = event.output.insert(CreativeTabPlacement::Last, stack, CreativeTabVisibility::Both);
                }
            }
        }
    }
}

/// The key, the tab and the rename window's OK (MessageOpenGui, MessageRenameBackpack).
fn on_command(host: &mut dyn ServerHost, uuid: u128, cmd: sync::Command) {
    match cmd.open {
        0 => {
            if store::worn(&*host, uuid).is_some() {
                backpack::display(host, uuid, Source::Worn);
            }
        }
        1 => backpack::display_personal(host, uuid),
        _ => {
            // MessageRenameBackpack.setName: the held backpack's custom name.
            let name: String = cmd.rename.trim().chars().take(32).collect();
            if name.is_empty() {
                return;
            }
            let place = ItemPlace::PlayerHand { player: uuid, hand: Hand::Main };
            let Some(stack) = place.with_stack(host, |s| s.project()).flatten() else { return };
            if backpack::kind_of(&*host, &stack).is_none() {
                return;
            }
            let mut tag = util::custom_data(&stack);
            util::set_s(&mut tag, store::CUSTOM_NAME, &name);
            let _ = host.transaction(|host, tx| {
                place
                    .edit(host, tx, |editor| {
                        let _ = editor.set(&util::CustomData, tag);
                    })
                    .map_err(|_| ())
            });
        }
    }
}

/// The client's window for `kind`.
fn screen(host: &dyn ClientHost, open: MenuScreenOpen<'_>, kind: MenuKind) -> Option<MenuScreen> {
    let layout = kind.layout();
    let title = screens::decode_title(host, open.extra);
    let buttons = layout.buttons.clone();
    let tips = layout.buttons.clone();
    let draw_layout = layout.clone();
    Some(
        MenuScreen::new(screens::screen_layout(&layout))
            .with_draw(move |host, frame, draw| screens::draw_window(host, &draw_layout, &title, &frame, draw))
            .with_click(move |_host, frame, right| {
                if right {
                    return None;
                }
                buttons.iter().find(|b| screens::inside(frame.pointer, frame.origin, b)).map(|b| b.id)
            })
            .with_tooltip(move |host, frame, slot, lines| {
                if slot.is_some() {
                    return;
                }
                if let Some(b) = tips.iter().find(|b| screens::inside(frame.pointer, frame.origin, b)) {
                    if b.id == 1 {
                        lines.push((Text::literal(screens::tr(host, "tooltip.clearCraftMatrix")), u32::MAX));
                    } else {
                        lines.push((Text::literal(screens::tr(host, "tooltip.saveRecipe")), u32::MAX));
                        lines.push((Text::literal(screens::tr(host, "tooltip.clickASlot")), u32::MAX));
                    }
                }
            }),
    )
}

#[mod_api::sunrise_part]
impl ItemPart for BackpackItem {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let ender = Kind::from_id(match &host {
            HostSide::Server(h) => util::id_of(&**h, event.stack.item()),
            HostSide::Client(h) => util::id_of(&**h, event.stack.item()),
        }
        .as_str())
            == Some(Kind::Ender);
        match host {
            HostSide::Client(h) => {
                // Sneaking: the rename window (not for the ender backpack).
                let sneaking = h.local_player().is_some_and(|p| p.entity().is_shift_key_down(&*h).unwrap_or(false));
                if sneaking && !ender {
                    client::open_rename(h);
                } else {
                    client::set_open_worn(false);
                }
                Some(InteractionResult::Success)
            }
            HostSide::Server(h) => {
                let sneaking = h.player(event.player).is_some_and(|p| p.entity().is_shift_key_down(&*h).unwrap_or(false));
                if !sneaking {
                    backpack::display(h, event.player, Source::Hand(event.hand));
                }
                Some(InteractionResult::Success)
            }
        }
    }

    fn item_name(&self, _host: &dyn LoopContext, event: &mut ItemNameEvent<'_>) {
        if let Some(name) = client::custom_name(&event.stack) {
            *event.name = Some(name);
        }
    }

    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let mut lines = Vec::new();
        client::tooltip_ro(host, event.stack, &mut lines);
        for line in lines {
            let _ = event.lines.push((line, u32::MAX));
        }
    }
}

#[mod_api::sunrise_part]
impl MenuPart for BackpackMenu {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        let Some(kind) = backpack::menu_kind(event.menu) else { return };
        if event.container != MenuContainer::Main {
            return;
        }
        match kind {
            MenuKind::Normal(_) => event.may_place &= backpack::may_go_in_backpack(host, event.stack),
            MenuKind::Workbench(_, smart) => {
                if event.slot < screens::wb_backpack_start(smart) {
                    // The result and the ghosts: clicks only (menu_clicked); the mod's own writes pass.
                    if !backpack::ghost_write() || event.slot == screens::WB_RESULT {
                        event.may_place = false;
                        event.may_pickup = false;
                    }
                } else {
                    event.may_place &= backpack::may_go_in_backpack(host, event.stack);
                }
            }
            MenuKind::Personal => {
                if event.slot == 0 {
                    // SlotBackpackOnly.
                    event.may_place &= backpack::kind_of(host, event.stack).is_some();
                } else {
                    if !backpack::ghost_write() {
                        event.may_place = false;
                        event.may_pickup = false;
                    }
                }
            }
        }
    }

    fn menu_pick_all(&self, _host: &dyn Host, event: &mut MenuPickAllEvent<'_>) {
        let Some(kind) = backpack::menu_kind(event.menu) else { return };
        if event.container != MenuContainer::Main {
            return;
        }
        match kind {
            MenuKind::Workbench(_, smart) if event.slot < screens::wb_backpack_start(smart) => event.allowed = false,
            MenuKind::Personal if event.slot > 0 => event.allowed = false,
            _ => {}
        }
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent<'_>) -> Flow {
        let handled = backpack::workbench_click(host, event.uuid, event.menu, event.slot, event.button, event.mode)
            || backpack::personal_click(host, event.uuid, event.menu, event.slot, event.button, event.mode);
        if handled { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if matches!(backpack::menu_kind(event.menu), Some(MenuKind::Workbench(..))) && (event.id == 1 || event.id == 2) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let menu = event.menu.to_owned();
        let id = event.context.id;
        let player = event.context.player;
        let host = event.subject.host();
        backpack::workbench_button(host, player, &menu, id);
    }

    fn menu_slot_changed(&self, host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
        backpack::slots_changed(host, event);
        backpack::personal_changed(host, event);
    }

    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        backpack::removed(host, event.uuid, event.window, event.menu, event.owned_slots);
        sync::forget_usage();
    }
}

/// The player's tick on the server: queued commands, then canInteractWith.
fn player_tick(host: &mut dyn ServerHost, uuid: u128) {
    let mine: Vec<sync::Command> = {
        let mut inbox = INBOX.lock().unwrap_or_else(|e| e.into_inner());
        if inbox.is_empty() {
            Vec::new()
        } else {
            let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *inbox).into_iter().partition(|(p, _)| *p == uuid);
            *inbox = rest;
            mine.into_iter().map(|(_, c)| c).collect()
        }
    };
    for cmd in mine {
        on_command(host, uuid, cmd);
    }
    backpack::check_still_valid(host, uuid);
}
