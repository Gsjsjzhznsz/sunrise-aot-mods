//! Sunrise Creatures, the library of the series (common/SPECS.md).
//!
//! The mods of the series reach it as the `creature` crate: the launcher adds it to their crate because their
//! `sunrise-mod.toml` lists it in `[dependencies]` (Sunrise's modding book, "Dependencies between mods"). What is here
//! is shared by several mods; what only one mod needs stays in that mod.
//!
//! - `model`: draws a Blockbench model converted by `cargo creature model` (SPECS §3.1).
//! - `sounds`: what a mod mob's goals play besides its entity type's sounds (SPECS §3.2).
//! - `colours`: colours and patterns, rolled per biome, saved, drawn as two tinted layers (SPECS §5).
//! - `mob`: a creature's own size and goals, its template's being a vanilla mob's (SPECS §3.2, §6.8).
//! - `territory`: where a released creature settles and stays (SPECS §4.2).
//! - `crawl`: how small crawlers move (worms, scorpions): a slow crawl on the ground, wandering or over a patch (SPECS §3.6).
//! - `body`: behaviours that move a creature by hand from its server tick (flight, following, carrying).
//! - `floating`: seabirds that sit on the water, bobbing and paddling (the seagull, the auk; SPECS §3.10).
//! - `flutter`: how small fliers move (butterflies, moths, fireflies): short flights, landing, resting (SPECS §3.5).
//! - `perch`: perching birds hopping about and flitting between trees, fleeing, flying down to food (the toucan, the
//!   blackbird; SPECS §3.5).
//! - `friend`: a creature befriended by a player, following them, sitting or wandering where told (SPECS §6.2).
//! - `whistle`: the key that tells the player's friends to sit, wander or follow, tapped or held for its wheel
//!   (SPECS §3.19).
//! - `keys`: the series' keys, registered by the library so Controls shows them under its title (SPECS §3.20).
//! - `hand`: the items in a player's hands, for items the server's hooks use (the jar, the guide, throwables).
//! - `incubator`: the machine hatching the eggs the creatures lay, active when a mod lays eggs (SPECS §3.21).
//! - `jar`: the glass jar, catching a small creature and releasing it, its look kept (SPECS §4.1).
//! - `projectile`: thrown things (the cyclops's boulder, the scorpion dagger), flown and ended (SPECS §3.9).
//! - `guide`: the creature guide book, given at a player's first login (SPECS §7).
//! - `bestiary`: the book's pages, what each player met and found out (SPECS §7).
//! - `particles`: the vanilla particles the mods send, their keys asked for at registration.
//! - `items`: the book's Items tab, a page per item of the series, with the recipes of `recipes.rs` (SPECS §7.2).
//! - `state`: what the series keeps about each creature (`EntityMap`, `EntitySet`), dropped when it leaves the level.
//! - `queue`: what a module's behaviours ask its tick to do (`Queue`).
//! - `sync`: how every mutex of the series is locked (`Locked::locked`), a poisoned one counted in crash reports.
pub mod anger;
pub mod aquatic;
pub mod bestiary;
pub mod body;
pub mod colours;
pub mod crawl;
pub mod creep;
pub mod flight;
pub mod floating;
pub mod flutter;
pub mod food;
pub mod friend;
pub mod glow;
pub mod growth;
mod guide;
pub mod hand;
pub mod incubator;
pub mod items;
pub mod jar;
pub mod keys;
pub mod mob;
pub mod model;
pub mod pack;
pub mod particles;
pub mod perch;
pub mod pick;
pub mod prey;
pub mod projectile;
pub mod queue;
mod recipes;
pub mod ride;
pub mod sounds;
pub mod state;
pub mod stats;
pub mod sync;
pub mod territory;
pub mod touch;
pub mod whistle;

use mod_api::{
    BreakBlockEvent, BuildCreativeModeTabContentsEvent, ClientHost, ClientPickEvent, ClientPlayerLoggingOutEvent,
    ClientTickPostEvent, CreativeTabVisibility, EntityInteractEvent, EntityJoinLevelEvent, EntityLeaveLevelEvent,
    EntitySizeEvent, EntityTickListenedEvent, EntityTickPostEvent, ExplosionDetonateEvent, Flow, HitHost, Hooks, Host,
    HostSide, InteractionResult, LevelTickPostEvent, LivingBreatheEvent, LivingChangeTargetEvent,
    LivingIncomingDamageEvent, LoopContext, MenuClickedEvent, MenuClosedEvent, PlayerInputEvent, PlayerLoggedInEvent,
    PlayerLoggedOutEvent, RegisterCommandsEvent, Registrar, RegistrationContext, RunModCommandEvent,
    ScreenClosingEvent, ScreenMouseButtonPressedPreEvent, ScreenMouseScrolledPreEvent, ScreenRenderPostEvent,
    ServerHost, ServerStartingEvent, ServerStoppedEvent, TabCompleteEvent, VisualsEvent,
};

