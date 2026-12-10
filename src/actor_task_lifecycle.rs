//! Trusted-host actor task lifetime ledger (not a source Task compiler/runtime).
//! Actor execution and carrier authenticity MUST be checked by the native
//! scheduler before calling this ledger. No guest closure is executed here.
//! The ledger deliberately never invents a physical quiescence receipt.
use std::collections::BTreeMap;
const MAX_TASKS: usize = 1024;
use std::sync::atomic::{AtomicU64, Ordering};

// In-process authority: separate ledgers may have identical numeric actor and
// task fields. Do not let their logical receipts alias. Exhaustion is terminal.
static NEXT_LEDGER: AtomicU64 = AtomicU64::new(1);
fn issue_ledger_identity(counter: &AtomicU64) -> Result<u64, TaskError> {
    counter.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
        if current == 0 { None } else { current.checked_add(1) }
    }).map_err(|_| TaskError::ExhaustedIds)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActorIncarnation {
    pub id: u64,
    pub generation: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TaskId(pub u64);

/// Logical replay fence only; the trusted scheduler must independently
/// authenticate the physical actor WAKE turn and the Future producer receipt.
/// Private fields prevent caller construction, not theft of a copied ticket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskWakeTicket {
    ledger: u64,
    owner: ActorIncarnation,
    task: TaskId,
    generation: u64,
}

