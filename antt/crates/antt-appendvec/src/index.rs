// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! A fixed-capacity hash index from caller-hashed keys to `u32` ids, written by one thread (the
//! holder of its [`IndexWriter`]) and probed lock-free by any number of readers — the dedup
//! index of an interner whose entries live in an [`AppendVec`](crate::AppendVec).
//! Open addressing, linear probing, no deletion, no resizing: a slot is
//! written ONCE (Release) and read with Acquire. A slot may name an id whose table entry the
//! prober cannot see yet — the writer inserts as it interns, and publishes its table later —
//! so the prober confirms a candidate only against a table length IT acquired (antt's
//! `Terms::find_shared`): what it cannot see it treats as absent. "Full" is reported at a
//! load factor of one half, long before probing degrades. No `unsafe` here beyond
//! viewing the zeroed reservation as atomics.
//!
//! The slots lie in TIERS, each sixteen times the one before, but for the last, which has the whole
//! capacity and may be fewer times. The writer fills one to a half and goes on to the next, so the
//! pages that are written go by the entries and not by the capacity.
//!
//! The memory is committed by tiers too. Windows charges it when it is committed, not when it is
//! touched, and the last tier is most of the index (512 MiB of the 547 of the largest): so the
//! first tier is committed when the index is made, and each of the others by the writer, just
//! before it first uses it. Who may read what, while that happens:
//!
//! - Only the writer commits, and only in `make_room` (which `insert` calls first), one tier at a
//!   time, in order. It commits tier `k` (which is the system call, whose effect on the pages is complete when it returns) and
//!   THEN stores `in_use = k + 1` with Release. No slot of tier `k` is written before that: the
//!   writer's own writes come after the store in its program order.
//! - A reader (`find`) loads `in_use` with Acquire and probes the tiers below it and no others.
//!   So every slot that it reads lies in a tier whose commit happens-before the reader's load of
//!   `in_use` that named the tier (the commit is sequenced before the Release store, which the
//!   Acquire load reads from or after). A reader can therefore never touch a page that is not
//!   committed: reading one would fault, as the reservation is `PROT_NONE` or `PAGE_NOACCESS`
//!   until committed. Tiers are never decommitted or moved, so what one load has shown stays
//!   safe for every later one.
//! - `tier_bounds` (where each tier begins and its size) is filled when the index is made, before
//!   anyone else holds it, and is never changed: readers and the writer read it with no
//!   synchronization of their own, and the commit of a tier is of the bytes `tier_bounds` names.
//! - `in_use` never goes backward and only the writer changes it, so the writer reads it
//!   Relaxed. If the commit is refused, nothing has changed (`in_use` and the writer's tier are
//!   as before), and the next `make_room` or `insert` asks again. A caller that calls `make_room`
//!   before it writes anything else learns of a refusal, whether of capacity or of a commit,
//!   while what it keeps beside the index is still as it was; after an `Ok` the following
//!   `insert` cannot be refused.
//! - The pages of a tier come up zeroed, which is an empty slot, and the writer writes none of
//!   them before the commit has returned.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

use crate::reserve::{Region, ReserveError};

/// Slot layout: bit 63 set = occupied; bits 62..32 = 31 bits of the key's hash (a filter:
/// most non-matching slots are rejected without reading the table); bits 31..0 = the id.
const OCCUPIED: u64 = 1 << 63;

/// The slots of the first tier. (Few under Miri, so that its small tests reach the others.)
const FIRST_TIER: usize = if cfg!(miri) { 16 } else { 1 << 14 };

/// Where each tier of an index of `cap` slots begins, and its size.
fn tiers(cap: usize) -> impl Iterator<Item = (usize, usize)> {
    let next = move |&(at, size): &(usize, usize)| {
        (size < cap).then(|| (at.saturating_add(size), size.saturating_mul(16).min(cap)))
    };
    std::iter::successors(Some((0, FIRST_TIER.min(cap))), next)
}

pub struct AtomicIndex {
    slots: *const AtomicU64,
    /// a power of two
    cap: usize,
    /// of all tiers
    all_slots: usize,
    /// Immutable slot boundaries, indexed in the same order as `tiers(cap)`.
    tier_bounds: Box<[(usize, usize)]>,
    /// How many tiers are probed: the one that is being filled and those before it. It is stored
    /// after a tier is committed and before its first slot is written, so whoever can see an
    /// entry sees its tier, and whoever can see a tier can read it (see the module's docs).
    in_use: AtomicUsize,
    /// The reservation of all tiers; its first `in_use` tiers are committed.
    region: Region,
}

