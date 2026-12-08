//! Reaction Chamber (slice 1): the ids the recipes, block entity and UI lanes share.

use std::ops::Range;

pub(crate) const REACTION_CHAMBER_MENU: &str = "advanced_ae:reaction_chamber";
/// Recipe type and serializer.
pub(crate) const REACTION: &str = "advanced_ae:reaction";
/// Server to client payload (fluid ids).
pub(crate) const NET_RC: &str = "advanced_ae:reaction_chamber";

pub(crate) const INPUTS: Range<usize> = 0..9;
pub(crate) const OUTPUT: usize = 9;
pub(crate) const CARDS: Range<usize> = 10..14;
pub(crate) const SLOTS: usize = 14;

/// Upstream's GenericStackInv indices: tank 0 is the output, tank 1 the input.
pub(crate) const TANK_OUT: usize = 0;
pub(crate) const TANK_IN: usize = 1;
pub(crate) const TANK_MB: i32 = 16_000;
pub(crate) const MAX_STEPS: i32 = 200;

pub(crate) const D_PROGRESS: usize = 0;
pub(crate) const D_MAX: usize = 1;
/// Bit 0 auto-export, bit 1 insufficient power, bit 2 working.
pub(crate) const D_FLAGS: usize = 2;
pub(crate) const D_IN_MB: usize = 3;
pub(crate) const D_OUT_MB: usize = 4;
/// Allowed outputs, bit i for `RELATIVE[i]`.
pub(crate) const D_SIDES: usize = 5;
pub(crate) const DATA_SLOTS: usize = 6;

pub(crate) const BTN_FLUSH_IN: i32 = 1;
pub(crate) const BTN_FLUSH_OUT: i32 = 2;
pub(crate) const BTN_AUTO_EXPORT: i32 = 3;
/// A click on the input tank with the carried item.
pub(crate) const BTN_TANK_IN: i32 = 4;
/// A click on the output tank with the carried item.
pub(crate) const BTN_TANK_OUT: i32 = 5;
pub(crate) const BTN_CLEAR_SIDES: i32 = 6;
/// `BTN_SIDE + i` toggles `RELATIVE[i]`.
pub(crate) const BTN_SIDE: i32 = 16;

/// AE2's RelativeSide in declaration order (EnumSet order, which auto-export walks).
pub(crate) const RELATIVE: [&str; 6] = ["FRONT", "BACK", "TOP", "BOTTOM", "LEFT", "RIGHT"];

const NONE: &str = "-";

/// The tanks' fluid ids for the open screen: `"<in id or ->\n<out id or ->"`.
pub(crate) fn encode_tanks(input: Option<&str>, output: Option<&str>) -> String {
    format!("{}\n{}", input.unwrap_or(NONE), output.unwrap_or(NONE))
}

pub(crate) fn decode_tanks(s: &str) -> Option<(Option<String>, Option<String>)> {
    let (input, output) = s.split_once('\n')?;
    let fluid = |id: &str| (id != NONE && !id.is_empty()).then(|| id.to_owned());
    Some((fluid(input), fluid(output)))
}

/// Sends `encode_tanks` to `player` on `NET_RC`.
pub(crate) fn send_tanks(host: &mut dyn mod_api::ServerHost, player: u128, input: Option<&str>, output: Option<&str>) {
    if let Some(target) = host.player(player) {
        let bytes = encode_tanks(input, output).into_bytes();
        let _ = target.send_payload(host, &mod_api::PayloadId(NET_RC.to_owned()), mod_api::PayloadBytes(bytes));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tanks_round_trip() {
        for (i, o) in [(Some("minecraft:water"), Some("minecraft:lava")), (None, Some("a:b")), (Some("a:b"), None), (None, None)] {
            let decoded = decode_tanks(&encode_tanks(i, o)).expect("decodes");
            assert_eq!(decoded, (i.map(str::to_owned), o.map(str::to_owned)));
        }
        assert_eq!(decode_tanks("no newline"), None);
    }

    #[test]
    fn slot_ranges_are_disjoint_and_cover_the_container() {
        assert_eq!(INPUTS.end, OUTPUT);
        assert_eq!(OUTPUT + 1, CARDS.start);
        assert_eq!(CARDS.end, SLOTS);
        let covered: Vec<usize> = INPUTS.chain(std::iter::once(OUTPUT)).chain(CARDS).collect();
        assert_eq!(covered, (0..SLOTS).collect::<Vec<_>>());
    }

    #[test]
    fn data_slots_and_buttons_fit() {
        let data = [D_PROGRESS, D_MAX, D_FLAGS, D_IN_MB, D_OUT_MB, D_SIDES];
        assert_eq!(data.iter().copied().collect::<std::collections::HashSet<_>>().len(), DATA_SLOTS);
        assert!(data.iter().all(|d| *d < DATA_SLOTS));
        assert!(BTN_SIDE + (RELATIVE.len() as i32) - 1 < 32);
        let buttons = [BTN_FLUSH_IN, BTN_FLUSH_OUT, BTN_AUTO_EXPORT, BTN_TANK_IN, BTN_TANK_OUT, BTN_CLEAR_SIDES];
        assert!(buttons.iter().all(|b| *b < BTN_SIDE));
        assert_eq!(buttons.iter().copied().collect::<std::collections::HashSet<_>>().len(), buttons.len());
        assert_ne!(TANK_IN, TANK_OUT);
    }
}
