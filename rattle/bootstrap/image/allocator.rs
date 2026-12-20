// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! The allocator of the antt that the bootstrap builds. With musl's, antt is many times slower.
//!
//! Each thread keeps a few free blocks of each size, and trades them in batches with shared spans.
//! A span holds blocks of one size. Once they are all free, it can take another size.

#[cfg(test)]
#[path = "allocator/tests.rs"]
mod tests;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ptr::{self, null_mut};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A larger block comes from libc, which maps it.
const LARGEST: usize = 1 << 20;
const CLASSES: usize = class_of_size(LARGEST) + 1;
const SMALLEST_SPAN: usize = 1 << 16;
const SPAN_SIZES: usize = pool_of(span_size(LARGEST)) + 1;
const CHUNK: usize = 1 << 26;
/// A thread keeps no larger block, and a span holds fewer of them.
const KEPT_UP_TO: usize = 1 << 15;
/// A pool keeps the pages of this many bytes of spans.
const POOLED: usize = 1 << 23;

/// The sizes go up by 16 to 128, and then by four steps to each doubling.
const fn class_of_size(size: usize) -> usize {
    let last = size - 1;
    if last < 128 {
        return last / 16;
    }

    let shift = last.ilog2() as usize - 2;
    4 * (shift - 4) + (last >> shift)
}

const fn size_of_class(class: usize) -> usize {
    if class < 8 { 16 * (class + 1) } else { (class % 4 + 5) << (class / 4 + 3) }
}

/// A block whose size is a power of two is aligned to that size, and any other to 16.
#[inline]
fn class_of(layout: Layout) -> Option<usize> {
    let size = if layout.align() <= 16 { layout.size() } else { layout.size().max(layout.align()).next_power_of_two() };
    (size <= LARGEST).then(|| class_of_size(size))
}

const fn span_size(block_size: usize) -> usize {
    let size = (if block_size > KEPT_UP_TO { 4 } else { 16 } * block_size).next_power_of_two();
    if size < SMALLEST_SPAN { SMALLEST_SPAN } else { size }
}

const fn pool_of(span_size: usize) -> usize {
    (span_size / SMALLEST_SPAN).ilog2() as usize
}

/// How many blocks a thread takes or gives back at once.
fn batch(class: usize) -> usize {
    ((1 << 15) / size_of_class(class)).clamp(1, 256)
}

/// How many blocks a thread may keep after it has given a batch back.
fn room_after_giving(class: usize) -> usize {
    if size_of_class(class) > KEPT_UP_TO { 0 } else { batch(class) }
}

/// A free block.
struct Block {
    next: *mut Block,
}

/// A span is aligned to its size. Its blocks come first, and this last.
struct Span {
    free: *mut Block,
    /// The first block that was never handed out.
    fresh: *mut u8,
    /// How many blocks are out, counting those that threads keep.
    used: usize,
    previous: *mut Span,
    next: *mut Span,
}

/// The spans of one class that have a block to give.
#[repr(align(128))]
struct Open(*mut Span);

/// The unused memory for spans of one size.
struct Pool {
    /// Spans that still have their pages, and how many.
    spans: *mut Block,
    count: usize,
    released: *mut Block,
    fresh: *mut u8,
    left: usize,
}

// SAFETY: what they point to is touched only under their locks.
unsafe impl Send for Open {}
unsafe impl Send for Pool {}

// A thread locks a pool only while it holds a class, and never two of either.
static OPEN: [Mutex<Open>; CLASSES] = [const { Mutex::new(Open(null_mut())) }; CLASSES];
static POOLS: [Mutex<Pool>; SPAN_SIZES] =
    [const { Mutex::new(Pool { spans: null_mut(), count: 0, released: null_mut(), fresh: null_mut(), left: 0 }) }; SPAN_SIZES];

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(unix)]
unsafe extern "C" {
    fn mmap(at: *mut u8, length: usize, protection: i32, flags: i32, file: i32, offset: i64) -> *mut u8;
    fn madvise(at: *mut u8, length: usize, advice: i32) -> i32;
}

#[cfg(unix)]
const READ_WRITE: i32 = 3;
#[cfg(unix)]
const PRIVATE_ANONYMOUS: i32 = 0x22;
#[cfg(unix)]
const DONT_NEED: i32 = 4;

/// Address space for `length` bytes, which has to be made usable by `commit` before it is touched. Null if there is none.
/// Linux gives pages when they are first touched, so there it is usable already.
#[cfg(unix)]
unsafe fn reserve(length: usize) -> *mut u8 {
    let start = unsafe { mmap(null_mut(), length, READ_WRITE, PRIVATE_ANONYMOUS, -1, 0) };
    if start.addr() == usize::MAX { null_mut() } else { start }
}

