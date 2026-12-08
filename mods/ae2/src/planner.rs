// The crafting calculations in flight (AE2's CraftingService.CRAFTING_POOL and TickHandler.craftingJobs): each on its
// own worker thread over a snapshot, granted `craftingCalculationTimePerTick` ms a level tick, split among that level's
// calculations. The server never waits for a slice. No `//!` comments: module payloads can't hold inner attributes.

use crate::core::{AeKey, KeyCounter};
use crate::crafting::{self, CalculationStrategy, CraftError, CraftingPlan, Gate, GatePhase, PatternBook, Slice};
use crate::util::Pos;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

/// Workers running at once; the rest of the calculations queue.
pub(crate) const MAX_RUNNING: usize = 4;
/// Level ticks a Ready result waits for its owner's poll.
pub(crate) const UNCLAIMED_TTL: u64 = 200;
/// A worker's stack (the recursion is MAX_DEPTH levels deep).
pub(crate) const STACK_BYTES: usize = 16 << 20;

type Outcome = Result<CraftingPlan, CraftError>;

/// Who a calculation is for: one at a time each (a new begin cancels the old one).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Owner {
    /// CraftConfirmMenu of this player.
    Player(u128),
    /// A machine's request: crafting card, interface, or `api::crafting::request` (its requester's position).
    Machine { dim: &'static str, pos: Pos, key: AeKey },
    /// `/ae2debug plan` at this position.
    Debug { dim: &'static str, pos: Pos },
}

/// Everything a worker needs, owned (taken on the server thread when the calculation begins).
pub(crate) struct Request {
    pub owner: Owner,
    /// The level whose ticks grant its slices.
    pub dim: &'static str,
    pub book: PatternBook,
    pub stock: KeyCounter,
    pub output: AeKey,
    pub amount: i64,
    pub strategy: CalculationStrategy,
}
const _: fn() = || {
    fn send<T: Send + 'static>() {}
    send::<Request>();
};

pub(crate) enum Poll {
    /// Queued or computing.
    Calculating,
    /// Finished; taken out of the planner by this poll.
    Ready(Outcome),
    /// Nothing for this owner (never begun, cancelled, or expired).
    Nothing,
}

/// One calculation in the debug listing.
pub(crate) struct Progress {
    pub owner: Owner,
    pub dim: &'static str,
    pub phase: GatePhase,
    pub steps: u64,
    pub ticks: u64,
}

enum JobState {
    Queued(Box<Request>),
    Running(JoinHandle<Outcome>),
    /// The result and the level tick it became ready.
    Ready(Outcome, u64),
}

struct Job {
    dim: &'static str,
    gate: Arc<Gate>,
    state: JobState,
    /// The level's tick when the calculation began.
    begun: u64,
    /// Order of arrival: queued jobs start oldest first.
    seq: u64,
}

/// The registry. A plain value, so that tests own their own; the server's is a static.
#[derive(Default)]
pub(crate) struct Planner {
    jobs: HashMap<Owner, Job>,
    dying: Vec<(Arc<Gate>, JoinHandle<Outcome>)>,
    ticks: HashMap<&'static str, u64>,
    seq: u64,
}

fn join(handle: JoinHandle<Outcome>) -> Outcome {
    handle.join().unwrap_or_else(|_| Err(CraftError::Bug("The crafting calculation failed (panic).".to_owned())))
}

fn spawn(req: Request, gate: Arc<Gate>) -> std::io::Result<JoinHandle<Outcome>> {
    std::thread::Builder::new().name("ae2-crafting-calculation".to_owned()).stack_size(STACK_BYTES).spawn(move || {
        crafting::calculate_gated(&req.book, &req.stock, &req.output, req.amount, req.strategy, &gate, crafting::PLAN_THREAD_STEPS)
    })
}

/// A Running job whose worker ended becomes Ready, joined now.
fn reap(job: &mut Job, tick: u64) {
    let ended = matches!(&job.state, JobState::Running(handle) if handle.is_finished() || job.gate.phase() == GatePhase::Done);
    if ended && let JobState::Running(handle) = std::mem::replace(&mut job.state, JobState::Ready(Err(CraftError::Cancelled), tick)) {
        job.state = JobState::Ready(join(handle), tick);
    }
}

impl Planner {
    fn tick_of(&self, dim: &'static str) -> u64 {
        self.ticks.get(dim).copied().unwrap_or(0)
    }

    fn running(&self) -> usize {
        self.jobs.values().filter(|j| matches!(j.state, JobState::Running(_))).count()
    }

    fn start(&self, req: Request, gate: &Arc<Gate>) -> JobState {
        let tick = self.tick_of(req.dim);
        match spawn(req, gate.clone()) {
            Ok(handle) => JobState::Running(handle),
            Err(e) => JobState::Ready(Err(CraftError::Bug(format!("The crafting calculation could not start: {e}"))), tick),
        }
    }

    /// Replaces `req.owner`'s calculation (the old one is cancelled and joined later). Spawns the worker now if fewer
    /// than MAX_RUNNING run, else queues it. A spawn error becomes Ready(Err(Bug)), never silent.
    pub(crate) fn begin(&mut self, req: Request) {
        self.cancel(&req.owner);
        let gate = Gate::new();
        let owner = req.owner.clone();
        let dim = req.dim;
        let state = if self.running() < MAX_RUNNING { self.start(req, &gate) } else { JobState::Queued(Box::new(req)) };
        self.seq += 1;
        self.jobs.insert(owner, Job { dim, gate, state, begun: self.tick_of(dim), seq: self.seq });
    }

    /// Ready is answered once. A Running job whose thread finished is joined here, so a result is ready the same tick
    /// the worker ends.
    pub(crate) fn poll(&mut self, owner: &Owner) -> Poll {
        let tick = self.jobs.get(owner).map_or(0, |j| self.tick_of(j.dim));
        let Some(job) = self.jobs.get_mut(owner) else { return Poll::Nothing };
        reap(job, tick);
        if !matches!(job.state, JobState::Ready(..)) {
            return Poll::Calculating;
        }
        match self.jobs.remove(owner).map(|j| j.state) {
            Some(JobState::Ready(outcome, _)) => Poll::Ready(outcome),
            _ => Poll::Nothing,
        }
    }

    /// Cancels and forgets; true if there was one.
    pub(crate) fn cancel(&mut self, owner: &Owner) -> bool {
        let Some(job) = self.jobs.remove(owner) else { return false };
        job.gate.cancel();
        if let JobState::Running(handle) = job.state {
            self.dying.push((job.gate, handle));
        }
        true
    }

    pub(crate) fn is_calculating(&self, owner: &Owner) -> bool {
        self.jobs.get(owner).is_some_and(|j| !matches!(j.state, JobState::Ready(..)))
    }

    /// One level tick of `dim`: reap finished workers into Ready, drop Ready results older than UNCLAIMED_TTL, join
    /// finished `dying` threads, start Queued jobs up to MAX_RUNNING, then grant `slice_for(n)` to each unfinished
    /// job of `dim` (n = how many of them run).
    pub(crate) fn tick_with(&mut self, dim: &'static str, slice_for: impl Fn(usize) -> Slice) {
        let now = {
            let tick = self.ticks.entry(dim).or_insert(0);
            *tick += 1;
            *tick
        };
        let ticks = self.ticks.clone();
        for job in self.jobs.values_mut() {
            reap(job, ticks.get(job.dim).copied().unwrap_or(0));
        }
        self.jobs.retain(|_, job| match job.state {
            JobState::Ready(_, at) => job.dim != dim || now.saturating_sub(at) <= UNCLAIMED_TTL,
            _ => true,
        });
        let (done, alive): (Vec<_>, Vec<_>) = std::mem::take(&mut self.dying).into_iter().partition(|(gate, handle)| handle.is_finished() || gate.phase() == GatePhase::Done);
        self.dying = alive;
        for (_, handle) in done {
            let _ = join(handle);
        }
        let mut queued: Vec<(u64, Owner)> = self.jobs.iter().filter(|(_, j)| matches!(j.state, JobState::Queued(_))).map(|(o, j)| (j.seq, o.clone())).collect();
        queued.sort_by_key(|(seq, _)| *seq);
        for (_, owner) in queued {
            if self.running() >= MAX_RUNNING {
                break;
            }
            let Some(job) = self.jobs.get_mut(&owner) else { continue };
            let gate = job.gate.clone();
            let JobState::Queued(req) = std::mem::replace(&mut job.state, JobState::Ready(Err(CraftError::Cancelled), 0)) else { continue };
            let state = self.start(*req, &gate);
            if let Some(job) = self.jobs.get_mut(&owner) {
                job.state = state;
            }
        }
        let live: Vec<&Job> = self.jobs.values().filter(|j| j.dim == dim && matches!(j.state, JobState::Running(_))).collect();
        let slice = slice_for(live.len());
        for job in live {
            job.gate.grant(slice);
        }
    }

    /// Cancel every gate and join every thread (server stop).
    pub(crate) fn shutdown(&mut self) {
        for job in self.jobs.values() {
            job.gate.cancel();
        }
        for (_, job) in self.jobs.drain() {
            if let JobState::Running(handle) = job.state {
                let _ = join(handle);
            }
        }
        for (gate, handle) in std::mem::take(&mut self.dying) {
            gate.cancel();
            let _ = join(handle);
        }
    }

    pub(crate) fn progress(&self) -> Vec<Progress> {
        let mut all: Vec<(u64, Progress)> = self
            .jobs
            .iter()
            .filter(|(_, j)| !matches!(j.state, JobState::Ready(..)))
            .map(|(owner, j)| {
                let progress = Progress {
                    owner: owner.clone(),
                    dim: j.dim,
                    phase: j.gate.phase(),
                    steps: j.gate.pauses() * crafting::PAUSE_EVERY,
                    ticks: self.tick_of(j.dim).saturating_sub(j.begun),
                };
                (j.seq, progress)
            })
            .collect();
        all.sort_by_key(|(seq, _)| *seq);
        all.into_iter().map(|(_, p)| p).collect()
    }
}

/// AE2's split: max(1, ms * 1000 / jobs) microseconds.
pub(crate) fn budget(ms_per_tick: i32, jobs: usize) -> Slice {
    let micros = u64::try_from(ms_per_tick).unwrap_or(0) * 1000 / (jobs.max(1) as u64);
    Slice::For(Duration::from_micros(micros.max(1)))
}

static PLANNER: Mutex<Option<Planner>> = Mutex::new(None);

fn with<R>(f: impl FnOnce(&mut Planner) -> R) -> R {
    f(PLANNER.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Planner::default))
}

