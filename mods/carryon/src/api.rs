//! Server-side events other mods listen to when Carry On handles a block or an entity.

use mod_api::{Compound, EntityRef, ServerHost, Tag};

use crate::{get_str, parse_state, uuid_of};

/// May `player` pick up the block at `pos`? Posted at the click and again at the pickup, so only decide here.
#[derive(mod_api::Event)]
#[event(id = "carryon:block_pickup", side = server, cancellable)]
#[non_exhaustive]
pub struct BlockPickupEvent {
    pub player: u128,
    pub dimension: String,
    pub pos: [i32; 3],
    pub block: String,
    /// Skips the whitelist, the block switches and the need for a block entity; the forbidden list still applies.
    pub allow: bool,
    /// Refuses the pickup, in creative too.
    pub cancelled: bool,
}

/// The pickup is going ahead: the block is still in the world and its data is not saved yet.
#[derive(mod_api::Event)]
#[event(id = "carryon:block_capture", side = server)]
#[non_exhaustive]
pub struct BlockCaptureEvent {
    pub player: u128,
    pub dimension: String,
    pub pos: [i32; 3],
    pub block: String,
}

/// A carried block left the player's arms; posted after the carry is cleared.
#[derive(mod_api::Event)]
#[event(id = "carryon:block_released", side = server)]
#[non_exhaustive]
pub struct BlockReleasedEvent {
    pub player: u128,
    pub dimension: String,
    pub block: String,
    /// Where it was set, or the player's place when thrown away.
    pub pos: [i32; 3],
    /// Never `Stacked`.
    pub release: Release,
}

/// May `player` pick up `entity`? Posted at the click and again at the pickup, so only decide here.
#[derive(mod_api::Event)]
#[event(id = "carryon:entity_pickup", side = server, cancellable)]
#[non_exhaustive]
pub struct EntityPickupEvent {
    pub player: u128,
    pub entity: EntityRef,
    pub kind: String,
    /// Skips the category switches and the whitelist; the deny list, reach, size and pet ownership still apply.
    pub allow: bool,
    /// Refuses the pickup, in creative too.
    pub cancelled: bool,
}

/// The pickup is going ahead: `entity` is still in the world and its data is not saved yet.
#[derive(mod_api::Event)]
#[event(id = "carryon:entity_capture", side = server)]
#[non_exhaustive]
pub struct EntityCaptureEvent {
    pub player: u128,
    pub entity: EntityRef,
    pub kind: String,
}

/// A carried entity left the player's arms; posted after the carry is cleared.
#[derive(mod_api::Event)]
#[event(id = "carryon:entity_released", side = server)]
#[non_exhaustive]
pub struct EntityReleasedEvent {
    pub player: u128,
    pub kind: String,
    /// The UUID in the carried data, which the summoned entity keeps.
    pub uuid: Option<u128>,
    /// The summoned entity; `None` when it was thrown away.
    pub entity: Option<EntityRef>,
    pub dimension: String,
    /// Where it was summoned, or the player's place when thrown away.
    pub pos: [f64; 3],
    pub release: Release,
}

/// How a carried block or entity left the player's arms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Release {
    /// Right-clicked a block: `clicked` is that block, even when the carried thing went beside it.
    Placed { clicked: [i32; 3], face: [i32; 3] },
    /// Set on top of another mob.
    Stacked,
    /// Set down by death, a hit or `/carryon place`.
    Dropped,
    /// Gone: `/carryon clear`, or a drop that could not set it down.
    Discarded,
}

/// `None` when a listener refused, else whether one allowed it.
pub(crate) fn ask_pickup(
    host: &mut dyn ServerHost,
    player: u128,
    entity: EntityRef,
    kind: &str,
) -> Option<bool> {
    let mut event = EntityPickupEvent {
        player,
        entity,
        kind: kind.to_owned(),
        allow: false,
        cancelled: false,
    };
    host.post(&mut event);
    (!event.cancelled).then_some(event.allow)
}

