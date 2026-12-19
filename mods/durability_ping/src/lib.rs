//! Durability Ping for Sunrise (native .smod): the hooks that feed the
//! pure-logic engine in `engine.rs`.
//!
//! The engine keeps all state behind one mutex; the hooks do the game's I/O:
//! - `client_tick_pre` polls the six worn and held slots from the local
//!   player's inventory menu (main hand 36 + selected, off hand 45,
//!   armor 5-8 head to feet) and runs the engine, then acts on its
//!   answer: every low item is named on one action-bar line via
//!   `host.set_overlay_message` (main hand, off hand, then armor top
//!   to bottom), falling back to a red chat line if that call is
//!   refused. The line updates on the same tick the low list changes
//!   and clears the moment nothing low is held or worn, but only when
//!   a read-back shows our line is the one displayed, so a server
//!   line that replaced ours is never wiped. There is no blind
//!   periodic re-send, which made the warning blink against a
//!   server's own action-bar line: while a read-back
//!   (`host.client_session().client_titles()`) shows our line, it
//!   is only refreshed once before its 60-tick fade. Server lines
//!   are kept off the slot while the notice is up where the API
//!   allows: `client_chat_received` cancels system overlay
//!   (action-bar) messages, and `client_packet` flags an incoming
//!   `minecraft:set_action_bar_text` packet (read-only, it cannot
//!   be cancelled) so the next tick re-asserts our line at once.
//!   A read-back showing our line gone or replaced also re-sends
//!   that tick. Only repeated overrides (three inside 100 ticks,
//!   a server spamming the action bar) also show the list as one
//!   tagged chat line (`chat_line_tagged`, tag `durability-ping`)
//!   that updates in place and is removed when nothing is low any
//!   more. The warning
//!   sound is a double ping (two orb-pickup plays a few ticks apart,
//!   so it does not blend with vanilla XP sounds): once when an item
//!   crosses, then as a reminder while the notice stays up, every
//!   30, 20, or 10 seconds by the most urgent item's uses left;
//! - `register` declares the two settings on the mod's page;
//! - `client_player_logging_in` resets the per-slot memory per connection.
//!
//! This is the first build, so there is no previous .smod saved state
//! to migrate: state starts fresh.

