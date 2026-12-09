// SPDX-License-Identifier: Apache-2.0

//! Fallible storage and shared ownership for already-bounded request data.
//!
//! [`RetainCapacity`] reserves vector elements or string bytes before mutation;
//! [`text`], [`boxed`] and [`Shared::try_new`] cover owned text, boxed children and
//! immutable shared roots. [`TryClone`] propagates failure through composite
//! values instead of hiding allocating copies behind ordinary `Clone`.
//!
//! These helpers enforce allocation success, not semantic limits. Callers must
//! check count, depth, total retention, work and cancellation before requesting
//! storage. A successful reservation also does not make an entire request atomic:
//! callers must keep incomplete results private until validation finishes.
//!
//! Every explicit reservation goes through [`checkpoint`]. With the
//! `allocation-testing` feature, tests can fail a chosen boundary or request
//! cancellation there; ordinary builds do not install a process-wide allocator
//! hook. Checkpoints count reservation attempts even when existing capacity would
//! suffice, so their sequence describes this implementation, not physical mallocs.

/// Allocation or capacity failure without formatting, heap-owned error text or partial output.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AllocationError;

/// Checks the test-only request-local allocation policy before an actual reservation.
///
/// # Errors
/// Returns an injected failure in instrumented tests; production builds always continue.
pub fn checkpoint() -> Result<(), AllocationError> {
    #[cfg(feature = "allocation-testing")]
    // Let the active test scope observe the reservation before the caller requests storage.
    testing::checkpoint()?;
    Ok(())
}

/// Fallible capacity growth shared by vectors and strings, with test-only failure observation.
pub trait RetainCapacity {
    /// Reserves additional elements/bytes before changing any retained content.
    ///
    /// # Errors
    /// Returns allocation/capacity failure or a deterministic test failure.
    fn try_retain(&mut self, additional: usize) -> Result<(), AllocationError>;
    /// Requests the minimum additional capacity, without changing retained content.
    ///
    /// The allocator may provide more storage; this avoids the collection's own
    /// speculative growth policy rather than promising an exact heap size.
    ///
    /// # Errors
    /// Returns allocation/capacity failure or a deterministic test failure.
    fn try_retain_exact(&mut self, additional: usize) -> Result<(), AllocationError>;
}

impl<T> RetainCapacity for Vec<T> {
    /// Checks the local policy before forwarding to the vector's fallible reservation.
    fn try_retain(&mut self, additional: usize) -> Result<(), AllocationError> {
        checkpoint()?;
        // Reserve additional elements relative to the vector’s current length.
        self.try_reserve(additional).map_err(|_| AllocationError)
    }
    /// Checks the local policy before forwarding to the vector's exact reservation.
    fn try_retain_exact(&mut self, additional: usize) -> Result<(), AllocationError> {
        checkpoint()?;
        // Request the minimum additional element capacity without the vector’s usual growth margin.
        self.try_reserve_exact(additional)
            .map_err(|_| AllocationError)
    }
}

impl RetainCapacity for String {
    /// Checks the local policy before forwarding to fallible UTF-8 byte retention.
    fn try_retain(&mut self, additional: usize) -> Result<(), AllocationError> {
        checkpoint()?;
        // Reserve additional UTF-8 bytes relative to the string’s current length.
        self.try_reserve(additional).map_err(|_| AllocationError)
    }
    /// Checks the local policy before forwarding to exact fallible UTF-8 byte retention.
    fn try_retain_exact(&mut self, additional: usize) -> Result<(), AllocationError> {
        checkpoint()?;
        // Request the needed bytes without adding a separate speculative growth margin.
        self.try_reserve_exact(additional)
            .map_err(|_| AllocationError)
    }
}

/// Deterministic allocation-boundary testing, absent from ordinary dependency builds.
///
/// This simulates reservation failure, not physical system-wide memory exhaustion.
/// Each scope affects only its calling thread and restores prior state on unwind.
#[cfg(feature = "allocation-testing")]
pub mod testing;

/// Fallibly constructed immutable shared ownership for allocation-aware public contracts.
///
/// Unlike standard `Arc` construction, this type offers no infallible allocating
/// constructor or slice conversion. Cloning shares an existing allocation.
/// Construction only covers this wrapper's allocation: any allocations used to
/// build `T` must already have succeeded through the caller's fallible path.
pub struct Shared<T>(triomphe::Arc<T>);

impl<T> Shared<T> {
    /// Creates shared ownership, returning allocation failure instead of aborting.
    ///
    /// # Errors
    /// Returns [`AllocationError`] if the shared header/data allocation fails.
    pub fn try_new(value: T) -> Result<Self, AllocationError> {
        // The checkpoint precedes ownership publication; failure drops the supplied value.
        checkpoint()?;
        // Allocate the shared value and reference count together, then wrap the successful owner.
        triomphe::Arc::try_new(value)
            .map(Self)
            .map_err(|_| AllocationError)
    }
}
impl<T> Clone for Shared<T> {
    /// Shares immutable ownership without allocating another value or header.
    fn clone(&self) -> Self {
        // Retain the existing allocation through the backing owner’s reference count.
        Self(self.0.clone())
    }
}
impl<T> std::ops::Deref for Shared<T> {
    type Target = T;
    /// Borrows the immutable shared value without copying.
    fn deref(&self) -> &T {
        &self.0
    }
}
impl<T> AsRef<T> for Shared<T> {
    /// Borrows the immutable shared value without copying.
    fn as_ref(&self) -> &T {
        self
    }
}
impl<T: std::fmt::Debug> std::fmt::Debug for Shared<T> {
    /// Delegates to the value's existing safe diagnostic projection.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl<T: PartialEq> PartialEq for Shared<T> {
    /// Compares retained meaning rather than allocator identity.
    fn eq(&self, other: &Self) -> bool {
        // Dereference both owners so equality uses the stored values.
        **self == **other
    }
}
impl<T: Eq> Eq for Shared<T> {}

