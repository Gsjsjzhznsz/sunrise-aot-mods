//! Preventer 0.1.0-alpha.1, per Sunrise build 94256510.
//!
//! Client, dal blocco sotto il mirino (toggle in config, messaggio in chat quando un click viene rifiutato):
//! vetro, ametista budding e immatura, spawner, tappeti, germogli, steli, colture non mature, torta,
//! trapped chest, note block, cartelli, chiseled bookshelf, uovo di drago, bacche dolci e luminose.
//! Entrambi i lati: trasformazioni con strumenti (`block_tool_modification`: scortecciare tronchi, raschiare
//! e de-cerare il rame, zappare la terra, spianare i sentieri) e interazione con gli item frame (`entity_interact`).
//! Client, dall'entità sotto il mirino: attacchi a villager, venditori ambulanti, golem ed end crystal.
//! Tasto override: tienilo premuto per disattivare le regole dei blocchi del client (letto dal vivo con `is_down`).
//! `/preventer debug`: stampa lo stato della mod in chat.
//! Le regole degli strumenti e degli item frame girano ancora su entrambi i lati e non vedono il tasto override.

use std::sync::atomic::{AtomicU32, Ordering};

use mod_api::{
    self, BlockToolModificationEvent, ClientHost, Command, CommandEvent, CrosshairTarget,
    EntityInteractEvent, Flow, Host, HostSide, Hooks, InteractionKey, InteractionKeyMappingTriggeredEvent,
    InteractionResult, KeyRegistration, Registrar, RegistrationContext,
    RegisterClientCommandsEvent, SettingSpec, SettingValue, Text, ToolAbility,
};

/// L'id della mod in `sunrise-mod.toml`.
const MOD_ID: &str = "sunrise_preventer";
/// Nome del tasto override, come registrato in `register`.
const OVERRIDE_KEY: &str = "override";
/// Impostazione `override_all`: true = il tasto salta OGNI regola, false = solo le regole di rottura dei blocchi.
const OVERRIDE_ALL: &str = "override_all";
/// Impostazione `enable`: interruttore generale, false = le regole del client non fanno nulla.
const ENABLE: &str = "enable";
/// Chiave di traduzione dell'etichetta di `enable` (la riga va aggiunta a en_us).
const ENABLE_LABEL: &str = "sunrise_preventer.setting.enable";
/// Chiave di traduzione dell'etichetta di `override_all` (la riga va aggiunta a en_us).
const OVERRIDE_ALL_LABEL: &str = "sunrise_preventer.setting.override_all";
/// Client ticks seen by the block rules, and the tick of the last refusal message (so messages do not spam).
static CLIENT_TICKS: AtomicU32 = AtomicU32::new(0);
static LAST_MESSAGE_TICK: AtomicU32 = AtomicU32::new(0);
/// Quante volte è girato l'hook degli strumenti, per `/preventer debug`.
static TOOL_CALLS: AtomicU32 = AtomicU32::new(0);

/// Regole che girano sul server (e regole strumenti / item frame, che girano su entrambi i lati).
/// Preventer ha ogni regola spenta di default; qui sono accese per poterle provare.
#[derive(Clone, Copy)]
pub struct Settings {
    pub prevent_villager_punching: bool,
    pub prevent_end_crystal_hitting: bool,
    pub prevent_golem_attacking: bool,
    pub prevent_item_frame_interacting: bool,
    pub prevent_log_stripping: bool,
    pub prevent_farmland_creation: bool,
    pub prevent_path_creation: bool,
    pub prevent_copper_oxidation_scraping: bool,
    pub prevent_copper_de_waxing: bool,
}

const SETTINGS: Settings = Settings {
    prevent_villager_punching: true,
    prevent_end_crystal_hitting: true,
    prevent_golem_attacking: true,
    prevent_item_frame_interacting: true,
    prevent_log_stripping: true,
    prevent_farmland_creation: true,
    prevent_path_creation: true,
    prevent_copper_oxidation_scraping: true,
    prevent_copper_de_waxing: true,
};

/// The client's block rules, as config toggles (`Options > Mods`). The key is what `setting_bool` reads.
const BLOCK_RULES: &[(&str, &str)] = &[
    ("budding_amethyst_breaking", "Prevent budding amethyst breaking"),
    ("immature_amethyst_breaking", "Prevent immature amethyst breaking"),
    ("glass_breaking", "Prevent glass breaking"),
    ("spawner_breaking", "Prevent spawner breaking"),
    ("carpet_breaking", "Prevent carpet breaking"),
    ("sapling_breaking", "Prevent sapling breaking"),
    ("stem_breaking", "Prevent stem breaking"),
    ("non_mature_crop_harvesting", "Prevent unripe crop harvesting"),
    ("cake_eating", "Prevent cake eating"),
    ("trapped_chest_opening", "Prevent trapped chest opening"),
    ("note_block_editing", "Prevent note block editing"),
    ("sign_editing", "Prevent sign editing"),
    ("chiseled_bookshelf_interacting", "Prevent chiseled bookshelf interacting"),
    ("dragon_egg_teleport", "Prevent dragon egg teleporting"),
    ("sweet_berry_harvesting", "Prevent sweet berry harvesting"),
    ("glow_berry_harvesting", "Prevent glow berry harvesting"),
];