// SAFETY: the slots are atomics, read and written only through atomic operations; the region
// is owned and unmapped on drop after every Arc is gone.
unsafe impl Sync for AtomicIndex {}
// SAFETY: as above; nothing thread-affine.
unsafe impl Send for AtomicIndex {}

/// The one inserter of an [`AtomicIndex`] (not `Clone`; antt moves it, with the table
/// writers, into the session's one driver).
pub struct IndexWriter {
    index: Arc<AtomicIndex>,
    occupied: usize,
    /// the tier that is being filled, and its entries
    tier: (usize, usize),
    in_tier: usize,
}

/// Why an insertion was refused: the index holds half its capacity (inserting more would
/// lengthen probes without bound), or the operating system would not commit the next tier.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IndexFull {
    Capacity { cap: usize },
    Commit { errno: i32 },
}

impl AtomicIndex {
    /// The slots of all tiers of an index whose capacity, a power of two, is `cap`.
    pub fn slots_for(cap: usize) -> usize {
        tiers(cap).fold(0, |all, (_, size)| all.saturating_add(size))
    }

    /// An empty index of `cap` slots (rounded up to a power of two, at least 16) and its smaller tiers, the first
    /// of which is committed (8 bytes a slot) and the others reserved: the writer commits each when it comes to it.
    pub fn with_capacity(cap: usize) -> Result<(Arc<AtomicIndex>, IndexWriter), ReserveError> {
        let cap = cap
            .max(16)
            .checked_next_power_of_two()
            .ok_or(ReserveError::TooLarge)?;
        cap.checked_mul(16).ok_or(ReserveError::TooLarge)?;
        let all_slots = AtomicIndex::slots_for(cap);
        let bytes = all_slots * 8;
        let region = Region::reserve(bytes, std::mem::align_of::<AtomicU64>())?;
        let first = FIRST_TIER.min(cap) * 8;
        region
            .ensure_writable_exact(first)
            .map_err(|errno| ReserveError::CommitRefused {
                bytes: first,
                errno,
            })?;
        let tier_bounds = tiers(cap).collect();
        let slots = region.start().cast::<AtomicU64>().as_ptr().cast_const();
        let index = Arc::new(AtomicIndex {
            slots,
            cap,
            all_slots,
            tier_bounds,
            in_use: AtomicUsize::new(1),
            region,
        });
        let writer = IndexWriter {
            index: Arc::clone(&index),
            occupied: 0,
            tier: (0, FIRST_TIER.min(cap)),
            in_tier: 0,
        };
        Ok((index, writer))
    }

    pub fn capacity(&self) -> usize {
        self.cap
    }

    /// How many tiers are probed (the tests' way to see it).
    #[cfg(all(test, not(miri), any(windows, target_os = "linux")))]
    pub(crate) fn tiers_in_use(&self) -> usize {
        self.in_use.load(Ordering::Relaxed)
    }

    /// How many bytes of the index the system has committed (the tests' way to see it).
    #[cfg(all(test, not(miri), any(windows, target_os = "linux")))]
    pub(crate) fn committed_bytes(&self) -> usize {
        self.region.committed_bytes()
    }

    #[inline]
    fn slot(&self, i: usize) -> &AtomicU64 {
        assert!(i < self.all_slots, "a slot past the index's capacity");
        // SAFETY: i < all_slots; the region holds so many AtomicU64s, page-aligned (so aligned for u64),
        // zero-initialized by the kernel (a valid AtomicU64), alive as long as self; all access is
        // atomic, so sharing is sound. The slot is committed (readable and writable): a caller
        // asks for a slot only of a tier below an `in_use` that it loaded with Acquire or that it
        // stored itself (`find`, `insert`), and the writer commits a tier before it stores
        // `in_use` past it (module docs).
        unsafe { &*self.slots.add(i) }
    }

    /// The id stored under `hash`, below `visible`, whose entry `is_it` accepts, if any.
    /// `visible` is a length of the entries' table the CALLER acquired (its snapshot, or what it
    /// wrote itself): a slot naming an id at or past it — written by a writer whose table the
    /// caller cannot yet read that far — is passed over without calling `is_it`, so `is_it` only
    /// ever reads entries the caller can read. It is called with candidates whose hash filter
    /// matches and compares the entry with the key.
    #[inline]
    pub fn find(&self, hash: u64, visible: u32, mut is_it: impl FnMut(u32) -> bool) -> Option<u32> {
        let tag = tag_of(hash);
        let active_tiers = self.in_use.load(Ordering::Acquire);
        for &(at, size) in self.tier_bounds.iter().take(active_tiers) {
            let mask = size - 1;
            let mut i = (hash as usize) & mask;
            // the writer keeps each tier at most half full, so an empty slot always ends the run
            for _ in 0..size {
                let s = self.slot(at + i).load(Ordering::Acquire);
                if s == 0 {
                    break;
                }
                if s & !0xFFFF_FFFF == tag && (s as u32) < visible && is_it(s as u32) {
                    return Some(s as u32);
                }
                i = (i + 1) & mask;
            }
        }
        None
    }
}