pub(crate) fn begin(req: Request) {
    with(|p| p.begin(req));
}

pub(crate) fn poll(owner: &Owner) -> Poll {
    with(|p| p.poll(owner))
}

pub(crate) fn cancel(owner: &Owner) -> bool {
    with(|p| p.cancel(owner))
}

#[allow(dead_code)] // The registry's own query, kept with its siblings.
pub(crate) fn is_calculating(owner: &Owner) -> bool {
    with(|p| p.is_calculating(owner))
}

pub(crate) fn level_tick(dim: &'static str) {
    let ms = crate::config::config().crafting_calculation_time_per_tick;
    with(|p| p.tick_with(dim, |n| budget(ms, n)));
}

pub(crate) fn progress() -> Vec<Progress> {
    with(|p| p.progress())
}

/// Shuts the planner down (cancels and joins every worker) and forgets it.
pub(crate) fn forget_all() {
    let planner = PLANNER.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(mut planner) = planner {
        planner.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crafting::{Pattern, PatternInput};
    use crate::core::GenericStack;

    fn item(id: &str) -> AeKey {
        AeKey::item(id, "", 0, 0)
    }

    fn book() -> PatternBook {
        let mut book = PatternBook::new();
        book.add(
            Pattern {
                definition: AeKey::item("ae2:processing_pattern", "planks", 0, 0),
                inputs: vec![PatternInput::of(item("minecraft:oak_log"), 1)],
                outputs: vec![GenericStack { what: item("minecraft:oak_planks"), amount: 4 }],
            },
            0,
        );
        book
    }

    fn stock() -> KeyCounter {
        let mut stock = KeyCounter::new();
        stock.add(&item("minecraft:oak_log"), 100);
        stock
    }

    fn debug_owner(x: i32) -> Owner {
        Owner::Debug { dim: "a", pos: [x, 0, 0] }
    }

    fn request(owner: Owner, dim: &'static str, amount: i64) -> Request {
        Request { owner, dim, book: book(), stock: stock(), output: item("minecraft:oak_planks"), amount, strategy: CalculationStrategy::ReportMissingItems }
    }

    fn direct(amount: i64) -> CraftingPlan {
        crafting::calculate(&book(), &stock(), &item("minecraft:oak_planks"), amount, CalculationStrategy::ReportMissingItems).unwrap()
    }

    fn gate_of(planner: &Planner, owner: &Owner) -> Arc<Gate> {
        planner.jobs[owner].gate.clone()
    }

    #[test]
    fn begin_tick_poll() {
        let mut planner = Planner::default();
        let owner = debug_owner(1);
        planner.begin(request(owner.clone(), "a", 40));
        assert!(matches!(planner.poll(&owner), Poll::Calculating));
        assert!(planner.is_calculating(&owner));
        let gate = gate_of(&planner, &owner);
        planner.tick_with("a", |_| Slice::Unbounded);
        assert_eq!(gate.wait_settled(), GatePhase::Done);
        let Poll::Ready(Ok(plan)) = planner.poll(&owner) else { panic!("not ready") };
        let expected = direct(40);
        assert_eq!(plan.bytes, expected.bytes);
        assert_eq!(plan.simulation, expected.simulation);
        assert_eq!(plan.final_output.amount, 40);
        assert!(matches!(planner.poll(&owner), Poll::Nothing));
    }

    #[test]
    fn begin_replaces() {
        let mut planner = Planner::default();
        let owner = debug_owner(1);
        planner.begin(request(owner.clone(), "a", 8));
        let first = gate_of(&planner, &owner);
        planner.begin(request(owner.clone(), "a", 16));
        assert!(first.is_cancelled());
        planner.tick_with("a", |_| Slice::Unbounded);
        gate_of(&planner, &owner).wait_settled();
        planner.tick_with("a", |_| Slice::Unbounded);
        let Poll::Ready(Ok(plan)) = planner.poll(&owner) else { panic!("not ready") };
        assert_eq!(plan.final_output.amount, 16);
        assert!(matches!(planner.poll(&owner), Poll::Nothing));
        planner.shutdown();
    }

    #[test]
    fn cancel_forgets() {
        let mut planner = Planner::default();
        let owner = debug_owner(1);
        planner.begin(request(owner.clone(), "a", 8));
        let gate = gate_of(&planner, &owner);
        assert!(planner.cancel(&owner));
        assert!(!planner.cancel(&owner));
        assert!(matches!(planner.poll(&owner), Poll::Nothing));
        planner.shutdown();
        assert_eq!(gate.phase(), GatePhase::Done);
    }

    #[test]
    fn max_running_queues() {
        let mut planner = Planner::default();
        let owners: Vec<Owner> = (0..MAX_RUNNING as i32 + 2).map(debug_owner).collect();
        for owner in &owners {
            planner.begin(request(owner.clone(), "a", 8));
        }
        let running = |p: &Planner| p.jobs.values().filter(|j| matches!(j.state, JobState::Running(_))).count();
        let queued = |p: &Planner| p.jobs.values().filter(|j| matches!(j.state, JobState::Queued(_))).count();
        assert_eq!((running(&planner), queued(&planner)), (MAX_RUNNING, 2));
        planner.tick_with("a", |_| Slice::Unbounded);
        assert_eq!((running(&planner), queued(&planner)), (MAX_RUNNING, 2));
        for owner in &owners[..MAX_RUNNING] {
            gate_of(&planner, owner).wait_settled();
        }
        planner.tick_with("a", |_| Slice::Unbounded);
        assert_eq!(queued(&planner), 0);
        for owner in &owners[MAX_RUNNING..] {
            gate_of(&planner, owner).wait_settled();
        }
        planner.tick_with("a", |_| Slice::Unbounded);
        for owner in &owners {
            assert!(matches!(planner.poll(owner), Poll::Ready(Ok(_))));
        }
    }

    #[test]
    fn budget_split() {
        assert_eq!(budget(5, 1), Slice::For(Duration::from_micros(5000)));
        assert_eq!(budget(5, 2), Slice::For(Duration::from_micros(2500)));
        assert_eq!(budget(0, 3), Slice::For(Duration::from_micros(1)));
        assert_eq!(budget(-4, 1), Slice::For(Duration::from_micros(1)));
    }

    #[test]
    fn levels_granted_apart() {
        let mut planner = Planner::default();
        let (a, b) = (debug_owner(1), Owner::Debug { dim: "b", pos: [2, 0, 0] });
        planner.begin(request(a.clone(), "a", 40));
        planner.begin(request(b.clone(), "b", 40));
        planner.tick_with("a", |_| Slice::Steps(1));
        let (gate_a, gate_b) = (gate_of(&planner, &a), gate_of(&planner, &b));
        gate_a.wait_settled();
        assert!(gate_a.pauses() >= 1);
        assert_eq!(gate_b.pauses(), 0);
        planner.shutdown();
    }

    #[test]
    fn unclaimed_expires() {
        let mut planner = Planner::default();
        let owner = debug_owner(1);
        planner.begin(request(owner.clone(), "a", 8));
        planner.tick_with("a", |_| Slice::Unbounded);
        gate_of(&planner, &owner).wait_settled();
        planner.tick_with("a", |_| Slice::Unbounded);
        for _ in 0..UNCLAIMED_TTL {
            planner.tick_with("a", |_| Slice::Unbounded);
        }
        assert!(matches!(planner.poll(&owner), Poll::Ready(_)));
        planner.begin(request(owner.clone(), "a", 8));
        planner.tick_with("a", |_| Slice::Unbounded);
        gate_of(&planner, &owner).wait_settled();
        planner.tick_with("a", |_| Slice::Unbounded);
        for _ in 0..=UNCLAIMED_TTL {
            planner.tick_with("a", |_| Slice::Unbounded);
        }
        assert!(matches!(planner.poll(&owner), Poll::Nothing));
    }

    #[test]
    fn shutdown_joins_all() {
        let mut planner = Planner::default();
        let owners: Vec<Owner> = (0..MAX_RUNNING as i32 + 1).map(debug_owner).collect();
        for owner in &owners {
            planner.begin(request(owner.clone(), "a", 100_000));
        }
        let gates: Vec<Arc<Gate>> = owners.iter().map(|o| gate_of(&planner, o)).collect();
        gate_of(&planner, &owners[1]).grant(Slice::Steps(1));
        planner.shutdown();
        assert!(planner.jobs.is_empty());
        assert!(planner.dying.is_empty());
        for gate in &gates[..MAX_RUNNING] {
            assert_eq!(gate.phase(), GatePhase::Done);
        }
        assert!(gates[MAX_RUNNING].is_cancelled());
    }

    #[test]
    fn a_panicking_worker_is_a_bug() {
        let handle = std::thread::spawn(|| -> Outcome { panic!("boom") });
        let outcome = join(handle);
        assert!(matches!(outcome, Err(CraftError::Bug(_))));
    }
}