/// The library's items in the guide's Items tab (SPECS §7.2).
static GUIDE_PAGE: items::ItemPage = items::ItemPage {
    item: guide::ITEM,
    dropped_by: &[],
    given_by: &[items::Use {
        icon: "minecraft:compass",
        key: "bestiary.creature.item.guide.given",
    }],
    uses: &[items::Use {
        icon: guide::ITEM,
        key: "bestiary.creature.item.guide.use",
    }],
};
static JAR_PAGE: items::ItemPage = items::ItemPage {
    item: jar::ITEM,
    dropped_by: &[],
    given_by: &[],
    uses: &[
        items::Use {
            icon: jar::ITEM,
            key: "bestiary.creature.item.glass_jar.catch",
        },
        items::Use {
            icon: "minecraft:poppy",
            key: "bestiary.creature.item.glass_jar.release",
        },
        items::Use {
            icon: "minecraft:oak_planks",
            key: "bestiary.creature.item.glass_jar.place",
        },
    ],
};

/// The mod a species or an item (`butterflies:moth`) belongs to: its namespace, Minecraft's own creatures the Vanilla
/// Bestiary's.
pub fn owner(id: &str) -> &str {
    match id.split_once(':').map_or(id, |(ns, _)| ns) {
        "minecraft" => "vanilla_bestiary",
        ns => ns,
    }
}

/// The library's own hooks; the mods call its other functions from theirs.
#[derive(Default)]
struct Creature;