impl IndexWriter {
    /// Make sure that the next [`insert`](IndexWriter::insert) cannot be refused: refuse now, if
    /// it would be, and change nothing then. That is the capacity test and, when the tier being
    /// filled is half full, the commit of the next tier, the store of `in_use` that lets readers
    /// probe it, and the move of the writer to it. A caller that must leave its tables as they
    /// were when the index is full or cannot commit calls this BEFORE it writes an entry, and
    /// `insert` after. Twice in a row it is the same as once; `insert` calls it first, so
    /// `insert` alone refuses as it always did.
    pub fn make_room(&mut self) -> Result<(), IndexFull> {
        let index = &*self.index;
        if self.occupied >= index.cap / 2 {
            return Err(IndexFull::Capacity { cap: index.cap });
        }
        // (the last tier is never half full before the index is)
        if self.in_tier >= self.tier.1 / 2 {
            // only this writer stores `in_use`: its own last store is what it reads
            let next = index.in_use.load(Ordering::Relaxed);
            // (the bounds are the ones `tiers` gave, kept when the index was made)
            let (at, size) = *index.tier_bounds.get(next).expect("the last has room");
            // First commit the tier, THEN let readers probe it (the module's docs): a reader that
            // sees `in_use` past it sees committed pages. If the commit is refused nothing changed.
            index
                .region
                .ensure_writable_exact((at + size) * 8)
                .map_err(|errno| IndexFull::Commit { errno })?;
            index.in_use.store(next + 1, Ordering::Release);
            self.tier = (at, size);
            self.in_tier = 0;
        }
        Ok(())
    }

    /// Record `id` under `hash`. The caller has written `id`'s entry (published or not: see the
    /// module's note) and has checked, as the one writer, that the key is absent — the index does
    /// not dedup by itself, it cannot read keys.
    pub fn insert(&mut self, hash: u64, id: u32) -> Result<(), IndexFull> {
        self.make_room()?;
        let index = &*self.index;
        let (at, mask) = (self.tier.0, self.tier.1 - 1);
        let mut i = (hash as usize) & mask;
        loop {
            let slot = index.slot(at + i);
            if slot.load(Ordering::Relaxed) == 0 {
                // whether a prober may read the ENTRY is decided by its own `visible` (a table
                // length it Acquired), not by this store; Release additionally orders the entry's
                // write before the slot's for a prober that confirms against it
                slot.store(tag_of(hash) | u64::from(id), Ordering::Release);
                self.occupied += 1;
                self.in_tier += 1;
                return Ok(());
            }
            i = (i + 1) & mask;
        }
    }

    /// Entries recorded.
    pub fn len(&self) -> usize {
        self.occupied
    }

    pub fn is_empty(&self) -> bool {
        self.occupied == 0
    }

    pub fn index(&self) -> &Arc<AtomicIndex> {
        &self.index
    }
}

/// The slot's upper word for `hash`: the occupied bit and 31 bits of the hash.
fn tag_of(hash: u64) -> u64 {
    OCCUPIED | ((hash >> 33) << 32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_crosses_tiers_in_order_without_offering_hidden_ids() {
        let boundary = (FIRST_TIER / 2) as u32;
        let (index, mut writer) = AtomicIndex::with_capacity(FIRST_TIER * 2).unwrap();
        for id in 0..boundary {
            writer
                .insert((u64::from(id) << 33) | u64::from(id), id)
                .unwrap();
        }
        assert_eq!(index.find(0, boundary, |_| true), Some(0));

        // Same hash, different ID, now in the first slot of the next tier.
        writer.insert(0, boundary).unwrap();
        let mut offered = Vec::new();
        assert_eq!(
            index.find(0, boundary, |id| {
                offered.push(id);
                false
            }),
            None
        );
        assert_eq!(offered, [0]);
        assert_eq!(index.find(0, boundary + 1, |_| true), Some(0));
        assert_eq!(
            index.find(0, boundary + 1, |id| id == boundary),
            Some(boundary)
        );
    }
}
