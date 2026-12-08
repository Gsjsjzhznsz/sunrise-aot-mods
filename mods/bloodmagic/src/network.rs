//! The Soul Network: SoulNetwork, SoulTicket and BMWorldSavedData ("BloodMagic-SoulNetworks").
//!
//! Each player's LP lives in the world's data, not on the player, so an altar fills an offline player's network and
//! a bound item reads it wherever its owner is. Java keeps the networks in the overworld's SavedData; here they are
//! one compound in an attachment on the overworld (`lib.rs` loads it when the overworld first ticks and writes it
//! back after a change), held in memory between (`NETWORKS`).

use crate::util::{get_i, set_i};
use mod_api::{Compound, JavaString, Tag};
use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;

/// What a sacrifice of LP the network can't pay costs its user (SoulNetwork.hurtPlayer): hits of 1 damage of
/// `bloodmagic:sacrifice`, each after clearing the hurt cooldown (`invulnerableTime = 0`).
pub fn hurt_hits(syphon: f32) -> i32 {
    if syphon > 0.0 && syphon < 100.0 {
        return 1;
    }
    if syphon >= 100.0 {
        // `for (int i = 0; i < ((syphon + 99) / 100); i++)`: a float bound, so 200 LP is 3 hits.
        let bound = (syphon + 99.0) / 100.0;
        let mut hits = 0;
        while (hits as f32) < bound {
            hits += 1;
        }
        return hits;
    }
    0
}

/// A SoulTicket's description (`item|<id>|<dimension>|<uuid>`, `block|...`), as its history keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ticket {
    pub description: String,
    pub amount: i32,
}

impl Ticket {
    pub fn new(description: impl Into<String>, amount: i32) -> Ticket {
        Ticket { description: description.into(), amount }
    }
}

/// One player's network.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SoulNetwork {
    pub player: u128,
    pub current_essence: i32,
    pub orb_tier: i32,
    /// The last 16 tickets (an EvictingQueue), newest last; not saved.
    pub history: VecDeque<Ticket>,
}

impl SoulNetwork {
    pub fn new(player: u128) -> SoulNetwork {
        SoulNetwork { player, ..SoulNetwork::default() }
    }

    /// `add`'s arithmetic on a bare amount (also the altar test world's).
    pub fn add_amount(current: &mut i32, amount: i32, maximum: i32) -> i32 {
        if *current >= maximum {
            return 0;
        }
        let new = maximum.min(current.wrapping_add(amount));
        let added = new - *current;
        *current = new;
        added
    }

    fn remember(&mut self, ticket: Ticket) {
        // "Pops" the existing ticket to the top of the queue (tickets are equal by description).
        self.history.retain(|t| t.description != ticket.description);
        if self.history.len() == 16 {
            self.history.pop_front();
        }
        self.history.push_back(ticket);
    }

    /// add(SoulTicket, int): LP into the network up to `maximum`; what went in.
    pub fn add(&mut self, ticket: Ticket, maximum: i32) -> i32 {
        if self.current_essence >= maximum {
            return 0;
        }
        let added = Self::add_amount(&mut self.current_essence, ticket.amount, maximum);
        self.remember(ticket);
        added
    }

    /// syphon(SoulTicket): takes the ticket's LP if the network has it all; what it took.
    pub fn syphon(&mut self, ticket: Ticket) -> i32 {
        let amount = ticket.amount;
        if self.current_essence >= amount {
            self.current_essence -= amount;
            self.remember(ticket);
            return amount;
        }
        0
    }

    /// syphonAndDamage: takes the LP, or, when the network can't pay, hurts the user instead (the hits to deal,
    /// `hurt_hits`). Always a success on the server: the use goes ahead either way.
    pub fn syphon_and_damage(&mut self, ticket: Ticket) -> (bool, i32) {
        let amount = ticket.amount;
        let drained = self.syphon(ticket.clone());
        let hits = if drained <= 0 { hurt_hits(amount as f32) } else { 0 };
        self.remember(ticket);
        (true, hits)
    }

    /// serializeNBT.
    pub fn write(&self) -> Compound {
        let mut c = Compound::new();
        c.insert(JavaString::from("playerId"), Tag::String(JavaString::from(uuid_string(self.player).as_str())));
        set_i(&mut c, "currentEssence", self.current_essence);
        set_i(&mut c, "orbTier", self.orb_tier);
        c
    }