/// La specifica di `override_all`: serve sia alla registrazione sia al comando, che ne ricava il testo salvato.
fn override_all_spec() -> SettingSpec {
    SettingSpec::toggle(OVERRIDE_ALL, OVERRIDE_ALL_LABEL, true)
}

/// La specifica di `enable`.
fn enable_spec() -> SettingSpec {
    SettingSpec::toggle(ENABLE, ENABLE_LABEL, true)
}

/// Valore attuale di `enable`; se non si legge vale true.
fn enable_on(host: &dyn ClientHost) -> bool {
    host.setting_bool(ENABLE).unwrap_or(true)
}

/// Scrive un'impostazione on/off dal comando: `word` è `true` o `false`, il testo salvato lo dà
/// `SettingSpec::store`. Conferma in chat con il valore riletto.
fn set_toggle_setting(host: &mut dyn ClientHost, key: &str, spec: SettingSpec, word: Option<&str>) {
    let value = match word {
        Some("true") => Some(true),
        Some("false") => Some(false),
        _ => None,
    };
    match value.and_then(|on| spec.store(SettingValue::Toggle(on))) {
        Some(text) => {
            host.set_setting(MOD_ID, key, &text);
            let now = host.setting_bool(key).unwrap_or(true);
            let _ = host.chat_line(Text::literal(&format!("{key} is now {now}")));
        }
        None => {
            let _ = host.chat_line(Text::literal(&format!("usage: /preventer {key} <true|false>")));
        }
    }
}

/// Valore attuale di `override_all`; se non si legge vale true.
fn override_all_on(host: &dyn ClientHost) -> bool {
    host.setting_bool(OVERRIDE_ALL).unwrap_or(true)
}

#[derive(Default)]
struct Preventer;

