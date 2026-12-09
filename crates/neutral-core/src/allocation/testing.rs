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
//! prove that normal cancellation checks reject publication. RAII guards restore
//! outer observation state even during unwinding; cancellation already requested
//! on a token stays requested. Child threads do not inherit either local policy.

use super::AllocationError;
use crate::CancellationToken;
// Use `Cell` for the copyable policy and `RefCell` for the owned cancellation token.
use std::cell::{Cell, RefCell};

/// Scalar-only state: observations cannot allocate while an allocation is failing.
#[derive(Clone, Copy, Default)]
struct State {
    /// Whether a test currently observes this thread.
    active: bool,
    /// Zero-based reservation to reject; absence only counts reservations.
    fail_at: Option<usize>,
    /// Observed reservation count.
    count: usize,
}

thread_local! {
    /// Independent allocation policy for this thread, not inherited by child threads.
    static STATE: Cell<State> = const { Cell::new(State { active: false, fail_at: None, count: 0 }) };
    /// Optional cancellation signal for one reservation inside the current scope.
    static CANCEL: RefCell<Option<(usize, CancellationToken)>> = const { RefCell::new(None) };
}

/// Restores a possibly nested observation scope even when test code panics.
struct Restore(State);

/// Restores the outer cancellation policy after an observed operation or unwind.
struct RestoreCancellation(Option<(usize, CancellationToken)>);
impl Drop for RestoreCancellation {
    /// Restores the previous signal without allocating.
    fn drop(&mut self) {
        // Move the saved token policy back into the thread-local slot as the guard drops.
        CANCEL.with(|signal| *signal.borrow_mut() = self.0.take());
    }
}

impl Drop for Restore {
    /// Restores the prior scalar policy without allocating or formatting.
    fn drop(&mut self) {
        // Replace the inner count and failure policy with the outer scope’s saved state.
        STATE.with(|state| state.set(self.0));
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
    // Install a fresh observation policy while keeping the previous scope for restoration.
    let previous = STATE.with(|state| {
        // Copy the old state before resetting its reservation count.
        let previous = state.get();
        // Start observing with a fresh zero-based checkpoint count.
        state.set(State {
            // Enable checkpoint counting for the current thread.
            active: true,
            // Use the requested failure index, if this sweep selects one.
            fail_at,
            // Count the first attempted reservation at index zero.
            count: 0,
        });
        // Move the saved policy out of the thread-local access closure.
        previous
    });
    // Install restoration before running user code, including code that might unwind.
    let restore = Restore(previous);
    // Run the observed operation while the restoration guard is alive.
    let result = operation();
    // Read the inner count before restoring the outer scope.
    let count = STATE.with(|state| state.get().count);
    // Restore any enclosing reservation observer before returning.
    drop(restore);
    // Return the operation result and the exact number of observed attempts.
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
    // Install a shared cancellation flag for the selected checkpoint while keeping the prior
    // policy.
    let previous = CANCEL.with(|slot| slot.replace(Some((index, signal.clone()))));
    // Restore the outer cancellation policy on ordinary return or panic.
    let restore = RestoreCancellation(previous);
    // Use the reservation count while leaving allocation failure injection disabled.
    let result = observe(None, operation);
    // Restore any enclosing cancellation injection policy before returning.
    drop(restore);
    result
}

/// Rejects exactly one observed reservation before its storage operation begins.
pub(super) fn checkpoint() -> Result<(), AllocationError> {
    STATE.with(|state| {
        // Take a scalar snapshot of the active observer before inspecting this checkpoint.
        let mut current = state.get();
        // Leave ordinary reservations alone when no observer is active.
        if !current.active {
            return Ok(());
        }
        // Compare before incrementing so failure and cancellation share zero-based indexes.
        let failed = current.fail_at == Some(current.count);
        // Check the cancellation signal against the same index used for failure injection.
        CANCEL.with(|signal| {
            // Request cancellation when this reservation reaches the selected index.
            if let Some((index, signal)) = signal.borrow().as_ref()
                && *index == current.count
            {
                // Set the real request flag so the operation follows its normal cancellation path.
                signal.cancel();
            }
        });
        // Record the attempt even when it will fail, keeping sweep counts reproducible.
        current.count += 1;
        // Persist the incremented count before returning the selected outcome.
        state.set(current);
        // Return the injected allocation error only for the chosen reservation.
        if failed { Err(AllocationError) } else { Ok(()) }
    })
}