/// Makes a page-aligned part of what `reserve` gave usable, as zeroed pages that are read and written. It is false if the system
/// has no room.
#[cfg(unix)]
unsafe fn commit(_start: *mut u8, _length: usize) -> bool {
    true
}

/// Lets the system have the pages back and keeps the range. Linux zeroes them for the next use and Windows doesn't, and
/// nothing here relies on either: a block is written before it is read, and `alloc_zeroed` zeroes its own.
#[cfg(unix)]
unsafe fn discard(start: *mut u8, length: usize) {
    unsafe { madvise(start, length, DONT_NEED) };
}

#[cfg(windows)]
unsafe extern "system" {
    fn VirtualAlloc(at: *mut u8, length: usize, kind: u32, protection: u32) -> *mut u8;
    /// Windows 8.1 and later. The range has to be page aligned, in whole pages, and committed as `PAGE_READWRITE`.
    fn DiscardVirtualMemory(at: *mut u8, length: usize) -> u32;
}

#[cfg(windows)]
const MEM_COMMIT: u32 = 0x1000;
#[cfg(windows)]
const MEM_RESERVE: u32 = 0x2000;
#[cfg(windows)]
const PAGE_READWRITE: u32 = 0x04;

/// Windows counts committed pages against the machine's limit as soon as they are committed, so a chunk is only reserved.
#[cfg(windows)]
unsafe fn reserve(length: usize) -> *mut u8 {
    unsafe { VirtualAlloc(null_mut(), length, MEM_RESERVE, PAGE_READWRITE) }
}

#[cfg(windows)]
unsafe fn commit(start: *mut u8, length: usize) -> bool {
    !unsafe { VirtualAlloc(start, length, MEM_COMMIT, PAGE_READWRITE) }.is_null()
}

#[cfg(windows)]
unsafe fn discard(start: *mut u8, length: usize) {
    unsafe { DiscardVirtualMemory(start, length) };
}

impl Pool {
    fn take(&mut self, size: usize) -> *mut u8 {
        if !self.spans.is_null() {
            let span = self.spans;
            self.spans = unsafe { (*span).next };
            self.count -= 1;
            return span.cast();
        }

        if !self.released.is_null() {
            let span = self.released;
            self.released = unsafe { (*span).next };
            return span.cast();
        }

        if self.left == 0 {
            let start = unsafe { reserve(CHUNK + size) };
            if start.is_null() {
                return null_mut();
            }
            self.fresh = start.map_addr(|at| at.next_multiple_of(size));
            self.left = CHUNK;
        }

        // A span is a multiple of 64 KiB at a multiple of its size, so it is whole pages.
        let span = self.fresh;
        if !unsafe { commit(span, size) } {
            return null_mut();
        }
        self.fresh = span.wrapping_add(size);
        self.left -= size;
        span
    }

    /// The system gets the pages back once the pool has enough.
    unsafe fn give(&mut self, start: *mut u8, size: usize) {
        let list = if self.count * size < POOLED {
            self.count += 1;
            &mut self.spans
        } else {
            unsafe { discard(start, size) };
            &mut self.released
        };

        unsafe { start.cast::<Block>().write(Block { next: *list }) };
        *list = start.cast();
    }
}

/// The start of the span of this size around a block, and its record.
fn span_around(block: *mut u8, size: usize) -> (*mut u8, *mut Span) {
    let start = block.map_addr(|at| at & !(size - 1));
    (start, start.wrapping_add(size - size_of::<Span>()).cast())
}

fn capacity(block_size: usize) -> usize {
    (span_size(block_size) - size_of::<Span>()) / block_size
}

impl Open {
    unsafe fn link(&mut self, span: *mut Span) {
        unsafe {
            (*span).previous = null_mut();
            (*span).next = self.0;
            if !self.0.is_null() {
                (*self.0).previous = span;
            }
        }
        self.0 = span;
    }

    unsafe fn unlink(&mut self, span: *mut Span) {
        unsafe {
            let Span { previous, next, .. } = *span;
            if previous.is_null() { self.0 = next } else { (*previous).next = next }
            if !next.is_null() {
                (*next).previous = previous;
            }
        }
    }

    /// Gives a list of `wanted` blocks and its length, which is less only if memory ran out.
    unsafe fn take(&mut self, block_size: usize, wanted: usize) -> (*mut Block, usize) {
        let (size, capacity) = (span_size(block_size), capacity(block_size));
        let mut first = null_mut();
        let mut end = &raw mut first;
        let mut count = 0;

        unsafe {
            while count < wanted {
                if self.0.is_null() {
                    let start = lock(&POOLS[pool_of(size)]).take(size);
                    if start.is_null() {
                        break;
                    }
                    let (_, span) = span_around(start, size);
                    span.write(Span { free: null_mut(), fresh: start, used: 0, previous: null_mut(), next: null_mut() });
                    self.link(span);
                }

                let span = self.0;
                let mut block = (*span).free;
                if block.is_null() {
                    block = (*span).fresh.cast();
                    (*span).fresh = (*span).fresh.add(block_size);
                } else {
                    (*span).free = (*block).next;
                }

                (*span).used += 1;
                if (*span).used == capacity {
                    self.unlink(span);
                }

                *end = block;
                end = &raw mut (*block).next;
                count += 1;
            }
            *end = null_mut();
        }
        (first, count)
    }

