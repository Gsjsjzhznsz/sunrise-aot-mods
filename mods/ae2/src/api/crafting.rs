//! Crafting requests (lane s0-seam-storage; docs/addon-api.md, seam 2).
//!
//! A mod asks the grid of a node to craft, and follows the job by its link: what ME Requester needs. The job is
//! worked out and started as a machine's (AE2's Crafting Card on an export bus or interface: CRAFT_LESS, a CPU chosen
//! for automation); its final output goes into the network, where the requester takes it from. The first call begins
//! the calculation and answers `Calculating`. Later calls with the same position and key answer it once it is planned
//! and started, as AE2's `MultiCraftingTracker` polls its future.
//!
//! A link is a job id. AE2 forgets a finished job's end at a restart: `status` then answers `Unknown`, which a
//! requester treats as "no job runs for this link" (ICraftingLink read back with no CPU is cancelled, as in Java).
//!
//! Mirrors: `appeng.api.networking.crafting.ICraftingService` (isCraftable, getCraftables, isRequesting,
//! isRequestingAny, beginCraftingCalculation with CalculationStrategy.CRAFT_LESS, submitJob),
//! `appeng.api.networking.crafting.ICraftingRequester` (getRequestedJobs, jobStateChange),
//! `appeng.api.networking.crafting.ICraftingLink` (isCanceled, isDone, cancel, getCraftingID).

use super::{AeKey, ApiError, Pos};
use mod_api::{Host, ServerHost};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

#[derive(Default)]
struct CraftingState {
    active: HashMap<u128, Requester>,
    ended: HashMap<u128, bool>,
    pending_ended: HashMap<Requester, Vec<(CraftingLink, JobState)>>,
}

static STATE: LazyLock<Mutex<CraftingState>> = LazyLock::new(Mutex::default);

fn with_state<R>(f: impl FnOnce(&mut CraftingState) -> R) -> R {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut g)
}

fn map_request_error(msg: &str) -> ApiError {
    if msg == "Network offline" {
        ApiError::Offline
    } else if msg == "not craftable" {
        ApiError::NotCraftable
    } else if msg == "already crafting" {
        ApiError::AlreadyCrafting
    } else if msg.starts_with("No CPU") || msg == "CPU gone" {
        ApiError::NoCpu
    } else if msg == "Missing ingredients" {
        ApiError::MissingIngredients
    } else {
        ApiError::Invalid(msg.to_owned())
    }
}

fn record_request(craft_id: u128, requester: Requester) -> CraftingLink {
    let link = CraftingLink::from_id(craft_id);
    with_state(|s| {
        s.active.insert(craft_id, requester);
        s.ended.remove(&craft_id);
    });
    link
}

/// A crafting job a mod asked for (ICraftingLink): its job id. Save it with `id` and make it again with `from_id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CraftingLink(u128);

impl CraftingLink {
    /// ICraftingLink.getCraftingID.
    pub fn id(self) -> u128 {
        self.0
    }

    /// A link saved with `id`.
    pub fn from_id(id: u128) -> Self {
        Self(id)
    }
}

/// Who asked (ICraftingRequester's host): the requester's block, so `links_of` and `take_ended` answer per block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Requester {
    pub dimension: &'static str,
    pub pos: Pos,
}

/// Where a job stands (ICraftingLink.isDone / isCanceled, and the CPU's progress while it runs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum JobState {
    /// On a CPU: how much of the final output is still to come, of how much.
    Running { remaining: i64, total: i64 },
    /// Finished: the final output went into the network.
    Done,
    /// Cancelled (by a player, `cancel`, or its CPU broken); what the CPU held went back into the network.
    Cancelled,
    /// No job with this id is known now (it ended before a restart, or never ran).
    Unknown,
}

/// ICraftingService.isCraftable on the grid of `pos`: a pattern or an emitter set to "emit to craft" makes `key`.
pub fn is_craftable(host: &dyn Host, pos: Pos, key: &AeKey) -> bool {
    crate::autocraft::craftables(host.dimension(), pos).0.iter().any(|k| k == key)
}

/// ICraftingService.getCraftables: every key the grid of `pos` can make.
pub fn craftables(host: &dyn Host, pos: Pos) -> Vec<AeKey> {
    crate::autocraft::craftables(host.dimension(), pos).0
}

/// ICraftingService.isRequesting (`Some(key)`: a CPU of the grid waits for it) / isRequestingAny (`None`: any CPU of
/// the grid has a job).
pub fn is_requesting(host: &dyn Host, pos: Pos, key: Option<&AeKey>) -> bool {
    crate::autocraft::grid_waiting(host.dimension(), pos, key)
}

