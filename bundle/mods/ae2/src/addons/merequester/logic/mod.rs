use crate::api::crafting::{self, CraftingLink, JobState, Requester};
use crate::api::{AeKey, ApiError, Pos, storage};
use mod_api::ServerHost;

pub(crate) const DEFAULT_REQUEST_LIMIT: usize = 5;
pub(crate) const MIN_REQUEST_LIMIT: usize = 1;
pub(crate) const MAX_REQUEST_LIMIT: usize = 64;
pub(crate) const DEFAULT_IDLE_ENERGY: f64 = 5.0;
pub(crate) const DEFAULT_REQUIRE_CHANNEL: bool = true;

const IDLE_TICK_CADENCE: u8 = 20;
const ACTIVE_TICK_CADENCE: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RequesterConfig {
    pub requests: usize,
    pub idle_energy: f64,
    pub require_channel: bool,
}

impl Default for RequesterConfig {
    fn default() -> Self {
        Self {
            requests: DEFAULT_REQUEST_LIMIT,
            idle_energy: DEFAULT_IDLE_ENERGY,
            require_channel: DEFAULT_REQUIRE_CHANNEL,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
#[repr(u8)]
pub(crate) enum RequestStatus {
    #[default]
    Idle = 0,
    Missing = 1,
    Request = 2,
    Plan = 3,
    Link = 4,
    Export = 5,
}

impl RequestStatus {
    pub(crate) fn from_u8(v: u8) -> Self {
        match v {
            0 => Self::Idle,
            1 => Self::Missing,
            2 => Self::Request,
            3 => Self::Plan,
            4 => Self::Link,
            5 => Self::Export,
            _ => Self::Idle,
        }
    }

    pub(crate) fn to_client(self) -> Self {
        match self {
            Self::Request | Self::Plan => Self::Idle,
            other => other,
        }
    }

    pub(crate) fn locks_request(self) -> bool {
        matches!(self, Self::Link | Self::Export)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RequestSlot {
    pub enabled: bool,
    pub key: Option<AeKey>,
    pub amount: i64,
    pub batch: i64,
    pub status: RequestStatus,
    pub link: Option<CraftingLink>,
}

impl Default for RequestSlot {
    fn default() -> Self {
        Self {
            enabled: true,
            key: None,
            amount: 0,
            batch: 1,
            status: RequestStatus::Idle,
            link: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RequesterState {
    pub slots: Vec<RequestSlot>,
    pub tick_cooldown: u8,
}

impl RequesterState {
    pub(crate) fn new(slot_count: usize) -> Self {
        Self {
            slots: vec![RequestSlot::default(); slot_count],
            tick_cooldown: 0,
        }
    }

    pub(crate) fn is_active(&self) -> bool {
        self.slots.iter().any(|slot| slot.status.to_client() != RequestStatus::Idle)
    }

    pub(crate) fn set_slot_key(&mut self, index: usize, key: Option<AeKey>, default_amount: i64) {
        let Some(slot) = self.slots.get_mut(index) else {
            return;
        };
        let Some(new_key) = key else {
            self.reset_slot(index);
            return;
        };
        let is_new = slot.key.as_ref() != Some(&new_key);
        slot.key = Some(new_key);
        slot.status = RequestStatus::Idle;
        slot.link = None;
        if is_new {
            slot.batch = default_amount.max(1);
        }
    }

    pub(crate) fn set_slot_enabled(&mut self, index: usize, enabled: bool) {
        let Some(slot) = self.slots.get_mut(index) else {
            return;
        };
        slot.enabled = enabled;
        if !enabled && !slot.status.locks_request() {
            slot.status = RequestStatus::Idle;
        }
    }

    pub(crate) fn set_slot_amount(&mut self, index: usize, amount: i64) {
        if index >= self.slots.len() {
            return;
        }
        if amount <= 0 {
            self.reset_slot(index);
            return;
        }
        self.slots[index].amount = amount;
    }

    pub(crate) fn set_slot_batch(&mut self, index: usize, batch: i64) {
        let Some(slot) = self.slots.get_mut(index) else {
            return;
        };
        slot.batch = batch.max(1);
    }

    pub(crate) fn reset_slot(&mut self, index: usize) {
        let Some(slot) = self.slots.get_mut(index) else {
            return;
        };
        *slot = RequestSlot::default();
    }
}

trait RequesterBackend {
    fn dimension(&self) -> &'static str;
    fn amount_of(&mut self, pos: Pos, key: &AeKey) -> i64;
    fn is_requesting(&self, pos: Pos, key: Option<&AeKey>) -> bool;
    fn is_craftable(&self, pos: Pos, key: &AeKey) -> bool;
    fn request(
        &mut self,
        pos: Pos,
        key: &AeKey,
        amount: i64,
        requester: Requester,
    ) -> Result<(CraftingLink, i64), ApiError>;
    fn job_status(&self, link: CraftingLink) -> JobState;
    fn cancel(&mut self, link: CraftingLink) -> bool;
    fn take_ended(&mut self, requester: Requester) -> Vec<(CraftingLink, JobState)>;
}

struct HostBackend<'a>(&'a mut dyn ServerHost);

impl RequesterBackend for HostBackend<'_> {
    fn dimension(&self) -> &'static str {
        self.0.dimension()
    }

    fn amount_of(&mut self, pos: Pos, key: &AeKey) -> i64 {
        storage::amount_of(self.0, pos, key)
    }

    fn is_requesting(&self, pos: Pos, key: Option<&AeKey>) -> bool {
        crafting::is_requesting(self.0, pos, key)
    }

    fn is_craftable(&self, pos: Pos, key: &AeKey) -> bool {
        crafting::is_craftable(self.0, pos, key)
    }

    fn request(
        &mut self,
        pos: Pos,
        key: &AeKey,
        amount: i64,
        requester: Requester,
    ) -> Result<(CraftingLink, i64), ApiError> {
        crafting::request(self.0, pos, key, amount, requester)
    }

    fn job_status(&self, link: CraftingLink) -> JobState {
        crafting::status(link)
    }

    fn cancel(&mut self, link: CraftingLink) -> bool {
        crafting::cancel(self.0, link)
    }

    fn take_ended(&mut self, requester: Requester) -> Vec<(CraftingLink, JobState)> {
        crafting::take_ended(requester)
    }
}

fn try_request_slot(
    backend: &mut dyn RequesterBackend,
    pos: Pos,
    requester: Requester,
    slot: &mut RequestSlot,
) {
    let Some(key) = slot.key.as_ref() else {
        slot.status = RequestStatus::Idle;
        slot.link = None;
        return;
    };
    let batch = slot.batch.max(1);
    if backend.is_requesting(pos, Some(key)) || !backend.is_craftable(pos, key) {
        slot.status = RequestStatus::Idle;
        return;
    }
    match backend.request(pos, key, batch, requester) {
        Ok((link, _qty)) => {
            slot.link = Some(link);
            slot.status = RequestStatus::Link;
        }
        Err(ApiError::MissingIngredients) => {
            slot.status = RequestStatus::Missing;
        }
        // Upstream's PLAN: the grid is still working the request out.
        // Keep Missing steady while re-checking so the status icon and blockstate do not blink.
        Err(ApiError::Calculating) => {
            if slot.status != RequestStatus::Missing {
                slot.status = RequestStatus::Plan;
            }
        }
        Err(_) => {
            slot.status = RequestStatus::Idle;
        }
    }
}

fn tick_slot(
    backend: &mut dyn RequesterBackend,
    pos: Pos,
    requester: Requester,
    slot: &mut RequestSlot,
) -> bool {
    let prev_status = slot.status;
    let prev_link = slot.link;

    match slot.status {
        RequestStatus::Idle => {
            if slot.enabled && slot.amount > 0 {
                if let Some(key) = slot.key.clone() {
                    if backend.amount_of(pos, &key) < slot.amount {
                        slot.status = RequestStatus::Request;
                        try_request_slot(backend, pos, requester, slot);
                    }
                }
            }
        }
        RequestStatus::Request | RequestStatus::Plan => {
            if !slot.enabled || slot.key.is_none() || slot.amount <= 0 {
                slot.status = RequestStatus::Idle;
            } else {
                try_request_slot(backend, pos, requester, slot);
            }
        }
        RequestStatus::Link => match slot.link {
            Some(link) => match backend.job_status(link) {
                JobState::Running { .. } => {}
                JobState::Done | JobState::Cancelled | JobState::Unknown => {
                    slot.link = None;
                    slot.status = RequestStatus::Idle;
                }
            },
            None => {
                slot.status = RequestStatus::Idle;
            }
        },
        RequestStatus::Missing => {
            if !slot.enabled || slot.amount <= 0 {
                slot.status = RequestStatus::Idle;
            } else if let Some(key) = slot.key.clone() {
                if backend.amount_of(pos, &key) >= slot.amount {
                    slot.status = RequestStatus::Idle;
                } else {
                    try_request_slot(backend, pos, requester, slot);
                }
            } else {
                slot.status = RequestStatus::Idle;
            }
        }
        RequestStatus::Export => {
            slot.status = RequestStatus::Idle;
        }
    }

    slot.status != prev_status || slot.link != prev_link
}

fn tick_requester_with(
    backend: &mut dyn RequesterBackend,
    pos: Pos,
    state: &mut RequesterState,
) -> bool {
    if state.tick_cooldown > 0 {
        state.tick_cooldown -= 1;
        if state.tick_cooldown > 0 {
            return false;
        }
    }

    let requester = Requester {
        dimension: backend.dimension(),
        pos,
    };
    let _ = backend.take_ended(requester);

    let mut changed = false;
    for slot in &mut state.slots {
        if tick_slot(backend, pos, requester, slot) {
            changed = true;
        }
    }

    let has_link = state.slots.iter().any(|s| s.status == RequestStatus::Link);
    state.tick_cooldown = if has_link {
        ACTIVE_TICK_CADENCE
    } else {
        IDLE_TICK_CADENCE
    };

    changed
}

fn cancel_all_links_with(backend: &mut dyn RequesterBackend, state: &mut RequesterState) {
    for slot in &mut state.slots {
        if let Some(link) = slot.link.take() {
            backend.cancel(link);
        }
        if slot.status.locks_request() {
            slot.status = RequestStatus::Idle;
        }
    }
}

pub(crate) fn tick_requester(host: &mut dyn ServerHost, pos: Pos, state: &mut RequesterState) -> bool {
    let mut backend = HostBackend(host);
    tick_requester_with(&mut backend, pos, state)
}

pub(crate) fn cancel_all_links(host: &mut dyn ServerHost, state: &mut RequesterState) {
    let mut backend = HostBackend(host);
    cancel_all_links_with(&mut backend, state);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    struct MockBackend {
        stock: HashMap<AeKey, i64>,
        craftable: HashSet<AeKey>,
        requesting: HashSet<AeKey>,
        next_id: u128,
        next_error: Option<ApiError>,
        jobs: HashMap<CraftingLink, JobState>,
        cancelled: Vec<CraftingLink>,
        ended_drains: usize,
        requests_made: Vec<(AeKey, i64)>,
    }

    impl Default for MockBackend {
        fn default() -> Self {
            Self {
                stock: HashMap::new(),
                craftable: HashSet::new(),
                requesting: HashSet::new(),
                next_id: 1,
                next_error: None,
                jobs: HashMap::new(),
                cancelled: Vec::new(),
                ended_drains: 0,
                requests_made: Vec::new(),
            }
        }
    }

    impl RequesterBackend for MockBackend {
        fn dimension(&self) -> &'static str {
            "minecraft:overworld"
        }

        fn amount_of(&mut self, _pos: Pos, key: &AeKey) -> i64 {
            *self.stock.get(key).unwrap_or(&0)
        }

        fn is_requesting(&self, _pos: Pos, key: Option<&AeKey>) -> bool {
            match key {
                Some(k) => self.requesting.contains(k),
                None => !self.requesting.is_empty(),
            }
        }

        fn is_craftable(&self, _pos: Pos, key: &AeKey) -> bool {
            self.craftable.contains(key)
        }

        fn request(
            &mut self,
            _pos: Pos,
            key: &AeKey,
            amount: i64,
            _requester: Requester,
        ) -> Result<(CraftingLink, i64), ApiError> {
            self.requests_made.push((key.clone(), amount));
            if let Some(err) = self.next_error.clone() {
                return Err(err);
            }
            let link = CraftingLink::from_id(self.next_id);
            self.next_id += 1;
            self.jobs.insert(link, JobState::Running { remaining: amount, total: amount });
            Ok((link, amount))
        }

        fn job_status(&self, link: CraftingLink) -> JobState {
            *self.jobs.get(&link).unwrap_or(&JobState::Unknown)
        }

        fn cancel(&mut self, link: CraftingLink) -> bool {
            self.cancelled.push(link);
            self.jobs.insert(link, JobState::Cancelled);
            true
        }

        fn take_ended(&mut self, _requester: Requester) -> Vec<(CraftingLink, JobState)> {
            self.ended_drains += 1;
            Vec::new()
        }
    }

    fn oak_planks() -> AeKey {
        AeKey::item("minecraft:oak_planks", "", 0, 0)
    }

    fn iron_ingot() -> AeKey {
        AeKey::item("minecraft:iron_ingot", "", 0, 0)
    }

    #[test]
    fn request_status_conversions_and_locks() {
        assert_eq!(RequestStatus::from_u8(0), RequestStatus::Idle);
        assert_eq!(RequestStatus::from_u8(1), RequestStatus::Missing);
        assert_eq!(RequestStatus::from_u8(2), RequestStatus::Request);
        assert_eq!(RequestStatus::from_u8(3), RequestStatus::Plan);
        assert_eq!(RequestStatus::from_u8(4), RequestStatus::Link);
        assert_eq!(RequestStatus::from_u8(5), RequestStatus::Export);
        assert_eq!(RequestStatus::from_u8(99), RequestStatus::Idle);

        assert_eq!(RequestStatus::Idle.to_client(), RequestStatus::Idle);
        assert_eq!(RequestStatus::Missing.to_client(), RequestStatus::Missing);
        assert_eq!(RequestStatus::Request.to_client(), RequestStatus::Idle);
        assert_eq!(RequestStatus::Plan.to_client(), RequestStatus::Idle);
        assert_eq!(RequestStatus::Link.to_client(), RequestStatus::Link);
        assert_eq!(RequestStatus::Export.to_client(), RequestStatus::Export);

        assert!(!RequestStatus::Idle.locks_request());
        assert!(!RequestStatus::Missing.locks_request());
        assert!(!RequestStatus::Request.locks_request());
        assert!(!RequestStatus::Plan.locks_request());
        assert!(RequestStatus::Link.locks_request());
        assert!(RequestStatus::Export.locks_request());
    }

    #[test]
    fn requester_state_mutators_and_active() {
        let mut state = RequesterState::new(3);
        assert_eq!(state.slots.len(), 3);
        assert!(!state.is_active());

        state.set_slot_key(0, Some(oak_planks()), 4);
        assert_eq!(state.slots[0].key, Some(oak_planks()));
        assert_eq!(state.slots[0].batch, 4);
        assert_eq!(state.slots[0].status, RequestStatus::Idle);

        state.set_slot_amount(0, 16);
        assert_eq!(state.slots[0].amount, 16);

        state.set_slot_batch(0, 0);
        assert_eq!(state.slots[0].batch, 1);
        state.set_slot_batch(0, -10);
        assert_eq!(state.slots[0].batch, 1);
        state.set_slot_batch(0, 8);
        assert_eq!(state.slots[0].batch, 8);

        state.slots[0].status = RequestStatus::Request;
        assert!(!state.is_active());
        state.slots[0].status = RequestStatus::Missing;
        assert!(state.is_active());

        state.set_slot_enabled(0, false);
        assert!(!state.slots[0].enabled);
        assert_eq!(state.slots[0].status, RequestStatus::Idle);
        assert!(!state.is_active());

        state.set_slot_amount(0, 0);
        assert_eq!(state.slots[0], RequestSlot::default());

        state.set_slot_key(1, Some(iron_ingot()), 1);
        state.set_slot_amount(1, 32);
        state.set_slot_key(1, None, 1);
        assert_eq!(state.slots[1], RequestSlot::default());

        // Out-of-bounds calls are safe no-ops.
        state.set_slot_key(99, Some(oak_planks()), 1);
        state.set_slot_enabled(99, false);
        state.set_slot_amount(99, 10);
        state.set_slot_batch(99, 10);
        state.reset_slot(99);
    }

    #[test]
    fn tick_submits_craft_and_completes_link() {
        let mut backend = MockBackend::default();
        let planks = oak_planks();
        backend.craftable.insert(planks.clone());
        backend.stock.insert(planks.clone(), 4);

        let mut state = RequesterState::new(1);
        state.set_slot_key(0, Some(planks.clone()), 4);
        state.set_slot_amount(0, 16);
        state.set_slot_batch(0, 4);

        let pos = [0, 64, 0];
        assert!(tick_requester_with(&mut backend, pos, &mut state));
        assert_eq!(state.slots[0].status, RequestStatus::Link);
        assert_eq!(state.tick_cooldown, ACTIVE_TICK_CADENCE);
        assert_eq!(backend.requests_made, vec![(planks.clone(), 4)]);
        assert_eq!(backend.ended_drains, 1);
        let link = state.slots[0].link.expect("link set");

        // Cooldown skips 4 ticks, runs on 5th.
        for _ in 0..4 {
            assert!(!tick_requester_with(&mut backend, pos, &mut state));
        }
        assert!(!tick_requester_with(&mut backend, pos, &mut state));
        assert_eq!(state.slots[0].status, RequestStatus::Link);
        assert_eq!(state.tick_cooldown, ACTIVE_TICK_CADENCE);

        // Complete the job and verify return to Idle and 20-tick cadence.
        backend.jobs.insert(link, JobState::Done);
        state.tick_cooldown = 0;
        assert!(tick_requester_with(&mut backend, pos, &mut state));
        assert_eq!(state.slots[0].status, RequestStatus::Idle);
        assert_eq!(state.slots[0].link, None);
        assert_eq!(state.tick_cooldown, IDLE_TICK_CADENCE);
    }

    #[test]
    fn tick_missing_ingredients_then_recovers() {
        let mut backend = MockBackend::default();
        let planks = oak_planks();
        backend.craftable.insert(planks.clone());
        backend.next_error = Some(ApiError::MissingIngredients);

        let mut state = RequesterState::new(1);
        state.set_slot_key(0, Some(planks.clone()), 4);
        state.set_slot_amount(0, 16);

        let pos = [1, 64, 1];
        assert!(tick_requester_with(&mut backend, pos, &mut state));
        assert_eq!(state.slots[0].status, RequestStatus::Missing);
        assert_eq!(state.tick_cooldown, IDLE_TICK_CADENCE);

        // Still missing on next active tick -> stays Missing, no change.
        state.tick_cooldown = 0;
        assert!(!tick_requester_with(&mut backend, pos, &mut state));
        assert_eq!(state.slots[0].status, RequestStatus::Missing);

        // Ingredients arrive -> transitions to Link.
        backend.next_error = None;
        state.tick_cooldown = 0;
        assert!(tick_requester_with(&mut backend, pos, &mut state));
        assert_eq!(state.slots[0].status, RequestStatus::Link);
        assert!(state.slots[0].link.is_some());
    }

    #[test]
    fn tick_skips_when_already_stocked_or_requesting_or_uncraftable() {
        let mut backend = MockBackend::default();
        let planks = oak_planks();
        backend.craftable.insert(planks.clone());
        backend.stock.insert(planks.clone(), 16);

        let mut state = RequesterState::new(1);
        state.set_slot_key(0, Some(planks.clone()), 4);
        state.set_slot_amount(0, 16);

        let pos = [2, 64, 2];
        assert!(!tick_requester_with(&mut backend, pos, &mut state));
        assert!(backend.requests_made.is_empty());

        // Below stock, but grid is already requesting this key.
        backend.stock.insert(planks.clone(), 0);
        backend.requesting.insert(planks.clone());
        state.tick_cooldown = 0;
        assert!(!tick_requester_with(&mut backend, pos, &mut state));
        assert!(backend.requests_made.is_empty());

        // Not requesting, but not craftable.
        backend.requesting.clear();
        backend.craftable.clear();
        state.tick_cooldown = 0;
        assert!(!tick_requester_with(&mut backend, pos, &mut state));
        assert!(backend.requests_made.is_empty());
    }

    #[test]
    fn tick_handles_non_missing_errors_export_and_cancel_all() {
        let mut backend = MockBackend::default();
        let planks = oak_planks();
        backend.craftable.insert(planks.clone());
        backend.next_error = Some(ApiError::NoCpu);

        let mut state = RequesterState::new(2);
        state.set_slot_key(0, Some(planks.clone()), 4);
        state.set_slot_amount(0, 16);
        state.slots[1].status = RequestStatus::Export;

        let pos = [3, 64, 3];
        assert!(tick_requester_with(&mut backend, pos, &mut state));
        assert_eq!(state.slots[0].status, RequestStatus::Idle);
        assert_eq!(state.slots[1].status, RequestStatus::Idle);

        // Start a real link, then cancel_all_links.
        backend.next_error = None;
        state.tick_cooldown = 0;
        assert!(tick_requester_with(&mut backend, pos, &mut state));
        let link = state.slots[0].link.expect("active link");
        cancel_all_links_with(&mut backend, &mut state);
        assert_eq!(backend.cancelled, vec![link]);
        assert_eq!(state.slots[0].link, None);
        assert_eq!(state.slots[0].status, RequestStatus::Idle);
    }

    #[test]
    fn calculating_is_plan() {
        let mut backend = MockBackend::default();
        let planks = oak_planks();
        backend.craftable.insert(planks.clone());
        backend.next_error = Some(ApiError::Calculating);

        let mut state = RequesterState::new(1);
        state.set_slot_key(0, Some(planks.clone()), 4);
        state.set_slot_amount(0, 16);

        let pos = [4, 64, 4];
        assert!(tick_requester_with(&mut backend, pos, &mut state));
        assert_eq!(state.slots[0].status, RequestStatus::Plan);
        assert_eq!(state.slots[0].status.to_client(), RequestStatus::Idle);

        // Still calculating on the next active tick: stays Plan.
        state.tick_cooldown = 0;
        tick_requester_with(&mut backend, pos, &mut state);
        assert_eq!(state.slots[0].status, RequestStatus::Plan);

        // The calculation is done: the request is answered and Plan goes to Link.
        backend.next_error = None;
        state.tick_cooldown = 0;
        assert!(tick_requester_with(&mut backend, pos, &mut state));
        assert_eq!(state.slots[0].status, RequestStatus::Link);
        assert!(state.slots[0].link.is_some());
    }

    #[test]
    fn missing_stays_missing_while_calculating() {
        let mut backend = MockBackend::default();
        let planks = oak_planks();
        backend.craftable.insert(planks.clone());
        backend.next_error = Some(ApiError::MissingIngredients);

        let mut state = RequesterState::new(1);
        state.set_slot_key(0, Some(planks), 4);
        state.set_slot_amount(0, 16);

        let pos = [5, 64, 5];
        assert!(tick_requester_with(&mut backend, pos, &mut state));
        assert_eq!(state.slots[0].status, RequestStatus::Missing);

        // Re-planning asynchronously must not blink back to Plan / Idle.
        backend.next_error = Some(ApiError::Calculating);
        state.tick_cooldown = 0;
        assert!(!tick_requester_with(&mut backend, pos, &mut state));
        assert_eq!(state.slots[0].status, RequestStatus::Missing);

        // Once ingredients arrive and planning finishes, Missing advances to Link.
        backend.next_error = None;
        state.tick_cooldown = 0;
        assert!(tick_requester_with(&mut backend, pos, &mut state));
        assert_eq!(state.slots[0].status, RequestStatus::Link);
    }
}
