//! Sunny Evolution for Sunrise: solarium ores and four material tiers, the energy vault multiblock, wireless energy
//! nodes, fusion crafting, a combustion generator and mob grinder, and modular energy tools and armour.
//!
//! `logic` holds every rule of the behaviour spec over small world views (unit-tested against tests.md); `game`
//! is the Sunrise side that reads and changes the world.

pub mod logic;
mod game;

use mod_api::*;

#[derive(Default)]
struct Mod;

fn host_of<'a>(host: &'a HostSide<'_>) -> &'a dyn Host {
    match host {
        HostSide::Server(h) => &**h,
        HostSide::Client(h) => &**h,
    }
}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        game::register(r);
    }

    /// Modular items' enchantability from the config (12-config `enchantability`).
    fn modify_default_components(&self, _context: &dyn DataLoadContext, event: &mut ModifyDefaultComponentsEvent<'_>) {
        game::items::default_components(event.item, event.components);
    }

    /// The reactor screen learns which component it was opened from.
    fn menu_extra_data(&self, _host: &mut dyn ServerHost, event: &mut MenuExtraDataEvent<'_>) -> Option<Vec<u8>> {
        game::reactor::extra_data(event.player, event.menu)
    }

    /// The solarium chest's window is filled once it is installed (11).
    fn player_container_open(&self, host: &mut dyn ServerHost, event: &mut PlayerContainerOpenEvent<'_>) {
        game::chest::opened(host, event.player, event.menu_type, event.menu);
    }

    /// A steady spawner's Corona+ mobs stay for 600 ticks (Q47).
    fn mob_despawn(&self, host: &dyn Host, event: &mut MobDespawnEvent<'_>) {
        game::spawner::mob_despawn(host, event);
    }

    /// Sneak + left-click on a placed item turns a stack or toggles tool mode instead of breaking it (11).
    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
        if game::placed::left_click(host, event.pos) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn server_starting(&self, host: &mut dyn ServerHost, _event: &mut ServerStartingEvent) {
        game::load_config(&*host);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, _event: &mut ServerTickEvent<'_>) {
        game::util::item_ids(&*host);
        game::server_tick(host);
        game::combat::arrows_tick(host);
        game::ender::tick(host);
        game::armour::dragon_watch(host);
    }

    fn screen_char_typed_pre(&self, _host: &mut dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if game::displacer_ui::char_typed(event.c) || game::grinder_ui::char_typed(event.c) || game::devices_ui::char_typed(event.c) {
            return Flow::Cancel;
        }
        game::ui::char_typed(event.c);
        if game::config_ui::typed_char(event.c) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_key_pressed_pre(&self, _host: &mut dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if game::displacer_ui::key_pressed(event.key) || game::grinder_ui::key_pressed(event.key) || game::devices_ui::key_pressed(event.key) {
            return Flow::Cancel;
        }
        game::ui::key_pressed(event.key);
        if game::config_ui::screen_key(event.screen, event.key, event.modifiers) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_mouse_button_pressed_pre(&self, host: &mut dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if game::ui::hud_editor_pressed(event.screen, event.button)
            || game::colour_ui::mouse_pressed(host, event.screen, event.button, event.modifiers)
            || game::config_ui::mouse_pressed(host, event.screen, event.button, event.modifiers) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_button_released_pre(&self, host: &mut dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        if game::ui::hud_editor_released(event.screen)
            || game::displacer_ui::mouse_released(event.screen, event.button)
            || game::colour_ui::mouse_released(host, event.screen, event.button, event.modifiers)
            || game::config_ui::mouse_released(host, event.screen, event.button, event.modifiers) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_dragged_pre(&self, host: &mut dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if game::ui::hud_editor_dragged(event.screen)
            || game::displacer_ui::mouse_dragged(event.screen, event.button)
            || game::colour_ui::mouse_dragged(host, event.screen, event.button, event.delta)
            || game::config_ui::mouse_dragged(host, event.screen, event.button, event.delta) { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_mouse_scrolled_pre(&self, host: &mut dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if game::displacer_ui::mouse_scrolled(event.screen, event.scroll[1])
            || game::extractor::mouse_scrolled(event.screen, event.scroll[1])
            || game::grinder_ui::mouse_scrolled(host, event.screen, event.scroll[1])
        {
            return Flow::Cancel;
        }
        if game::config_ui::mouse_scrolled(host, event.screen, event.scroll, event.modifiers) { Flow::Cancel } else { Flow::Continue }
    }

    /// Sneak + mouse wheel with an advanced displacer in the main hand moves its selection, not the hotbar (10).
    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        if game::displacer::mouse_scrolling(host, event.scroll[1]) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// The paired displacer record is saved before the world closes; the session's displacer state is dropped.
    fn server_stopping(&self, host: &mut dyn ServerHost, _event: &mut ServerStoppingEvent) {
        game::displacer::stopping(host);
        game::displacer_portal::forget();
    }

    fn client_player_logging_out(&self, _host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingOutEvent) {
        game::displacer_fx::forget();
    }

    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        game::block_drops(level, event);
        Flow::Continue
    }

    /// Modular tools, chestpieces and capacitors on the ground never despawn and only the void destroys them.
    fn entity_join_level(&self, host: &mut dyn ServerHost, event: &mut EntityJoinLevelEvent<'_>) -> Flow {
        game::despawn::item_joined(host, event.kind, event.subject);
        Flow::Continue
    }

    /// The killer's junk filter also destroys matching mob drops.
    fn living_drops(&self, host: &mut dyn ServerHost, event: &mut LivingDropsEvent<'_>) -> Flow {
        // Warden withers drop nothing (no nether star; vanilla XP stays, 09).
        if game::warden::is_warden_wither(host, event.entity) {
            event.drops.clear();
            return Flow::Continue;
        }
        // A soul from a Reaper kill (11), before the junk filter sees the drops.
        game::souls::living_drops(host, event);
        if let Some(uuid) = event.player
            && let Some(p) = host.player(uuid)
            && let Some(tool) = game::util::main_hand(&*host, p)
        {
            game::combat::junk_filter(Some(&tool), event.drops);
        }
        Flow::Continue
    }

    /// Energy arrows: our own hit rules, shrapnel and shield breaking (07 "Energy arrow").
    /// A displacer in the main hand sends a left-clicked entity away instead of hitting it (10).
    fn attack_entity(&self, host: &mut dyn ServerHost, event: &mut AttackEntityEvent<'_>) -> Flow {
        // The Eclipse Warden's puppets: our own hit rules (09).
        if game::warden::attack(host, event.entity) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        if game::displacer::attack(host, event.entity, event.kind) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn projectile_impact(&self, host: &mut dyn ServerHost, event: &mut ProjectileImpactEvent<'_>) -> Flow {
        if game::warden::projectile_hit(host, event) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        if game::combat::arrow_impact(host, event) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// The shield bubble: its quads prepared with the frame's buffers...
    fn register_particle_providers(&self, _context: &RegistrationContext, event: &mut RegisterParticleProvidersEvent<'_>) {
        game::particle_fx::register_providers(event);
        game::displacer_fx::register_providers(event);
        game::warden_fx::register_providers(event);
        game::devices_fx::register_providers(event);
    }

    /// The Eclipse Warden, its crystals and its projectile (general entities) draw only through their renderers.
    fn register_entity_renderers(&self, _context: &RegistrationContext, event: &mut RegisterEntityRenderersEvent<'_>) {
        game::warden_fx::register_renderers(event);
    }

    /// The warden's boss bar leaves room for its shield strip and crystal counter (14).
    fn customize_boss_event_progress(&self, _host: &dyn ClientHost, event: &mut CustomizeBossEventProgressEvent<'_>) -> Flow {
        game::warden_fx::boss_bar(event.bar, event.x, event.y, &mut event.increment);
        Flow::Continue
    }

    fn register_render_pipelines(&self, _context: &RegistrationContext, event: &mut RegisterRenderPipelinesEvent<'_>) {
        game::vault_fx::register_pipelines(event);
        game::reactor_fx::register_pipelines(event);
        game::warden_fx::register_pipelines(event);
    }

    fn client_resources_reloaded(&self, _context: &dyn ClientReloadHost, _event: &mut ClientResourcesReloadedEvent) {
        game::vault_fx::forget();
        game::reactor_fx::forget();
        game::warden_fx::forget();
        game::spawner::resources_reloaded();
    }

    fn prepare_render_buffers(&self, host: &dyn ClientHost, event: &mut PrepareRenderBuffersEvent<'_>) {
        game::combat::shield_bubble(host, event);
        game::vault_fx::prepare(host, event);
        game::reactor_fx::prepare(host, event);
        game::warden_fx::prepare(host, event);
        game::guide_fx::prepare(event);
    }

    /// ...and drawn after translucent blocks.
    fn render_level_stage(&self, _host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        game::combat::shield_bubble_draw(event);
        game::vault_fx::draw(event);
        game::reactor_fx::draw(event);
        game::warden_fx::draw(event);
        game::guide_fx::draw(event);
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        game::reactor_fx::screen_flash(host, event.draw);
        game::ui::hud(host, event.draw);
        game::displacer::hud(host, event.draw);
        game::warden_fx::hud(host, event.draw);
    }

    /// The HUD editor, the mod's own screen.
    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        game::ui::hud_editor_render(host, event.draw, event.screen);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        game::util::remember_config_dir(&*host);
        game::ui::client_tick(host);
        game::displacer_ui::client_tick(host);
        game::magnet::client_tick(host);
        game::displacer_fx::client_tick(host);
        game::placed::client_tick(host);
        game::particle_fx::client_tick(host);
        game::reactor_fx::client_tick(host);
        game::warden_fx::client_tick(host);
        game::devices_fx::client_tick(host);
        game::sky::client_tick(host);
        game::devices_ui::client_tick(host);
    }

    fn tags_updated(&self, _context: &dyn ReloadContext, _event: &mut TagsUpdatedEvent) {
        game::fusion::forget();
    }

    /// Modular tools' mining speed (07 "Mining speed").
    fn player_break_speed(&self, mut host: HostSide, event: &mut PlayerBreakSpeedEvent) -> Flow {
        let player = match &mut host {
            HostSide::Server(h) => {
                let uuid = h.entity(event.player).and_then(|e| e.uuid(&mut **h));
                uuid.and_then(|u| h.player(u))
            }
            HostSide::Client(h) => h.local_player(),
        };
        let h = host_of(&host);
        game::util::item_ids(h);
        // A melting core cannot be mined (S28).
        if game::reactor::unbreakable_now(h, event.pos) || game::warden::unbreakable_now(h, event.pos) {
            event.new_speed = 0.0;
            return Flow::Continue;
        }
        if let Some(player) = player
            && let Some(speed) = game::items::break_speed_event(h, player, event)
        {
            event.new_speed = speed;
        }
        Flow::Continue
    }

    /// Attack damage and speed of modular weapons (07 "Tool and weapon stats").
    fn item_attribute_modifier(&self, event: &mut ItemAttributeModifierEvent<'_>) {
        game::items::attribute_modifiers(event);
    }

    /// Each block broken with a modular tool costs 256 E.
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        // The eclipse crystal stays while its warden is undefeated, even in creative (09: it puts itself back).
        if game::warden::unbreakable_now(&*host, event.pos) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        if let Some(p) = host.players().acting_player()
            && let Some(player) = p.entity().uuid(host)
        {
            game::items::block_broken(host, player);
            game::items::area_mine(host, player, event.pos, event.state);
        }
        Flow::Continue
    }

    /// The chestpiece shield and undying's invulnerability (07 "Shield", "Undying").
    fn living_incoming_damage(&self, level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
        // The reactor's large explosion bypasses armour, protection, resistance, shields and the cooldown (08).
        if game::reactor::fusion_damage(event.source.damage_type, &mut event.container) {
            return Flow::Continue;
        }
        // The warden's damage types ignore armour, Protection, Resistance and the hurt cooldown (09); the modular
        // shield below still takes them, as armour-bypassing.
        game::warden::strip(event.source.damage_type, &mut event.container);
        if game::armour::incoming(&*level, event.entity, event.source.damage_type, &mut event.container) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// Chestpiece jump boost (07 "Jump").
    fn living_jump(&self, _context: &dyn LoopContext, event: &mut LivingJumpEvent<'_>) {
        game::tooluse::jump(event.entity, &mut event.velocity);
    }

    /// Jump modules shorten falls by 2 x J.
    fn living_fall(&self, _context: &dyn LoopContext, event: &mut LivingFallEvent<'_>) -> Flow {
        game::tooluse::fall(event.entity, &mut event.distance);
        Flow::Continue
    }

    /// Undying saves the wearer from death (not from our own kill damage or the void).
    fn living_death(&self, host: &mut dyn ServerHost, event: &mut LivingDeathEvent<'_>) -> Flow {
        if game::armour::death(host, event.entity, event.source.damage_type) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        game::armour::dragon_death(host, event.entity, event.kind);
        Flow::Continue
    }
}
