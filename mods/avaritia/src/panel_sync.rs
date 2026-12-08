//! The recipe viewer uses the joining server's startup configuration.
//!
//! The payload and the server's configuration task are always registered, so every Avaritia client and server agree
//! on the channel whichever JEI a build links. Only reading it back ([`client_config`]) is the recipe cards' (either
//! JEI route; built for tests too).

use crate::config::{self, Config};
use mod_api::wire::{Reader, Writer};
use mod_api::*;
use std::sync::{Arc, Mutex};

const CHANNEL: &str = "avaritia:panel_config";
const SWITCHES: [&str; 10] = [
    "copper", "tin", "silver", "lead", "steel", "nickel", "enderium", "metallurgy", "numanuma", "darksteel",
];

static SERVER_CONFIG: Mutex<Option<PanelConfig>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq, Wire)]
struct PanelConfig {
    cost_modifier: i32,
    cost_multiplier: i32,
    switches: u16,
}

impl PanelConfig {
    fn snapshot(config: &Config) -> Self {
        let mut switches = 0;
        for (bit, name) in SWITCHES.iter().enumerate() {
            if config.option(name) == Some(true) {
                switches |= 1 << bit;
            }
        }
        Self { cost_modifier: config.cost_modifier, cost_multiplier: config.cost_multiplier, switches }
    }

    #[cfg(any(test, feature = "jei", avaritia_builtin_jei))]
    fn apply(self, config: &mut Config) {
        config.cost_modifier = self.cost_modifier;
        config.cost_multiplier = self.cost_multiplier;
        for (bit, name) in SWITCHES.iter().enumerate() {
            *config.option_mut(name).expect("known panel option") = self.switches & (1 << bit) != 0;
        }
    }
}

#[cfg(any(test, feature = "jei", avaritia_builtin_jei))]
pub(crate) fn client_config() -> Config {
    let mut config = config::current().clone();
    if let Some(server) = *SERVER_CONFIG.lock().unwrap() {
        server.apply(&mut config);
    }
    config
}

/// The last server's config no longer applies: on a disconnect, and when a join reaches configuration (another
/// server, a transfer), so a server that sends none (a vanilla one) leaves the viewer on the client's own config.
pub(crate) fn disconnect() {
    *SERVER_CONFIG.lock().unwrap() = None;
}

pub(crate) fn register(registrar: &mut dyn Registrar) {
    registrar.payload_handlers().registrar("1").optional().configuration_to_client(
        PayloadId(CHANNEL.into()),
        Some(Arc::new(ReceivePanelConfig)),
    );
}

struct ReceivePanelConfig;

impl IPayloadHandler for ReceivePanelConfig {
    fn handle(&self, payload: PayloadBytes, _context: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let received = Reader::decode(&payload.0).map_err(|error| PayloadHandleError::Failed(error.to_string()))?;
        *SERVER_CONFIG.lock().unwrap() = Some(received);
        Ok(())
    }
}

pub(crate) fn register_task(host: &dyn ServerHost, event: &mut RegisterConfigurationTasksEvent<'_>) {
    let channel = PayloadId(CHANNEL.into());
    if event.connection.has_channel(host, &channel) {
        event.register(SendPanelConfig(Identifier::parse(CHANNEL).expect("valid channel identifier"), channel));
    }
}

struct SendPanelConfig(Identifier, PayloadId);

impl ConfigurationTask for SendPanelConfig {
    fn task_type(&self) -> &Identifier {
        &self.0
    }

    fn start(&mut self, host: &mut dyn ServerHost, context: &mut ConfigurationTaskContext<'_>) {
        let mut bytes = Writer::new();
        bytes.put(&PanelConfig::snapshot(config::current()));
        // Configuration sends publish before the peer enters play and JEI sees its recipes.
        // A refused send leaves the viewer using the client's own config.
        let _ = context.send_payload(host, &self.1, PayloadBytes(bytes.into_bytes()));
        context.finish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_payload_overrides_all_panel_options_and_preserves_unrelated_options() {
        let mut server = Config::default();
        let mut local = Config::default();
        local.fractured = true;
        for (bit, name) in SWITCHES.iter().enumerate() {
            let enabled = bit % 2 == 0;
            *server.option_mut(name).unwrap() = enabled;
            *local.option_mut(name).unwrap() = !enabled;
        }
        server.cost_modifier = -1;
        server.cost_multiplier = i32::MAX;
        let mut bytes = Writer::new();
        bytes.put(&PanelConfig::snapshot(&server));
        let bytes = bytes.into_bytes();
        let received: PanelConfig = Reader::decode(&bytes).unwrap();
        assert!(Reader::decode::<PanelConfig>(&bytes[..bytes.len() - 1]).is_err());
        received.apply(&mut local);
        assert_eq!(PanelConfig::snapshot(&local), PanelConfig::snapshot(&server));
        for name in SWITCHES {
            assert_eq!(local.option(name), server.option(name), "{name}");
        }
        assert!(local.fractured);
        assert_eq!(local.compressor_cost(608), i32::MAX);
    }

    #[test]
    fn forgetting_the_server_puts_the_clients_own_config_back() {
        let mut server = Config::default();
        server.cost_modifier = 77;
        *SERVER_CONFIG.lock().unwrap() = Some(PanelConfig::snapshot(&server));
        assert_eq!(client_config().cost_modifier, 77);
        disconnect();
        assert_eq!(client_config().cost_modifier, config::current().cost_modifier);
    }
}
