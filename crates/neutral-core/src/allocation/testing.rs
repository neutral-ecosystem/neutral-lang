// SPDX-License-Identifier: Apache-2.0

//! Thread-local reservation failure scopes; never replace the process allocator.
//!
//! A sweep first calls [`observe`](crate::allocation::testing::observe)
//! without a failure index to count checkpoints,
//! then repeats the same operation with each zero-based index selected. Setup,
//! fixture construction and result assertions belong outside the observed closure
//! so they do not shift the boundary being tested. The operation itself still
//! owns error propagation, rollback and publication guarantees.
//!
//! [`observe_cancellation`](crate::allocation::testing::observe_cancellation)
//! uses the same checkpoint sequence but cancels a real
//! token instead of synthesizing an allocation error. A passing test must therefore
//! prove that normal cancellation checks reject publication. Nested observations
//! count only their own reservations and restore the entire outer scope on
//! return or unwind. Once set, a cancellation token stays set.

use super::AllocationError;
use crate::CancellationToken;
use std::cell::RefCell;

/// One action tied to an index in the current observation scope.
enum CheckpointAction {
    /// Rejects the selected reservation with a synthetic allocation error.
    FailAt(usize),
    /// Sets the supplied token at the selected reservation.
    CancelAt(usize, CancellationToken),
}

/// The reservation count and its policy are installed and restored together.
struct State {
    /// Optional action for this scope’s own checkpoint sequence.
    action: Option<CheckpointAction>,
    /// Observed reservation count.
    count: usize,
}

thread_local! {
    /// The current thread’s active scope, absent during ordinary reservations.
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

/// Restores a possibly nested observation scope even when test code panics.
struct Restore(Option<State>);

impl Drop for Restore {
    /// Restores the outer policy and its counter without allocating.
    fn drop(&mut self) {
        STATE.with(|slot| slot.replace(self.0.take()));
    }
}

/// Counts or fails one reservation inside a thread-local, unwind-safe scope.
///
/// Setup and assertions should run outside the closure so only the operation
/// under review contributes to the count. The result carries no partial output
/// unless the operation's own public contract explicitly permits it.
/// The returned count includes the rejected checkpoint if execution reached it;
/// subsequent checkpoints are counted if the operation continues after failure.
pub fn observe<T>(fail_at: Option<usize>, operation: impl FnOnce() -> T) -> (T, usize) {
    observe_with_action(fail_at.map(CheckpointAction::FailAt), operation)
}

/// Runs a fresh counting scope with the supplied checkpoint action.
fn observe_with_action<T>(
    action: Option<CheckpointAction>,
    operation: impl FnOnce() -> T,
) -> (T, usize) {
    // Replace both policy and count before running a potentially nested operation.
    let previous = STATE.with(|slot| slot.replace(Some(State { action, count: 0 })));
    // Restore the entire outer scope on return or unwind.
    let restore = Restore(previous);
    let result = operation();
    // Read the inner count before restoring the outer scope.
    let count = STATE.with(|slot| slot.borrow().as_ref().map_or(0, |state| state.count));
    drop(restore);
    (result, count)
}

/// Cancels at a reservation boundary without returning a synthetic allocation error.
///
/// The operation must observe cancellation through its real token checks and
/// reject publication. The signal and policy remain confined to this thread.
pub fn observe_cancellation<T>(
    index: usize,
    signal: &CancellationToken,
    operation: impl FnOnce() -> T,
) -> (T, usize) {
    observe_with_action(
        Some(CheckpointAction::CancelAt(index, signal.clone())),
        operation,
    )
}

/// Applies the current scope’s action before the reservation begins.
pub(super) fn checkpoint() -> Result<(), AllocationError> {
    STATE.with(|slot| {
        let mut state = slot.borrow_mut();
        // Leave ordinary reservations alone when no observer is active.
        let Some(current) = state.as_mut() else {
            return Ok(());
        };
        // Record this attempt even if its action rejects the reservation.
        let index = current.count;
        current.count += 1;
        match &current.action {
            Some(CheckpointAction::FailAt(target)) if *target == index => Err(AllocationError),
            Some(CheckpointAction::CancelAt(target, signal)) if *target == index => {
                // Set the real request flag so the operation follows its normal cancellation path.
                signal.cancel();
                Ok(())
            }
            _ => Ok(()),
        }
    })
}