/// Logical cleanup receipt. The trusted scheduler must independently prove
/// return of the exact physical cleanup turn and destruction of its captures.
/// Each ordinal is consumed once after the task leaves guest execution.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TaskCleanupReceipt {
    ledger: u64,
    owner: ActorIncarnation,
    task: TaskId,
    ordinal: u8,
}
impl TaskCleanupReceipt {
    pub fn ordinal(self) -> u8 { self.ordinal }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskStage {
    Ready,
    Running,
    Suspending,
    Suspended,
    CleanupReady,
    Cleaning,
    Quarantined,
    Done,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskError {
    StaleActor,
    Stopped,
    Capacity,
    ExhaustedIds,
    MissingTask,
    InvalidTransition,
    ParentUnavailable,
    HasLiveChildren,
    NotQuiescent,
    Cancelled,
    ActorBusy,
    WakeRequired,
    InvalidWake,
    InvalidCleanup,
    Quarantined,
}
#[derive(Clone, Copy, Debug)]
struct Entry {
    parent: Option<TaskId>,
    stage: TaskStage,
    cancel_requested: bool,
    cancel_walk: bool, // transient, cleared before request_cancel returns
    wake_generation: u64,
    cleanup_mask: u64,
    cleanup_receipt: Option<TaskCleanupReceipt>,
}

/// A bounded per-actor logical task ledger. `Done` records still count toward
/// the actor's completion barrier until the runtime explicitly calls `retire`.
/// An awaited Future producer does not hold the actor's physical carrier lease.
pub struct ActorTaskLedger {
    ledger: u64,
    incarnation: ActorIncarnation,
    capacity: usize,
    next_id: u64,
    stopped: bool,
    tasks: BTreeMap<TaskId, Entry>,
}
impl ActorTaskLedger {
    pub fn new(incarnation: ActorIncarnation, capacity: usize) -> Result<Self, TaskError> {
        if incarnation.id == 0 || incarnation.generation == 0 || capacity == 0 || capacity > MAX_TASKS {
            return Err(TaskError::InvalidTransition);
        }
        Ok(Self { ledger: issue_ledger_identity(&NEXT_LEDGER)?, incarnation, capacity, next_id: 0, stopped: false, tasks: BTreeMap::new() })
    }
    fn check_owner(&self, owner: ActorIncarnation) -> Result<(), TaskError> {
        if owner != self.incarnation { Err(TaskError::StaleActor) } else { Ok(()) }
    }
    pub fn admit_in_authenticated_turn(
        &mut self, owner: ActorIncarnation, parent: Option<TaskId>
    ) -> Result<TaskId, TaskError> {
        self.check_owner(owner)?;
        if self.stopped { return Err(TaskError::Stopped); }
        // Check parent identity and lifecycle before revealing actor task
        // occupancy. A fabricated parent must never become a capacity oracle.
        if let Some(p) = parent {
            let entry = self.tasks.get(&p).ok_or(TaskError::ParentUnavailable)?;
            if entry.cancel_requested || entry.stage != TaskStage::Running {
                // A child may be admitted only while its actual parent owns
                // the actor turn, never by a late Future producer or after
                // that parent has suspended or settled.
                return Err(TaskError::ParentUnavailable);
            }
        }
        if self.tasks.len() >= self.capacity { return Err(TaskError::Capacity); }
        self.next_id = self.next_id.checked_add(1).ok_or(TaskError::ExhaustedIds)?;
        let id = TaskId(self.next_id);
        self.tasks.insert(id, Entry {
            parent, stage: TaskStage::Ready, cancel_requested: false, cancel_walk: false, wake_generation: 0,
            cleanup_mask: 0, cleanup_receipt: None
        });
        Ok(id)
    }
    pub fn start_or_resume(
        &mut self, owner: ActorIncarnation, id: TaskId
    ) -> Result<(), TaskError> {
        self.check_owner(owner)?;
        if self.stopped { return Err(TaskError::Stopped); }
        // Validate identity and lifecycle before observing other running
        // tasks, so a forged TaskId never leaks actor scheduling state.
        let task = self.tasks.get(&id).ok_or(TaskError::MissingTask)?;
        if task.cancel_requested { return Err(TaskError::Cancelled); }
        if task.stage == TaskStage::Suspended { return Err(TaskError::WakeRequired); }
        if task.stage != TaskStage::Ready { return Err(TaskError::InvalidTransition); }
        // Suspended tasks are logical concurrency, not simultaneous
        // mutable execution on two physical carriers for one actor.
        if self.tasks.iter().any(|(other, task)|
            *other != id && matches!(task.stage, TaskStage::Running | TaskStage::Suspending | TaskStage::Cleaning)) {
            return Err(TaskError::ActorBusy);
        }
        self.tasks.get_mut(&id).expect("validated task").stage = TaskStage::Running;
        Ok(())
    }
    /// This is a logical ticket consumption check. Only a physical actor WAKE
    /// callback may call it after checking the scheduler's exact incarnation,
    /// carrier lease and trusted producer ticket. It does not do that itself.
    pub fn resume_from_authenticated_wake(
        &mut self, owner: ActorIncarnation, id: TaskId, ticket: TaskWakeTicket
    ) -> Result<(), TaskError> {
        self.check_owner(owner)?;
        if self.stopped { return Err(TaskError::Stopped); }
        // Reject wrong task/replay before revealing another actor turn state.
        let task = self.tasks.get(&id).ok_or(TaskError::MissingTask)?;
        if task.cancel_requested { return Err(TaskError::Cancelled); }
        if task.stage != TaskStage::Suspended || ticket.ledger != self.ledger || ticket.owner != owner
            || ticket.task != id || ticket.generation != task.wake_generation {
            return Err(TaskError::InvalidWake);
        }
        if self.tasks.iter().any(|(other, task)|
            *other != id && matches!(task.stage, TaskStage::Running | TaskStage::Suspending | TaskStage::Cleaning)) {
            return Err(TaskError::ActorBusy);
        }
        self.tasks.get_mut(&id).expect("validated task").stage = TaskStage::Running;
        Ok(())
    }
    pub fn suspend(
        &mut self, owner: ActorIncarnation, id: TaskId
    ) -> Result<TaskWakeTicket, TaskError> {
        self.check_owner(owner)?;
        if self.stopped { return Err(TaskError::Stopped); }
        let task = self.tasks.get_mut(&id).ok_or(TaskError::MissingTask)?;
        if task.cancel_requested { return Err(TaskError::Cancelled); }
        if task.stage != TaskStage::Running { return Err(TaskError::InvalidTransition); }
        task.wake_generation = task.wake_generation.checked_add(1)
            .ok_or(TaskError::ExhaustedIds)?;
        // This callback still owns the physical lease until the trusted
        // carrier has returned, not merely until the Future was registered.
        task.stage = TaskStage::Suspending;
        Ok(TaskWakeTicket { ledger: self.ledger, owner, task: id, generation: task.wake_generation })
    }
    /// Trusted scheduler-only physical-turn retirement acknowledgement.
    /// Logical Future readiness on an external producer cannot call this.
    pub fn confirm_suspended_turn_returned(
        &mut self, owner: ActorIncarnation, id: TaskId, ticket: TaskWakeTicket
    ) -> Result<(), TaskError> {
        self.check_owner(owner)?;
        let task = self.tasks.get_mut(&id).ok_or(TaskError::MissingTask)?;
        if task.stage != TaskStage::Suspending || ticket.ledger != self.ledger || ticket.owner != owner
            || ticket.task != id || ticket.generation != task.wake_generation {
            return Err(TaskError::InvalidWake);
        }
        task.stage = TaskStage::Suspended;
        Ok(())
    }
    /// Called only after the task's physical turn has returned.
    pub fn complete_turn(&mut self, owner: ActorIncarnation, id: TaskId) -> Result<(), TaskError> {
        self.check_owner(owner)?;
        let task = self.tasks.get_mut(&id).ok_or(TaskError::MissingTask)?;
        if task.stage != TaskStage::Running { return Err(TaskError::InvalidTransition); }
        task.stage = if task.cleanup_mask == 0 { TaskStage::Done } else { TaskStage::CleanupReady };
        Ok(())
    }
    /// Cancellation is a request. It does NOT imply physical completion.
    /// A completed parent's result remains settled, but live children are
    /// still marked for cancellation.
    pub fn request_cancel(
        &mut self, owner: ActorIncarnation, id: TaskId
    ) -> Result<(), TaskError> {
        self.check_owner(owner)?;
        if !self.tasks.contains_key(&id) { return Err(TaskError::MissingTask); }
        // IDs strictly increase on admission, and a parent cannot retire
        // while any child remains. BTreeMap iteration therefore visits each
        // parent before its children. Collect the exact subtree in one ordered
        // pass, then publish under the existing exclusive ledger borrow.
        // Cursor over strictly increasing IDs. Parent entries precede their
        // children. Overwrite each transient mark (including unrelated roots)
        // independently of prior cancellation and scratch bits. Exclusive
        // &mut self prevents external observation until publication completes.
        // No heap allocation and no task-count-sized stack scratch.
        use std::ops::Bound::{Excluded, Unbounded};
        let mut previous = TaskId(0);
        while let Some((&child, entry)) = self.tasks.range((Excluded(previous), Unbounded)).next() {
            let selected = child == id || entry.parent.is_some_and(|p|
                self.tasks.get(&p).is_some_and(|parent| parent.cancel_walk));
            self.tasks.get_mut(&child).expect("cursor entry exists").cancel_walk = selected;
            previous = child;
        }
        for entry in self.tasks.values_mut() {
            entry.cancel_requested |= entry.cancel_walk;
            entry.cancel_walk = false;
        }
        Ok(())
    }
    pub fn stop(&mut self, owner: ActorIncarnation) -> Result<(), TaskError> {
        self.check_owner(owner)?;
        self.stopped = true;
        for task in self.tasks.values_mut() { task.cancel_requested = true; }
        Ok(())
    }
    /// Scheduler-owned cancellation cleanup callback for never-started or
    /// suspended tasks. An actively running guest turn MUST return first.
    pub fn cleanup_cancelled(
        &mut self, owner: ActorIncarnation, id: TaskId
    ) -> Result<(), TaskError> {
        self.check_owner(owner)?;
        let task = self.tasks.get_mut(&id).ok_or(TaskError::MissingTask)?;
        if !task.cancel_requested ||
            (task.stage != TaskStage::Ready && task.stage != TaskStage::Suspended) {
            return Err(TaskError::NotQuiescent);
        }
        task.stage = if task.cleanup_mask == 0 { TaskStage::Done } else { TaskStage::CleanupReady };
        Ok(())
    }
    /// Trusted compiler/runtime bridge: commit only a fully initialized
    /// contiguous capture ordinal. This ledger does not own guest captures.
    pub fn commit_cleanup(
        &mut self, owner: ActorIncarnation, id: TaskId, ordinal: u8
    ) -> Result<(), TaskError> {
        self.check_owner(owner)?;
        if self.stopped { return Err(TaskError::Stopped); }
        let task = self.tasks.get_mut(&id).ok_or(TaskError::MissingTask)?;
        if task.cancel_requested { return Err(TaskError::Cancelled); }
        if task.stage != TaskStage::Running || ordinal >= 64
            || u32::from(ordinal) != task.cleanup_mask.count_ones() {
            return Err(TaskError::InvalidCleanup);
        }
        task.cleanup_mask |= 1u64 << ordinal;
        Ok(())
    }
    /// Claim one LIFO cleanup handler after the guest turn has physically
    /// returned. STOP does not suppress cleanup; quarantine does.
    pub fn claim_cleanup(
        &mut self, owner: ActorIncarnation, id: TaskId
    ) -> Result<TaskCleanupReceipt, TaskError> {
        self.check_owner(owner)?;
        let task = self.tasks.get(&id).ok_or(TaskError::MissingTask)?;
        if task.stage != TaskStage::CleanupReady || task.cleanup_mask == 0
            || task.cleanup_receipt.is_some() {
            return Err(TaskError::InvalidCleanup);
        }
        if self.tasks.values().any(|t| t.stage == TaskStage::Quarantined) {
            return Err(TaskError::Quarantined);
        }
        if self.tasks.values().any(|t|
            matches!(t.stage, TaskStage::Running | TaskStage::Suspending | TaskStage::Cleaning)) {
            return Err(TaskError::ActorBusy);
        }
        let ordinal = (63 - task.cleanup_mask.leading_zeros()) as u8;
        let receipt = TaskCleanupReceipt { ledger: self.ledger, owner, task: id, ordinal };
        let task = self.tasks.get_mut(&id).expect("validated task");
        task.cleanup_receipt = Some(receipt);
        task.stage = TaskStage::Cleaning;
        Ok(receipt)
    }
    /// Only an authenticated scheduler receipt of physical return AND
    /// capture destruction may discharge the corresponding obligation.
    pub fn confirm_cleanup_turn_returned(
        &mut self, owner: ActorIncarnation, id: TaskId, receipt: TaskCleanupReceipt
    ) -> Result<(), TaskError> {
        self.check_owner(owner)?;
        let task = self.tasks.get_mut(&id).ok_or(TaskError::MissingTask)?;
        if task.stage != TaskStage::Cleaning || task.cleanup_receipt != Some(receipt) {
            return Err(TaskError::InvalidCleanup);
        }
        task.cleanup_mask &= !(1u64 << receipt.ordinal);
        task.cleanup_receipt = None;
        task.stage = if task.cleanup_mask == 0 { TaskStage::Done } else { TaskStage::CleanupReady };
        Ok(())
    }
    /// Incomplete cleanup retains its debt and stops the actor ledger. No
    /// further guest dispatch or cleanup claim can reclaim quarantined state.
    pub fn quarantine_cleanup_turn(
        &mut self, owner: ActorIncarnation, id: TaskId, receipt: TaskCleanupReceipt
    ) -> Result<(), TaskError> {
        self.check_owner(owner)?;
        let task = self.tasks.get(&id).ok_or(TaskError::MissingTask)?;
        if task.stage != TaskStage::Cleaning || task.cleanup_receipt != Some(receipt) {
            return Err(TaskError::InvalidCleanup);
        }
        self.stop(owner)?;
        let task = self.tasks.get_mut(&id).expect("validated task");
        task.cleanup_receipt = None;
        task.stage = TaskStage::Quarantined;
        Ok(())
    }
    /// Must follow proof that this exact task's physical callback/cleanup has
    /// returned. Never infer this from a Promise result or Future settlement.
    pub fn retire(&mut self, owner: ActorIncarnation, id: TaskId) -> Result<(), TaskError> {
        self.check_owner(owner)?;
        let task = self.tasks.get(&id).ok_or(TaskError::MissingTask)?;
        if task.stage != TaskStage::Done || task.cleanup_mask != 0 || task.cleanup_receipt.is_some() {
            return Err(TaskError::NotQuiescent);
        }
        if self.tasks.values().any(|entry| entry.parent == Some(id)) {
            return Err(TaskError::HasLiveChildren);
        }
        self.tasks.remove(&id);
        Ok(())
    }
    pub fn is_cancel_requested(&self, id: TaskId) -> Option<bool> {
        self.tasks.get(&id).map(|task| task.cancel_requested)
    }
    pub fn stage(&self, id: TaskId) -> Option<TaskStage> {
        self.tasks.get(&id).map(|task| task.stage)
    }
    pub fn outstanding(&self) -> usize { self.tasks.len() }
    pub fn is_physically_quiescent(&self) -> bool { self.tasks.is_empty() }
}

#[cfg(test)]
mod tests {
    use super::*;
    const OWNER: ActorIncarnation = ActorIncarnation { id: 7, generation: 11 };
    fn ledger(n: usize) -> ActorTaskLedger { ActorTaskLedger::new(OWNER, n).unwrap() }
    #[test]
    fn separate_ledgers_reject_identical_numeric_wake_and_cleanup_receipts() {
        for _ in 0..128 {
            let mut a = ledger(2); let mut b = ledger(2);
            let x = a.admit_in_authenticated_turn(OWNER, None).unwrap();
            let y = b.admit_in_authenticated_turn(OWNER, None).unwrap();
            assert_eq!(x, y); // local IDs deliberately collide
            a.start_or_resume(OWNER, x).unwrap(); b.start_or_resume(OWNER, y).unwrap();
            a.commit_cleanup(OWNER,x,0).unwrap(); b.commit_cleanup(OWNER,y,0).unwrap();
            let wa=a.suspend(OWNER,x).unwrap(); let wb=b.suspend(OWNER,y).unwrap();
            assert_ne!(wa,wb);
            assert_eq!(b.confirm_suspended_turn_returned(OWNER,y,wa),Err(TaskError::InvalidWake));
            assert_eq!(b.stage(y),Some(TaskStage::Suspending));
            a.confirm_suspended_turn_returned(OWNER,x,wa).unwrap();
            b.confirm_suspended_turn_returned(OWNER,y,wb).unwrap();
            assert_eq!(b.resume_from_authenticated_wake(OWNER,y,wa),Err(TaskError::InvalidWake));
            assert_eq!(b.stage(y),Some(TaskStage::Suspended));
            a.resume_from_authenticated_wake(OWNER,x,wa).unwrap();
            b.resume_from_authenticated_wake(OWNER,y,wb).unwrap();
            a.complete_turn(OWNER,x).unwrap(); b.complete_turn(OWNER,y).unwrap();
            let ra=a.claim_cleanup(OWNER,x).unwrap(); let rb=b.claim_cleanup(OWNER,y).unwrap();
            assert_ne!(ra,rb);
            assert_eq!(b.confirm_cleanup_turn_returned(OWNER,y,ra),Err(TaskError::InvalidCleanup));
            assert_eq!(b.quarantine_cleanup_turn(OWNER,y,ra),Err(TaskError::InvalidCleanup));
            assert_eq!(b.stage(y),Some(TaskStage::Cleaning));
            a.confirm_cleanup_turn_returned(OWNER,x,ra).unwrap();
            b.confirm_cleanup_turn_returned(OWNER,y,rb).unwrap();
            a.retire(OWNER,x).unwrap(); b.retire(OWNER,y).unwrap();
        }
    }
    #[test]
    fn ledger_identity_exhaustion_and_concurrent_issuance() {
        let counter=AtomicU64::new(u64::MAX-64);
        let mut ids=std::thread::scope(|scope| {
            let mut workers=Vec::new();
            for _ in 0..8 {
                let c=&counter;
                workers.push(scope.spawn(move || {
                    (0..16).filter_map(|_|issue_ledger_identity(c).ok()).collect::<Vec<_>>()
                }));
            }
            workers.into_iter().flat_map(|w|w.join().unwrap()).collect::<Vec<_>>()
        });
        ids.sort_unstable();
        assert_eq!(ids, ((u64::MAX-64)..u64::MAX).collect::<Vec<_>>());
        for _ in 0..64 { assert_eq!(issue_ledger_identity(&counter),Err(TaskError::ExhaustedIds)); }
    }
    #[test]
    fn cancellation_cursor_full_capacity_and_prior_cancelled_root() {
        let mut l=ledger(MAX_TASKS);
        let root=l.admit_in_authenticated_turn(OWNER,None).unwrap();
        l.start_or_resume(OWNER,root).unwrap();
        let mut children=Vec::new();
        for _ in 1..MAX_TASKS {
            children.push(l.admit_in_authenticated_turn(OWNER,Some(root)).unwrap());
        }
        assert_eq!(l.admit_in_authenticated_turn(OWNER,Some(root)),Err(TaskError::Capacity));
        l.request_cancel(OWNER,children[0]).unwrap();
        assert_eq!(l.is_cancel_requested(children[1]),Some(false));
        l.request_cancel(OWNER,root).unwrap();
        l.request_cancel(OWNER,root).unwrap();
        assert_eq!(l.is_cancel_requested(root),Some(true));
        for id in children {
            assert_eq!(l.is_cancel_requested(id),Some(true));
            l.cleanup_cancelled(OWNER,id).unwrap();
            l.retire(OWNER,id).unwrap();
        }
        l.complete_turn(OWNER,root).unwrap();
        l.retire(OWNER,root).unwrap();
        assert!(l.is_physically_quiescent());
    }

    #[test]
    fn cursor_overwrites_stale_marks_and_does_not_use_prior_cancellation() {
        let mut l=ledger(4);
        let a=l.admit_in_authenticated_turn(OWNER,None).unwrap();
        let b=l.admit_in_authenticated_turn(OWNER,None).unwrap();
        l.start_or_resume(OWNER,b).unwrap();
        let c=l.admit_in_authenticated_turn(OWNER,Some(b)).unwrap();
        l.complete_turn(OWNER,b).unwrap();
        // Deliberate white-box contamination of scratch and unrelated marks.
        l.tasks.get_mut(&b).unwrap().cancel_requested=true;
        for e in l.tasks.values_mut() { e.cancel_walk=true; }
        l.request_cancel(OWNER,a).unwrap();
        assert_eq!(l.is_cancel_requested(a),Some(true));
        assert_eq!(l.is_cancel_requested(b),Some(true));
        assert_eq!(l.is_cancel_requested(c),Some(false));
        assert!(l.tasks.values().all(|e| !e.cancel_walk));
        l.request_cancel(OWNER,b).unwrap();
        assert_eq!(l.is_cancel_requested(c),Some(true));
        assert!(l.tasks.values().all(|e| !e.cancel_walk));
        l.cleanup_cancelled(OWNER,c).unwrap();l.retire(OWNER,c).unwrap();
        l.retire(OWNER,b).unwrap();
        l.cleanup_cancelled(OWNER,a).unwrap();l.retire(OWNER,a).unwrap();
        assert!(l.is_physically_quiescent());
    }
    #[test]
    fn cancellation_visits_deep_subtree_and_preserves_unrelated_root() {
        let mut l=ledger(1024);
        let root=l.admit_in_authenticated_turn(OWNER,None).unwrap();
        let sibling=l.admit_in_authenticated_turn(OWNER,None).unwrap();
        let mut chain=vec![root];
        for _ in 0..1022 {
            let p=*chain.last().unwrap();
            l.start_or_resume(OWNER,p).unwrap();
            let c=l.admit_in_authenticated_turn(OWNER,Some(p)).unwrap();
            l.complete_turn(OWNER,p).unwrap();
            chain.push(c);
        }
        l.request_cancel(OWNER,root).unwrap();
        for &id in &chain { assert_eq!(l.is_cancel_requested(id),Some(true)); }
        assert_eq!(l.is_cancel_requested(sibling),Some(false));
        assert_eq!(l.retire(OWNER,root),Err(TaskError::HasLiveChildren));
        let last=*chain.last().unwrap();
        l.cleanup_cancelled(OWNER,last).unwrap();
        for id in chain.into_iter().rev() { l.retire(OWNER,id).unwrap(); }
        l.start_or_resume(OWNER,sibling).unwrap();
        l.complete_turn(OWNER,sibling).unwrap();
        l.retire(OWNER,sibling).unwrap();
        assert!(l.is_physically_quiescent());
    }
    #[test]
    fn completed_parent_still_owns_and_cancels_nested_child() {
        let mut l = ledger(8);
        let p = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        l.start_or_resume(OWNER, p).unwrap();
        let c = l.admit_in_authenticated_turn(OWNER, Some(p)).unwrap();
        l.complete_turn(OWNER, p).unwrap();
        assert_eq!(l.retire(OWNER, p), Err(TaskError::HasLiveChildren));
        l.request_cancel(OWNER, p).unwrap();
        assert_eq!(l.stage(p), Some(TaskStage::Done));
        assert_eq!(l.start_or_resume(OWNER, c), Err(TaskError::Cancelled));
        l.cleanup_cancelled(OWNER, c).unwrap();
        l.retire(OWNER, c).unwrap();
        l.retire(OWNER, p).unwrap();
        assert!(l.is_physically_quiescent());
    }
    #[test]
    fn stop_during_await_keeps_done_barrier_closed_until_cleanup() {
        let mut l = ledger(8);
        let t = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        l.start_or_resume(OWNER, t).unwrap();
        let ticket = l.suspend(OWNER, t).unwrap();
        l.confirm_suspended_turn_returned(OWNER, t, ticket).unwrap();
        l.stop(OWNER).unwrap();
        assert_eq!(l.start_or_resume(OWNER, t), Err(TaskError::Stopped));
        assert_eq!(l.admit_in_authenticated_turn(OWNER, None), Err(TaskError::Stopped));
        assert!(!l.is_physically_quiescent());
        l.cleanup_cancelled(OWNER, t).unwrap();
        assert!(!l.is_physically_quiescent());
        l.retire(OWNER, t).unwrap();
        assert!(l.is_physically_quiescent());
    }
    #[test]
    fn running_task_cannot_be_cleanup_retired_by_stop() {
        let mut l = ledger(8);
        let t = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        l.start_or_resume(OWNER, t).unwrap();
        l.stop(OWNER).unwrap();
        assert_eq!(l.cleanup_cancelled(OWNER, t), Err(TaskError::NotQuiescent));
        assert_eq!(l.retire(OWNER, t), Err(TaskError::NotQuiescent));
        l.complete_turn(OWNER, t).unwrap();
        l.retire(OWNER, t).unwrap();
        assert!(l.is_physically_quiescent());
    }
    #[test]
    fn quota_and_generation_fence() {
        let mut l = ledger(1);
        let t = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        assert_eq!(l.admit_in_authenticated_turn(OWNER, None), Err(TaskError::Capacity));
        let stale = ActorIncarnation { id: 7, generation: 12 };
        assert_eq!(l.stop(stale), Err(TaskError::StaleActor));
        assert_eq!(l.start_or_resume(stale, t), Err(TaskError::StaleActor));
        l.start_or_resume(OWNER, t).unwrap();
        l.complete_turn(OWNER, t).unwrap();
        l.retire(OWNER, t).unwrap();
        assert!(l.admit_in_authenticated_turn(OWNER, None).is_ok());
    }
    #[test]
    fn missing_task_identity_precedes_actor_busy_signal() {
        let mut l = ledger(2);
        let running = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        l.start_or_resume(OWNER, running).unwrap();
        let ghost = TaskId(999);
        assert_eq!(l.start_or_resume(OWNER, ghost), Err(TaskError::MissingTask));
        let bogus = TaskWakeTicket {
            ledger: l.ledger, owner: OWNER, task: ghost, generation: 1
        };
        assert_eq!(l.resume_from_authenticated_wake(OWNER, ghost, bogus),
            Err(TaskError::MissingTask));
        l.complete_turn(OWNER, running).unwrap();
        l.retire(OWNER, running).unwrap();
    }
    #[test]
    fn parent_must_be_actively_running_to_admit_nested_task() {
        let mut l = ledger(4);
        let parent = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        assert_eq!(l.admit_in_authenticated_turn(OWNER, Some(parent)),
            Err(TaskError::ParentUnavailable));
        l.start_or_resume(OWNER, parent).unwrap();
        let child = l.admit_in_authenticated_turn(OWNER, Some(parent)).unwrap();
        l.start_or_resume(OWNER, child).unwrap_err(); // same mutable actor turn
        let wake = l.suspend(OWNER, parent).unwrap();
        l.confirm_suspended_turn_returned(OWNER, parent, wake).unwrap();
        assert_eq!(l.admit_in_authenticated_turn(OWNER, Some(parent)),
            Err(TaskError::ParentUnavailable));
        l.resume_from_authenticated_wake(OWNER, parent, wake).unwrap();
        l.complete_turn(OWNER, parent).unwrap();
        assert_eq!(l.admit_in_authenticated_turn(OWNER, Some(parent)),
            Err(TaskError::ParentUnavailable));
        l.request_cancel(OWNER, parent).unwrap();
        l.cleanup_cancelled(OWNER, child).unwrap();
        l.retire(OWNER, child).unwrap();
        l.retire(OWNER, parent).unwrap();
        assert!(l.is_physically_quiescent());
    }
    #[test]
    fn wake_replay_wrong_task_and_stale_incarnation_fail_closed() {
        let mut l = ledger(3);
        let a = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        let b = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        l.start_or_resume(OWNER, a).unwrap();
        let first = l.suspend(OWNER, a).unwrap();
        assert_eq!(l.resume_from_authenticated_wake(OWNER, a, first),
            Err(TaskError::InvalidWake));
        l.confirm_suspended_turn_returned(OWNER, a, first).unwrap();
        assert_eq!(l.resume_from_authenticated_wake(OWNER, b, first),
            Err(TaskError::InvalidWake));
        let stale = ActorIncarnation { id: OWNER.id, generation: OWNER.generation + 1 };
        assert_eq!(l.resume_from_authenticated_wake(stale, a, first),
            Err(TaskError::StaleActor));
        l.resume_from_authenticated_wake(OWNER, a, first).unwrap();
        assert_eq!(l.resume_from_authenticated_wake(OWNER, a, first),
            Err(TaskError::InvalidWake));
        let second = l.suspend(OWNER, a).unwrap();
        l.confirm_suspended_turn_returned(OWNER, a, second).unwrap();
        assert_ne!(first, second);
        assert_eq!(l.resume_from_authenticated_wake(OWNER, a, first),
            Err(TaskError::InvalidWake));
        l.resume_from_authenticated_wake(OWNER, a, second).unwrap();
        l.complete_turn(OWNER, a).unwrap();
        l.retire(OWNER, a).unwrap();
        l.start_or_resume(OWNER, b).unwrap();
        l.complete_turn(OWNER, b).unwrap();
        l.retire(OWNER, b).unwrap();
        assert!(l.is_physically_quiescent());
    }
    #[test]
    fn stop_revokes_late_wake_without_forging_physical_retirement() {
        let mut l = ledger(1);
        let t = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        l.start_or_resume(OWNER, t).unwrap();
        let wake = l.suspend(OWNER, t).unwrap();
        l.confirm_suspended_turn_returned(OWNER, t, wake).unwrap();
        l.stop(OWNER).unwrap();
        assert_eq!(l.resume_from_authenticated_wake(OWNER, t, wake),
            Err(TaskError::Stopped));
        assert!(!l.is_physically_quiescent());
        l.cleanup_cancelled(OWNER, t).unwrap();
        assert!(!l.is_physically_quiescent());
        l.retire(OWNER, t).unwrap();
        assert!(l.is_physically_quiescent());
    }
    #[test]
    fn physical_suspend_completion_precedes_resume_and_cleanup() {
        let mut l = ledger(2);
        let a = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        let b = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        l.start_or_resume(OWNER, a).unwrap();
        let ticket = l.suspend(OWNER, a).unwrap();
        assert_eq!(l.stage(a), Some(TaskStage::Suspending));
        assert_eq!(l.start_or_resume(OWNER, b), Err(TaskError::ActorBusy));
        assert_eq!(l.resume_from_authenticated_wake(OWNER, a, ticket),
            Err(TaskError::InvalidWake));
        l.stop(OWNER).unwrap();
        assert_eq!(l.cleanup_cancelled(OWNER, a), Err(TaskError::NotQuiescent));
        assert_eq!(l.retire(OWNER, a), Err(TaskError::NotQuiescent));
        let stale = TaskWakeTicket { generation: ticket.generation + 1, ..ticket };
        assert_eq!(l.confirm_suspended_turn_returned(OWNER, a, stale),
            Err(TaskError::InvalidWake));
        l.confirm_suspended_turn_returned(OWNER, a, ticket).unwrap();
        assert_eq!(l.confirm_suspended_turn_returned(OWNER, a, ticket),
            Err(TaskError::InvalidWake));
        assert_eq!(l.resume_from_authenticated_wake(OWNER, a, ticket),
            Err(TaskError::Stopped));
        l.cleanup_cancelled(OWNER, a).unwrap();
        l.retire(OWNER, a).unwrap();
        l.cleanup_cancelled(OWNER, b).unwrap();
        l.retire(OWNER, b).unwrap();
        assert!(l.is_physically_quiescent());
    }
    #[test]
    fn concurrent_logical_tasks_never_run_mutable_actor_turns_together() {
        let mut l = ledger(2);
        let a = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        let b = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        l.start_or_resume(OWNER, a).unwrap();
        assert_eq!(l.start_or_resume(OWNER, b), Err(TaskError::ActorBusy));
        let ticket = l.suspend(OWNER, a).unwrap();
        assert_eq!(l.start_or_resume(OWNER, b), Err(TaskError::ActorBusy));
        assert_eq!(l.resume_from_authenticated_wake(OWNER, a, ticket),
            Err(TaskError::InvalidWake));
        l.confirm_suspended_turn_returned(OWNER, a, ticket).unwrap();
        l.start_or_resume(OWNER, b).unwrap();
        assert_eq!(l.resume_from_authenticated_wake(OWNER, a, ticket),
            Err(TaskError::ActorBusy));
        l.complete_turn(OWNER, b).unwrap();
        l.retire(OWNER, b).unwrap();
        assert_eq!(l.start_or_resume(OWNER, a), Err(TaskError::WakeRequired));
        l.resume_from_authenticated_wake(OWNER, a, ticket).unwrap();
        l.complete_turn(OWNER, a).unwrap();
        l.retire(OWNER, a).unwrap();
        assert!(l.is_physically_quiescent());
    }

    #[test]
    fn invalid_parent_cannot_probe_capacity_or_consume_a_task_id() {
        let mut l = ledger(1);
        let parent = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        l.start_or_resume(OWNER, parent).unwrap();

        // Even at full capacity, a guessed parent must fail on identity first.
        assert_eq!(
            l.admit_in_authenticated_turn(OWNER, Some(TaskId(u64::MAX))),
            Err(TaskError::ParentUnavailable)
        );
        // A real active parent may observe the capacity bound.
        assert_eq!(
            l.admit_in_authenticated_turn(OWNER, Some(parent)),
            Err(TaskError::Capacity)
        );
        assert_eq!(l.outstanding(), 1);

        l.complete_turn(OWNER, parent).unwrap();
        l.retire(OWNER, parent).unwrap();
        let next = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        assert_eq!(next, TaskId(parent.0 + 1));
    }

    #[test]
    fn full_width_cleanup_lifo_blocks_retirement_and_replay() {
        let mut l = ledger(2);
        let task = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        let other = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        l.start_or_resume(OWNER, task).unwrap();
        assert_eq!(l.commit_cleanup(OWNER, task, 1), Err(TaskError::InvalidCleanup));
        for n in 0..64 { l.commit_cleanup(OWNER, task, n).unwrap(); }
        assert_eq!(l.commit_cleanup(OWNER, task, 64), Err(TaskError::InvalidCleanup));
        l.complete_turn(OWNER, task).unwrap();
        assert_eq!(l.stage(task), Some(TaskStage::CleanupReady));
        assert_eq!(l.retire(OWNER, task), Err(TaskError::NotQuiescent));
        let mut previous = None;
        for ordinal in (0..64).rev() {
            let receipt = l.claim_cleanup(OWNER, task).unwrap();
            assert_eq!(receipt.ordinal(), ordinal);
            assert_eq!(l.start_or_resume(OWNER, other), Err(TaskError::ActorBusy));
            assert_eq!(l.retire(OWNER, task), Err(TaskError::NotQuiescent));
            if let Some(old) = previous {
                assert_eq!(l.confirm_cleanup_turn_returned(OWNER, task, old), Err(TaskError::InvalidCleanup));
            }
            assert_eq!(l.confirm_cleanup_turn_returned(OWNER, other, receipt), Err(TaskError::InvalidCleanup));
            l.confirm_cleanup_turn_returned(OWNER, task, receipt).unwrap();
            assert_eq!(l.confirm_cleanup_turn_returned(OWNER, task, receipt), Err(TaskError::InvalidCleanup));
            previous = Some(receipt);
        }
        assert_eq!(l.stage(task), Some(TaskStage::Done));
        l.retire(OWNER, task).unwrap();
        l.start_or_resume(OWNER, other).unwrap();
        l.complete_turn(OWNER, other).unwrap();
        l.retire(OWNER, other).unwrap();
        assert!(l.is_physically_quiescent());
    }

    #[test]
    fn cancelled_suspension_needs_physical_return_and_cleanup_receipt() {
        let mut l = ledger(1);
        let task = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        l.start_or_resume(OWNER, task).unwrap();
        l.commit_cleanup(OWNER, task, 0).unwrap();
        let wake = l.suspend(OWNER, task).unwrap();
        l.stop(OWNER).unwrap();
        assert_eq!(l.cleanup_cancelled(OWNER, task), Err(TaskError::NotQuiescent));
        l.confirm_suspended_turn_returned(OWNER, task, wake).unwrap();
        l.cleanup_cancelled(OWNER, task).unwrap();
        assert_eq!(l.resume_from_authenticated_wake(OWNER, task, wake), Err(TaskError::Stopped));
        assert_eq!(l.retire(OWNER, task), Err(TaskError::NotQuiescent));
        let receipt = l.claim_cleanup(OWNER, task).unwrap();
        l.confirm_cleanup_turn_returned(OWNER, task, receipt).unwrap();
        l.retire(OWNER, task).unwrap();
        assert!(l.is_physically_quiescent());
    }

    #[test]
    fn quarantined_cleanup_retains_debt_and_blocks_sibling_claim() {
        let mut l = ledger(2);
        let a = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        let b = l.admit_in_authenticated_turn(OWNER, None).unwrap();
        for task in [a,b] {
            l.start_or_resume(OWNER, task).unwrap();
            l.commit_cleanup(OWNER, task, 0).unwrap();
            l.complete_turn(OWNER, task).unwrap();
        }
        let receipt = l.claim_cleanup(OWNER, a).unwrap();
        assert_eq!(l.claim_cleanup(OWNER, b), Err(TaskError::ActorBusy));
        l.quarantine_cleanup_turn(OWNER, a, receipt).unwrap();
        assert_eq!(l.stage(a), Some(TaskStage::Quarantined));
        assert_eq!(l.confirm_cleanup_turn_returned(OWNER, a, receipt), Err(TaskError::InvalidCleanup));
        assert_eq!(l.retire(OWNER, a), Err(TaskError::NotQuiescent));
        assert_eq!(l.claim_cleanup(OWNER, b), Err(TaskError::Quarantined));
        assert_eq!(l.admit_in_authenticated_turn(OWNER, None), Err(TaskError::Stopped));
        assert_eq!(l.outstanding(), 2);
        assert!(!l.is_physically_quiescent());
    }
}
