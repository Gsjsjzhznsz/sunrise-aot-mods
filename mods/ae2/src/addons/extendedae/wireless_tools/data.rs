//! The kits' item NBT, under upstream's key names (`freq`, `bind`, `addMode`, `connections`).

use crate::api::Pos;
use mod_api::{Compound, JavaString, Tag};

const FREQ: &str = "freq";
const BIND: &str = "bind";
const ADD_MODE: &str = "addMode";
const CONNECTIONS: &str = "connections";
const DIMENSION: &str = "dimension";
const POS: &str = "pos";

fn key(s: &str) -> JavaString {
    JavaString::from(s)
}

/// A connector's place (`GlobalPos`): its level and position.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Bind {
    pub(super) dimension: String,
    pub(super) pos: Pos,
}

/// A frequency and the end it was made for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Link {
    pub(super) freq: i64,
    pub(super) bind: Bind,
}

impl Bind {
    /// `{dimension: "<id>", pos: [I; x, y, z]}`.
    fn to_tag(&self) -> Compound {
        let mut out = Compound::new();
        out.insert(key(DIMENSION), Tag::String(key(&self.dimension)));
        out.insert(key(POS), Tag::IntArray(self.pos.to_vec()));
        out
    }

    fn from_tag(tag: &Tag) -> Option<Self> {
        let Tag::Compound(c) = tag else { return None };
        let Some(Tag::String(dimension)) = c.get(&key(DIMENSION)) else { return None };
        let Some(Tag::IntArray(pos)) = c.get(&key(POS)) else { return None };
        Some(Self { dimension: dimension.to_string().ok()?, pos: Pos::try_from(pos.as_slice()).ok()? })
    }
}

impl Link {
    /// `{freq: L, bind: {..}}`.
    fn to_tag(&self) -> Compound {
        let mut out = Compound::new();
        out.insert(key(FREQ), Tag::Long(self.freq));
        out.insert(key(BIND), Tag::Compound(self.bind.to_tag()));
        out
    }

    fn from_tag(tag: &Compound) -> Option<Self> {
        let Some(Tag::Long(freq)) = tag.get(&key(FREQ)) else { return None };
        Some(Self { freq: *freq, bind: Bind::from_tag(tag.get(&key(BIND))?)? })
    }
}

/// The setup kit's bound end; a tag with a frequency but no readable bind counts as unbound.
pub(super) fn read_link(tag: &Compound) -> Option<Link> {
    Link::from_tag(tag).filter(|link| link.freq != 0)
}

pub(super) fn write_link(tag: &mut Compound, link: &Link) {
    tag.insert(key(FREQ), Tag::Long(link.freq));
    tag.insert(key(BIND), Tag::Compound(link.bind.to_tag()));
}

pub(super) fn clear_link(tag: &mut Compound) {
    tag.remove(&key(FREQ));
    tag.remove(&key(BIND));
}

/// What the advanced kit holds: its mode (absent is use mode, as `getBoolean`) and its queued connections.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Queue {
    pub(super) add_mode: bool,
    pub(super) entries: Vec<Link>,
}

pub(super) fn read_queue(tag: &Compound) -> Queue {
    let add_mode = matches!(tag.get(&key(ADD_MODE)), Some(Tag::Byte(b)) if *b != 0);
    let entries = match tag.get(&key(CONNECTIONS)) {
        Some(Tag::List(list)) => list.iter().filter_map(|t| if let Tag::Compound(c) = t { Link::from_tag(c) } else { None }).collect(),
        _ => Vec::new(),
    };
    Queue { add_mode, entries }
}

/// `addMode` is kept as it is; an empty queue drops its key.
pub(super) fn write_queue(tag: &mut Compound, queue: &Queue) {
    tag.insert(key(ADD_MODE), Tag::Byte(queue.add_mode.into()));
    if queue.entries.is_empty() {
        tag.remove(&key(CONNECTIONS));
    } else {
        tag.insert(key(CONNECTIONS), Tag::List(queue.entries.iter().map(|l| Tag::Compound(l.to_tag())).collect()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(freq: i64, x: i32) -> Link {
        Link { freq, bind: Bind { dimension: "minecraft:overworld".into(), pos: [x, 64, -3] } }
    }

    #[test]
    fn a_bound_kit_has_freq_and_a_globalpos_bind() {
        let mut tag = Compound::new();
        write_link(&mut tag, &link(-42, 7));
        assert_eq!(tag.get(&key("freq")), Some(&Tag::Long(-42)));
        let Some(Tag::Compound(bind)) = tag.get(&key("bind")) else { panic!("bind missing") };
        assert_eq!(bind.get(&key("dimension")), Some(&Tag::String(key("minecraft:overworld"))));
        assert_eq!(bind.get(&key("pos")), Some(&Tag::IntArray(vec![7, 64, -3])));
        assert_eq!(read_link(&tag), Some(link(-42, 7)));
    }

    #[test]
    fn clearing_removes_both_keys_and_nothing_else() {
        let mut tag = Compound::new();
        tag.insert(key("other"), Tag::Int(1));
        write_link(&mut tag, &link(5, 0));
        clear_link(&mut tag);
        assert_eq!(read_link(&tag), None);
        assert!(tag.get(&key("freq")).is_none() && tag.get(&key("bind")).is_none());
        assert_eq!(tag.get(&key("other")), Some(&Tag::Int(1)));
    }

    #[test]
    fn a_frequency_without_a_readable_bind_is_unbound() {
        let mut tag = Compound::new();
        tag.insert(key("freq"), Tag::Long(9));
        assert_eq!(read_link(&tag), None);
        write_link(&mut tag, &link(9, 1));
        tag.insert(key("bind"), Tag::Compound(Compound::new()));
        assert_eq!(read_link(&tag), None);
    }

    #[test]
    fn a_zero_frequency_is_unbound() {
        let mut tag = Compound::new();
        write_link(&mut tag, &link(0, 1));
        assert_eq!(read_link(&tag), None);
    }

    #[test]
    fn the_queue_keeps_upstreams_keys_and_order() {
        let queue = Queue { add_mode: true, entries: vec![link(1, 1), link(2, 2)] };
        let mut tag = Compound::new();
        write_queue(&mut tag, &queue);
        assert_eq!(tag.get(&key("addMode")), Some(&Tag::Byte(1)));
        let Some(Tag::List(list)) = tag.get(&key("connections")) else { panic!("connections missing") };
        assert_eq!(list.len(), 2);
        let Tag::Compound(first) = &list[0] else { panic!("entry") };
        assert_eq!(first.get(&key("freq")), Some(&Tag::Long(1)));
        assert!(matches!(first.get(&key("bind")), Some(Tag::Compound(_))));
        assert_eq!(read_queue(&tag), queue);
    }

    #[test]
    fn an_empty_tag_is_use_mode_with_no_connections() {
        assert_eq!(read_queue(&Compound::new()), Queue::default());
        let mut tag = Compound::new();
        write_queue(&mut tag, &Queue { add_mode: false, entries: vec![link(1, 1)] });
        write_queue(&mut tag, &Queue::default());
        assert!(tag.get(&key("connections")).is_none());
        assert_eq!(tag.get(&key("addMode")), Some(&Tag::Byte(0)));
    }

    #[test]
    fn unreadable_entries_are_skipped() {
        let mut tag = Compound::new();
        tag.insert(key("connections"), Tag::List(vec![Tag::Int(3), Tag::Compound(Compound::new()), Tag::Compound(link(4, 4).to_tag())]));
        assert_eq!(read_queue(&tag).entries, vec![link(4, 4)]);
    }
}
