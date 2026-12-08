//! The Demon Will Aura Gauge (milestone 3): ItemDemonWillGauge, its aura packet (DemonAuraClientPacket) and the HUD
//! element ElementDemonAura.
//!
//! A gauge in a player's inventory sends them, every 50 ticks, the will of the chunk they stand in. A player who
//! carries one sees five bars at the top left of the screen (raw, corrosive, steadfast, destructive, vengeful, each
//! full at 100), with the amounts beside them while sneaking.
//!
//! Differences: the aura travels in a synced player attachment (`bloodmagic:aura_view`, Java's `currentAura` on the
//! client) instead of a packet, the 50 ticks are counted on the level's time (Java's on the player's age), and the
//! element sits at 1% of the screen from the top left, as Java's default; Java's HUD editor isn't ported.

use crate::aura::Holder as Aura;
use crate::will::WillType;
use mod_api::*;
use std::sync::{Mutex, OnceLock};

pub const GAUGE: &str = "bloodmagic:demonwillgauge";
/// The bars (textures/hud/bars.png, 128 pixels square; Java's blit coordinates are on 256).
const BARS: &str = "bloodmagic:gui/bars";

static VIEW: OnceLock<AttachmentKey<Compound>> = OnceLock::new();
static GAUGE_KEY: OnceLock<ItemKey> = OnceLock::new();

const CODEC: AttachmentSyncCodec<Compound> = AttachmentSyncCodec {
    encode: |c, _, _| Ok(Some(c.clone())),
    decode: |c, _| Ok(c.clone()),
};

pub fn register(r: &mut dyn Registrar) {
    let _ = GAUGE_KEY.set(r.item_key(GAUGE));
    if let Ok(key) = r.register_attachment_type(AttachmentDescriptor::new("bloodmagic:aura_view", Compound::new).sync(CODEC)) {
        let _ = VIEW.set(key);
    }
}

/// ItemDemonWillGauge.inventoryTick, then GenericHandler.sendPlayerDemonWillAura: every 50 ticks, the chunk's will.
pub fn inventory_tick(host: &mut dyn ServerHost, place: &ItemPlace) {
    let ItemPlace::PlayerSlot { player, .. } = *place else { return };
    let Some(p) = host.player(player) else { return };
    let Some(level) = p.level(&*host) else { return };
    if level.game_time(&*host).unwrap_or(1) % 50 != 0 {
        return;
    }
    let Some(at) = p.entity().position(&*host) else { return };
    let pos = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
    let aura = crate::aura::chunk_will(host, pos);
    let Some(key) = VIEW.get() else { return };
    let mut tag = Compound::new();
    aura.write(&mut tag, "current");
    let holder = Holder::Player(player);
    if key.set(host, holder, tag).is_ok() {
        let _ = key.sync_data(host, holder);
    }
}

/// What the client knows: the last aura sent, and whether the local player carries a gauge.
#[derive(Clone, Default)]
struct Seen {
    aura: Aura,
    visible: bool,
}

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);

/// Utils.canPlayerSeeDemonWill: a gauge in the player's inventory (main, armour, off hand).
fn carries_gauge(host: &dyn Host, player: PlayerRef) -> bool {
    let Some(&gauge) = GAUGE_KEY.get() else { return false };
    player
        .with_inventory(host, |view| view.iter().any(|(slot, s)| slot < 41 && s.item() == gauge))
        .unwrap_or(false)
}

/// Each client tick: copy the synced aura and the gauge check for the HUD (the draw hook can't read attachments).
pub fn client_tick(host: &mut dyn ClientHost) {
    let seen = host.local_player().map(|p| {
        let aura = VIEW
            .get()
            .and_then(|key| key.get_existing(&mut *host, Holder::Player(p.uuid()), |v| v.cloned()).ok().flatten())
            .map(|tag| Aura::read(&tag, "current"))
            .unwrap_or_default();
        Seen { aura, visible: carries_gauge(&*host, p) }
    });
    if let Ok(mut s) = SEEN.lock() {
        *s = seen;
    }
}

/// ElementDemonAura's order, top to bottom.
const ORDER: [WillType; 5] = [WillType::Default, WillType::Corrosive, WillType::Steadfast, WillType::Destructive, WillType::Vengeful];

/// ElementDemonAura.draw at its default place (1% from the top left).
pub fn hud(host: &dyn ClientHost, draw: &mut dyn DrawContext) {
    let Some(seen) = SEEN.lock().ok().and_then(|s| s.clone()) else { return };
    if !seen.visible {
        return;
    }
    let [w, h] = draw.size();
    let (dx, dy) = ((w * 0.01).floor(), (h * 0.01).floor());
    draw.sprite(BARS, [0.0, 105.0, 40.0, 23.0], [dx, dy, 80.0, 46.0], None);
    // getDemonWillResolution: the gauge's 100.
    let max = 100.0;
    let sneaking = host.local_player().is_some_and(|p| p.entity().is_shift_key_down(host).unwrap_or(false));
    for (n, t) in ORDER.into_iter().enumerate() {
        let i = n as f32 + 1.0;
        let off = (i - 3.0).abs();
        let max_bar = 30.0 - 2.0 * off;
        let amount = seen.aura.get(t);
        let ratio = (amount / max).clamp(0.0, 1.0) as f32;
        let width = (max_bar * ratio * 2.0).floor();
        let x = dx + 2.0 * off + 10.0;
        let y = dy + 4.0 * i + 10.0;
        if width > 0.0 {
            draw.sprite(BARS, [off + 42.0, 2.0 * i + 110.0, width / 2.0, 1.0], [x, y, width, 2.0], None);
        }
        if sneaking {
            draw.text_scaled(&(amount as i64).to_string(), [x - 2.0 * off + 70.0, y - 1.0], 0.5, 0xFFFF_FFFF, true);
        }
    }
}
