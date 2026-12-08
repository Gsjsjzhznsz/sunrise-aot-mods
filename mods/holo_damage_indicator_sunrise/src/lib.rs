//! Native Sunrise port of Holo Damage Indicator.
//!
//! Damage/heal observation, animation, text formatting, and settings live in
//! focused modules; Sunrise hooks at the edges read settings and feed the runtime.
use mod_api::{
    self, ClientDisconnectingEvent, ClientLevelUnloadEvent, ClientPacketEvent, ClientTickPostEvent,
    Config, ConfigFile, ConfigKind, ConfigLoadingEvent, ConfigReloadingEvent, CriticalHitEvent,
    EntityRef, EntityTickListenedEvent, EntityTickPostEvent, Flow, GuiLayerDrawEvent, HitHost,
    Hooks, HostSide, LivingDamagePostEvent, LivingHealEvent, LoopContext, LoopSide,
    RegisterConfigsEvent, RegisterGuiLayersEvent, Registrar, RegistrationContext, ServerHost,
    ServerStoppedEvent, ServerTickEvent,
};

mod animation;
mod client;
mod config;
mod formats;
mod indicator;
mod network;
mod render;
mod rng;
mod runtime;
mod server;
mod settings;
mod text;
mod tracker;

#[derive(Default)]
struct Mod;

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    fn register(&self, registrar: &mut dyn Registrar, _context: &RegistrationContext) {
        settings::register(registrar);
        // Raw (unnegotiated) so a server installation stays optional and vanilla
        // clients can still join. Clients with this mod read it in `client_packet`.
        registrar
            .payload_handlers()
            .registrar("1")
            .play_raw(network::payload_id(), None);
    }

    fn register_configs(&self, _host: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        event.configs.push(Config::new(
            settings::MOD_ID,
            ConfigKind::Client,
            formats::default_config_text(),
        ));
    }

    fn config_loading(&self, _host: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        load_config(event.config);
    }

    fn config_reloading(&self, _host: HostSide, event: &mut ConfigReloadingEvent<'_>) {
        load_config(event.config);
    }

    fn register_gui_layers(
        &self,
        context: &RegistrationContext,
        event: &mut RegisterGuiLayersEvent<'_>,
    ) {
        render::register_layer(context, event);
    }

    fn gui_layer_draw(&self, host: &dyn mod_api::ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        render::draw_layer(host, event);
    }

    fn client_tick_post(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut ClientTickPostEvent,
    ) {
        runtime::with(|runtime| {
            runtime.advance_tick();

            if host.local_player().is_none() {
                runtime.clear();
                return;
            }

            let config = settings::read(host);
            observe_local_health(host, runtime, &config);
            resolve_queued_heals(host, runtime, &config);
        });
    }

    fn entity_tick_listened(&self, _host: HostSide, event: &mut EntityTickListenedEvent) {
        event.listened = true;
    }

    fn entity_tick_post(&self, host: HostSide, event: &mut EntityTickPostEvent<'_>) {
        let HostSide::Client(host) = host else {
            return;
        };

        runtime::with(|runtime| {
            let config = settings::read(host);
            observe_tracked_entities(host, event, runtime, &config);
        });
    }

    fn living_heal(&self, context: &dyn LoopContext, event: &mut LivingHealEvent) -> Flow {
        if context.side() == LoopSide::Client {
            runtime::with(|runtime| runtime.queue_heal(event.entity as u64, event.amount));
        }
        Flow::Continue
    }

    fn client_packet(&self, host: &mut dyn mod_api::ClientHost, event: &mut ClientPacketEvent<'_>) {
        network::on_client_packet(host, event);
    }

    fn living_damage_post(&self, level: &mut dyn HitHost, event: &mut LivingDamagePostEvent<'_>) {
        server::on_living_damage_post(level, event);
    }

    fn critical_hit(&self, host: &mut dyn ServerHost, event: &mut CriticalHitEvent<'_>) {
        server::on_critical_hit(host, event);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        server::on_server_tick(host, event);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        let _ = runtime::with(|runtime| runtime.clear_server());
    }

    fn client_disconnecting(
        &self,
        _host: &dyn mod_api::ClientHost,
        _event: &mut ClientDisconnectingEvent,
    ) {
        clear_runtime();
    }

    fn client_level_unload(
        &self,
        _host: &mut dyn mod_api::ClientHost,
        _event: &mut ClientLevelUnloadEvent<'_>,
    ) {
        clear_runtime();
    }
}