    /// Takes back up to `count` blocks of a list, and gives the rest.
    unsafe fn give(&mut self, block_size: usize, mut block: *mut Block, mut count: usize) -> *mut Block {
        let (size, capacity) = (span_size(block_size), capacity(block_size));

        unsafe {
            while count > 0 && !block.is_null() {
                let next = (*block).next;
                let (start, span) = span_around(block.cast(), size);
                if (*span).used == capacity {
                    self.link(span);
                }

                (*block).next = (*span).free;
                (*span).free = block;
                (*span).used -= 1;
                if (*span).used == 0 {
                    self.unlink(span);
                    lock(&POOLS[pool_of(size)]).give(start, size);
                }

                block = next;
                count -= 1;
            }
        }
        block
    }
}

/// A thread's free blocks of one class.
struct Kept {
    blocks: Cell<*mut Block>,
    /// How many more it may keep.
    room: Cell<usize>,
}

thread_local! {
    // It has no destructor, so it can be used while its thread ends.
    static KEPT: [Kept; CLASSES] = const { [const { Kept { blocks: Cell::new(null_mut()), room: Cell::new(0) } }; CLASSES] };
}

/// Gives back a thread's blocks when it ends.
struct Keeper;

thread_local!(static KEEPER: Keeper = const { Keeper });

impl Drop for Keeper {
    fn drop(&mut self) {
        KEPT.with(|all| {
            for (class, kept) in all.iter().enumerate() {
                kept.room.set(0);
                let blocks = kept.blocks.replace(null_mut());
                if !blocks.is_null() {
                    unsafe { lock(&OPEN[class]).give(size_of_class(class), blocks, usize::MAX) };
                }
            }
        });
    }
}

fn is_ending() -> bool {
    KEEPER.try_with(|_| ()).is_err()
}

#[cold]
fn refill(class: usize) -> *mut u8 {
    let is_ending = is_ending();
    let wanted = if is_ending { 1 } else { batch(class) };
    let (first, count) = unsafe { lock(&OPEN[class]).take(size_of_class(class), wanted) };

    if count > 0 && !is_ending {
        KEPT.with(|all| {
            all[class].blocks.set(unsafe { (*first).next });
            all[class].room.set((2 * room_after_giving(class)).saturating_sub(count - 1));
        });
    }
    first.cast()
}

#[cold]
fn spill(class: usize) {
    let room = if is_ending() { 0 } else { room_after_giving(class) };
    KEPT.with(|all| {
        let kept = &all[class];
        kept.blocks.set(unsafe { lock(&OPEN[class]).give(size_of_class(class), kept.blocks.get(), batch(class) + 1) });
        kept.room.set(room);
    });
}

pub struct Allocator;

// Inlined, these would touch memory that the optimizer takes to be outside the caller's block.
unsafe impl GlobalAlloc for Allocator {
    #[inline(never)]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let Some(class) = class_of(layout) else { return unsafe { System.alloc(layout) } };
        KEPT.with(|all| {
            let kept = &all[class];
            let block = kept.blocks.get();
            if block.is_null() {
                return refill(class);
            }

            kept.blocks.set(unsafe { (*block).next });
            kept.room.set(kept.room.get() + 1);
            block.cast()
        })
    }

    #[inline(never)]
    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        let Some(class) = class_of(layout) else { return unsafe { System.dealloc(block, layout) } };
        KEPT.with(|all| {
            let kept = &all[class];
            unsafe { block.cast::<Block>().write(Block { next: kept.blocks.get() }) };
            kept.blocks.set(block.cast());

            match kept.room.get() {
                0 => spill(class),
                room => kept.room.set(room - 1),
            }
        })
    }

    #[inline(never)]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        unsafe {
            if class_of(layout).is_none() {
                return System.alloc_zeroed(layout);
            }

            let block = self.alloc(layout);
            if !block.is_null() {
                block.write_bytes(0, layout.size());
            }
            block
        }
    }

    #[inline(never)]
    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        unsafe {
            let wanted = Layout::from_size_align_unchecked(size, layout.align());
            match (class_of(layout), class_of(wanted)) {
                (None, None) => System.realloc(block, layout, size),
                (old, new) if old == new => block,
                _ => {
                    let moved = self.alloc(wanted);
                    if !moved.is_null() {
                        ptr::copy_nonoverlapping(block, moved, layout.size().min(size));
                        self.dealloc(block, layout);
                    }
                    moved
                }
            }
        }
    }
}
