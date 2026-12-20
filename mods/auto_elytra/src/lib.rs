//! Auto Elytra for Sunrise. Port of https://github.com/Anti-Vision/auto_elytra
//! Copyright (c) 2026 Anti-Vision, MIT License (see LICENSE).
mod compat;

use std::sync::Mutex;

use mod_api::{
    self, ClientHost, 
    Component, EffectKey, HostSide, Hooks,
    ItemStack, KeyRegistration, MenuClick, MouseButton, PlayerRef, PlayerTickPreEvent,
    RegistrationContext, Registrar, Tag, Text,
};

/// Ticks allowed between the two jumps.
const DOUBLE_JUMP_TICKS: u32 = 7;
/// `Inventory` number of the chest slot, and its slot in the inventory menu.
const CHEST_INVENTORY: u32 = 38;
const CHEST_MENU: usize = 6;

struct State {
    enabled: bool,
    grounded_before: bool,
    jump_was_down: bool,
    window: u32,
    levitation: Option<EffectKey>,
}

struct Mod(Mutex<State>);

impl Default for Mod {
    fn default() -> Self {
        Self(Mutex::new(State {
            enabled: true,
            grounded_before: true,
            jump_was_down: false,
            window: 0,
            levitation: None,
        }))
    }
}

/// A patch component kept as raw NBT.
struct Raw(&'static str);

impl Component for Raw {
    type Value = Tag;
    fn id(&self) -> &str {
        self.0
    }
    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }
    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

fn level(enchantments: &Option<Tag>, id: &str) -> i64 {
    let Some(tag) = enchantments else { return 0 };
    match tag.get("levels").unwrap_or(tag).get(id) {
        Some(Tag::Int(level)) => i64::from(*level),
        _ => 0,
    }
}

/// Base protection of a vanilla chestplate (armor and toughness), None for any other item.
fn chestplate_armor(item: &str) -> Option<i64> {
    Some(match item.strip_prefix("minecraft:")? {
        "netherite_chestplate" => 11,
        "diamond_chestplate" => 10,
        "iron_chestplate" => 6,
        "chainmail_chestplate" | "golden_chestplate" => 5,
        "copper_chestplate" => 4,
        "leather_chestplate" => 3,
        _ => return None,
    })
}

struct Stack {
    item: String,
    enchantments: Option<Tag>,
    named: bool,
    damage: u32,
}

impl Stack {
    fn elytra_score(&self) -> Option<i64> {
        // An elytra at 431 damage no longer glides.
        (self.item == "minecraft:elytra" && self.damage < 431).then(|| {
            level(&self.enchantments, "minecraft:mending") * 3
                + level(&self.enchantments, "minecraft:unbreaking")
                + 1
        })
    }

    fn chestplate_score(&self) -> Option<i64> {
        if level(&self.enchantments, "minecraft:binding_curse") > 0 {
            return None;
        }
        let armor = chestplate_armor(&self.item)?;
        Some(
            (armor + 1) * 1000
                + level(&self.enchantments, "minecraft:protection") * 2000
                + level(&self.enchantments, "minecraft:mending") * 500
                + i64::from(self.named) * 250
                + level(&self.enchantments, "minecraft:unbreaking") * 80,
        )
    }
}

fn read_inventory(host: &dyn ClientHost, player: PlayerRef) -> Vec<(u32, Stack)> {
    let mut stacks: Vec<(u32, ItemStack)> = compat::inventory(host, player);
    // Main inventory, chest and offhand.
    stacks.retain(|(slot, _)| *slot < 36 || *slot == CHEST_INVENTORY || *slot == 40);
    stacks
        .into_iter()
        .map(|(slot, stack)| {
            let read = Stack {
                item: compat::item_id(host, stack.item()),
                enchantments: stack.get(&Raw("minecraft:enchantments")),
                named: stack.get(&Raw("minecraft:custom_name")).is_some(),
                damage: stack.damage(),
            };
            (slot, read)
        })
        .collect()
}

/// Puts the best stack `score` accepts on the chest. True when the clicks were sent.
fn wear(
    host: &mut dyn ClientHost,
    player: PlayerRef,
    stacks: &[(u32, Stack)],
    score: fn(&Stack) -> Option<i64>,
) -> bool {
    let best = stacks
        .iter()
        .filter(|(slot, _)| *slot != CHEST_INVENTORY)
        .filter_map(|(slot, stack)| Some((score(stack)?, *slot)))
        .max_by_key(|(score, _)| *score);
    let Some((_, slot)) = best else { return false };
    let menu_slot = match slot {
        40 => 45,
        0..=8 => slot as usize + 36,
        _ => slot as usize,
    };
    let Some(menu) = player.container_menu(host) else { return false };
    let click = |slot| MenuClick::Pickup {
        slot: Some(slot),
        button: MouseButton::Left,
    };
    menu.click(host, &[click(menu_slot), click(CHEST_MENU), click(menu_slot)])
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        r.register_key_mapping(
            KeyRegistration::new("toggle", "key.keyboard.unknown").label("autoelytra.keybind"),
        );
        self.0.lock().unwrap().levitation = Some(r.effect_key("minecraft:levitation"));
    }

    fn player_tick_pre(&self, host: HostSide, event: &mut PlayerTickPreEvent) {
        let HostSide::Client(host) = host else { return };
        let Some(player) = host.local_player() else { return };
        if player.uuid() != event.player.uuid() {
            return;
        }
        let mut state = self.0.lock().unwrap();

        while compat::toggle_clicked(host) {
            state.enabled = !state.enabled;
            let key = if state.enabled {
                "autoelytra.enabled"
            } else {
                "autoelytra.disabled"
            };
            let _ = host.chat_line(Text::translate(key, Vec::new()));
        }

        let jump_down = compat::jump_down(host);
        let pressed = jump_down && !state.jump_was_down;
        state.jump_was_down = jump_down;
        // With a screen open the inventory is left alone; a landing is handled once it closes.
        if !state.enabled || !host.playing() {
            state.window = 0;
            return;
        }

        let entity = player.entity();
        let grounded = entity.on_ground(host) == Some(true)
            || entity.is_in_water(host) == Some(true)
            || entity.is_in_lava(host) == Some(true);
        let landed = grounded && !state.grounded_before;
        state.grounded_before = grounded;

        let takeoff = pressed && state.window > 0 && !grounded;
        if pressed {
            state.window = if takeoff { 0 } else { DOUBLE_JUMP_TICKS };
        } else {
            state.window = state.window.saturating_sub(1);
        }
        if !landed && !takeoff {
            return;
        }

        let stacks = read_inventory(host, player);
        let wearing_elytra = stacks
            .iter()
            .any(|(slot, stack)| *slot == CHEST_INVENTORY && stack.item == "minecraft:elytra");

        if landed && wearing_elytra {
            wear(host, player, &stacks, Stack::chestplate_score);
        } else if takeoff && !wearing_elytra {
            let Some(living) = host.living(entity) else { return };
            let levitating = state
                .levitation
                .is_some_and(|effect| living.potion_affected(host, effect));
            // The elytra is on before this tick reads the jump press, so the game itself
            // starts the glide and tells the server, as with an elytra already worn.
            if living.is_gliding(host) != Some(true) && !levitating {
                wear(host, player, &stacks, Stack::elytra_score);
            }
        }
    }
}