    /// deserializeNBT; none for a compound without a readable `playerId`.
    pub fn read(c: &Compound) -> Option<SoulNetwork> {
        let id = match c.get(&JavaString::from("playerId")) {
            Some(Tag::String(s)) => s.to_string().ok()?,
            _ => return None,
        };
        Some(SoulNetwork {
            player: parse_uuid(&id)?,
            current_essence: get_i(c, "currentEssence"),
            orb_tier: get_i(c, "orbTier"),
            history: VecDeque::new(),
        })
    }
}

/// BMWorldSavedData: every network, and the dungeon counter it also keeps.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Networks {
    pub networks: HashMap<u128, SoulNetwork>,
    pub number_of_dungeons: i32,
    /// Changed since it was last written to the world (SavedData.setDirty).
    pub dirty: bool,
    /// Read from the world yet: until then nothing is written back over the saved networks.
    pub loaded: bool,
}

impl Networks {
    /// getNetwork: the player's network, made empty on first use.
    pub fn get(&mut self, player: u128) -> &mut SoulNetwork {
        self.dirty = true;
        self.networks.entry(player).or_insert_with(|| SoulNetwork::new(player))
    }

    /// A network's LP without making one (an unknown player has none).
    pub fn essence(&self, player: u128) -> i32 {
        self.networks.get(&player).map_or(0, |n| n.current_essence)
    }

    /// save: `networkData`, one compound a network, and `numberOfDungeons`.
    pub fn write(&self) -> Compound {
        let mut list: Vec<&SoulNetwork> = self.networks.values().collect();
        list.sort_by_key(|n| n.player);
        let mut c = Compound::new();
        c.insert(
            JavaString::from("networkData"),
            Tag::List(list.into_iter().map(|n| Tag::Compound(n.write())).collect::<Vec<_>>()),
        );
        set_i(&mut c, "numberOfDungeons", self.number_of_dungeons);
        c
    }

    /// load.
    pub fn read(c: &Compound) -> Networks {
        let mut out = Networks::default();
        if let Some(Tag::List(list)) = c.get(&JavaString::from("networkData")) {
            for tag in list.iter() {
                if let Tag::Compound(n) = tag
                    && let Some(network) = SoulNetwork::read(n)
                {
                    out.networks.insert(network.player, network);
                }
            }
        }
        out.number_of_dungeons = get_i(c, "numberOfDungeons");
        out
    }

    /// The saved networks under the ones made before they were read (a use in the first tick of a world): saved
    /// LP is kept, and a network only used so far adds its LP to it.
    pub fn merge_loaded(&mut self, saved: Networks) {
        let early = std::mem::take(&mut self.networks);
        self.networks = saved.networks;
        self.number_of_dungeons = saved.number_of_dungeons;
        for (player, network) in early {
            let n = self.networks.entry(player).or_insert_with(|| SoulNetwork::new(player));
            n.current_essence = n.current_essence.saturating_add(network.current_essence);
            n.orb_tier = n.orb_tier.max(network.orb_tier);
        }
        self.loaded = true;
    }
}

/// The server's networks.
pub static NETWORKS: Mutex<Option<Networks>> = Mutex::new(None);

pub fn with_networks<T>(f: impl FnOnce(&mut Networks) -> T) -> T {
    let mut guard = NETWORKS.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(Networks::default))
}

/// UUID.toString: 8-4-4-4-12 lower-case hex digits.
pub fn uuid_string(id: u128) -> String {
    let h = format!("{id:032x}");
    format!("{}-{}-{}-{}-{}", &h[0..8], &h[8..12], &h[12..16], &h[16..20], &h[20..32])
}

