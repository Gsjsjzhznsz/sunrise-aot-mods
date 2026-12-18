//! Everything that reads the game or draws with it. When Sunrise's API changes, this file and `lib.rs` change with it.
use crate::app::{Effect, Food, Gear, ItemCharge, Keys, Snd, Supply, World, key_label, plain};
use crate::dark::{DOWN, Marks, UP, dark};
use crate::pack::Pack;
use crate::paint::Canvas;
use crate::spots::{At, server_id};
use mod_api::client::hud_layout::{Blend, PoseOp};
use mod_api::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::ControlFlow;

/// The vanilla controls the HUD reads as held.
const VANILLA_NAMES: [&str; 9] = ["key.forward", "key.back", "key.left", "key.right", "key.jump", "key.sneak", "key.sprint", "key.attack", "key.use"];
thread_local! {
    /// Resolved once at client setup: the game's movement, jump, sneak, sprint, attack and use controls.
    static VANILLA_REFS: RefCell<[Option<VanillaKeyMappingRef>; VANILLA_NAMES.len()]> = RefCell::new([None; VANILLA_NAMES.len()]);
    /// The block tag `minecraft:prevent_mob_spawning_inside`, looked up once.
    static INSIDE_TAG: Cell<Option<TagKey<BlockKey>>> = const { Cell::new(None) };
}
/// Resolves the vanilla controls the HUD reads, once at client setup.
pub fn bind_vanilla(host: &dyn ClientSetupContext) {
    VANILLA_REFS.with(|refs| {
        let mut refs = refs.borrow_mut();
        for (slot, name) in refs.iter_mut().zip(VANILLA_NAMES) {
            *slot = host.vanilla_key_mapping(name).ok();
        }
    });
}
/// Whether the player holds vanilla control `name` (a mapping name such as `key.forward`).
pub fn held(host: &dyn ClientHost, name: &str) -> bool {
    let Some(i) = VANILLA_NAMES.iter().position(|n| *n == name) else { return false };
    let mut map = VANILLA_REFS.with(|refs| refs.borrow()[i]);
    if map.is_none() {
        map = host.vanilla_key_mapping(name).ok();
        VANILLA_REFS.with(|refs| refs.borrow_mut()[i] = map);
    }
    let Some(map) = map else { return false };
    match map.is_down(host) {
        Ok(v) => v,
        Err(_) => {
            let fresh = host.vanilla_key_mapping(name).ok();
            VANILLA_REFS.with(|refs| refs.borrow_mut()[i] = fresh);
            fresh.is_some_and(|f| f.is_down(host).unwrap_or(false))
        }
    }
}

const SLOTS: [EquipmentSlot; 6] = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet, EquipmentSlot::MainHand, EquipmentSlot::OffHand];

