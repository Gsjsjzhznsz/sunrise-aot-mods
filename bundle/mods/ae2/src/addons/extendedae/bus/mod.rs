//! The Extended Import and Export Buses: AE2's I/O buses at 8x the items a run (upstream `ex_import_bus_part`, `ex_export_bus_part`).

use crate::api::hosts::{HostKind, HostSpec};
use mod_api::{Registrar, RegistrationContext};

/// Upstream `EPPConfig.busSpeed` default: the multiplier on AE2's items per run.
pub(crate) const BUS_SPEED: u32 = 8;

fn import_spec() -> HostSpec {
    HostSpec::new(crate::addons::extendedae::EX_IMPORT_BUS_PART, HostKind::ImportBus).with_speed(BUS_SPEED)
}

fn export_spec() -> HostSpec {
    HostSpec::new(crate::addons::extendedae::EX_EXPORT_BUS_PART, HostKind::ExportBus).with_speed(BUS_SPEED)
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    for spec in [import_spec(), export_spec()] {
        if let Err(e) = crate::api::hosts::register_host(r, spec) {
            panic!("extendedae: register_host {}: {e:?}", spec.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::extendedae::{EX_EXPORT_BUS_PART, EX_IMPORT_BUS_PART};

    #[test]
    fn specs_are_ae2_buses_at_8x() {
        assert_eq!(BUS_SPEED, 8);
        assert_eq!(import_spec(), HostSpec::new(EX_IMPORT_BUS_PART, HostKind::ImportBus).with_speed(8));
        assert_eq!(export_spec(), HostSpec::new(EX_EXPORT_BUS_PART, HostKind::ExportBus).with_speed(8));
        assert_eq!(import_spec().menu, None);
        assert_eq!(export_spec().menu, None);
    }

    #[test]
    fn buses_have_no_slot_count() {
        assert_eq!(crate::api::hosts::host_slots(EX_IMPORT_BUS_PART), None);
        assert_eq!(crate::api::hosts::host_slots(EX_EXPORT_BUS_PART), None);
    }
}