pub(crate) fn capture(host: &mut dyn ServerHost, player: u128, entity: EntityRef, kind: &str) {
    host.post(&mut EntityCaptureEvent {
        player,
        entity,
        kind: kind.to_owned(),
    });
}

/// `None` when a listener refused, else whether one allowed it.
pub(crate) fn ask_block_pickup(
    host: &mut dyn ServerHost,
    player: u128,
    dimension: &str,
    pos: [i32; 3],
    block: &str,
) -> Option<bool> {
    let mut event = BlockPickupEvent {
        player,
        dimension: dimension.to_owned(),
        pos,
        block: block.to_owned(),
        allow: false,
        cancelled: false,
    };
    host.post(&mut event);
    (!event.cancelled).then_some(event.allow)
}

pub(crate) fn block_capture(
    host: &mut dyn ServerHost,
    player: u128,
    dimension: &str,
    pos: [i32; 3],
    block: &str,
) {
    host.post(&mut BlockCaptureEvent {
        player,
        dimension: dimension.to_owned(),
        pos,
        block: block.to_owned(),
    });
}

/// Posts the block or the entity event, by what `carry` holds.
pub(crate) fn released(
    host: &mut dyn ServerHost,
    player: u128,
    carry: &Compound,
    dimension: &str,
    pos: [f64; 3],
    entity: Option<EntityRef>,
    release: Release,
) {
    match get_str(carry, "type").as_deref() {
        Some("entity") => {}
        Some("block") => {
            let (block, _) = parse_state(&get_str(carry, "block").unwrap_or_default());
            host.post(&mut BlockReleasedEvent {
                player,
                dimension: dimension.to_owned(),
                block,
                pos: pos.map(|v| v.floor() as i32),
                release,
            });
            return;
        }
        _ => return,
    }
    let uuid = match carry.get(&"entity".into()) {
        Some(Tag::Compound(data)) => uuid_of(data.get(&"UUID".into())),
        _ => None,
    };
    host.post(&mut EntityReleasedEvent {
        player,
        kind: get_str(carry, "kind").unwrap_or_default(),
        uuid,
        entity,
        dimension: dimension.to_owned(),
        pos,
        release,
    });
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use mod_api::__private::part_tests::install_parts_fixture;
    use mod_api::testing::{FakeHost, with_mods};
    use mod_api::{Flow, Hooks, ModEntry, Mods, ServerHost};

    use super::*;
    use crate::config::{BlockCase, Category, EntityCase, Lists, Settings};
    use crate::{Mod, let_go, set_carry};

    type Heard = Arc<Mutex<Vec<(Release, Option<u128>, String)>>>;
    type HeardBlocks = Arc<Mutex<Vec<(Release, [i32; 3], String)>>>;

    #[derive(Default)]
    struct Listener {
        cancel: bool,
        allow: bool,
        heard: Heard,
        blocks: HeardBlocks,
    }

    #[mod_api::__subscriptions]
    impl Hooks for Listener {
        #[subscribe]
        fn pickup(&self, _: &mut dyn ServerHost, event: &mut EntityPickupEvent) -> Flow {
            event.allow = self.allow;
            if self.cancel {
                Flow::Cancel
            } else {
                Flow::Continue
            }
        }

        #[subscribe]
        fn block_pickup(&self, _: &mut dyn ServerHost, event: &mut BlockPickupEvent) -> Flow {
            event.allow = self.allow;
            if self.cancel {
                Flow::Cancel
            } else {
                Flow::Continue
            }
        }

        #[subscribe]
        fn block_released(&self, _: &mut dyn ServerHost, event: &mut BlockReleasedEvent) {
            self.blocks
                .lock()
                .unwrap()
                .push((event.release, event.pos, event.block.clone()));
        }

        #[subscribe]
        fn released(&self, _: &mut dyn ServerHost, event: &mut EntityReleasedEvent) {
            self.heard
                .lock()
                .unwrap()
                .push((event.release, event.uuid, event.kind.clone()));
        }
    }

    fn hearing(listener: Listener, run: impl FnOnce(&mut FakeHost)) {
        hearing_with(Vec::new(), listener, run);
    }

    fn hearing_with(mut mods: Vec<ModEntry>, listener: Listener, run: impl FnOnce(&mut FakeHost)) {
        mods.push(ModEntry::new("listener", Box::new(listener)));
        let mods: Mods = mods.into();
        with_mods(mods.clone(), || {
            install_parts_fixture(&mods).unwrap();
            let mut host = FakeHost::new();
            host.join(42, 4);
            run(&mut host);
        });
    }

    fn ask(host: &mut FakeHost) -> Option<bool> {
        let entity = mod_api::prelude::PlayersHost::player(host, 42)
            .unwrap()
            .entity();
        ask_pickup(host, 42, entity, "minecraft:ghast")
    }

    fn carried(kind: &str) -> Compound {
        let mut data = Compound::new();
        data.insert("UUID".into(), Tag::IntArray(vec![0, 0, 0, 7]));
        let mut c = Compound::new();
        c.insert("type".into(), crate::s(kind));
        c.insert("kind".into(), crate::s("minecraft:pig"));
        c.insert("entity".into(), Tag::Compound(data));
        c
    }

    /// A hostile mob under the default settings: refused unless a listener forces it.
    fn hostile(forced: bool, denied: bool) -> bool {
        Settings::from_values(|_| None).picks_up_entity(&EntityCase {
            category: Category::Hostile,
            denied,
            allow_listed: false,
            forced,
            baby: false,
            tamed: false,
            creative: false,
        })
    }

    fn carried_block() -> Compound {
        let mut c = Compound::new();
        c.insert("type".into(), crate::s("block"));
        c.insert("block".into(), crate::s("minecraft:chest[facing=north]"));
        c
    }

    fn ask_block(host: &mut FakeHost) -> Option<bool> {
        ask_block_pickup(host, 42, "d", [1, 2, 3], "minecraft:stone")
    }

    /// A plain block under the default settings, with the whitelist on or off.
    fn plain_block(forced: bool, denied: bool, whitelist: bool) -> bool {
        let mut settings = Settings::from_values(|_| None);
        settings.whitelist_blocks = whitelist;
        let forbidden = denied.then(|| "minecraft:stone".to_owned());
        let lists = Lists {
            forbidden_tiles: forbidden.into_iter().collect(),
            forbidden_entities: Vec::new(),
            forbidden_stacking: Vec::new(),
            allowed_blocks: Vec::new(),
            allowed_entities: Vec::new(),
            allowed_stacking: Vec::new(),
            placement_exceptions: Vec::new(),
        };
        let case = BlockCase {
            name: "minecraft:stone",
            has_block_entity: false,
            forced,
            scripted: false,
        };
        settings.permits_block(&case, &lists, &|_| false)
    }

    #[test]
    fn with_no_listener_a_plain_block_stays() {
        let mut host = FakeHost::new();
        host.join(42, 4);
        assert_eq!(ask_block(&mut host), Some(false));
        assert!(!plain_block(false, false, false));
    }

    #[test]
    fn a_cancelling_listener_refuses_a_block() {
        let listener = Listener {
            cancel: true,
            allow: true,
            ..Listener::default()
        };
        hearing(listener, |host| assert_eq!(ask_block(host), None));
    }

    #[test]
    fn an_allowed_block_passes_the_switches_and_whitelist_but_not_the_deny_list() {
        let listener = Listener {
            allow: true,
            ..Listener::default()
        };
        hearing(listener, |host| {
            let allow = ask_block(host).unwrap();
            for whitelist in [false, true] {
                assert!(plain_block(allow, false, whitelist));
                assert!(!plain_block(allow, true, whitelist));
            }
        });
    }

    #[test]
    fn a_block_release_is_heard_once_with_its_mode_and_place() {
        let (blocks, heard) = (HeardBlocks::default(), Heard::default());
        let listener = Listener {
            blocks: blocks.clone(),
            heard: heard.clone(),
            ..Listener::default()
        };
        let placed = Release::Placed {
            clicked: [1, 2, 3],
            face: [0, 1, 0],
        };
        hearing(listener, |host| {
            for release in [placed, Release::Dropped, Release::Discarded] {
                let at = [1.5, -2.5, 3.0];
                released(host, 42, &carried_block(), "d", at, None, release);
                assert_eq!(
                    std::mem::take(&mut *blocks.lock().unwrap()),
                    [(release, [1, -3, 3], "minecraft:chest".to_owned())]
                );
            }
        });
        assert!(heard.lock().unwrap().is_empty());
    }

    #[test]
    fn with_no_listener_the_settings_decide() {
        let mut host = FakeHost::new();
        host.join(42, 4);
        assert_eq!(ask(&mut host), Some(false));
        assert!(!hostile(false, false));
    }

    #[test]
    fn a_cancelling_listener_refuses() {
        let listener = Listener {
            cancel: true,
            allow: true,
            ..Listener::default()
        };
        hearing(listener, |host| assert_eq!(ask(host), None));
    }

    #[test]
    fn an_allowing_listener_passes_an_off_category_but_not_the_deny_list() {
        let listener = Listener {
            allow: true,
            ..Listener::default()
        };
        hearing(listener, |host| {
            let allow = ask(host).unwrap();
            assert!(hostile(allow, false));
            assert!(!hostile(allow, true));
        });
    }

    #[test]
    fn an_entity_release_is_heard_once_with_its_mode_and_never_for_a_block() {
        let heard = Heard::default();
        let listener = Listener {
            heard: heard.clone(),
            ..Listener::default()
        };
        let placed = Release::Placed {
            clicked: [1, 2, 3],
            face: [0, 1, 0],
        };
        hearing(listener, |host| {
            for release in [placed, Release::Stacked, Release::Dropped] {
                let carry = carried("entity");
                released(host, 42, &carry, "d", [0.0; 3], None, release);
                assert_eq!(
                    std::mem::take(&mut *heard.lock().unwrap()),
                    [(release, Some(7), "minecraft:pig".to_owned())]
                );
            }
            released(host, 42, &carried("block"), "d", [0.0; 3], None, placed);
            assert!(heard.lock().unwrap().is_empty());
        });
    }

    #[test]
    fn clearing_or_a_failed_drop_discards_once() {
        let (blocks, heard) = (HeardBlocks::default(), Heard::default());
        let listener = Listener {
            blocks: blocks.clone(),
            heard: heard.clone(),
            ..Listener::default()
        };
        // Only this test registers Carry On: its attachment key is one global.
        let carryon = ModEntry::new("carryon", Box::new(Mod::default()));
        hearing_with(vec![carryon], listener, |host| {
            let here = Some([0.0; 3]);
            let unloaded = Some("minecraft:the_nether".to_owned());
            for (at, dim, place) in [
                (here, unloaded.clone(), false),
                (None, None, true),
                (here, unloaded.clone(), true),
            ] {
                assert!(set_carry(host, 42, carried("entity")));
                assert!(let_go(host, 42, at, dim.clone(), place));
                assert!(!let_go(host, 42, at, dim, place));
                assert_eq!(
                    std::mem::take(&mut *heard.lock().unwrap()),
                    [(Release::Discarded, Some(7), "minecraft:pig".to_owned())]
                );
            }
            assert!(set_carry(host, 42, carried_block()));
            assert!(let_go(host, 42, here, unloaded.clone(), false));
            assert_eq!(
                std::mem::take(&mut *blocks.lock().unwrap()),
                [(Release::Discarded, [0; 3], "minecraft:chest".to_owned())]
            );
        });
    }
}
