//! The HUD elements (Elements, ElementDivinedInformation, ElementTileInformation, ElementHolding).
//!
//! Looking at a Blood Altar with a Divination Sigil in hand (and no Seer's Sigil): its tier and blood; with the Seer's
//! Sigil: also its crafting progress, consumption rate and charge. Looking at an Incense Altar with either: its
//! tranquility and sacrifice bonus. Each line is an icon from the widgets sheet and its value (1% from the top left).
//! Holding a Sigil of Holding: its five sigils on a bar, the selected one framed (72% across, 90% down). A sigil
//! selected in a held Sigil of Holding counts as held.
//!
//! Differences: the elements stay where Java places them by default (GuiEditHUD, which moves them, isn't ported).

use crate::util::*;
use mod_api::*;
use std::sync::Mutex;

const WIDGETS: &str = "bloodmagic:gui/widgets";
const ALTAR: &str = "bloodmagic:altar";
const INCENSE: &str = "bloodmagic:incensealtar";
const DIVINATION: &str = "bloodmagic:divinationsigil";
const SEER: &str = "bloodmagic:seersigil";

#[derive(Clone, Default)]
struct Seen {
    /// (icon column on the sheet, text) per line.
    lines: Vec<(f32, String)>,
    /// The held Sigil of Holding: its five sigils and the selected one.
    holding: Option<([Option<ItemStack>; 5], usize)>,
}

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

/// The item a hand holds, or the selected sigil of a Sigil of Holding there.
fn effective(host: &dyn Host, stack: &ItemStack) -> String {
    let id = id_of(host, stack.item());
    if id == crate::holding::HOLDING {
        let tag = custom_data(stack);
        let inv = crate::holding::inventory(host, &tag);
        if let Some(Some(inner)) = inv.get(crate::holding::current(&tag)) {
            return id_of(host, inner.item());
        }
    }
    id
}

/// The client tick: what the HUD shows this frame.
pub fn client_tick(host: &mut dyn ClientHost) {
    let host: &dyn ClientHost = host;
    let seen = (|| {
        let p = host.local_player()?;
        let hands: Vec<ItemStack> = [Hand::Main, Hand::Off]
            .into_iter()
            .filter_map(|h| {
                let slot = match h {
                    Hand::Main => p.selected_slot(host)? as u32,
                    Hand::Off => 40,
                };
                p.with_inventory(host, |view| view.get(slot).and_then(|s| s.project())).flatten()
            })
            .collect();
        let mut seen = Seen::default();
        // ElementHolding: the main hand's sigil, else the off hand's.
        if let Some(h) = hands.iter().find(|s| id_of(host, s.item()) == crate::holding::HOLDING) {
            let tag = custom_data(h);
            seen.holding = Some((crate::holding::inventory(host, &tag), crate::holding::current(&tag)));
        }
        let divination = hands.iter().any(|s| effective(host, s) == DIVINATION);
        let seer = hands.iter().any(|s| effective(host, s) == SEER);
        if let Some(CrosshairTarget::Block { pos, .. }) = host.crosshair_target()
            && (divination || seer)
            && let Some(level) = p.level(host)
        {
            let at = [pos.x, pos.y, pos.z];
            let id = block_id(host, level, at);
            let data = host.block_entity(level, at).and_then(|e| e.data(host)).unwrap_or_default();
            match id.as_deref() {
                Some(ALTAR) => {
                    let a = crate::altar_block::altar_of(&data);
                    // blood_altar (simple: divination without the seer) or blood_altar_adv (the seer).
                    seen.lines.push((0.0, roman(a.tier.to_int())));
                    seen.lines.push((16.0, format!("{}/{}", a.fluid, a.capacity)));
                    if seer {
                        let count = get_c(&data, "renderItem").map_or(0, |i| get_i(&i, "count").max(i32::from(i.contains_key(&java("id")))));
                        let crafting = if a.is_active {
                            format!("{}/{}", a.progress, a.liquid_required * count)
                        } else {
                            "Inactive".to_owned()
                        };
                        seen.lines.push((32.0, crafting));
                        seen.lines.push((48.0, ((a.consumption_rate as f32 * (a.consumption_multiplier + 1.0)) as i32).to_string()));
                        seen.lines.push((64.0, a.total_charge.to_string()));
                    }
                }
                Some(INCENSE) => {
                    let tranquility = get_d(&data, "tranquility");
                    let addition = get_d(&data, "incenseAddition");
                    seen.lines.push((80.0, (((100.0 * (100.0 * tranquility).trunc()) / 100.0) as i32).to_string()));
                    seen.lines.push((96.0, ((100.0 * addition) as i32).to_string()));
                }
                _ => {}
            }
        }
        Some(seen)
    })();
    if let Ok(mut s) = SEEN.lock() {
        *s = seen;
    }
}

/// The HUD layer.
pub fn draw(_host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let Some(seen) = SEEN.lock().ok().and_then(|s| s.clone()) else { return };
    let [w, h] = draw.size();
    if !seen.lines.is_empty() {
        let (x, mut y) = ((w * 0.01).floor(), (h * 0.01).floor());
        for (u, text) in &seen.lines {
            draw.sprite(WIDGETS, [*u, 46.0, 16.0, 16.0], [x, y, 16.0, 16.0], None);
            draw.text(text, [x + 18.0, y + 4.0], 0xFFFF_FFFF, true);
            y += 18.0;
        }
    }
    if let Some((sigils, current)) = &seen.holding {
        let (x, y) = ((w * 0.72).floor(), (h * 0.9).floor());
        draw.sprite(WIDGETS, [0.0, 0.0, 102.0, 22.0], [x, y, 102.0, 22.0], None);
        draw.sprite(WIDGETS, [0.0, 22.0, 24.0, 24.0], [x - 1.0 + *current as f32 * 20.0, y - 1.0, 24.0, 24.0], None);
        for (i, s) in sigils.iter().enumerate() {
            if let Some(s) = s {
                draw.item_stack(s, [x + 3.0 + i as f32 * 20.0, y + 3.0], 16.0);
            }
        }
    }
}
