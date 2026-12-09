// SPDX-License-Identifier: Apache-2.0

//! Canonical request-local maps and sets with fallible storage growth.
//!
//! [`OrderedMap`] keeps unique keys in a sorted vector. Binary search gives
//! deterministic lookup and iteration follows key order regardless of insertion
//! order, without hash seeds or per-node tree allocations. [`OrderedSet`] reuses
//! that storage with unit values rather than maintaining a second algorithm.
//! Borrowed-key lookup avoids allocating a temporary owned key.
//!
//! This trades insertion/removal speed for simple, fallible ownership: a shift
//! can move a linear number of entries and a comparison may itself inspect long
//! keys. Callers must budget those costs before accepting hostile input. The map
//! does not enforce work, cancellation or key/value size limits on their behalf.
//!
//! New membership reserves capacity before mutation; replacing an existing value
//! needs no growth. An [`Entry`] holds an exclusive borrow and pre-reserved slot,
//! so installation cannot lose that reservation to another mutation. Construction
//! of the supplied value (including its `Default`) remains the caller's concern.

use crate::allocation::{AllocationError as E, RetainCapacity, TryClone};
use std::borrow::Borrow;

/// Canonically ordered request-local index with no infallible allocating insertion.
///
/// Insertion shifts up to `len()` entries; callers must charge that work before
/// inserting attacker-controlled data. Read-only lookup uses binary search.
#[derive(Debug, Eq, PartialEq)]
pub struct OrderedMap<K, V> {
    /// Sorted unique keys and their owned or borrowed values.
    entries: Vec<(K, V)>,
}
impl<K, V> Default for OrderedMap<K, V> {
    /// Starts empty without allocating storage.
    fn default() -> Self {
        Self {
            // Start with an empty backing vector whose key order is already valid.
            entries: Vec::new(),
        }
    }
}
impl<K: Ord, V> OrderedMap<K, V> {
    /// Starts empty without allocating storage.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Returns the exact unique entry count, also an upper bound on one insertion shift.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    /// Returns whether the index is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    /// Finds a borrowed key without allocating.
    /// Returns the occupied index or the insertion point that preserves ordering.
    /// Borrowed and owned key ordering must agree, as required by [`Borrow`].
    fn position<Q: Ord + ?Sized>(&self, key: &Q) -> Result<usize, usize>
    where
        K: Borrow<Q>,
    {
        // Compare borrowed keys in the sorted vector and retain the insertion index on a miss.
        self.entries
            .binary_search_by(|(existing, _)| existing.borrow().cmp(key))
    }
    /// Returns immutable value access for one exact borrowed key.
    pub fn get<Q: Ord + ?Sized>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
    {
        // Borrow only the value when binary search locates the key.
        self.position(key).ok().map(|index| &self.entries[index].1)
    }
    /// Returns mutable request-local value access without growing storage.
    pub fn get_mut<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
    {
        // Keep the key and its position fixed while granting mutable access to the value.
        self.position(key)
            .ok()
            .map(|index| &mut self.entries[index].1)
    }
    /// Checks exact membership without allocating.
    pub fn contains_key<Q: Ord + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.position(key).is_ok()
    }
    /// Inserts with fallible growth, returning replaced data if the key already existed.
    ///
    /// # Errors
    /// Returns allocation failure without changing the index when growth cannot be reserved.
    pub fn insert(&mut self, key: K, value: V) -> Result<Option<V>, E> {
        // Use one binary search to distinguish replacement from an insertion that may need
        // capacity.
        match self.position(&key) {
            // Preserve the stored key: replacement changes only its associated value.
            Ok(index) => Ok(Some(std::mem::replace(&mut self.entries[index].1, value))),
            Err(index) => {
                // Reserve before shifting: a failed reservation leaves membership and values intact.
                self.entries.try_retain(1)?;
                // Shift the sorted suffix into the available capacity and install the new key and
                // value.
                self.entries.insert(index, (key, value));
                // Signal that insertion added a key without replacing a value.
                Ok(None)
            }
        }
    }
    /// Reserves a vacant entry before any nonallocating default is installed.
    ///
    /// Holding the returned handle prevents intervening map mutations. Dropping
    /// it without installation leaves membership unchanged, but may retain capacity.
    ///
    /// # Errors
    /// Returns allocation failure before changing entry membership.
    pub fn entry(&mut self, key: K) -> Result<Entry<'_, K, V>, E> {
        // Check the key once so the entry handle can reuse its position.
        let position = self.position(&key);
        // Reserve an additional slot only when the key is vacant.
        if position.is_err() {
            self.entries.try_retain(1)?;
        }
        // Return the exclusive map borrow with the original key and the established position.
        Ok(Entry {
            // Hold the mutable borrow so intervening insertions cannot invalidate the stored
            // position.
            map: self,
            // Keep ownership of the key until the entry is installed or dropped.
            key,
            // Retain the occupied index or the insertion point in the sorted vector.
            position,
        })
    }
    /// Removes one exact key without allocating.
    /// Removing an entry shifts its sorted suffix; callers must account for that work.
    pub fn remove<Q: Ord + ?Sized>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
    {
        // Remove only an exact match and return its value after the sorted suffix shifts.
        self.position(key)
            .ok()
            .map(|index| self.entries.remove(index).1)
    }
    /// Enumerates keys and values in canonical order without copying them.
    #[must_use = "iterators do nothing unless consumed"]
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = (&K, &V)> {
        // Project each borrowed pair without exposing the backing tuple as a mutable entry.
        self.entries.iter().map(|(k, v)| (k, v))
    }
    /// Enumerates canonical borrowed keys without allocating.
    #[must_use = "iterators do nothing unless consumed"]
    pub fn keys(&self) -> impl DoubleEndedIterator<Item = &K> {
        self.entries.iter().map(|(k, _)| k)
    }
    /// Enumerates canonical borrowed values without allocating.
    #[must_use = "iterators do nothing unless consumed"]
    pub fn values(&self) -> impl DoubleEndedIterator<Item = &V> {
        self.entries.iter().map(|(_, v)| v)
    }
    /// Moves canonical values out without allocating or cloning them.
    pub fn into_values(self) -> impl Iterator<Item = V> {
        self.entries.into_iter().map(|(_, v)| v)
    }
}
impl<K: TryClone, V: TryClone> TryClone for OrderedMap<K, V> {
    /// Copies retained canonical entries fallibly without repeating insertion work.
    fn try_clone(&self) -> Result<Self, E> {
        // Copying the already-sorted sequence preserves uniqueness without quadratic reinsertion.
        Ok(Self {
            entries: self.entries.try_clone()?,
        })
    }
}
impl<K: Ord + Borrow<Q>, Q: Ord + ?Sized, V> std::ops::Index<&Q> for OrderedMap<K, V> {
    type Output = V;

