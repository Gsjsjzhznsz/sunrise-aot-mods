//! Unlimited lifetime and the damage policy of Java's EntityImmortalItem.

use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

pub(crate) const ITEM: &str = "minecraft:item";
const IMMORTAL_TAG: &str = "avaritia:immortal_items";

/// Which dropped items are protected, deciding the tag lookup only when an entity's item is new to it.
struct Verdicts<K> {
    // The last item each entity was decided for: a tick whose item is the same skips the tag lookup.
    decided: HashMap<u32, K>,
    // The damage hook only receives the entity ID. Sunrise allocates IDs from one
    // counter across the server's levels and does not reuse them within a session.
    protected: HashSet<u32>,
}

impl<K> Default for Verdicts<K> {
    fn default() -> Self {
        Self { decided: HashMap::new(), protected: HashSet::new() }
    }
}

impl<K: Copy + PartialEq> Verdicts<K> {
    /// The entity now holds `item`: `in_tag` is asked only on the join or when the item is not the one last decided.
    fn refresh(&mut self, entity: u32, item: K, in_tag: impl FnOnce() -> Option<bool>) {
        if self.decided.get(&entity) == Some(&item) {
            return;
        }
        let Some(protect) = in_tag() else { return };
        self.decided.insert(entity, item);
        if protect {
            self.protected.insert(entity);
        } else {
            self.protected.remove(&entity);
        }
    }

    fn leave(&mut self, entity: u32) {
        self.decided.remove(&entity);
        self.protected.remove(&entity);
    }
}

#[derive(Default)]
pub(crate) struct ImmortalDrops {
    tag: OnceLock<TagKey<ItemKey>>,
    verdicts: Mutex<Verdicts<ItemKey>>,
}

impl ImmortalDrops {
    pub(crate) fn register(&self, registrar: &mut dyn Registrar) {
        let _ = self.tag.set(registrar.tag_key(IMMORTAL_TAG).typed());
        registrar.item_part_tag(IMMORTAL_TAG, Immortal);
    }

    pub(crate) fn refresh(&self, host: &dyn ServerHost, entity: EntityRef) {
        let (Some(tag), Some(item)) = (self.tag.get(), host.item_entity(entity)) else { return };
        let Some(key) = item.with_stack(host, |stack| stack.item()) else { return };
        self.verdicts.lock().unwrap().refresh(entity.id(), key, || {
            item.with_stack(host, |stack| stack.item().is_in_tag(host.tags(), *tag)).flatten()
        });
    }

    pub(crate) fn leave(&self, entity: u32) {
        self.verdicts.lock().unwrap().leave(entity);
    }

    pub(crate) fn clear(&self) {
        *self.verdicts.lock().unwrap() = Verdicts::default();
    }

    /// Tags changed (`/reload`): every drop is decided again on its next tick, the damage verdicts standing till then.
    pub(crate) fn tags_changed(&self) {
        self.verdicts.lock().unwrap().decided.clear();
    }

    pub(crate) fn blocks_damage(&self, entity: u32, damage_type: &str) -> bool {
        damage_type != "minecraft:out_of_world" && self.verdicts.lock().unwrap().protected.contains(&entity)
    }
}


pub(crate) struct Immortal;

#[mod_api::sunrise_part]
impl ItemPart for Immortal {
    fn on_entity_item_update(&self, event: &mut OnEntityItemUpdateEvent<'_>) -> Flow {
        let first_update = event
            .subject
            .with_view(|view| (view.age() != ItemDrop::UNLIMITED_LIFETIME).then(|| view.entity()));
        if let Some(Some(entity)) = first_update {
            // The item NBT loader keeps the live row and restores only the designated age.
            let age = Tag::Short(ItemDrop::UNLIMITED_LIFETIME as i16);
            entity.merge_nbt(event.subject.host(), Compound::from([("Age".into(), age)]));
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_tracked_drops_block_non_void_damage() {
        let drops = ImmortalDrops::default();
        drops.verdicts.lock().unwrap().protected.insert(12);
        for source in ["minecraft:explosion", "minecraft:cactus", "minecraft:generic_kill", "example:custom"] {
            assert!(drops.blocks_damage(12, source));
            assert!(!drops.blocks_damage(13, source));
        }
        assert!(!drops.blocks_damage(12, "minecraft:out_of_world"));
        drops.leave(12);
        assert!(!drops.blocks_damage(12, "minecraft:explosion"));
    }

    #[test]
    fn the_tag_is_looked_up_on_the_join_and_when_the_item_changes_not_every_tick() {
        let mut v = Verdicts::<u32>::default();
        let lookups = std::cell::Cell::new(0);
        let ask = |v: &mut Verdicts<u32>, item: u32, answer: bool| v.refresh(7, item, || { lookups.set(lookups.get() + 1); Some(answer) });
        ask(&mut v, 1, true);
        assert!(v.protected.contains(&7));
        for _ in 0..100 {
            ask(&mut v, 1, true);
        }
        assert_eq!(lookups.get(), 1, "the same item is not looked up again");
        // A command swaps the stack for a plain one: decided again, no longer protected.
        ask(&mut v, 2, false);
        assert_eq!(lookups.get(), 2);
        assert!(!v.protected.contains(&7));
        ask(&mut v, 1, true);
        assert_eq!(lookups.get(), 3);
        assert!(v.protected.contains(&7));
    }

    #[test]
    fn an_unanswered_lookup_changes_nothing_and_is_asked_again() {
        let mut v = Verdicts::<u32>::default();
        v.refresh(3, 1, || None);
        assert!(v.decided.is_empty() && v.protected.is_empty());
        let mut asked = false;
        v.refresh(3, 1, || { asked = true; Some(true) });
        assert!(asked && v.protected.contains(&3));
    }

    #[test]
    fn leaving_forgets_the_entity_and_a_tag_reload_decides_again() {
        let mut v = Verdicts::<u32>::default();
        v.refresh(5, 1, || Some(true));
        v.decided.clear(); // `tags_changed`
        assert!(v.protected.contains(&5), "the verdict stands until the next tick");
        v.refresh(5, 1, || Some(false));
        assert!(!v.protected.contains(&5));
        v.refresh(5, 1, || Some(true));
        v.leave(5);
        assert!(v.decided.is_empty() && v.protected.is_empty());
    }
}