fn clear_runtime() {
    let _ = runtime::with(|runtime| runtime.clear());
}

fn local_entity_id(host: &dyn mod_api::ClientHost) -> Option<u32> {
    host.local_player().map(|player| player.entity().id())
}

fn bounding_box_height(host: &dyn mod_api::ClientHost, entity: EntityRef) -> f64 {
    entity
        .bounding_box(host)
        .map(|[min, max]| (max[1] - min[1]).max(0.0))
        .unwrap_or(1.8)
}

/// The pinned client API exposes exact health only for the local player.
fn observe_local_health(
    host: &dyn mod_api::ClientHost,
    runtime: &mut runtime::Runtime,
    config: &config::Config,
) {
    let Some(player) = host.local_player() else {
        return;
    };
    let entity = player.entity();
    let Some(living) = host.living(entity) else {
        return;
    };
    let (Some(health), Some(max_health)) = (living.health(host), living.max_health(host)) else {
        return;
    };
    let Some(position) = entity.position(host) else {
        return;
    };

    runtime.observe_health(
        entity.id() as u64,
        health,
        max_health,
        config::SourceKind::None,
        config,
        position,
        bounding_box_height(host, entity),
        true,
    );
}

/// Other entities are polled in case the client can read their health; when it
/// cannot, their damage cannot be inferred from the pinned API.
fn observe_tracked_entities(
    host: &dyn mod_api::ClientHost,
    event: &EntityTickPostEvent<'_>,
    runtime: &mut runtime::Runtime,
    config: &config::Config,
) {
    let local_id = local_entity_id(host);

    for &id in event.entities {
        if Some(id) == local_id {
            continue;
        }
        let Some(entity) = host.entity(id) else {
            continue;
        };
        let Some(living) = host.living(entity) else {
            continue;
        };
        let (Some(health), Some(max_health)) = (living.health(host), living.max_health(host))
        else {
            continue;
        };
        let Some(position) = entity.position(host) else {
            continue;
        };

        runtime.observe_health(
            id as u64,
            health,
            max_health,
            config::SourceKind::None,
            config,
            position,
            bounding_box_height(host, entity),
            false,
        );
    }
}

/// `living_heal` has no host, so queue the amount and resolve it on the next tick.
fn resolve_queued_heals(
    host: &dyn mod_api::ClientHost,
    runtime: &mut runtime::Runtime,
    config: &config::Config,
) {
    let local_id = local_entity_id(host);

    for (entity_id, amount) in runtime.take_heals() {
        if Some(entity_id as u32) == local_id {
            // The local player's heal is already covered by the health delta.
            continue;
        }
        let Some(entity) = host.entity(entity_id as u32) else {
            continue;
        };
        let Some(position) = entity.position(host) else {
            continue;
        };

        runtime.observe(
            tracker::HealthChange::Heal { amount },
            config,
            entity_id,
            position,
            bounding_box_height(host, entity),
            false,
        );
    }
}

fn is_our_config(mod_id: &str, file: &str) -> bool {
    mod_id == settings::MOD_ID && file == format!("{}-client.toml", settings::MOD_ID)
}

fn load_config(config: &ConfigFile) {
    if is_our_config(&config.mod_id, &config.file) {
        formats::replace(&config.text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_own_client_config_is_accepted() {
        let file = format!("{}-client.toml", settings::MOD_ID);
        assert!(is_our_config(settings::MOD_ID, &file));
        assert!(!is_our_config("other_mod", &file));
        assert!(!is_our_config(settings::MOD_ID, "other-file.toml"));
    }
}