    /// Accesses an already established key; untrusted membership must use `get` first.
    ///
    /// # Panics
    /// Panics if the caller has not established that the key is present.
    fn index(&self, key: &Q) -> &V {
        // Treat an absent key as a caller invariant failure for indexing syntax.
        self.get(key).expect("established ordered index key")
    }
}
impl<K, V> IntoIterator for OrderedMap<K, V> {
    type Item = (K, V);
    type IntoIter = std::vec::IntoIter<(K, V)>;
    /// Moves entries in canonical order without allocating.
    fn into_iter(self) -> Self::IntoIter {
        self.entries.into_iter()
    }
}
impl<'a, K, V> IntoIterator for &'a OrderedMap<K, V> {
    type Item = &'a (K, V);
    type IntoIter = std::slice::Iter<'a, (K, V)>;
    /// Borrows entries in canonical order without allocating.
    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter()
    }
}
/// A reserved occupied/vacant slot; no allocation occurs when its value is installed.
pub struct Entry<'a, K, V> {
    /// Exclusively borrowed request-local index.
    map: &'a mut OrderedMap<K, V>,
    /// Owned insertion key, discarded when already present.
    key: K,
    /// Canonical occupied index or pre-reserved insertion position.
    position: Result<usize, usize>,
}
impl<'a, K, V> Entry<'a, K, V> {
    /// Installs the supplied nonallocating value after successful reservation.
    ///
    /// An occupied slot keeps its current value and drops the supplied value.
    /// Arguments are evaluated before this method runs, even for occupied slots.
    pub fn or_insert(self, value: V) -> &'a mut V {
        // Reuse the position established when the entry was reserved.
        let index = match self.position {
            // Keep the existing value and let the supplied value drop.
            Ok(index) => index,
            Err(index) => {
                // Install the new entry with capacity reserved while obtaining the handle.
                self.map.entries.insert(index, (self.key, value));
                index
            }
        };
        // Give the caller mutable access to the value at the final position.
        &mut self.map.entries[index].1
    }
}
impl<'a, K, V: Default> Entry<'a, K, V> {
    /// Installs an empty default; callers must use a nonallocating `Default` implementation.
    /// The default is constructed even when the key already exists.
    pub fn or_default(self) -> &'a mut V {
        // Construct the empty default before delegating the occupied or vacant decision.
        self.or_insert(V::default())
    }
}

