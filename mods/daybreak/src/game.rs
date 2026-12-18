//! Everything that reads the game or draws with it. When Sunrise's API changes, this file and `lib.rs` change with it.
use crate::app::{Effect, Gear, Snd, World};
use crate::paint::Canvas;
use mod_api::client::hud_layout::{Blend, GuiDraw, PoseOp};
use mod_api::*;
use std::collections::HashMap;

const SLOTS: [EquipmentSlot; 6] = [EquipmentSlot::Head, EquipmentSlot::Chest, EquipmentSlot::Legs, EquipmentSlot::Feet, EquipmentSlot::MainHand, EquipmentSlot::OffHand];

#[derive(Default)]
pub struct Reader {
    pub world: World,
    pub stacks: Vec<ItemStack>,
    names: HashMap<String, String>,
}
impl Reader {
    /// Cheap reads, every frame.
    pub fn frame(&mut self, host: &dyn ClientHost) -> bool {
        let Some(me) = host.local_player().map(|p| p.entity()) else { return false };
        if let Some(at) = me.position(host) {
            self.world.pos = at.map(|v| v.floor() as i32);
        }
        if let Some([yaw, _]) = me.rotation(host) {
            self.world.yaw = yaw;
        }
        if let Some(stats) = host.client_session().client_frame_stats() {
            self.world.fps = stats.fps.round() as u32;
        }
        true
    }
    /// The rest, every tick.
    pub fn tick(&mut self, host: &dyn ClientHost, effects_shown: bool) {
        let Some(me) = host.local_player().map(|p| p.entity()) else { return };
        let session = host.client_session();
        let local = session.client_server().is_some_and(|s| s.integrated_local);
        self.world.ping = session.client_latency().filter(|_| !local);
        self.world.dimension = host.dimension().to_owned();
        if let Some(level) = host.level(host.dimension()) {
            self.world.time = level.day_time(host).unwrap_or(self.world.time);
            self.world.biome = level.client_biome(host, self.world.pos).map(|id| self.name(host, "biome", &id));
        }
        let Some(me) = host.living(me) else { return };
        self.stacks.clear();
        self.world.gear.clear();
        for stack in SLOTS.into_iter().filter_map(|s| me.equipment(host, s)) {
            if let Some(max) = host.max_damage(stack.item()).filter(|m| *m > 0) {
                self.world.gear.push(Gear { left: max.saturating_sub(stack.damage()), max });
                self.stacks.push(stack);
            }
        }
        let (mut good, mut bad) = (false, false);
        self.world.effects = me
            .effects(host)
            .unwrap_or_default()
            .into_iter()
            .filter(|e| e.show_icon)
            .map(|e| {
                let id = e.id.id(host).to_string();
                let first_row = e.id.category(host) == Some(EffectCategory::Beneficial);
                (good, bad) = (good || first_row, bad || !first_row);
                let level = if e.amplifier > 0 { host.translate(&format!("potion.potency.{}", e.amplifier)).unwrap_or_else(|| (e.amplifier + 1).to_string()) } else { String::new() };
                let name = self.name(host, "effect", &id);
                Effect { name: format!("{name} {level}").trim_end().to_owned(), icon: id.strip_prefix("minecraft:").map(|n| format!("mob_effect/{n}")), ticks: e.duration }
            })
            .collect();
        // The game draws good effects in a first row of icons and the others in a second.
        self.world.icons = if effects_shown { 0. } else if bad { 52. } else if good { 26. } else { 0. };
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
    /// The player may have changed language.
    pub fn forget_names(&mut self) {
        self.names.clear();
    }
}
/// `mymod:deep_dark` as "Deep dark", for things without a translation.
fn plain(id: &str) -> String {
    let words = id.rsplit([':', '/']).next().unwrap_or(id).replace('_', " ");
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}
/// What is printed on a key: "Right Shift", "M".
pub fn key_name(host: &dyn ClientHost, key: &str) -> String {
    host.translate(key).unwrap_or_else(|| {
        let last = key.rsplit('.').next().unwrap_or(key);
        if last.len() == 1 { last.to_uppercase() } else { plain(last) }
    })
}

pub struct Screen<'a> {
    pub draw: &'a mut dyn DrawContext,
    pub stacks: &'a [ItemStack],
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
        let _ = self.draw.gui_paint(&[
            GuiDraw::Push(vec![PoseOp::Translate(x, y), PoseOp::Scale(w / scale, h / scale)]),
            GuiDraw::Blit { texture: path.to_owned().into(), blend: Blend::Textured, x: 0, y: 0, w: side, h: side, uv: [0., 0.], src: [side, side], tex: [side, side], color: argb },
            GuiDraw::Pop,
        ]);
    }
    fn gear(&mut self, n: usize, at: [f32; 2], size: f32) {
        if let Some(stack) = self.stacks.get(n) {
            self.draw.item_stack(stack, at, size);
        }
    }
    fn clip(&mut self, rect: [f32; 4]) {
        let _ = self.draw.push_clip(rect);
    }
    fn unclip(&mut self) {
        let _ = self.draw.pop_clip();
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