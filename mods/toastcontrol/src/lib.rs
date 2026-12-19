//! A client-only admission filter. No game patches, world state, or network access.
use mod_api::{
    ClientHost, Flow, Hooks, Registrar, RegistrationContext, SettingSpec, ToastAddEvent, ToastKind,
};

#[derive(Default)]
struct ToastControl;

#[derive(Clone, Copy)]
struct Filter {
    key: &'static str,
    default: bool,
}

impl Filter {
    const fn new(key: &'static str, default: bool) -> Self {
        Self { key, default }
    }

    fn enabled(self, read: &impl Fn(&str) -> Option<bool>) -> bool {
        read(self.key).unwrap_or(self.default)
    }
}

const ALL: Filter = Filter::new("block_all", false);
const STANDARD: Filter = Filter::new("block_standard", false);
const ADVANCEMENT: Filter = Filter::new("block_advancements", true);
const RECIPE: Filter = Filter::new("block_recipes", true);
const TUTORIAL: Filter = Filter::new("block_tutorial", true);
const SYSTEM: Filter = Filter::new("block_system", false);
const OTHER: Filter = Filter::new("block_other", false);
const FILTERS: [Filter; 7] = [ALL, STANDARD, ADVANCEMENT, RECIPE, TUTORIAL, SYSTEM, OTHER];

fn blocks(kind: ToastKind, read: impl Fn(&str) -> Option<bool>) -> bool {
    if ALL.enabled(&read) {
        return true;
    }
    let filter = match kind {
        ToastKind::Advancement => ADVANCEMENT,
        ToastKind::Recipe => RECIPE,
        ToastKind::Tutorial => TUTORIAL,
        ToastKind::System => SYSTEM,
        _ => return OTHER.enabled(&read),
    };
    STANDARD.enabled(&read) || filter.enabled(&read)
}

#[mod_api::horizon_mod]
impl Hooks for ToastControl {
    fn register(&self, registrar: &mut dyn Registrar, _: &RegistrationContext) {
        for Filter { key, default } in FILTERS {
            let label = format!("toastcontrol.setting.{key}");
            registrar
                .register_setting(
                    SettingSpec::toggle(key, &label, default).tooltip(format!("{label}.tooltip")),
                )
                .expect("Toast Control setting keys must be valid and unique");
        }
    }

    fn toast_add(&self, host: &dyn ClientHost, event: &mut ToastAddEvent<'_>) -> Flow {
        if host.on("toastcontrol") && blocks(event.kind, |key| host.setting_bool(key)) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KINDS: [ToastKind; 5] = [
        ToastKind::Advancement,
        ToastKind::Recipe,
        ToastKind::Tutorial,
        ToastKind::System,
        ToastKind::Other,
    ];

    #[test]
    fn defaults_match_toast_control() {
        assert_eq!(
            KINDS.map(|kind| blocks(kind, |_| None)),
            [true, true, true, false, false]
        );
    }

    #[test]
    fn each_family_can_be_changed_independently() {
        for (index, filter) in [ADVANCEMENT, RECIPE, TUTORIAL, SYSTEM, OTHER]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                KINDS.map(|kind| blocks(kind, |key| Some(key == filter.key))),
                std::array::from_fn(|candidate| candidate == index),
            );
        }
        assert!(!blocks(ToastKind::Recipe, |key| (key == RECIPE.key)
            .then_some(false)));
    }

    #[test]
    fn global_filters_override_individual_preferences() {
        let block = |filter: Filter| KINDS.map(|kind| blocks(kind, |key| Some(key == filter.key)));
        assert_eq!(block(ALL), [true; 5]);
        assert_eq!(block(STANDARD), [true, true, true, true, false]);
    }
}