#[mod_api::sunrise_mod]
impl Hooks for Creature {
    fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
        colours::declare(r);
        stats::declare(r);
        pack::declare(r);
        growth::declare(r);
        particles::declare(r);
        territory::declare(r);
        friend::declare(r);
        whistle::declare(r);
        ride::declare(r);
        keys::declare(r, cx);
        jar::declare(r);
        incubator::declare(r);
        guide::declare(r);
        bestiary::declare(r);
        bestiary::register_item(&GUIDE_PAGE);
        bestiary::register_item(&JAR_PAGE);
        r.crash_section("locks", std::sync::Arc::new(sync::Report));
    }

    /// A blast spares the placed jars.
    fn explosion_detonate(&self, host: &mut dyn ServerHost, event: &mut ExplosionDetonateEvent<'_>) {
        if let Some(level) = host.level(event.dimension) {
            jar::spare_from_blast(territory::Ground::new(&*host, level), event.blocks);
        }
    }

    /// A world opens: nothing kept by entity id from a world before (`state::forget_all`).
    fn server_starting(&self, _: &mut dyn ServerHost, _: &mut ServerStartingEvent) {
        state::forget_all();
    }

    /// A world closed: what was kept by entity id goes with it (`state::forget_all`).
    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut ServerStoppedEvent) {
        state::forget_all();
    }

    /// A creature's screen (`pack`).
    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent) {
        pack::clicked(host, event);
    }

    fn menu_closed(&self, _: &mut dyn ServerHost, event: &mut MenuClosedEvent) {
        pack::closed(event);
    }

    /// The keys of the players riding one of our creatures (`ride`).
    fn player_input(&self, host: &mut dyn ServerHost, event: &mut PlayerInputEvent<'_>) {
        let riding = host
            .player(event.player)
            .and_then(|p| p.entity().vehicle(&*host))
            .and_then(|v| v.kind(&*host))
            .is_some_and(|k| mob::is_ours(&k.id(&*host)));
        ride::heard(event.player, event.flags, riding);
    }

    fn player_logged_out(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        ride::left(event.player);
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        if let Some(player) = host.player(event.player) {
            guide::on_login(host, player);
        }
    }

    /// A placed jar broken gives its filled jar back.
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        jar::broken(host, event.pos);
        Flow::Continue
    }

    /// The game tells entities' ticks (`entity_tick_post`) only to a mod that asks: the series' creatures live in them
    /// (their behaviours, `body`; the bestiary's meetings).
    fn entity_tick_listened(&self, host: HostSide, event: &mut EntityTickListenedEvent) {
        event.listened |= matches!(host, HostSide::Server(_));
    }

    fn entity_tick_post(&self, host: HostSide, event: &mut EntityTickPostEvent<'_>) {
        mob::each_ticked(host, event, |host, event| {
            bestiary::tick(host, event.dimension, event.entity, event.kind);
        });
    }

    fn entity_leave_level(&self, _: &mut dyn ServerHost, event: &mut EntityLeaveLevelEvent<'_>) {
        // Everything kept by entity id, the library's and the mods' (`state`); then what isn't kept that way: touches
        // (by pairs), the hunters going for prey (by the hunter too), the sounds queued (a list).
        state::forget(event.entity);
        touch::forget(event.entity);
        prey::forget(event.entity);
        sounds::forget(event.entity);
    }

    /// Small fliers come out near players.
    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        if let HostSide::Server(host) = host {
            flutter::spawn(host, event.level);
            aquatic::spawn(host, event.level);
        }
    }

    /// An empty glass jar catches a registered creature, a water bucket a water creature (before the mods' own
    /// right-click). Both sides answer, so the client neither trades with it nor tries the off hand.
    fn entity_interact(&self, host: HostSide, event: &mut EntityInteractEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Server(host) => {
                (jar::catch(host, event) || aquatic::catch(host, event)).then_some(InteractionResult::Success)
            }
            HostSide::Client(host) => {
                (jar::catches(&*host, event) || aquatic::catches(&*host, event)).then_some(InteractionResult::Success)
            }
        }
    }

    /// Water creatures never drown (`aquatic`).
    fn living_breathe(&self, _: &dyn LoopContext, event: &mut LivingBreatheEvent<'_>) {
        aquatic::breathe(event);
    }

    /// The operators' `/bestiary`, to check its pages.
    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        bestiary::commands(event.commands);
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        if bestiary::perform(host, event) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn tab_complete(&self, _: &mut dyn ServerHost, event: &mut TabCompleteEvent<'_>) {
        bestiary::complete(event);
    }

    /// A creature that fights back takes whoever hit it as its target (`anger`).
    fn living_incoming_damage(&self, _: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
        if let (Ok(entity), Ok(by)) = (u32::try_from(event.entity), u32::try_from(event.source.causing)) {
            anger::hit(event.kind, entity, by);
        }
        Flow::Continue
    }

    /// The crosshair finds a creature by its outline (`pick`).
    fn client_pick(&self, host: &mut dyn ClientHost, event: &mut ClientPickEvent<'_>) {
        pick::pick(&*host, event);
    }

    /// The glowing creatures' lights (`glow`).
    fn visuals(&self, _: &dyn ClientHost, event: &mut VisualsEvent<'_>) {
        glow::visuals(event);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        bestiary::draw(host, event);
        whistle::draw(host, event);
    }

    /// The whistle's key: a tap, or held for its wheel (`whistle`).
    /// Leaving a server: a bestiary transfer cut off is dropped (`bestiary`).
    fn client_player_logging_out(&self, _: &mut dyn ClientHost, _: &mut ClientPlayerLoggingOutEvent) {
        bestiary::disconnected();
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        whistle::client_tick(host);
        ride::client_tick(host);
    }

    fn screen_closing(&self, host: &dyn ClientHost, _: &mut ScreenClosingEvent<'_>) {
        whistle::closing(host);
    }

    /// The wheel over the book's lists scrolls them.
    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if bestiary::scrolled(host, event.screen, event.scroll[1]) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if whistle::clicked(host, event.button) || bestiary::clicked(host, event) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    /// The series' tab shows the glass jar only when a mod uses it, followed by a jar holding each creature it catches,
    /// and the incubator only when a mod lays eggs (common/SPECS.md §3.3, §3.21).
    fn build_creative_mode_tab_contents(&self, host: HostSide, event: &mut BuildCreativeModeTabContentsEvent<'_>) {
        if event.tab != "creature:creature" {
            return;
        }
        let host: &dyn Host = match &host {
            HostSide::Server(h) => &**h,
            HostSide::Client(h) => &**h,
        };
        if !incubator::used() {
            let _ = event.edit.remove_if(host, CreativeTabVisibility::Both, |s| {
                hand::is(host, s, incubator::ITEM)
            });
        }
        if !jar::used() {
            let _ = event
                .edit
                .remove_if(host, CreativeTabVisibility::Both, |s| hand::is(host, s, jar::ITEM));
            return;
        }
        jar::fill_tab(host, event.edit);
    }

    /// Our creatures' own boxes.
    fn entity_size(&self, host: &dyn Host, event: &mut EntitySizeEvent<'_>) {
        mob::size(host, event);
    }

    /// Our creatures lose their template's goals for their mod's own.
    fn entity_join_level(&self, host: &mut dyn ServerHost, event: &mut EntityJoinLevelEvent<'_>) -> Flow {
        if mob::is_ours(event.kind)
            && let Some(m) = host.entity(event.entity).and_then(|e| host.mob(e))
        {
            mob::clear_template_goals(host, m, aquatic::is(event.kind));
        }
        Flow::Continue
    }

    /// Monsters leave our creatures alone: a target change onto one of them is cancelled.
    fn living_change_target(&self, host: &dyn Host, event: &mut LivingChangeTargetEvent<'_>) -> Flow {
        let Some(target) = *event.new_target else {
            return Flow::Continue;
        };
        let kind = |e: mod_api::EntityRef| e.kind(host).map(|k| k.id(host));
        match (kind(event.mob.entity()), kind(target.entity())) {
            (Some(entity), Some(target)) if mob::spared(&entity, &target) => Flow::Cancel,
            _ => Flow::Continue,
        }
    }
}
