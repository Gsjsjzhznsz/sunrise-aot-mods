//! Creation of damage and heal indicators from observed health changes.
//!
//! This module keeps the original mod's check order, formatting, spawn jitter,
//! and per-event random draw order. Rendering is handled elsewhere from the
//! resulting [`Indicator`] values.

use crate::animation::IndicatorAnimation;
use crate::config::{Config, SourceKind};
use crate::rng::Rng;
use crate::text::{self, StyledSpan};
use crate::tracker::HealthChange;

use std::f64::consts::PI;

/// Whether an indicator shows damage or healing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IndicatorKind {
    Damage { critical: bool },
    Heal,
}

/// A live indicator attached to an entity id.
#[allow(dead_code)]
#[derive(Clone, Debug)]
pub struct Indicator {
    pub entity_id: u64,
    pub kind: IndicatorKind,
    pub spans: Vec<StyledSpan>,
    pub animation: IndicatorAnimation,
    pub shadow: bool,
    pub background: bool,
    pub render_in_front: bool,
    pub render_distance: u32,
}

/// Calculates the spawn point around an entity.
///
/// This mirrors `DamageRenderer.java`, including the original's unusual use of
/// the azimuth angle for the Y offset.
pub fn spawn_position(
    entity: [f64; 3],
    bounding_box_height: f64,
    offset: f32,
    rng: &mut Rng,
) -> [f64; 3] {
    let start_y = entity[1] + bounding_box_height * 0.85;
    let radius = 0.2 + rng.next_f32() * 0.3;
    let u = rng.next_f32();
    let v = rng.next_f32();
    let theta = 2.0 * PI * u as f64;
    let phi = (2.0 * v as f64 - 1.0).acos();

    [
        entity[0] + offset as f64 * (radius as f64 * phi.sin() * theta.cos() * 1.5),
        start_y + offset as f64 * (radius as f64 * phi.sin() * theta.sin()),
        entity[2] + offset as f64 * (radius as f64 * phi.cos()),
    ]
}

/// Builds an indicator from a health change, or `None` if settings hide it.
#[allow(clippy::too_many_arguments)]
pub fn create_indicator(
    change: HealthChange,
    config: &Config,
    entity_id: u64,
    entity_position: [f64; 3],
    bounding_box_height: f64,
    is_self: bool,
    seed: u64,
) -> Option<Indicator> {
    if config.disable_self && is_self {
        return None;
    }

    let (kind, template, placeholder, amount, animation_kind, lifetime, offset, scale) =
        match change {
            HealthChange::Damage {
                amount,
                source,
                critical,
            } => {
                if !config.damage_enable || !source.matches(config.damage_source) {
                    return None;
                }
                (
                    IndicatorKind::Damage { critical },
                    if critical {
                        config.crit_damage_format.as_str()
                    } else {
                        config.damage_format.as_str()
                    },
                    "{dmg}",
                    amount,
                    config.damage_animation,
                    config.damage_lifetime,
                    config.damage_offset,
                    config.damage_scale,
                )
            }
            HealthChange::Heal { amount } => {
                if !config.heal_enable {
                    return None;
                }
                (
                    IndicatorKind::Heal,
                    config.heal_format.as_str(),
                    "{heal}",
                    amount,
                    config.heal_animation,
                    config.heal_lifetime,
                    config.heal_offset,
                    config.heal_scale,
                )
            }
        };

    if !config.enable_indicator || !amount.is_finite() || amount <= 0.0 {
        return None;
    }

    let mut rng = Rng::new(seed);
    let position = spawn_position(entity_position, bounding_box_height, offset, &mut rng);
    let formatted = text::fill_template(
        template,
        placeholder,
        &text::format_amount(amount, config.decimal_places),
    );
    let spans = text::parse_color_codes(&formatted);
    let animation = IndicatorAnimation::new(animation_kind, lifetime, scale, position, &mut rng);

    Some(Indicator {
        entity_id,
        kind,
        spans,
        animation,
        shadow: config.shadow,
        background: config.background,
        render_in_front: config.render_in_front,
        render_distance: config.render_distance,
    })
}

/// Converts a source entity's relationship to the local player into the filter enum.
#[allow(dead_code)]
pub fn source_kind(is_local_player: bool, is_player: Option<bool>) -> SourceKind {
    match (is_local_player, is_player) {
        (true, _) => SourceKind::LocalPlayer,
        (false, Some(true)) => SourceKind::Player,
        (false, Some(false)) => SourceKind::Other,
        (false, None) => SourceKind::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> Config {
        Config::default()
    }

    fn damage(source: SourceKind) -> HealthChange {
        HealthChange::Damage {
            amount: 3.0,
            source,
            critical: false,
        }
    }

    #[test]
    fn spawn_position_stays_within_the_original_jitter_limits() {
        let mut rng = Rng::new(123);
        let position = spawn_position([0.0, 0.0, 0.0], 2.0, 1.0, &mut rng);
        assert!((1.2..2.2).contains(&position[1]));
        assert!(position[0].abs() <= 0.75 + f64::EPSILON);
        assert!(position[2].abs() <= 0.5 + f64::EPSILON);
    }

    #[test]
    fn self_indicators_can_be_disabled() {
        assert!(
            create_indicator(
                damage(SourceKind::None),
                &config(),
                1,
                [0.0; 3],
                1.0,
                true,
                0,
            )
            .is_none()
        );
    }

    #[test]
    fn source_filter_hides_unwanted_damage() {
        let mut config = config();
        config.damage_source = crate::config::DamageSourceFilter::Player;
        assert!(
            create_indicator(
                damage(SourceKind::None),
                &config,
                1,
                [0.0; 3],
                1.0,
                false,
                0,
            )
            .is_none()
        );
        assert!(
            create_indicator(
                damage(SourceKind::Player),
                &config,
                1,
                [0.0; 3],
                1.0,
                false,
                0,
            )
            .is_some()
        );
    }

    #[test]
    fn critical_damage_uses_the_bold_red_template() {
        let indicator = create_indicator(
            HealthChange::Damage {
                amount: 2.0,
                source: SourceKind::None,
                critical: true,
            },
            &config(),
            1,
            [0.0; 3],
            1.0,
            false,
            0,
        )
        .unwrap();
        assert_eq!(indicator.kind, IndicatorKind::Damage { critical: true });
        assert_eq!(indicator.spans.len(), 1);
        assert_eq!(indicator.spans[0].text, "-2.0");
        assert!(indicator.spans[0].style.bold);
    }

    #[test]
    fn healing_uses_the_green_template() {
        let indicator = create_indicator(
            HealthChange::Heal { amount: 1.5 },
            &config(),
            1,
            [0.0; 3],
            1.0,
            false,
            0,
        )
        .unwrap();
        assert_eq!(indicator.kind, IndicatorKind::Heal);
        assert_eq!(indicator.spans[0].text, "+1.5");
    }

    #[test]
    fn source_kind_maps_local_and_other_players() {
        assert_eq!(source_kind(true, None), SourceKind::LocalPlayer);
        assert_eq!(source_kind(false, Some(true)), SourceKind::Player);
        assert_eq!(source_kind(false, Some(false)), SourceKind::Other);
        assert_eq!(source_kind(false, None), SourceKind::None);
    }
}
