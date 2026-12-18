//! The Advanced Processing Pattern: a processing pattern whose inputs each go to a chosen face of the machine.

use crate::addons::advanced_ae::wire::{ADV_PATTERN, dirs_of_key, read_dirs, write_dirs};
use crate::api::AeKey;
use crate::api::hosts::{PatternExtension, pattern_lists, pattern_tooltip, register_pattern_extension, register_pattern_look, retag_pattern};
use mod_api::*;

const GRAY: u32 = 0xFFAA_AAAA;

type Faces = Vec<(AeKey, Option<Direction>)>;

struct AdvPattern;

static ADV: AdvPattern = AdvPattern;

/// `key`'s face in `faces`, if it has one.
fn face_of(faces: &Faces, key: &AeKey) -> Option<Direction> {
    faces.iter().find(|(k, _)| k == key).and_then(|(_, face)| *face)
}

/// `previous`'s faces whose key is still one of `inputs` (AdvPatternEncoding.getInputDirections after a re-encode).
fn kept_faces(previous: &Faces, inputs: &[AeKey]) -> Faces {
    previous.iter().filter(|(k, face)| face.is_some() && inputs.contains(k)).cloned().collect()
}

/// The first letter of the face's name, upper-cased (AdvProcessingPatternItem.appendHoverText).
fn letter(face: Direction) -> char {
    match face {
        Direction::Down => 'D',
        Direction::Up => 'U',
        Direction::North => 'N',
        Direction::South => 'S',
        Direction::West => 'W',
        Direction::East => 'E',
    }
}

/// AE2's tooltip lines (`outputs` output lines, then one line per input) with ` (X)` after each input that has a face.
fn lettered(lines: Vec<String>, outputs: usize, faces: &[Option<Direction>]) -> Vec<String> {
    lines
        .into_iter()
        .enumerate()
        .map(|(i, line)| match i.checked_sub(outputs).and_then(|input| faces.get(input)) {
            Some(Some(face)) => format!("{line} ({})", letter(*face)),
            _ => line,
        })
        .collect()
}

impl PatternExtension for AdvPattern {
    fn item(&self) -> &'static str {
        ADV_PATTERN
    }

    fn processing(&self) -> bool {
        true
    }

    fn input_face(&self, definition: &AeKey, _input: usize, key: &AeKey, default: Direction) -> Direction {
        face_of(&dirs_of_key(definition), key).unwrap_or(default)
    }

    fn reencode(&self, host: &dyn Host, previous: &ItemStack, encoded: &ItemStack) -> Option<ItemStack> {
        let (inputs, _) = pattern_lists(encoded)?;
        let inputs: Vec<AeKey> = inputs.into_iter().map(|(key, _)| key).collect();
        let kept = kept_faces(&read_dirs(previous), &inputs);
        if kept.is_empty() {
            return None;
        }
        let mut out = retag_pattern(host, encoded, ADV_PATTERN)?;
        write_dirs(&mut out, &kept);
        Some(out)
    }
}

/// The item's Part: AE2's own tooltip hook skips extension items, so the whole tooltip is here.
struct PatternTooltip;

