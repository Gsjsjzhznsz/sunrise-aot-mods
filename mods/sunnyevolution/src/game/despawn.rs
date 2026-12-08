//! Tier-wide item rule (02 "Tier-wide item rules"): modular tools, chestpieces and capacitors on the ground never
//! despawn and can only be destroyed by the void. Done when the item entity joins a level: its age goes to vanilla's
//! "never expire" value and it becomes invulnerable (out-of-world damage bypasses invulnerability, so the void still
//! takes it). Fire and lava are already covered by the items' fire resistance.

use super::util::*;
use mod_api::*;

/// Vanilla's item age that never expires (`ItemEntity` "Age" = -32768).
const NEVER_EXPIRE: i16 = -32768;

/// `Hooks::entity_join_level` for dropped items.
pub(crate) fn item_joined(host: &mut dyn ServerHost, kind: &str, subject: EntityRef) {
    if kind != "minecraft:item" {
        return;
    }
    let Some(item) = host.item_entity(subject) else { return };
    let ours = item
        .with_stack(&*host, |s| cached_item_id(s.item()).and_then(|id| id.strip_prefix("sunnyevolution:")).is_some_and(|p| super::items::host_of(p).is_some() || super::displacer::is_any_displacer(p)))
        .unwrap_or(false);
    if !ours {
        return;
    }
    let mut c = Compound::new();
    c.insert(j("Age"), Tag::Short(NEVER_EXPIRE));
    let _ = subject.merge_nbt(host, c);
    let _ = subject.set_invulnerable(host, true);
}