#[mod_api::sunrise_mod]
impl Hooks for Preventer {
    /// Once, at startup: the override key and the config toggles of the client's block rules.
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        r.register_key_mapping(KeyRegistration::new(OVERRIDE_KEY, "key.keyboard.r"));
        for (key, label) in BLOCK_RULES {
            let _ = r.register_setting(SettingSpec::toggle(*key, *label, true));
        }
        let _ = r.register_setting(enable_spec());
        let _ = r.register_setting(override_all_spec());
    }

    /// Client command: `/preventer debug` prints the mod's state in chat, for anyone reporting a bug.
    fn register_client_commands(&self, _host: &mut dyn ClientHost, event: &mut RegisterClientCommandsEvent<'_>) {
        event.commands.push(Command::new("preventer debug"));
        event.commands.push(Command::new("preventer enable <value:boolean>"));
        event.commands.push(Command::new("preventer override_all <value:boolean>"));
    }

    fn command(&self, host: &mut dyn ClientHost, event: &mut CommandEvent<'_>) -> Flow {
        let mut words = event.command.split_whitespace();
        if words.next() != Some("preventer") {
            return Flow::Continue;
        }
        match words.next() {
            Some("debug") => {
                for line in debug_lines(host) {
                    let _ = host.chat_line(Text::literal(&line));
                }
            }
            Some("enable") => set_toggle_setting(host, ENABLE, enable_spec(), words.next()),
            Some("override_all") => set_toggle_setting(host, OVERRIDE_ALL, override_all_spec(), words.next()),
            _ => {
                let _ = host.chat_line(Text::literal(
                    "usage: /preventer debug | enable <true|false> | override_all <true|false>",
                ));
            }
        }
        // Marks the command as ours, so no other listener runs it again.
        event.cancelled = true;
        Flow::Cancel
    }

    /// Scatta a ogni tick in cui un tasto (attacco o uso) sta per agire sul bersaglio del mirino (client).
    /// Annullare qui ferma il click prima che il gioco lo esegua: un uso annullato non manda nessun pacchetto.
    /// Ordine: prima `enable`, poi il tasto override. Con il tasto premuto le regole dei blocchi si saltano
    /// sempre; le regole delle entità si saltano solo se anche `override_all` è true.
    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn ClientHost,
        event: &mut InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        CLIENT_TICKS.fetch_add(1, Ordering::Relaxed);
        if !enable_on(host) {
            return Flow::Continue;
        }
        let key_down = host.is_down(MOD_ID, OVERRIDE_KEY);
        let Some(target) = host.crosshair_target() else {
            return Flow::Continue;
        };

        let blocked = match target {
            CrosshairTarget::Block { state, .. } => {
                if key_down {
                    false
                } else {
                    match host.block_state_string(state) {
                        Some(state_text) => {
                            let block = block_name(&state_text).to_owned();
                            let on = |key: &str| host.setting_bool(key).unwrap_or(true);
                            match event.key {
                                InteractionKey::Attack => attack_blocked(&on, &block, &state_text),
                                InteractionKey::Use => use_blocked(&on, &block, &state_text),
                                _ => false,
                            }
                        }
                        None => false,
                    }
                }
            }
            CrosshairTarget::Entity { entity, .. } => {
                matches!(event.key, InteractionKey::Attack)
                    && !(key_down && override_all_on(host))
                    && entity
                        .kind(&*host)
                        .map(|key| key.id(&*host))
                        .is_some_and(|id| entity_attack_blocked(&SETTINGS, &id))
            }
            _ => false,
        };
        if blocked {
            notify_refused(host);
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// Right click on an entity, on either side. The event carries the entity type, so item frames
    /// can be refused here, before the game puts or takes an item.
    fn entity_interact(&self, _host: HostSide<'_>, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
        if SETTINGS.prevent_item_frame_interacting && is_item_frame(event.kind) {
            Some(InteractionResult::Fail)
        } else {
            None
        }
    }

    /// A tool is about to transform a block (strip a log, scrape or de-wax copper, till farmland, flatten a
    /// path). Runs on both sides; the server refuses it on its own. The `simulated` previews get the same
    /// answer, and change nothing.
    fn block_tool_modification(&self, _host: &dyn Host, event: &mut BlockToolModificationEvent<'_>) -> Flow {
        TOOL_CALLS.fetch_add(1, Ordering::Relaxed);
        if tool_transform_blocked(&SETTINGS, &event.tool.ability) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
}

/// Il nome del tasto override come lo vede il giocatore: `key.keyboard.g` diventa `G`, `key.mouse.left` diventa
/// `Mouse Left`, con i modificatori davanti se ce ne sono (`Ctrl+Shift+G`). Non assegnato: `unbound`.
/// Se il tasto non si legge, una frase generica.
fn override_label(host: &dyn ClientHost) -> String {
    let Some((key, mods)) = host.mod_key(MOD_ID, OVERRIDE_KEY) else {
        return "the override key".to_owned();
    };
    // Tasti e pulsanti del mouse hanno nomi diversi; "unknown" è un tasto non assegnato.
    let name = if key == "key.keyboard.unknown" {
        return "unbound".to_owned();
    } else if let Some(button) = key.strip_prefix("key.mouse.") {
        match button {
            "left" => "Mouse Left".to_owned(),
            "right" => "Mouse Right".to_owned(),
            "middle" => "Mouse Middle".to_owned(),
            n => format!("Mouse {n}"),
        }
    } else {
        key.strip_prefix("key.keyboard.").unwrap_or(&key).replace('_', " ").to_uppercase()
    };
    let mut label = String::new();
    if mods.control() {
        label.push_str("Ctrl+");
    }
    if mods.shift() {
        label.push_str("Shift+");
    }
    if mods.alt() {
        label.push_str("Alt+");
    }
    if mods.super_key() {
        label.push_str("Super+");
    }
    label.push_str(&name);
    label
}

/// Tells the player, in chat, that a click was refused. At most one message every 40 client ticks, so a held
/// button does not flood the chat.
fn notify_refused(host: &mut dyn ClientHost) {
    let now = CLIENT_TICKS.load(Ordering::Relaxed);
    let last = LAST_MESSAGE_TICK.load(Ordering::Relaxed);
    if now.wrapping_sub(last) > 40 {
        LAST_MESSAGE_TICK.store(now, Ordering::Relaxed);
        let line = format!("Preventer blocked that action (hold {} to override).", override_label(host));
        let _ = host.chat_line(Text::literal(&line));
    }
}

/// What `/preventer debug` prints, one chat line each.
fn debug_lines(host: &dyn ClientHost) -> Vec<String> {
    vec![
        "Preventer debug".to_owned(),
        format!("override key held: {}", host.is_down(MOD_ID, OVERRIDE_KEY)),
        format!("override key: {}", override_label(host)),
        format!("enable: {}", enable_on(host)),
        format!("override_all: {}", override_all_on(host)),
        format!("glass breaking config: {:?}", host.setting_bool("glass_breaking")),
        format!("block_tool_modification calls: {}", TOOL_CALLS.load(Ordering::Relaxed)),
    ]
}

/// `minecraft:wheat[age=3]` -> `minecraft:wheat`.
fn block_name(state: &str) -> &str {
    state.split('[').next().unwrap_or(state)
}

/// Rules for breaking (left click), read from the config toggles. `on` answers for a toggle key.
fn attack_blocked(on: &dyn Fn(&str) -> bool, block: &str, state: &str) -> bool {
    (on("budding_amethyst_breaking") && block == "minecraft:budding_amethyst")
        || (on("immature_amethyst_breaking") && is_immature_amethyst(block))
        || (on("glass_breaking") && is_glass(block))
        || (on("spawner_breaking") && block == "minecraft:spawner")
        || (on("carpet_breaking") && block.ends_with("_carpet"))
        || (on("sapling_breaking") && block.ends_with("_sapling"))
        || (on("stem_breaking") && is_stem(block))
        || (on("non_mature_crop_harvesting") && !is_mature_crop(block, state))
        || (on("dragon_egg_teleport") && block == "minecraft:dragon_egg")
}

/// Rules for using a block (right click), read from the config toggles.
fn use_blocked(on: &dyn Fn(&str) -> bool, block: &str, state: &str) -> bool {
    (on("cake_eating") && (block == "minecraft:cake" || block.ends_with("_candle_cake")))
        || (on("trapped_chest_opening") && block == "minecraft:trapped_chest")
        || (on("note_block_editing") && block == "minecraft:note_block")
        || (on("sign_editing") && block.ends_with("_sign"))
        || (on("chiseled_bookshelf_interacting") && block == "minecraft:chiseled_bookshelf")
        || (on("dragon_egg_teleport") && block == "minecraft:dragon_egg")
        || (on("sweet_berry_harvesting") && block == "minecraft:sweet_berry_bush")
        || (on("glow_berry_harvesting") && is_glow_berry_vine(block, state))
}

/// Tool transformations, by the ability the tool is about to use. Each ability only acts on the blocks it
/// names, so the ability alone says what is about to change.
fn tool_transform_blocked(s: &Settings, ability: &ToolAbility) -> bool {
    match ability {
        ToolAbility::AxeStrip => s.prevent_log_stripping,
        ToolAbility::AxeScrape => s.prevent_copper_oxidation_scraping,
        ToolAbility::AxeWaxOff => s.prevent_copper_de_waxing,
        ToolAbility::HoeTill => s.prevent_farmland_creation,
        ToolAbility::ShovelFlatten => s.prevent_path_creation,
        _ => false,
    }
}

/// Attacchi alle entità, per tipo.
fn entity_attack_blocked(s: &Settings, kind: &str) -> bool {
    match kind {
        "minecraft:villager" | "minecraft:wandering_trader" => s.prevent_villager_punching,
        "minecraft:end_crystal" => s.prevent_end_crystal_hitting,
        "minecraft:iron_golem" | "minecraft:snow_golem" => s.prevent_golem_attacking,
        _ => false,
    }
}

fn is_item_frame(kind: &str) -> bool {
    matches!(kind, "minecraft:item_frame" | "minecraft:glow_item_frame")
}

fn is_immature_amethyst(block: &str) -> bool {
    matches!(
        block,
        "minecraft:small_amethyst_bud" | "minecraft:medium_amethyst_bud" | "minecraft:large_amethyst_bud"
    )
}

fn is_glass(block: &str) -> bool {
    matches!(block, "minecraft:glass" | "minecraft:glass_pane")
        || block.ends_with("_stained_glass")
        || block.ends_with("_stained_glass_pane")
}

/// Pumpkin and melon stems, attached or not.
fn is_stem(block: &str) -> bool {
    matches!(
        block,
        "minecraft:pumpkin_stem" | "minecraft:melon_stem" | "minecraft:attached_pumpkin_stem" | "minecraft:attached_melon_stem"
    )
}

/// Cave vines that still hold glow berries (`berries=true` in the state).
fn is_glow_berry_vine(block: &str, state: &str) -> bool {
    matches!(block, "minecraft:cave_vines" | "minecraft:cave_vines_plant") && state.contains("berries=true")
}

/// Vanilla `CropBlock.isMaxAge` and the nether wart and cocoa thresholds of Preventer.
/// Blocks that are not in the list count as mature.
fn is_mature_crop(block: &str, state: &str) -> bool {
    let max_age = match block {
        "minecraft:wheat" | "minecraft:carrots" | "minecraft:potatoes" => 7,
        "minecraft:beetroots" | "minecraft:nether_wart" => 3,
        "minecraft:cocoa" => 2,
        _ => return true,
    };
    age(state).is_none_or(|age| age >= max_age)
}

/// The `age=N` property of a block state string.
fn age(state: &str) -> Option<u32> {
    state
        .split(['[', ',', ']'])
        .find_map(|part| part.strip_prefix("age=")?.parse::<u32>().ok())
}
