//! Client settings for the port.
//!
//! Defaults, ranges, and enum orders mirror the original mod's `Config.java`.
//! Reading the values from Sunrise's settings host happens in `lib.rs`; the
//! plain types here are kept independent so they can be tested without the game.

/// Which damage sources may show an indicator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageSourceFilter {
    /// Damage caused by the local player (the original `SELF` option).
    SelfPlayer,
    /// Damage caused by any player.
    Player,
    /// All damage sources.
    All,
}

impl DamageSourceFilter {
    /// Index in the original enum's declaration order: `SELF, PLAYER, ALL`.
    pub const fn choice_index(self) -> usize {
        match self {
            Self::SelfPlayer => 0,
            Self::Player => 1,
            Self::All => 2,
        }
    }

    pub const fn from_choice_index(index: usize) -> Self {
        match index {
            0 => Self::SelfPlayer,
            1 => Self::Player,
            _ => Self::All,
        }
    }
}

/// Animation presets shared by damage and healing indicators.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationKind {
    Stationary,
    Rise,
    Arc,
    ZoomOut,
}

impl AnimationKind {
    /// Index in the original enum's declaration order:
    /// `STATIONARY, RISE, ARC, ZOOM_OUT`.
    pub const fn choice_index(self) -> usize {
        match self {
            Self::Stationary => 0,
            Self::Rise => 1,
            Self::Arc => 2,
            Self::ZoomOut => 3,
        }
    }

    pub const fn from_choice_index(index: usize) -> Self {
        match index {
            0 => Self::Stationary,
            1 => Self::Rise,
            2 => Self::Arc,
            _ => Self::ZoomOut,
        }
    }
}

/// Origin of a damage event, used by [`DamageSourceFilter`].
///
/// The pinned client API cannot identify a damage source, so only `None` is
/// constructed while observing clients. The other variants are kept for parity
/// with the original logic and for a future server-assisted port.
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    /// Environmental or unknown damage with no causing entity.
    None,
    /// Damage caused by a player other than the local player.
    Player,
    /// Damage caused by the local player.
    LocalPlayer,
    /// Damage caused by a non-player entity.
    Other,
}

impl SourceKind {
    /// Stable index sent in the server-assist payload.
    pub const fn to_payload(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Player => 1,
            Self::LocalPlayer => 2,
            Self::Other => 3,
        }
    }

    /// Decodes a server-assist index, treating unknown values as no source.
    pub const fn from_payload(index: u8) -> Self {
        match index {
            1 => Self::Player,
            2 => Self::LocalPlayer,
            3 => Self::Other,
            _ => Self::None,
        }
    }

    pub fn matches(self, filter: DamageSourceFilter) -> bool {
        match filter {
            DamageSourceFilter::All => true,
            DamageSourceFilter::Player => matches!(self, Self::Player | Self::LocalPlayer),
            DamageSourceFilter::SelfPlayer => matches!(self, Self::LocalPlayer),
        }
    }
}

/// All configurable values, collected from Sunrise client settings each tick.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    // General → Holograms.
    pub enable_indicator: bool,
    pub render_in_front: bool,
    pub shadow: bool,
    pub background: bool,
    pub disable_self: bool,
    pub render_distance: u32,
    pub decimal_places: u32,

    // Damage → Damage Appearance.
    pub damage_enable: bool,
    pub damage_source: DamageSourceFilter,
    pub damage_animation: AnimationKind,
    pub damage_format: String,
    pub crit_damage_format: String,
    pub damage_lifetime: u32,
    pub damage_offset: f32,
    pub damage_scale: f32,

    // Healing → Heal Appearance.
    pub heal_enable: bool,
    pub heal_format: String,
    pub heal_animation: AnimationKind,
    pub heal_lifetime: u32,
    pub heal_offset: f32,
    pub heal_scale: f32,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enable_indicator: true,
            render_in_front: true,
            shadow: true,
            background: false,
            disable_self: true,
            render_distance: 30,
            decimal_places: 1,

            damage_enable: true,
            damage_source: DamageSourceFilter::All,
            damage_animation: AnimationKind::ZoomOut,
            damage_format: "&c-{dmg}".to_owned(),
            crit_damage_format: "&c&l-{dmg}".to_owned(),
            damage_lifetime: 30,
            damage_offset: 1.0,
            damage_scale: 1.0,

            heal_enable: true,
            heal_format: "§a+{heal}".to_owned(),
            heal_animation: AnimationKind::Rise,
            heal_lifetime: 30,
            heal_offset: 1.0,
            heal_scale: 1.0,
        }
    }
}

/// Ranges used by the original config screen.
pub mod ranges {
    pub const RENDER_DISTANCE: (i64, i64) = (1, 128);
    pub const DECIMAL_PLACES: (i64, i64) = (0, 5);
    pub const LIFETIME: (i64, i64) = (0, 200);
    pub const OFFSET: (f64, f64) = (0.0, 5.0);
    pub const SCALE: (f64, f64) = (0.0, 5.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enum_orders_match_the_original() {
        assert_eq!(DamageSourceFilter::All.choice_index(), 2);
        assert_eq!(AnimationKind::ZoomOut.choice_index(), 3);
        assert_eq!(AnimationKind::from_choice_index(1), AnimationKind::Rise);
    }

    #[test]
    fn source_filter_matches_the_original_semantics() {
        assert!(SourceKind::None.matches(DamageSourceFilter::All));
        assert!(!SourceKind::None.matches(DamageSourceFilter::Player));
        assert!(SourceKind::LocalPlayer.matches(DamageSourceFilter::SelfPlayer));
        assert!(!SourceKind::Player.matches(DamageSourceFilter::SelfPlayer));
        assert!(SourceKind::Player.matches(DamageSourceFilter::Player));
        assert!(!SourceKind::Other.matches(DamageSourceFilter::Player));
    }

    #[test]
    fn source_kind_survives_the_payload_index() {
        for kind in [
            SourceKind::None,
            SourceKind::Player,
            SourceKind::LocalPlayer,
            SourceKind::Other,
        ] {
            assert_eq!(SourceKind::from_payload(kind.to_payload()), kind);
        }
        assert_eq!(SourceKind::from_payload(255), SourceKind::None);
    }

    #[test]
    fn defaults_are_preserved() {
        let config = Config::default();
        assert_eq!(config.damage_format, "&c-{dmg}");
        assert_eq!(config.crit_damage_format, "&c&l-{dmg}");
        assert_eq!(config.heal_format, "§a+{heal}");
        assert_eq!(config.damage_animation, AnimationKind::ZoomOut);
        assert_eq!(config.heal_animation, AnimationKind::Rise);
    }
}