/// A kind of item, for lists that count them.
pub struct Item {
    /// One of them, to draw.
    pub stack: ItemStack,
    id: String,
    name: String,
    /// Two of these can differ in more than wear, like potions.
    varied: bool,
}
/// Which of the slower reads somebody looks at.
#[derive(Clone, Copy, Default)]
pub struct Want {
    pub effects: bool,
    pub supplies: bool,
    pub picks: bool,
}
/// What a block means for monsters.
#[derive(Clone, Copy, Default)]
struct Ground {
    floor: bool,
    open: bool,
}
#[derive(Default)]
pub struct Reader {
    pub world: World,
    pub stacks: Vec<ItemStack>,
    /// Every kind of item seen in this world; what is drawn refers to them by number.
    pub items: Vec<Item>,
    /// What was just picked up: which item, its name, how many.
    pub gained: Vec<(usize, String, u32)>,
    pack: Pack,
    ground: HashMap<BlockState, Ground>,
    names: HashMap<String, String>,
    /// Click times on the game's clock in the last second: left and right.
    clicks: [Vec<u64>; 2],
    /// Where the player was last tick, for pace.
    last_pos: Option<[f64; 3]>,
    pace: f32,
    /// Ticks since the last swing, and the main hand's attacks per second.
    attack_ticks: f32,
    attack_speed: f64,
    attack_down: bool,
}
impl Reader {
    /// Cheap reads, every frame. `partial` is the tick's fraction, for the attack bar.
    pub fn frame(&mut self, host: &dyn ClientHost, partial: f32) -> bool {
        let Some(player) = host.local_player() else { return false };
        let me = player.entity();
        if let Some(at) = me.position(host) {
            self.world.pos = at.map(|v| v.floor() as i32);
        }
        if let Some([yaw, _]) = me.rotation(host) {
            self.world.yaw = yaw;
        }
        if let Some(eye) = me.eye_position(host) {
            self.world.eye = eye;
        }
        if let Some(stats) = host.client_session().client_frame_stats() {
            self.world.fps = stats.fps.round() as u32;
        }
        let down = |name: &str| held(host, name);
        let keys = Keys {
            forward: down("key.forward"), back: down("key.back"), left: down("key.left"), right: down("key.right"),
            jump: down("key.jump"), sneak: down("key.sneak"), sprint: down("key.sprint"),
            mouse: [down("key.attack"), down("key.use")],
        };
        if keys.mouse[0] && !self.world.keys.mouse[0] {
            self.attack_ticks = 0.;
        }
        self.world.keys = keys;
        let now = host.millis();
        for c in &mut self.clicks {
            c.retain(|t| now.saturating_sub(*t) < 1000);
        }
        let count = |c: &Vec<u64>| c.len().min(u16::MAX as usize) as u16;
        self.world.cps = [count(&self.clicks[0]), count(&self.clicks[1])];
        let delay = (20. / self.attack_speed.max(0.05)).max(1.) as f32;
        self.world.attack = ((self.attack_ticks + partial) / delay).clamp(0., 1.);
        self.world.item_use = host.local_item_use().map(|u| {
            // Open-ended uses (bow, shield, trident: 72000 ticks) fill over a second, as a bow draws.
            let duration = u.ticks_used.saturating_add(u.ticks_remaining);
            let total = if duration > 1200 { 20 } else { duration.max(1) };
            ItemCharge { used: u.ticks_used, total }
        });
        true
    }
    /// A left click while playing swings: the attack bar starts again.
    pub fn swing(&mut self) {
        self.attack_ticks = 0.;
    }
    /// A click while playing, at the game's clock `now`, for clicks per second.
    pub fn click(&mut self, button: i32, now: u64) {
        let Some(v) = self.clicks.get_mut(button as usize) else { return };
        v.push(now);
        if v.len() > 128 {
            v.remove(0);
        }
    }
    /// The rest, every tick.
    pub fn tick(&mut self, host: &dyn ClientHost, want: Want) {
        let Some(player) = host.local_player() else { return };
        let me = player.entity();
        let session = host.client_session();
        self.world.own = session.client_server().is_some_and(|s| s.integrated_local);
        self.world.ping = session.client_latency().filter(|_| !self.world.own);
        if self.world.dimension != host.dimension() {
            self.world.dimension = host.dimension().to_owned();
            self.pack.hush(40);
            (self.last_pos, self.pace, self.attack_ticks) = (None, 0., 0.);
        }
        // How fast the player is going along the ground.
        let at = me.position(host);
        if let Some(at) = at {
            if let Some(last) = self.last_pos {
                let d = (at[0] - last[0]).hypot(at[2] - last[2]);
                if d < 8. {
                    let now = (d / 0.05) as f32;
                    self.pace += (now - self.pace) * 0.35;
                } else {
                    self.pace = 0.;
                }
            } else {
                self.pace = 0.;
            }
            self.last_pos = Some(at);
        }
        self.world.pace = self.pace;
        // Light where the player stands, and the attack charge.
        self.world.light = at.and_then(|at| {
            let feet = at.map(|v| v.floor() as i32);
            let level = host.level(host.dimension())?;
            Some([level.brightness(host, LightLayer::Block, feet)?, level.brightness(host, LightLayer::Sky, feet)?])
        });
        self.attack_speed = host.living(me).and_then(|l| l.attribute_value(host, "minecraft:attack_speed")).unwrap_or(4.);
        let attack_down = held(host, "key.attack");
        if attack_down && !self.attack_down {
            self.attack_ticks = 0.;
        } else {
            self.attack_ticks = (self.attack_ticks + 1.).min(40.);
        }
        self.attack_down = attack_down;
        if let Some(level) = host.level(host.dimension()) {
            self.world.time = level.day_time(host).unwrap_or(self.world.time);
            self.world.biome = level.client_biome(host, self.world.pos).map(|id| self.name(host, "biome", &id));
        }
        self.world.death = player.last_death_location(host).map(|at| {
            let pos = at.pos();
            At { pos: [pos.x, pos.y, pos.z], dimension: at.dimension().to_string() }
        });
        self.world.food = self.food(host, player);
        self.world.dead = host.living(me).and_then(|me| me.health(host)).is_some_and(|h| h <= 0.);
        if self.world.dead {
            self.pack.hush(40);
        }
        if want.supplies || want.picks {
            self.inventory(host, player, want);
        }
        let Some(me) = host.living(me) else { return };
        self.stacks.clear();
        self.world.gear.clear();
        for stack in SLOTS.into_iter().filter_map(|s| me.with_equipment(host, s, |v| v.project())).flatten() {
            if let Some(max) = host.max_damage(stack.item()).filter(|m| *m > 0) {
                self.world.gear.push(Gear { left: max.saturating_sub(stack.damage()), max });
                self.stacks.push(stack);
            }
        }
        let mut active = Vec::new();
        let _ = me.visit_effects(host, &mut |e| {
            active.push(e);
            ControlFlow::Continue(())
        });
        let (mut good, mut bad) = (false, false);
        self.world.effects = active
            .into_iter()
            .filter(|e| e.show_icon)
            .map(|e| {
                let id = e.id.id(host).map(str::to_owned);
                let first_row = e.id.category(host) == Some(EffectCategory::Beneficial);
                (good, bad) = (good || first_row, bad || !first_row);
                let level = if e.amplifier > 0 { host.translate(&format!("potion.potency.{}", e.amplifier)).unwrap_or_else(|| (e.amplifier + 1).to_string()) } else { String::new() };
                let name = self.name(host, "effect", id.as_deref().unwrap_or(""));
                Effect { name: format!("{name} {level}").trim_end().to_owned(), icon: id.as_deref().and_then(|id| id.strip_prefix("minecraft:").map(|n| format!("mob_effect/{n}"))), ticks: e.duration }
            })
            .collect();
        // The game draws good effects in a first row of icons and the others in a second.
        self.world.icons = if want.effects { 0. } else if bad { 52. } else if good { 26. } else { 0. };
    }
    /// The number of an item's kind.
    fn kind(&mut self, host: &dyn ClientHost, stack: &ItemStack) -> usize {
        if let Some(n) = self.items.iter().position(|i| i.stack.same_item(stack) && (!i.varied || i.stack.same_components(stack))) {
            return n;
        }
        let id = stack.item().id(host).unwrap_or("").to_owned();
        let varied = id.ends_with("potion") || id.ends_with("tipped_arrow") || id.ends_with("enchanted_book");
        let mut one = if varied { stack.clone() } else { ItemStack::of(stack.item()) };
        let _ = one.set_count(1);
        let name = host.hover_name(&one).ok().map(|t| host.text_string(&t)).filter(|n| !n.is_empty()).unwrap_or_else(|| plain(&id));
        self.items.push(Item { stack: one, id, name, varied });
        self.items.len() - 1
    }
    /// Counts what the player carries, for the supplies and the pickups.
    fn inventory(&mut self, host: &dyn ClientHost, player: PlayerRef, want: Want) {
        const HOTBAR_AND_BAG: u32 = 36;
        const CHEST: u32 = 38;
        let hand = player.selected_slot(host).map(|s| s as u32);
        let mut counts: HashMap<usize, u32> = HashMap::new();
        let (mut free, mut held, mut gliding) = (HOTBAR_AND_BAG, None, false);
        let seen = player.with_inventory(host, |inv| {
            for (slot, view) in inv.iter() {
                let Some(stack) = view.project() else { continue };
                let kind = self.kind(host, &stack);
                *counts.entry(kind).or_default() += stack.count();
                free -= u32::from(slot < HOTBAR_AND_BAG);
                if Some(slot) == hand && host.max_stack_size(stack.item()).is_some_and(|m| m > 1) {
                    held = Some(kind);
                }
                gliding |= slot == CHEST && self.items[kind].id == "minecraft:elytra";
            }
        });
        if seen.is_none() {
            return;
        }
        if want.supplies {
            self.world.free = free;
            self.world.supplies = self.supplies(host, &counts, held, gliding);
        }
        // Creative takes what it likes out of nowhere.
        let creative = !matches!(player.game_mode(host), Some(GameMode::Survival | GameMode::Adventure));
        let more = self.pack.see(counts, creative || !host.playing());
        if want.picks {
            self.gained.extend(more.into_iter().map(|(k, n)| (k, self.items[k].name.clone(), n)));
        }
    }
    /// What is in hand, and what the player relies on right now: arrows only with a bow, rockets only with wings.
    fn supplies(&mut self, host: &dyn ClientHost, counts: &HashMap<usize, u32>, held: Option<usize>, gliding: bool) -> Vec<Supply> {
        let count = |this: &Self, ids: &[&str]| -> u32 { counts.iter().filter(|(k, _)| ids.contains(&this.items[**k].id.as_str())).map(|(_, n)| n).sum() };
        let mut out: Vec<Supply> = held.map(|k| Supply { item: k, count: counts[&k] }).into_iter().collect();
        let bow = count(self, &["minecraft:bow", "minecraft:crossbow"]) > 0;
        for (ids, always) in [
            (&["minecraft:arrow", "minecraft:spectral_arrow", "minecraft:tipped_arrow"][..], bow),
            (&["minecraft:firework_rocket"], gliding),
            (&["minecraft:torch"], false),
            (&["minecraft:totem_of_undying"], false),
        ] {
            let n = count(self, ids);
            if held.is_some_and(|k| ids.contains(&self.items[k].id.as_str())) || n == 0 && !always {
                continue;
            }
            // Arrows without a bow are only luggage.
            if ids[0] == "minecraft:arrow" && !bow {
                continue;
            }
            let Some(item) = Identifier::parse(ids[0]).ok().and_then(|id| host.item_key(&id)) else { continue };
            let item = self.kind(host, &ItemStack::of(item));
            out.push(Supply { item, count: n });
        }
        out
    }
    /// Looks at some of the ground around the player for spots where monsters can appear.
    pub fn scan(&mut self, host: &dyn ClientHost, marks: &mut Marks, radius: i32) {
        let Some(level) = host.level(host.dimension()) else { return };
        let [.., y, _] = self.world.pos;
        let heights = [y - DOWN, y + UP];
        let mut found = Vec::new();
        for [x, z] in marks.columns(self.world.pos, radius) {
            found.clear();
            // From the bottom up, so every block is looked at once.
            let mut below = self.ground(host, level, [x, heights[0] - 1, z]);
            let mut here = self.ground(host, level, [x, heights[0], z]);
            for y in heights[0]..=heights[1] {
                let above = self.ground(host, level, [x, y + 1, z]);
                if below.floor && here.open && above.open {
                    let light = |layer| level.brightness(host, layer, [x, y, z]);
                    if let (Some(block), Some(sky)) = (light(LightLayer::Block), light(LightLayer::Sky))
                        && let Some(kind) = dark(block, sky, &self.world.dimension)
                    {
                        found.push((y, kind));
                    }
                }
                (below, here) = (here, above);
            }
            marks.column([x, z], heights, &found);
        }
    }
    fn ground(&mut self, host: &dyn ClientHost, level: LevelRef, at: [i32; 3]) -> Ground {
        let Some(state) = level.block_state(host, at) else { return Ground::default() };
        if let Some(known) = self.ground.get(&state) {
            return *known;
        }
        let block = level.block(host, at);
        let name = block.and_then(|b| b.id(host)).unwrap_or("");
        let name = name.strip_prefix("minecraft:").unwrap_or(name);
        let never = matches!(name, "bedrock" | "barrier" | "ice") || ["leaves", "glass", "copper_grate"].iter().any(|n| name.ends_with(n));
        // Things with power and rails keep monsters from appearing in them.
        let wired = ["redstone_wire", "redstone_torch", "redstone_wall_torch", "lever", "tripwire"].contains(&name) || name.ends_with("_button") || name.ends_with("_pressure_plate");
        let [x, y, z] = at.map(f64::from);
        let inside = [x + 0.01, y + 0.01, z + 0.01, x + 0.99, y + 0.99, z + 0.99];
        let inside_tag = INSIDE_TAG.with(|cell| {
            if let Some(tag) = cell.get() {
                return Some(tag);
            }
            let id = Identifier::parse("minecraft:prevent_mob_spawning_inside").ok()?;
            let tag: TagKey<BlockKey> = host.tags().key(&id)?.typed();
            cell.set(Some(tag));
            Some(tag)
        });
        let blocks_spawning = match (block, inside_tag) {
            (Some(b), Some(tag)) => host.tags().block_in_tag(b, tag) == Some(true),
            _ => false,
        };
        let ground = Ground {
            floor: !never && level.block_face_sturdy(host, at, BlockFace::Up, SupportType::Full) == Some(true) && host.block_states().light_emission(state).is_none_or(|l| l < 14),
            open: !wired
                && level.has_collisions(host, inside) == Some(false)
                && level.fluid_state(host, at).is_none_or(FluidState::is_empty)
                && !blocks_spawning,
        };
        self.ground.insert(state, ground);
        ground
    }
    /// `None` while the game shows no food bar: in creative, as a spectator, or on a mount with hearts.
    fn food(&self, host: &dyn ClientHost, player: PlayerRef) -> Option<Food> {
        if !matches!(player.game_mode(host)?, GameMode::Survival | GameMode::Adventure) {
            return None;
        }
        if let Some(mount) = player.entity().vehicle(host).and_then(|v| v.kind(host)) {
            let kind = mount.id(host).map(|id| id.as_str().to_owned()).unwrap_or_default();
            if !["boat", "raft", "minecart"].iter().any(|k| kind.contains(k)) {
                return None;
            }
        }
        let now = player.food(host)?;
        let me = host.living(player.entity());
        let held = [EquipmentSlot::MainHand, EquipmentSlot::OffHand].into_iter().filter_map(|s| me?.with_equipment(host, s, |v| v.project())).flatten();
        let gain = held.filter_map(|s| meal(host, &s)).find(|m| player.can_eat(host, m.2) == Some(true)).map(|(nutrition, saturation, _)| {
            let level = (now.level + nutrition).min(20);
            (level, (now.saturation + saturation).min(level as f32))
        });
        Some(Food { level: now.level, saturation: now.saturation, gain })
    }
    fn name(&mut self, host: &dyn ClientHost, kind: &str, id: &str) -> String {
        let key = format!("{kind}.{}", id.replace([':', '/'], "."));
        if let Some(name) = self.names.get(&key) {
            return name.clone();
        }
        let name = host.translate(&key).unwrap_or_else(|| plain(id));
        self.names.insert(key, name.clone());
        name
    }
    /// Another world. The player may also have changed language.
    pub fn forget(&mut self) {
        self.names.clear();
        self.items.clear();
        self.gained.clear();
        self.world.supplies.clear();
        self.world.keys = Keys::default();
        (self.world.cps, self.world.attack, self.world.pace, self.world.item_use, self.world.light) = ([0; 2], 0., 0., None, None);
        self.clicks = Default::default();
        (self.last_pos, self.pace, self.attack_ticks, self.attack_down) = (None, 0., 0., false);
        self.pack = Pack::default();
        self.pack.hush(40);
    }
}
/// Nutrition, saturation and whether it can always be eaten, for a stack that is food.
fn meal(host: &dyn ClientHost, stack: &ItemStack) -> Option<(i32, f32, bool)> {
    const FOOD: &str = "minecraft:food";
    let own = stack.components().and_then(|c| c.as_nbt().get(&JavaString::from(FOOD))).cloned();
    let Tag::Compound(food) = own.or_else(|| host.item_default_component(stack.item(), FOOD))? else { return None };
    let number = |key: &str| match food.get(&JavaString::from(key)) {
        Some(Tag::Byte(n)) => f64::from(*n),
        Some(Tag::Short(n)) => f64::from(*n),
        Some(Tag::Int(n)) => f64::from(*n),
        Some(Tag::Long(n)) => *n as f64,
        Some(Tag::Float(bits)) => f64::from(f32::from_bits(*bits)),
        Some(Tag::Double(bits)) => f64::from_bits(*bits),
        _ => 0.,
    };
    Some((number("nutrition") as i32, number("saturation") as f32, number("can_always_eat") != 0.))
}
/// What tells this world or server from every other one.
pub fn world_id(host: &dyn ClientHost) -> Option<String> {
    let server = host.client_session().client_server()?;
    match (server.save_folder, server.address) {
        (Some(folder), _) => Some(format!("world {folder}")),
        (None, Some(address)) => Some(server_id(&address)),
        // An invite from a friend has no address to show.
        (None, None) => Some("friend".into()),
    }
}
/// What is printed on a key: "Right Shift", "M".
pub fn key_name(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).unwrap_or_else(|| key_label(key))
}