/// Copies previously bounded owned data using fallible allocation throughout the implementation.
///
/// Callers must preflight hostile recursive values before copying; this trait is
/// not a validator and does not replace depth, retention or cancellation policy.
pub trait TryClone: Sized {
    /// Returns an exact independent copy or an allocation failure, never partial ownership.
    ///
    /// # Errors
    /// Returns [`AllocationError`] when any constituent allocation cannot be reserved.
    fn try_clone(&self) -> Result<Self, AllocationError>;
}

/// Copies previously bounded UTF-8 bytes without an infallible string growth operation.
///
/// # Errors
/// Returns [`AllocationError`] when capacity or allocator limits prevent the copy.
pub fn text(value: &str) -> Result<String, AllocationError> {
    // Start with an empty owned UTF-8 buffer.
    let mut result = String::new();
    // Reserve one byte of capacity for each input UTF-8 byte before copying.
    result
        .try_retain_exact(value.len())
        .map_err(|_| AllocationError)?;
    // UTF-8 byte length is also the capacity required by push_str, so it cannot grow here.
    result.push_str(value);
    Ok(result)
}

/// Moves a value into a fallible standard box without changing public data representations.
///
/// The reviewed dependency checks the global allocation result for null; errors
/// are discarded directly, never formatted or converted to allocating I/O errors.
///
/// # Errors
/// Returns [`AllocationError`] when the box allocation fails.
pub fn boxed<T>(value: T) -> Result<Box<T>, AllocationError> {
    checkpoint()?;
    // Transfer ownership to the fallible box operation, which drops the input if allocation fails.
    trybox::or_drop(value).map_err(|_| AllocationError)
}

impl TryClone for String {
    /// Copies the exact UTF-8 bytes after one fallible reservation.
    fn try_clone(&self) -> Result<Self, AllocationError> {
        text(self)
    }
}
impl TryClone for u64 {
    /// Copies a nonallocating scalar used by optional length restrictions.
    fn try_clone(&self) -> Result<Self, AllocationError> {
        Ok(*self)
    }
}
impl<T: ?Sized> TryClone for &T {
    /// Copies a borrowed reference without allocating or copying the referent.
    fn try_clone(&self) -> Result<Self, AllocationError> {
        Ok(*self)
    }
}
impl<T: TryClone> TryClone for Vec<T> {
    /// Reserves the outer collection and copies every owned child fallibly.
    fn try_clone(&self) -> Result<Self, AllocationError> {
        copy_slice(self)
    }
}

/// Copies a preflighted borrowed slice with fallible outer and constituent retention.
///
/// # Errors
/// Returns [`AllocationError`] when any outer reservation or child copy fails.
pub fn copy_slice<T: TryClone>(values: &[T]) -> Result<Vec<T>, AllocationError> {
    // Start an empty vector before reserving capacity for the entire input slice.
    let mut result = Vec::new();
    // Reserve all outer element slots before any child clone is attempted.
    result
        .try_retain_exact(values.len())
        .map_err(|_| AllocationError)?;
    // Keep the copied prefix local: a failed child drops it instead of exposing a partial copy.
    for value in values {
        // Complete the fallible child clone before adding that child to the reserved vector.
        result.push(value.try_clone()?);
    }
    Ok(result)
}
impl<T: TryClone> TryClone for Box<T> {
    /// Copies the child and reserves its box, propagating either allocation failure.
    fn try_clone(&self) -> Result<Self, AllocationError> {
        // Finish copying the child before allocating its new box.
        boxed((**self).try_clone()?)
    }
}
impl<T: TryClone> TryClone for Option<T> {
    /// Preserves absence without allocating and copies present values fallibly.
    fn try_clone(&self) -> Result<Self, AllocationError> {
        // Move a child allocation error outside the option so it propagates to the caller.
        self.as_ref().map(TryClone::try_clone).transpose()
    }
}
impl<A: TryClone, B: TryClone> TryClone for (A, B) {
    /// Copies both tuple fields without exposing an incomplete tuple.
    fn try_clone(&self) -> Result<Self, AllocationError> {
        // Copy fields in tuple order and drop the first copy if the second field fails.
        Ok((self.0.try_clone()?, self.1.try_clone()?))
    }
}
impl<A: TryClone, B: TryClone, C: TryClone> TryClone for (A, B, C) {
    /// Copies a complete nominal key fallibly, dropping any successful prefix on failure.
    fn try_clone(&self) -> Result<Self, AllocationError> {
        Ok((
            // Copy the first component before proceeding to the rest of the tuple.
            self.0.try_clone()?,
            // Copy the second component after the first succeeds.
            self.1.try_clone()?,
            // Finish the tuple only after all three copies succeed.
            self.2.try_clone()?,
        ))
    }
}
impl TryClone for std::convert::Infallible {
    /// Eliminates the uninhabited closed-reference representation.
    fn try_clone(&self) -> Result<Self, AllocationError> {
        // An empty match is exhaustive because an `Infallible` value cannot exist.
        match *self {}
    }
}

#[cfg(test)]
#[path = "../tests/unit/allocation.rs"]
mod tests;