use mod_api::text::{TextContent, TextStyle};
use mod_api::{
    self, ClientChatReceivedEvent, ClientHost, ClientPacketEvent, ClientPlayerLoggingInEvent,
    ClientTickPreEvent, Flow, Hooks, Host, ItemKey, ItemStack, JavaString, Registrar,
    RegistrationContext, SettingChangedEvent, SettingKey, SettingSpec, SoundPlay, Tag, Text,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

mod engine;

/// The player's own inventory menu, as the client shows it: 46 slots
/// (crafting result, grid and armour, then the main inventory and the
/// hotbar).
const INVENTORY_MENU_SLOTS: usize = 46;

/// The owner-bound keys `register` returned for the two settings.
#[derive(Clone, Copy)]
struct SettingKeys {
    threshold: SettingKey,
    enable_sound: SettingKey,
}

static SETTING_KEYS: LazyLock<Mutex<Option<SettingKeys>>> = LazyLock::new(|| Mutex::new(None));

#[derive(Default)]
struct Mod;

/// The registered setting key for a setting name, if `register` ran.
fn setting_key(name: &str) -> Option<SettingKey> {
    let keys = SETTING_KEYS.lock().unwrap_or_else(|e| e.into_inner());
    let keys = (*keys)?;
    Some(match name {
        "threshold" => keys.threshold,
        "enable_sound" => keys.enable_sound,
        _ => return None,
    })
}

/// Read the settings into the engine. The threshold comes from the
/// host as the percent the settings page holds (1-50); the engine
/// keeps the fraction.
fn load(host: &dyn ClientHost) {
    engine::load(&|key| match key {
        "threshold" => setting_key(key)
            .and_then(|k| host.setting_f64(k).ok())
            .map(|f| format!("{f}")),
        "enable_sound" => setting_key(key)
            .and_then(|k| host.setting_bool(k).ok())
            .map(|b| b.to_string()),
        _ => None,
    });
}

/// An item's id (`minecraft:diamond_pickaxe`), for the snapshot and
/// the warning text.
fn item_id(host: &dyn ClientHost, key: ItemKey) -> Option<String> {
    key.id(host).map(str::to_string)
}

/// The stack's Unbreaking level (0-3), read from its
/// `minecraft:enchantments` component patch: a compound of
/// enchantment id to level. Anything unreadable reads as 0, so a
/// failed parse only warns slightly later on enchanted tools, never
/// wrongly.
fn unbreaking_level(stack: &ItemStack) -> u32 {
    let Some(patch) = stack.components() else {
        return 0;
    };
    let Some(enchantments) = patch
        .as_nbt()
        .get(&JavaString::from("minecraft:enchantments"))
    else {
        return 0;
    };
    let level = match enchantments.get("minecraft:unbreaking") {
        Some(Tag::Int(level)) => *level,
        Some(Tag::Short(level)) => *level as i32,
        Some(Tag::Byte(level)) => *level as i32,
        _ => return 0,
    };
    level.clamp(0, 3) as u32
}

/// What the adapter saw this tick: the six monitored slots, in engine
/// order (main hand, off hand, helmet, chestplate, leggings, boots).
/// Empty when no player is in a world, or when another menu is open
/// (a chest, a furnace): that menu's slots are not the player's
/// inventory, so nothing is read from it.
///
/// Menu slots, verified against Sunrise's `InventoryMenu` slot map
/// (`sunrise-sim/src/menu.rs`): 5-8 are the armour slots head first,
/// 9-35 the main inventory, 36-44 the hotbar, 45 the off hand.
fn snapshot(host: &dyn ClientHost) -> engine::Snapshot {
    let mut snap = engine::Snapshot::default();
    let Some(player) = host.local_player() else {
        return snap;
    };
    let Some(selected) = player.selected_slot(&*host) else {
        return snap;
    };
    let Some(menu) = player.container_menu(&*host) else {
        return snap;
    };
    if menu.slot_count(&*host) != Some(INVENTORY_MENU_SLOTS) {
        return snap;
    }
    // Main hand, off hand, helmet, chestplate, leggings, boots.
    let menu_slots = [36 + selected, 45, 5, 6, 7, 8];
    for (i, menu_slot) in menu_slots.iter().enumerate() {
        let Some(Some(stack)) = menu.slot(&*host, *menu_slot) else {
            continue;
        };
        let Some(item) = item_id(host, stack.item()) else {
            continue;
        };
        let max_damage = host.max_damage(stack.item()).unwrap_or(0);
        if max_damage == 0 {
            continue;
        }
        snap.slots[i] = Some(engine::Slot {
            item,
            damage: stack.damage(),
            max_damage,
            unbreaking: unbreaking_level(&stack),
        });
    }
    snap
}

/// The item's display name: its translation (`item.minecraft.*`),
/// falling back to the prettified id when the key is missing.
fn item_name(id: &str) -> Text {
    Text::translate_with_fallback(
        format!("item.{}", id.replace(':', ".")),
        pretty_item_name(id),
        vec![],
    )
}

/// `minecraft:diamond_pickaxe` to `Diamond Pickaxe`.
fn pretty_item_name(id: &str) -> String {
    let name = id.strip_prefix("minecraft:").unwrap_or(id);
    name.split('_')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The red, bold warning style.
fn red_bold() -> TextStyle {
    let mut style = TextStyle::default();
    style.color = Some("#ff5555".to_string());
    style.bold = Some(true);
    style
}

/// The action-bar warning line naming every low item, in slot
/// order: red, bold, with the warning mark. One item keeps the
/// original wording; several are listed after a colon, since
/// "Your X, Y is almost broken" reads badly.
fn warning_line(active: &[engine::Warning]) -> Text {
    match active {
        [only] => Text::literal("\u{26a0} Your ")
            .append(item_name(&only.item))
            .append(Text::literal(" is almost broken!"))
            .with_style(red_bold()),
        _ => {
            let mut line = Text::literal("\u{26a0} Almost broken: ");
            for (i, warning) in active.iter().enumerate() {
                if i > 0 {
                    line = line.append(Text::literal(", "));
                }
                line = line.append(item_name(&warning.item));
            }
            line.with_style(red_bold())
        }
    }
}

/// The same warning as a chat line, tagged so repeated sends update
/// the one line in place instead of adding new lines.
fn tagged_line(active: &[engine::Warning]) -> Text {
    Text::literal("[Durability Ping] ")
        .append(warning_line(active))
        .with_style(red_bold())
}

/// A text's plain characters: literals as written, a translation's
/// fallback (or its key when it has none), then its children. Style
/// is ignored, so a line read back from the client compares equal to
/// the line sent even if the round trip normalised its style, and
/// whether the item name came back translated or as its fallback.
fn plain_text(text: &Text) -> String {
    let mut out = String::new();
    push_plain(text, &mut out);
    out
}

fn push_plain(text: &Text, out: &mut String) {
    match &text.content {
        TextContent::Literal(s) => out.push_str(s),
        TextContent::Translatable {
            key,
            fallback,
            arguments,
        } => {
            match fallback {
                Some(f) => out.push_str(f),
                None => out.push_str(key),
            }
            for arg in arguments {
                push_plain(arg, out);
            }
        }
        TextContent::Keybind(k) => out.push_str(k),
        TextContent::Score { name, .. } => out.push_str(name),
        TextContent::Selector { pattern, .. } => out.push_str(pattern),
        TextContent::Nbt { path, .. } => out.push_str(path),
        TextContent::Object(_) => {}
    }
    for child in &text.children {
        push_plain(child, out);
    }
}

/// Show the low-item list on the action bar in red, bold, with the
/// warning mark. A refused action-bar line falls back to a red chat
/// line, but only when `chat_fallback` is set (a new crossing or a
/// list change), so a re-send cannot spam chat if the action bar
/// keeps refusing. Returns true when the action-bar line
/// was set, so the caller can read it back later to check for a
/// server overwrite.
fn show_line(host: &mut dyn ClientHost, active: &[engine::Warning], chat_fallback: bool) -> bool {
    if host
        .set_overlay_message(warning_line(active), false)
        .is_ok()
    {
        return true;
    }
    if chat_fallback {
        let _ = host.chat_line(tagged_line(active));
    }
    false
}

/// One ping of the double ping: the orb-pickup sound at half volume.
/// Two of these a few ticks apart are the mod's signature, distinct
/// from a single vanilla XP pickup.
fn ping(host: &mut dyn ClientHost) {
    let _ = host.play_local_sound(
        &SoundPlay::ui("minecraft:entity.experience_orb.pickup").with_volume(0.5),
        0,
    );
}

/// The tag for the chat fallback line: one stable tag, so repeated
/// sends update the same line in place.
const CHAT_TAG: &str = "durability-ping";

/// The protocol id of the server's action-bar packet, as
/// `client_packet` reports it (`set_action_bar_text` in the
/// protocol packet table, under the `minecraft` namespace).
const SET_ACTION_BAR_TEXT_PACKET: &str = "minecraft:set_action_bar_text";

/// Ticks between the two pings of a double ping.
const SECOND_PING_AFTER_TICKS: u64 = 4;

/// What the adapter remembers about the action-bar line it last
/// sent, the tagged chat fallback, and the ping schedule.
#[derive(Default)]
struct DisplayState {
    /// Ticks since the mod was (re)started.
    tick: u64,
    /// Plain text of the last action-bar line sent, and when.
    last_sent: Option<(String, u64)>,
    /// Plain text of the low-item list currently shown, so a change
    /// sends at once instead of waiting for a re-send.
    shown: Option<String>,
    /// Recent server overrides of the action-bar line, for the
    /// tagged-chat fallback threshold.
    overrides: engine::OverrideTracker,
    /// Plain text of the list the tagged chat fallback currently
    /// shows, if any.
    chat_fallback: Option<String>,
    /// Tick the second ping of a double ping is due, if any.
    second_ping_due: Option<u64>,
    /// Tick of the last double ping (crossing or reminder), so the
    /// next reminder is due one urgency interval after it. The
    /// interval is recomputed from current uses left every tick, so
    /// reminders speed up as the item wears down.
    last_ping_tick: Option<u64>,
}

static DISPLAY: LazyLock<Mutex<DisplayState>> =
    LazyLock::new(|| Mutex::new(DisplayState::default()));

/// Whether the low-item notice is currently up. The tick keeps it
/// in step with `DisplayState::shown`; the chat and packet hooks
/// read it without taking the display lock, so they can never
/// deadlock against a tick in progress.
static NOTICE_UP: AtomicBool = AtomicBool::new(false);

/// Set by the packet hook when a server action-bar packet arrives
/// while the notice is up; the next tick re-asserts our line and
/// clears it. The packet itself cannot be cancelled, so the
/// server line may flash for a tick.
static PACKET_REASSERT: AtomicBool = AtomicBool::new(false);

/// Drop the tagged chat fallback line if one is shown.
fn remove_chat_fallback(host: &mut dyn ClientHost, display: &mut DisplayState) {
    if display.chat_fallback.take().is_some() {
        let _ = host.chat_remove_tagged(CHAT_TAG);
    }
}

/// Plain text of the action-bar line the client currently shows, if
/// any. None when the slot is empty or cannot be read.
fn shown_action_bar_plain(host: &dyn ClientHost) -> Option<String> {
    match host.client_session().client_titles() {
        Ok(Some(titles)) => titles.action_bar.as_ref().map(plain_text),
        _ => None,
    }
}

/// How the action-bar slot currently compares with our line, for
/// the re-send decision. Distinguishes an empty slot and a
/// different line from a slot that cannot be read at all.
fn action_bar_read_back(host: &dyn ClientHost, ours: &str) -> engine::ActionBarReadBack {
    match host.client_session().client_titles() {
        Ok(Some(titles)) => match &titles.action_bar {
            Some(shown) if plain_text(shown) == ours => engine::ActionBarReadBack::Ours,
            Some(_) => engine::ActionBarReadBack::Other,
            None => engine::ActionBarReadBack::Empty,
        },
        _ => engine::ActionBarReadBack::Unreadable,
    }
}

/// Clear our action-bar line at once by sending an empty line, but
/// only when the read-back shows our line is the one displayed: a
/// server line that replaced ours is left alone.
fn clear_overlay_if_ours(host: &mut dyn ClientHost, display: &DisplayState) {
    let Some((plain, _sent_tick)) = &display.last_sent else {
        return;
    };
    if shown_action_bar_plain(host).as_deref() == Some(plain.as_str()) {
        let _ = host.set_overlay_message(Text::literal(""), false);
    }
}

/// Forget everything shown and scheduled, clearing the action-bar
/// line (with the read-back guard) and the tagged chat line. Used
/// when the low list empties, the mod is turned off, and on login.
fn clear_display(host: &mut dyn ClientHost, display: &mut DisplayState) {
    NOTICE_UP.store(false, Ordering::Relaxed);
    PACKET_REASSERT.store(false, Ordering::Relaxed);
    clear_overlay_if_ours(host, display);
    remove_chat_fallback(host, display);
    display.last_sent = None;
    display.shown = None;
    display.overrides.clear();
    display.second_ping_due = None;
    display.last_ping_tick = None;
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // The threshold is a percent on the page (1-50, default 10);
        // the engine keeps the fraction.
        let threshold = r.register_setting(SettingSpec::range(
            "threshold",
            "Warn at (% durability left)",
            1.0,
            50.0,
            1.0,
            10.0,
        ));
        let enable_sound =
            r.register_setting(SettingSpec::toggle("enable_sound", "Warning sound", true));
        if let (Ok(threshold), Ok(enable_sound)) = (threshold, enable_sound) {
            let mut keys = SETTING_KEYS.lock().unwrap_or_else(|e| e.into_inner());
            *keys = Some(SettingKeys {
                threshold,
                enable_sound,
            });
        }
        // Both settings share one section on the mod's page.
        for key in ["threshold", "enable_sound"] {
            let _ = r.categorize_setting(key, "Durability Ping");
        }
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPreEvent) {
        let mut display = DISPLAY.lock().unwrap_or_else(|e| e.into_inner());
        if !host.on(engine::ID) {
            // Off: forget the per-slot memory, so turning it back on
            // warns on sight for anything already below the threshold,
            // and clear the notice at once.
            engine::reset();
            clear_display(host, &mut display);
            display.tick = 0;
            return;
        }
        load(host);
        let snap = snapshot(host);
        let out = engine::tick(snap);
        display.tick += 1;
        let now = display.tick;
        if out.active.is_empty() {
            // Nothing low is held or worn any more: the notice goes
            // at once, action-bar line cleared (read-back guarded),
            // tagged chat line removed, reminders stopped.
            if display.shown.is_some() || display.chat_fallback.is_some() {
                clear_display(host, &mut display);
            } else {
                NOTICE_UP.store(false, Ordering::Relaxed);
                PACKET_REASSERT.store(false, Ordering::Relaxed);
                display.overrides.clear();
                display.second_ping_due = None;
                display.last_ping_tick = None;
            }
            return;
        }
        NOTICE_UP.store(true, Ordering::Relaxed);
        // The notice names every low item, in slot order. Its plain
        // text is the signature: any change sends on this tick.
        let plain = plain_text(&warning_line(&out.active));
        let list_changed = display.shown.as_deref() != Some(plain.as_str());
        let new_crossing = !out.warnings.is_empty();
        // An action-bar packet flagged by the packet hook since the
        // last tick. Consumed here either way: a crossing or list
        // change send below already re-asserts our line.
        let packet_flagged = PACKET_REASSERT.swap(false, Ordering::Relaxed);
        if new_crossing || list_changed {
            // Show at once on a crossing or a list change.
            if show_line(host, &out.active, true) {
                display.last_sent = Some((plain.clone(), now));
            }
            display.shown = Some(plain.clone());
        } else {
            // No blind re-send: that made the warning blink against
            // a server's own line. Read the slot back and re-send
            // only when our line is gone or replaced, when a packet
            // was flagged, or once before the 60-tick fade.
            let (elapsed, read_back) = match &display.last_sent {
                Some((sent_plain, sent_tick)) => (
                    now.saturating_sub(*sent_tick),
                    action_bar_read_back(host, sent_plain),
                ),
                // The last send was refused: retry, with no elapsed
                // time to call it an override.
                None => (u64::MAX, engine::ActionBarReadBack::Empty),
            };
            if engine::is_override(elapsed, read_back, packet_flagged)
                && display.overrides.record(now)
                && display.chat_fallback.as_deref() != Some(plain.as_str())
                && host
                    .chat_line_tagged(CHAT_TAG, tagged_line(&out.active))
                    .is_ok()
            {
                // Overrides keep happening despite the re-assert:
                // the server is spamming the action bar, so also
                // show the list as one tagged chat line. A single
                // override fixed within a tick stays action-bar
                // only.
                display.chat_fallback = Some(plain.clone());
            }
            if engine::action_bar_needs_resend(elapsed, read_back, packet_flagged)
                && show_line(host, &out.active, false)
            {
                display.last_sent = Some((plain.clone(), now));
            }
            display.shown = Some(plain.clone());
        }
        // If the tagged chat fallback is already up, keep it naming
        // the current list, updating the one line in place.
        if list_changed
            && display.chat_fallback.is_some()
            && display.chat_fallback.as_deref() != Some(plain.as_str())
            && host
                .chat_line_tagged(CHAT_TAG, tagged_line(&out.active))
                .is_ok()
        {
            display.chat_fallback = Some(plain.clone());
        }
        // Sound: a double ping on a new crossing, then reminder
        // double pings while the notice stays up. The interval keys
        // off the most urgent item's uses left and is recomputed
        // every tick, so reminders speed up as it wears down. A
        // crossing restarts the reminder timer.
        let most_urgent_uses = out.active.iter().map(|w| w.uses_left).min().unwrap_or(0);
        if new_crossing {
            if out.play_sound {
                ping(host);
                display.second_ping_due = Some(now + SECOND_PING_AFTER_TICKS);
            }
            display.last_ping_tick = Some(now);
        } else {
            match display.last_ping_tick {
                None => {
                    // The notice is up without a crossing this run
                    // (for example sound was toggled, or state was
                    // reset): start the reminder timer from here
                    // rather than pinging out of nowhere.
                    display.last_ping_tick = Some(now);
                }
                Some(last) => {
                    let interval = engine::reminder_interval_ticks(most_urgent_uses);
                    if now.saturating_sub(last) >= interval {
                        if out.sound_enabled {
                            ping(host);
                            display.second_ping_due = Some(now + SECOND_PING_AFTER_TICKS);
                        }
                        display.last_ping_tick = Some(now);
                    }
                }
            }
        }
        // The second ping of a double ping, a few ticks after the
        // first. Cancelled with the notice if the list empties or
        // the mod turns off before it is due.
        if let Some(due) = display.second_ping_due {
            if now >= due {
                if out.sound_enabled {
                    ping(host);
                }
                display.second_ping_due = None;
            }
        }
    }

    fn client_chat_received(
        &self,
        host: &mut dyn ClientHost,
        event: &mut ClientChatReceivedEvent<'_>,
    ) -> Flow {
        // While the notice is up, keep server action-bar lines off
        // the slot: cancel only system messages with the overlay
        // flag, which is how a server action-bar line arrives on
        // this path. Normal chat, player messages, and everything
        // while the notice is not up pass through untouched.
        if event.system && event.overlay && NOTICE_UP.load(Ordering::Relaxed) && host.on(engine::ID)
        {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn client_packet(&self, host: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        // The dedicated action-bar packet cannot be cancelled (this
        // hook is read-only), so flag it and let the next tick
        // re-assert our line at once. The server line may flash for
        // a tick.
        if NOTICE_UP.load(Ordering::Relaxed)
            && event.packet.id.as_str() == SET_ACTION_BAR_TEXT_PACKET
            && host.on(engine::ID)
        {
            PACKET_REASSERT.store(true, Ordering::Relaxed);
        }
    }

    fn setting_changed(&self, _host: &dyn Host, _event: &mut SettingChangedEvent<'_>) {
        // No refresh here: load() re-reads the settings on every tick,
        // so the new value is picked up at once.
    }

    fn client_player_logging_in(
        &self,
        host: &mut dyn ClientHost,
        _event: &mut ClientPlayerLoggingInEvent,
    ) {
        if host.on(engine::ID) {
            load(host);
        }
        engine::reset();
        let mut display = DISPLAY.lock().unwrap_or_else(|e| e.into_inner());
        clear_display(host, &mut display);
        display.tick = 0;
    }
}