pub struct Screen<'a> {
    pub host: &'a dyn ClientHost,
    pub draw: &'a mut dyn DrawContext,
    pub stacks: &'a [ItemStack],
    pub items: &'a [Item],
}
impl Canvas for Screen<'_> {
    fn fill(&mut self, rect: [f32; 4], argb: u32) {
        self.draw.fill(rect, argb);
    }
    fn text(&mut self, text: &str, at: [f32; 2], scale: f32, argb: u32, shadow: bool) {
        if scale == 1. { self.draw.text(text, at, argb, shadow) } else { self.draw.text_scaled(text, at, scale, argb, shadow) }
    }
    fn width(&self, text: &str) -> f32 {
        self.draw.text_width(text)
    }
    fn texture(&mut self, path: &str, side: i32, [x, y, w, h]: [f32; 4], argb: u32) {
        let scale = side as f32;
        // A texture the game does not have draws nothing; the words beside it still say what it is.
        let _ = self.draw.draw_gui(&mut |canvas| {
            canvas.scope(&[PoseOp::Translate(x, y), PoseOp::Scale(w / scale, h / scale)], None, &mut |c| {
                c.blit(path, [0., 0., scale, scale], GuiBlitRegion::new([0., 0.], [side, side], [side, side]), argb, Blend::Textured)
            })
        });
    }
    fn gear(&mut self, n: usize, at: [f32; 2], size: f32) {
        if let Some(stack) = self.stacks.get(n) {
            self.draw.item_stack(stack, at, size);
        }
    }
    fn item(&mut self, n: usize, at: [f32; 2], size: f32) {
        if let Some(item) = self.items.get(n) {
            self.draw.item_stack(&item.stack, at, size);
        }
    }
    fn clip(&mut self, rect: [f32; 4], draw: &mut dyn FnMut(&mut dyn Canvas)) {
        let (host, stacks, items) = (self.host, self.stacks, self.items);
        let _ = self.draw.with_scissor(rect, &mut |d| {
            let mut inner = Screen { host, draw: d, stacks, items };
            draw(&mut inner);
        });
    }
    fn project(&self, at: [f64; 3]) -> Option<[f32; 2]> {
        let ([x, y, _], [w, h]) = (self.host.project(at)?, self.draw.size());
        Some([(x + 1.) / 2. * w, (1. - y) / 2. * h])
    }
}