#[mod_api::sunrise_part]
impl ItemPart for PatternTooltip {
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let lines = pattern_tooltip(host, event.stack);
        let Some((inputs, outputs)) = pattern_lists(event.stack) else { return };
        let faces = read_dirs(event.stack);
        let per_input: Vec<Option<Direction>> = inputs.iter().map(|(key, _)| face_of(&faces, key)).collect();
        for line in lettered(lines, outputs.len(), &per_input) {
            let _ = event.lines.push((Text::literal(line), GRAY));
        }
    }
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    if let Err(e) = register_pattern_extension(&ADV) {
        panic!("advanced_ae: register_pattern_extension {ADV_PATTERN}: {e:?}");
    }
    register_pattern_look(r, ADV_PATTERN);
    let item = r.item_key(ADV_PATTERN);
    r.item_part(item, PatternTooltip);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::advanced_ae::wire::DIRS_KEY;
    use crate::api::storage::key_to_string;

    fn item(id: &str) -> AeKey {
        AeKey::item(id, "", 0, 0)
    }

    /// A pattern key whose components hold `faces`.
    fn pattern_key(faces: &Faces) -> AeKey {
        let list = faces
            .iter()
            .map(|(key, face)| {
                let mut c = Compound::new();
                c.insert(JavaString::from("key"), Tag::String(JavaString::from(key_to_string(key).as_str())));
                c.insert(JavaString::from("dir"), Tag::Int(face.map_or(-1, |f| f as i32)));
                Tag::Compound(c)
            })
            .collect();
        let mut data = Compound::new();
        data.insert(JavaString::from(DIRS_KEY), Tag::List(list));
        let mut patch = Compound::new();
        patch.insert(JavaString::from("minecraft:custom_data"), Tag::Compound(data));
        let hex: String = Tag::Compound(patch).to_network_bytes().expect("encodes").iter().map(|b| format!("{b:02x}")).collect();
        AeKey::item(ADV_PATTERN, &hex, 0, 0)
    }

    #[test]
    fn extension_is_a_processing_pattern_item() {
        assert_eq!((ADV.item(), ADV.processing()), (ADV_PATTERN, true));
    }

    #[test]
    fn every_input_goes_to_its_keys_face() {
        let names = ["a", "b", "c", "d", "e", "f"];
        let faces: Faces = names.iter().zip(Direction::ALL).map(|(n, d)| (item(&format!("test:{n}")), Some(d))).collect();
        let definition = pattern_key(&faces);
        for (i, (key, face)) in faces.iter().enumerate() {
            assert_eq!(ADV.input_face(&definition, i, key, Direction::North), face.expect("a face"));
        }
    }

    #[test]
    fn unknown_or_faceless_keys_use_the_default() {
        let faces: Faces = vec![(item("test:a"), Some(Direction::Up)), (item("test:none"), None)];
        let definition = pattern_key(&faces);
        for key in [item("test:none"), item("test:other")] {
            assert_eq!(ADV.input_face(&definition, 0, &key, Direction::West), Direction::West);
        }
        assert_eq!(ADV.input_face(&pattern_key(&Vec::new()), 0, &item("test:a"), Direction::South), Direction::South);
    }

    #[test]
    fn reencode_keeps_the_faces_of_inputs_that_remain() {
        let previous: Faces = vec![
            (item("test:a"), Some(Direction::Up)),
            (item("test:b"), Some(Direction::East)),
            (item("test:c"), None),
            (item("test:d"), Some(Direction::Down)),
        ];
        let kept = kept_faces(&previous, &[item("test:d"), item("test:a"), item("test:c"), item("test:new")]);
        assert_eq!(kept, vec![(item("test:a"), Some(Direction::Up)), (item("test:d"), Some(Direction::Down))]);
    }

    #[test]
    fn reencode_has_nothing_to_keep_without_a_surviving_face() {
        let previous: Faces = vec![(item("test:a"), Some(Direction::Up)), (item("test:b"), None)];
        assert!(kept_faces(&previous, &[item("test:b"), item("test:c")]).is_empty());
        assert!(kept_faces(&Vec::new(), &[item("test:a")]).is_empty());
        assert!(kept_faces(&previous, &[]).is_empty());
    }

    #[test]
    fn faces_have_their_letters() {
        let letters: String = Direction::ALL.iter().map(|d| letter(*d)).collect();
        assert_eq!(letters, "DUNSWE");
    }

    #[test]
    fn tooltip_letters_follow_the_input_lines_only() {
        let lines = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let all = [Some(Direction::Down), Some(Direction::Up), Some(Direction::North), Some(Direction::South), Some(Direction::West), Some(Direction::East)];
        let tooltip = lines(&["Produces: 1 Out", "and 2 Extra", "Ingredients: 1 A", "and 1 B", "and 1 C", "and 1 D", "and 1 E", "and 1 F"]);
        assert_eq!(
            lettered(tooltip, 2, &all),
            lines(&["Produces: 1 Out", "and 2 Extra", "Ingredients: 1 A (D)", "and 1 B (U)", "and 1 C (N)", "and 1 D (S)", "and 1 E (W)", "and 1 F (E)"])
        );
    }

    #[test]
    fn tooltip_leaves_faceless_and_surplus_lines_alone() {
        let lines = vec!["Produces: 1 Out".to_owned(), "Ingredients: 1 A".to_owned(), "and 1 B".to_owned(), "and 1 C".to_owned()];
        let faces = [None, Some(Direction::East)];
        assert_eq!(
            lettered(lines, 1, &faces),
            vec!["Produces: 1 Out".to_owned(), "Ingredients: 1 A".to_owned(), "and 1 B (E)".to_owned(), "and 1 C".to_owned()]
        );
    }
}
