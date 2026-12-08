//! The Threshold Level Emitter's hysteresis (upstream `isLevelEmitterOn` and `checkState`).

use crate::api::hosts::{BusLogic, PartView};

pub(super) const UPPER: &str = "upperValue";
pub(super) const LOWER: &str = "lowerValue";

pub(super) struct ThresholdLogic;

pub(super) static LOGIC: ThresholdLogic = ThresholdLogic;

/// A saved threshold: unset is upstream's 0, anything but a non-negative decimal is no threshold.
fn threshold(saved: Option<String>) -> Option<i64> {
    match saved {
        None => Some(0),
        Some(text) => text.parse().ok().filter(|n| *n >= 0),
    }
}

/// On at `upper`, off below `lower`; `below` (the low signal mode) inverts both the output and the remembered state.
fn on(held: i64, upper: i64, lower: i64, below: bool, was_on: bool) -> bool {
    if lower > upper {
        return false;
    }
    let reached = held >= if below != was_on { lower } else { upper };
    below != reached
}

impl BusLogic for ThresholdLogic {
    fn settings(&self) -> &'static [&'static str] {
        &[UPPER, LOWER]
    }

    fn emits(&self, part: &PartView<'_>, held: i64, was_on: bool) -> Option<bool> {
        let bounds = threshold(part.setting(UPPER)).zip(threshold(part.setting(LOWER)));
        Some(bounds.is_some_and(|(upper, lower)| on(held, upper, lower, part.flag("below") != 0, was_on)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: i64 = 40;
    const LOW: i64 = 20;

    fn run(below: bool, amounts: &[i64]) -> Vec<bool> {
        let mut state = false;
        amounts
            .iter()
            .map(|&held| {
                state = on(held, UP, LOW, below, state);
                state
            })
            .collect()
    }

    #[test]
    fn turns_on_at_upper_and_off_below_lower() {
        for (held, was_on, expected) in [
            (19, false, false),
            (20, false, false),
            (39, false, false),
            (40, false, true),
            (64, false, true),
            (19, true, false),
            (20, true, true),
            (39, true, true),
            (40, true, true),
        ] {
            assert_eq!(on(held, UP, LOW, false, was_on), expected, "held {held}, was on {was_on}");
        }
        assert_eq!(run(false, &[64, 30, 19, 30, 40]), [true, true, false, false, true]);
    }

    #[test]
    fn low_signal_mode_inverts_the_cycle() {
        for (held, was_on, expected) in [
            (19, false, true),
            (20, false, false),
            (39, false, false),
            (40, false, false),
            (19, true, true),
            (20, true, true),
            (39, true, true),
            (40, true, false),
        ] {
            assert_eq!(on(held, UP, LOW, true, was_on), expected, "held {held}, was on {was_on}");
        }
        assert_eq!(run(true, &[64, 30, 19, 30, 40]), [false, false, true, true, false]);
    }

    #[test]
    fn a_lower_above_upper_never_emits() {
        for below in [false, true] {
            for was_on in [false, true] {
                for held in [0, 5, 10, 100] {
                    assert!(!on(held, 5, 10, below, was_on));
                }
            }
        }
    }

    #[test]
    fn thresholds_are_non_negative_decimals() {
        assert_eq!(threshold(None), Some(0));
        assert_eq!(threshold(Some("40".into())), Some(40));
        assert_eq!(threshold(Some(i64::MAX.to_string())), Some(i64::MAX));
        for bad in ["", "-1", "4.5", "forty", "9223372036854775808"] {
            assert_eq!(threshold(Some(bad.into())), None, "{bad:?}");
        }
        assert_eq!(LOGIC.settings(), ["upperValue", "lowerValue"]);
    }
}