/// UUID.fromString for the canonical form.
pub fn parse_uuid(s: &str) -> Option<u128> {
    let hex: String = s.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 {
        return None;
    }
    u128::from_str_radix(&hex, 16).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALEX: u128 = 0x0123_4567_89ab_cdef_0123_4567_89ab_cdef;

    #[test]
    fn add_stops_at_the_orb() {
        let mut n = SoulNetwork::new(ALEX);
        assert_eq!(n.add(Ticket::new("a", 200), 5000), 200);
        n.current_essence = 4900;
        assert_eq!(n.add(Ticket::new("a", 200), 5000), 100);
        assert_eq!(n.current_essence, 5000);
        assert_eq!(n.add(Ticket::new("a", 200), 5000), 0);
        // Above a smaller orb's capacity, nothing goes in (and nothing is taken out).
        n.current_essence = 6000;
        assert_eq!(n.add(Ticket::new("a", 200), 5000), 0);
        assert_eq!(n.current_essence, 6000);
    }

    #[test]
    fn syphon_takes_all_or_nothing() {
        let mut n = SoulNetwork::new(ALEX);
        n.current_essence = 150;
        assert_eq!(n.syphon(Ticket::new("s", 100)), 100);
        assert_eq!(n.syphon(Ticket::new("s", 100)), 0);
        assert_eq!(n.current_essence, 50);
    }

    #[test]
    fn syphon_and_damage_hurts_when_short() {
        let mut n = SoulNetwork::new(ALEX);
        n.current_essence = 1000;
        assert_eq!(n.syphon_and_damage(Ticket::new("w", 100)), (true, 0));
        assert_eq!(n.current_essence, 900);
        n.current_essence = 50;
        // The water sigil's 100 LP: 199 / 100 = 1.99, two hits; the lava sigil's 1000: 10.99, eleven.
        assert_eq!(n.syphon_and_damage(Ticket::new("w", 100)), (true, 2));
        assert_eq!(n.syphon_and_damage(Ticket::new("l", 1000)), (true, 11));
        assert_eq!(n.current_essence, 50);
    }

    #[test]
    fn hurt_player_hits() {
        assert_eq!(hurt_hits(0.0), 0);
        assert_eq!(hurt_hits(50.0), 1);
        assert_eq!(hurt_hits(99.0), 1);
        assert_eq!(hurt_hits(100.0), 2);
        // A blood orb's 200: three hits.
        assert_eq!(hurt_hits(200.0), 3);
    }

    #[test]
    fn history_keeps_sixteen_and_pops_repeats() {
        let mut n = SoulNetwork::new(ALEX);
        for i in 0..20 {
            n.add(Ticket::new(format!("t{i}"), 1), i32::MAX);
        }
        assert_eq!(n.history.len(), 16);
        assert_eq!(n.history.front().unwrap().description, "t4");
        n.add(Ticket::new("t5", 1), i32::MAX);
        assert_eq!(n.history.back().unwrap().description, "t5");
        assert_eq!(n.history.len(), 16);
    }

    #[test]
    fn networks_survive_a_save() {
        let mut all = Networks::default();
        all.get(ALEX).current_essence = 12_345;
        all.get(ALEX).orb_tier = 3;
        all.get(7).current_essence = 1;
        all.number_of_dungeons = 2;
        let back = Networks::read(&all.write());
        assert_eq!(back.networks, all.networks);
        assert_eq!(back.number_of_dungeons, 2);
    }

    #[test]
    fn an_offline_players_network_fills() {
        // An altar filling the orb of a player who is not on the server: only the UUID is needed.
        let mut all = Networks::default();
        let added = all.get(ALEX).add(Ticket::new("block|minecraft:overworld|0", 25), 5000);
        assert_eq!(added, 25);
        assert_eq!(all.essence(ALEX), 25);
        assert_eq!(all.essence(42), 0);
    }

    #[test]
    fn early_networks_join_the_saved_ones() {
        let mut saved = Networks::default();
        saved.get(ALEX).current_essence = 1000;
        let mut live = Networks::default();
        live.get(ALEX).current_essence = 5;
        live.get(9).current_essence = 7;
        live.merge_loaded(Networks::read(&saved.write()));
        assert_eq!(live.essence(ALEX), 1005);
        assert_eq!(live.essence(9), 7);
        assert!(live.loaded);
    }

    #[test]
    fn uuids_print_as_java() {
        assert_eq!(uuid_string(ALEX), "01234567-89ab-cdef-0123-456789abcdef");
        assert_eq!(parse_uuid(&uuid_string(ALEX)), Some(ALEX));
        assert_eq!(parse_uuid("nope"), None);
    }
}