/// The flames of burning, lower than the game's own.
pub fn low_fire(draw: &mut dyn CameraDrawContext) {
    // Camera-space quads go through the hand projection (70 degrees, near plane 0.05). Vanilla's screen quads sit
    // on the near plane (clip z 0, w 1): corners scaled by it land in the same place on screen.
    const NEAR: f32 = 0.05;
    for (dx, angle) in [(0.24_f32, -10_f32), (-0.24, 10.)] {
        let (s, c) = angle.to_radians().sin_cos();
        // Each sheet stands half the view's depth and turns about the middle; then it moves to its side, and lower
        // than the game's own flames, so only the top of the sheet shows.
        let corner = |x: f32, y: f32| [(x * c - 0.5 * s + dx) * NEAR, (y - 0.5) * NEAR, -NEAR];
        let corners = [corner(-0.5, -0.5), corner(0.5, -0.5), corner(0.5, 0.5), corner(-0.5, 0.5)];
        // Inside the sheet: a coordinate of exactly 1 wraps round to 0.
        draw.sprite("block/fire_1", corners, [[0.999, 0.999], [0.001, 0.999], [0.001, 0.001], [0.999, 0.001]], 0xE5FF_FFFF);
    }
}
/// The menu's sounds are the game's own, kept quiet.
pub fn play(host: &dyn ClientHost, snd: Snd) {
    let (name, volume, pitch) = match snd {
        Snd::Click => ("ui.button.click", 0.2, 1.3),
        Snd::On => ("block.copper_bulb.turn_on", 0.5, 1.3),
        Snd::Off => ("block.copper_bulb.turn_off", 0.5, 1.15),
        Snd::Tick => ("block.note_block.hat", 0.1, 1.9),
        Snd::Snap => ("block.note_block.hat", 0.16, 1.3),
        Snd::Drop => ("entity.item_frame.place", 0.4, 1.2),
        Snd::Open => ("item.spyglass.use", 0.5, 1.1),
        Snd::Close => ("item.spyglass.stop_using", 0.5, 1.1),
        Snd::Step(n) => ("block.copper_bulb.turn_on", 0.3, 1.1 + f32::from(n) * 0.12),
    };
    let mut sound = SoundPlay::ui(&format!("minecraft:{name}"));
    (sound.volume, sound.pitch) = (volume, pitch);
    host.play_local_sound(&sound, 0);
}