/// Canonically ordered unique membership using the same fallible storage as an index.
#[derive(Debug, Eq, PartialEq)]
pub struct OrderedSet<K>(OrderedMap<K, ()>);
impl<K> Default for OrderedSet<K> {
    /// Starts empty without allocating.
    fn default() -> Self {
        // Use an empty map with unit values as the set’s backing storage.
        Self(OrderedMap::default())
    }
}
impl<K: Ord> OrderedSet<K> {
    /// Starts empty without allocating.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Returns the unique key count and insertion-shift upper bound.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }
    /// Checks whether the set is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    /// Inserts membership after a fallible growth reservation.
    ///
    /// # Errors
    /// Returns allocation failure without adding a key.
    pub fn insert(&mut self, key: K) -> Result<bool, E> {
        // Convert map replacement into a Boolean that reports whether membership was added.
        self.0.insert(key, ()).map(|old| old.is_none())
    }
    /// Checks borrowed exact membership without allocating.
    pub fn contains<Q: Ord + ?Sized>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        self.0.contains_key(key)
    }
    /// Removes exact membership without allocating.
    pub fn remove<Q: Ord + ?Sized>(&mut self, key: &Q) -> bool
    where
        K: Borrow<Q>,
    {
        // Report successful removal by checking for the stored unit value.
        self.0.remove(key).is_some()
    }
    /// Borrows all keys in canonical order without allocating.
    #[must_use = "iterators do nothing unless consumed"]
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = &K> {
        self.0.keys()
    }
}
impl<K> IntoIterator for OrderedSet<K> {
    type Item = K;
    type IntoIter = std::iter::Map<std::vec::IntoIter<(K, ())>, fn((K, ())) -> K>;
    /// Moves keys out in canonical order without allocating.
    fn into_iter(self) -> Self::IntoIter {
        // Move keys out and discard their unit values without collecting a new vector.
        self.0.entries.into_iter().map(|(k, ())| k)
    }
}
impl<'a, K> IntoIterator for &'a OrderedSet<K> {
    type Item = &'a K;
    type IntoIter = std::iter::Map<std::slice::Iter<'a, (K, ())>, fn(&'a (K, ())) -> &'a K>;
    /// Borrows keys in canonical order without allocating.
    fn into_iter(self) -> Self::IntoIter {
        // Borrow each key and omit the map’s unit value from iteration.
        self.0.entries.iter().map(|(k, ())| k)
    }
}

#[cfg(test)]
#[path = "../tests/unit/ordered.rs"]
mod tests;