/// Asks the grid of `pos` to craft up to `amount` of `key` (CRAFT_LESS: as much as it can make now) for `requester`:
/// the job's link and how much it will make. Refused with why (`NotOnGrid`, `Offline`, `NotCraftable`,
/// `AlreadyCrafting`, `NoCpu`, `MissingIngredients`), or `Calculating` while the grid works the plan out: ask again
/// with the same position and key.
pub fn request(host: &mut dyn ServerHost, pos: Pos, key: &AeKey, amount: i64, requester: Requester) -> Result<(CraftingLink, i64), ApiError> {
    let (grid, online, _) = crate::net::device_state(host.dimension(), pos);
    if grid.is_none() {
        return Err(ApiError::NotOnGrid);
    }
    if !online {
        return Err(ApiError::Offline);
    }
    if amount <= 0 {
        return Err(ApiError::Invalid("amount must be positive".into()));
    }
    match crate::autocraft::request_for_machine(host, pos, key, amount).map_err(|e| map_request_error(&e))? {
        crate::autocraft::MachinePlan::Started { id, amount } => Ok((record_request(id, requester), amount)),
        crate::autocraft::MachinePlan::Calculating => Err(ApiError::Calculating),
    }
}

/// Where the job of `link` stands.
pub fn status(link: CraftingLink) -> JobState {
    if let Some((remaining, total)) = crate::autocraft::job_progress(link.id()) {
        return JobState::Running { remaining, total };
    }
    with_state(|s| match s.ended.get(&link.id()) {
        Some(true) => JobState::Done,
        Some(false) => JobState::Cancelled,
        None => JobState::Unknown,
    })
}

/// ICraftingLink.cancel: cancels the job (its CPU's items go back into the network). False when it isn't running.
pub fn cancel(host: &mut dyn ServerHost, link: CraftingLink) -> bool {
    crate::autocraft::cancel_job(host, link.id())
}

/// ICraftingRequester.getRequestedJobs: the links `requester` asked for that haven't ended (this session).
pub fn links_of(requester: Requester) -> Vec<CraftingLink> {
    with_state(|s| {
        let mut links: Vec<CraftingLink> = s
            .active
            .iter()
            .filter_map(|(&id, &req)| (req == requester).then_some(CraftingLink::from_id(id)))
            .collect();
        links.sort();
        links
    })
}

/// ICraftingRequester.jobStateChange, polled: the links of `requester` that ended since the last call, with how
/// (`Done` or `Cancelled`). Each end is answered once.
pub fn take_ended(requester: Requester) -> Vec<(CraftingLink, JobState)> {
    with_state(|s| s.pending_ended.remove(&requester).unwrap_or_default())
}

/// Hook (s0-seam-hooks calls it from `autocraft::run_cpus`, beside `craft_cards::job_ended`): a job ended, done or
/// cancelled. With no request made through this module it does nothing.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn job_ended(craft_id: u128, done: bool) {
    with_state(|s| {
        let Some(requester) = s.active.remove(&craft_id) else {
            return;
        };
        s.ended.insert(craft_id, done);
        let state = if done { JobState::Done } else { JobState::Cancelled };
        s.pending_ended.entry(requester).or_default().push((CraftingLink::from_id(craft_id), state));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_signature_frozen() {
        let _: fn(&mut dyn ServerHost, Pos, &AeKey, i64, Requester) -> Result<(CraftingLink, i64), ApiError> = request;
    }

    #[test]
    fn calculating_has_its_text() {
        assert_eq!(ApiError::Calculating.to_string(), "crafting calculation in progress");
    }

    #[test]
    fn empty_job_ended_is_noop() {
        let unknown_id = 0xDEAD_BEEF_CAFE_0001u128;
        job_ended(unknown_id, true);
        assert_eq!(status(CraftingLink::from_id(unknown_id)), JobState::Unknown);
    }

    #[test]
    fn lifecycle_links_status_and_take_ended() {
        let req = Requester { dimension: "minecraft:overworld", pos: [100, 64, 200] };
        let id_done = 0x1111_0000_0000_0001u128;
        let id_cancel = 0x1111_0000_0000_0002u128;

        let link_done = record_request(id_done, req);
        let link_cancel = record_request(id_cancel, req);
        assert_eq!(links_of(req), vec![link_done, link_cancel]);
        assert!(take_ended(req).is_empty());

        job_ended(id_done, true);
        assert_eq!(links_of(req), vec![link_cancel]);
        assert_eq!(status(link_done), JobState::Done);
        assert_eq!(take_ended(req), vec![(link_done, JobState::Done)]);
        assert!(take_ended(req).is_empty());

        job_ended(id_cancel, false);
        assert!(links_of(req).is_empty());
        assert_eq!(status(link_cancel), JobState::Cancelled);
        assert_eq!(take_ended(req), vec![(link_cancel, JobState::Cancelled)]);
        assert!(take_ended(req).is_empty());
    }

    #[test]
    fn error_mapping_covers_machine_errors() {
        assert_eq!(map_request_error("Network offline"), ApiError::Offline);
        assert_eq!(map_request_error("not craftable"), ApiError::NotCraftable);
        assert_eq!(map_request_error("already crafting"), ApiError::AlreadyCrafting);
        assert_eq!(map_request_error("No CPU is free"), ApiError::NoCpu);
        assert_eq!(map_request_error("No CPU is free and big enough"), ApiError::NoCpu);
        assert_eq!(map_request_error("CPU gone"), ApiError::NoCpu);
        assert_eq!(map_request_error("Missing ingredients"), ApiError::MissingIngredients);
        assert_eq!(map_request_error("other"), ApiError::Invalid("other".into()));
    }
}
