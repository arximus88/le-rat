//! A global allocator for Windows. Small blocks come from mimalloc. A block of [`threshold`] bytes or more is a
//! mapping of its own temporary file, so it takes disk space and not commit charge: a table that reserves eight
//! times its size costs nothing but room on the disk until it is written.
//!
//! * The file's clusters are allocated before it is mapped (it is NOT sparse). On a sparse file a full disk shows
//!   only when the system writes a page back, after the program has gone on, and that page would be lost.
//! * A block grows by lengthening its file and mapping it anew: no copy, and the old view stays valid until the new
//!   one is there.
//! * Where there can be no such file, the block is committed memory (`VirtualAlloc`), as it would be without this crate.
//!   If that fails too, the allocator returns null.
//! * Which allocator owns a block follows from its `Layout` alone. So the threshold is read once and never changes.
//! * Nothing here uses Rust's allocator: buffers are on the stack.
//!
//! Environment: `ANTT_SPILL_MIN_MIB` (64), `ANTT_SPILL_DIR` (absolute; else `antt-spill` beside the executable),
//! `ANTT_SPILL_DISK_RESERVE_GIB` (16; stays free on the disk), `ANTT_SPILL_TRACE` (any value: a line on standard
//! error for each step).
#![cfg(windows)]

mod sys;

use mimalloc::MiMalloc;
use std::alloc::{GlobalAlloc, Layout};
use std::fmt::Write;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use sys::Handle;

const MIB: usize = 1 << 20;
const PAGE: usize = 4096;
/// Views and allocations begin at multiples of this.
const GRANULE: usize = 1 << 16;

pub struct SpillAlloc;

/// 0 until it is read, so that every request then takes the cold way once.
static THRESHOLD: AtomicUsize = AtomicUsize::new(0);

static FILE_BYTES: AtomicU64 = AtomicU64::new(0);
static FILE_PEAK: AtomicU64 = AtomicU64::new(0);
static FILES: AtomicU64 = AtomicU64::new(0);
static REMAPS: AtomicU64 = AtomicU64::new(0);
static FALLBACKS: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// in live mapped files, and the most there have been
    pub file_bytes: u64,
    pub file_peak: u64,
    /// how many files were made, and how often one grew in place
    pub files: u64,
    pub remaps: u64,
    /// large blocks that became committed memory
    pub fallbacks: u64,
}

pub fn stats() -> Stats {
    Stats {
        file_bytes: FILE_BYTES.load(Relaxed),
        file_peak: FILE_PEAK.load(Relaxed),
        files: FILES.load(Relaxed),
        remaps: REMAPS.load(Relaxed),
        fallbacks: FALLBACKS.load(Relaxed),
    }
}

/// What lies at the start of a large block's mapping, before its data.
#[repr(C)]
struct Head {
    /// null: committed memory
    file: Handle,
    /// the bytes mapped, this head's page included
    len: usize,
    check: usize,
}

const CHECK: usize = 0x5350_494c_4c21_a770;

#[cold]
fn read_threshold() -> usize {
    let mib = sys::env_number(sys::w!("ANTT_SPILL_MIN_MIB")).filter(|n| (1..=1 << 20).contains(n));
    let read = mib.unwrap_or(64) as usize * MIB;
    // (the first thread to get here decides for all)
    match THRESHOLD.compare_exchange(0, read, Relaxed, Relaxed) {
        Ok(_) => read,
        Err(first) => first,
    }
}

/// From how many bytes on a block is a mapping of its own.
pub fn threshold() -> usize {
    match THRESHOLD.load(Relaxed) {
        0 => read_threshold(),
        it => it,
    }
}

#[inline(always)]
fn may_be_large(size: usize) -> bool {
    size >= THRESHOLD.load(Relaxed)
}

fn is_large(size: usize, align: usize) -> bool {
    size >= threshold() && align <= GRANULE
}

/// Where the data begins. A view lies at a multiple of `GRANULE`, so this keeps every alignment up to that.
fn offset(align: usize) -> usize {
    align.max(PAGE)
}

fn whole(size: usize, align: usize) -> Option<usize> {
    Some(size.checked_add(offset(align))?.checked_add(GRANULE - 1)? & !(GRANULE - 1))
}

/// Steps that a test can make fail.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
enum Step {
    Create = 1,
    Lengthen,
    Section,
    View,
    Commit,
}

#[cfg(test)]
thread_local! {
    static REFUSED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Whether a test refuses this step (a bit for each). Never, in any other build.
fn refused(_step: Step) -> bool {
    #[cfg(test)]
    return (REFUSED.get() >> _step as u32) & 1 == 1;
    #[cfg(not(test))]
    false
}

/// The step that failed and the system's code, for the trace.
type Failed = (&'static str, u32);

fn failed(step: &'static str) -> Failed {
    (step, sys::last_error())
}

/// Gives the file `len` bytes, `more` than it has, with clusters for all of them.
fn lengthen(file: Handle, len: usize, more: usize) -> Result<(), Failed> {
    if refused(Step::Lengthen) {
        return Err(("lengthen", 0));
    }
    let reserve = sys::env_number(sys::w!("ANTT_SPILL_DISK_RESERVE_GIB")).unwrap_or(16);
    let free = sys::disk_free(file).ok_or(("free space", 0))?;
    if free < reserve.saturating_mul(1 << 30).saturating_add(more as u64) {
        return Err(("disk reserve", 0));
    }
    if !sys::set_len(file, len) {
        return Err(failed("lengthen"));
    }
    // (a compressed or sparse file would have fewer)
    match sys::allocated(file) {
        Some(there) if there >= len as u64 => Ok(()),
        _ => Err(failed("clusters")),
    }
}

/// A view of the file's first `len` bytes.
fn view(file: Handle, len: usize) -> Result<*mut u8, Failed> {
    if refused(Step::Section) {
        return Err(("section", 0));
    }
    let section = sys::section(file, len);
    if section.is_null() {
        return Err(failed("section"));
    }
    let base = if refused(Step::View) {
        null_mut()
    } else {
        sys::view(section, len)
    };
    let error = failed("view");
    // (the view keeps the section)
    sys::close(section);
    if base.is_null() { Err(error) } else { Ok(base) }
}

fn in_file(len: usize) -> Result<*mut u8, Failed> {
    if refused(Step::Create) {
        return Err(("create", 0));
    }
    let file = sys::temporary_file()?;
    match lengthen(file, len, len).and_then(|()| view(file, len)) {
        Ok(base) => {
            let check = CHECK;
            // SAFETY: a fresh view of `len` >= PAGE bytes, at a multiple of 64 KiB.
            unsafe { base.cast::<Head>().write(Head { file, len, check }) };
            FILES.fetch_add(1, Relaxed);
            holds_more(len);
            Ok(base)
        }
        Err(error) => {
            // which deletes it
            sys::close(file);
            Err(error)
        }
    }
}

fn holds_more(bytes: usize) {
    let now = FILE_BYTES.fetch_add(bytes as u64, Relaxed) + bytes as u64;
    FILE_PEAK.fetch_max(now, Relaxed);
}

/// Zeroed, or null.
fn large(size: usize, align: usize) -> *mut u8 {
    let Some(len) = whole(size, align) else {
        return null_mut();
    };
    let base = match in_file(len) {
        Ok(base) => {
            trace("file", len, ("", 0));
            base
        }
        Err(error) => {
            let base = if refused(Step::Commit) {
                null_mut()
            } else {
                sys::commit(len)
            };
            if base.is_null() {
                trace("refused", len, error);
                return base;
            }
            trace("committed", len, error);
            FALLBACKS.fetch_add(1, Relaxed);
            let (file, check) = (null_mut(), CHECK);
            // SAFETY: as above, of committed memory.
            unsafe { base.cast::<Head>().write(Head { file, len, check }) };
            base
        }
    };
    // SAFETY: the offset is at most 64 KiB, and `len` is more than it.
    unsafe { base.add(offset(align)) }
}

/// # Safety
/// `ptr` is a block that `large` or `grown` gave for this alignment, and is in use.
unsafe fn head(ptr: *mut u8, align: usize) -> *mut Head {
    // SAFETY: the mapping begins so far before the data.
    let head = unsafe { ptr.sub(offset(align)) }.cast::<Head>();
    // SAFETY: it was written when the mapping was made.
    if unsafe { (*head).check } != CHECK {
        // the program wrote outside of its blocks, or gave a layout that is not the block's
        sys::die("antt-spill: the head of a large block is damaged\r\n");
    }
    head
}

/// # Safety
/// As `head`, and nothing uses the block after.
unsafe fn give_back(ptr: *mut u8, align: usize) {
    // SAFETY: the caller's.
    let (base, file, len) = unsafe {
        let head = head(ptr, align);
        (head.cast::<u8>(), (*head).file, (*head).len)
    };
    if file.is_null() {
        // SAFETY: `sys::commit` gave it.
        unsafe { sys::release(base) };
        trace("released", len, ("", 0));
    } else {
        // SAFETY: `view` gave it.
        unsafe { sys::unmap(base) };
        // which deletes it
        sys::close(file);
        FILE_BYTES.fetch_sub(len as u64, Relaxed);
        trace("deleted", len, ("", 0));
    }
}

/// The same block at a new place with room for `size`, its content kept, or why not; then it is as it was.
///
/// # Safety
/// As `head`.
unsafe fn grown(ptr: *mut u8, align: usize, size: usize) -> Result<*mut u8, Failed> {
    // SAFETY: the caller's.
    let (old, file, had) = unsafe {
        let head = head(ptr, align);
        (head.cast::<u8>(), (*head).file, (*head).len)
    };
    let len = whole(size, align).ok_or(("size", 0))?;
    if file.is_null() {
        return Err(("not a file", 0));
    }
    lengthen(file, len, len - had)?;
    // Both views show the same pages of one file. If there can be no second, the file stays long, which harms nothing.
    let base = view(file, len)?;
    // SAFETY: the new view has the head that the old one shows; the old view is not used again.
    unsafe {
        (*base.cast::<Head>()).len = len;
        sys::unmap(old);
        holds_more(len - had);
        REMAPS.fetch_add(1, Relaxed);
        trace("grown", len, ("", 0));
        Ok(base.add(offset(align)))
    }
}

/// Runs `work` and leaves the thread's last error as it was, since callers may read it after they allocate.
fn quietly<T>(work: impl FnOnce() -> T) -> T {
    let before = sys::last_error();
    let done = work();
    sys::set_last_error(before);
    done
}

fn trace(what: &str, len: usize, (step, code): Failed) {
    /// 0: not read yet, 1: off, 2: on
    static ON: AtomicU32 = AtomicU32::new(0);
    if ON.load(Relaxed) == 0 {
        let on = sys::env_is_set(sys::w!("ANTT_SPILL_TRACE"));
        ON.store(1 + u32::from(on), Relaxed);
    }
    if ON.load(Relaxed) == 1 {
        return;
    }
    let mut line = sys::Line::default();
    let held = FILE_BYTES.load(Relaxed) >> 20;
    let mib = len >> 20;
    _ = write!(line, "antt-spill: {what} {mib} MiB; in files {held} MiB");
    if !step.is_empty() {
        _ = write!(line, "; no file: {step}, error {code}");
    }
    _ = line.write_str("\r\n");
    line.print();
}

#[cold]
#[inline(never)]
fn cold_alloc(layout: Layout, zeroed: bool) -> *mut u8 {
    if is_large(layout.size(), layout.align()) {
        return quietly(|| large(layout.size(), layout.align()));
    }
    // SAFETY: the caller's layout, which has a size (GlobalAlloc's contract).
    unsafe {
        if zeroed {
            MiMalloc.alloc_zeroed(layout)
        } else {
            MiMalloc.alloc(layout)
        }
    }
}

/// # Safety
/// `GlobalAlloc::dealloc`'s.
#[cold]
#[inline(never)]
unsafe fn cold_dealloc(ptr: *mut u8, layout: Layout) {
    // SAFETY: the layout says whose the block is.
    unsafe {
        if is_large(layout.size(), layout.align()) {
            quietly(|| give_back(ptr, layout.align()));
        } else {
            MiMalloc.dealloc(ptr, layout);
        }
    }
}

/// # Safety
/// `GlobalAlloc::realloc`'s.
#[cold]
#[inline(never)]
unsafe fn cold_realloc(ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
    let align = layout.align();
    let (was, will) = (is_large(layout.size(), align), is_large(size, align));
    // SAFETY: each block is given back by the allocator that owns it, after its content was copied; `size` is a valid
    // layout's by the contract.
    unsafe {
        if !was && !will {
            return MiMalloc.realloc(ptr, layout, size);
        }
        let mut in_place = false;
        if was && will {
            let room = (*head(ptr, align)).len;
            in_place = whole(size, align).is_some_and(|len| len <= room);
            // (if it becomes much smaller it moves, and what it had goes back to the system)
            if in_place && (size >= layout.size() || size >= room / 4) {
                return ptr;
            }
            if !in_place {
                match quietly(|| grown(ptr, align, size)) {
                    Ok(new) => return new,
                    Err(error) => quietly(|| trace("to be copied:", size, error)),
                }
            }
        }
        let new = SpillAlloc.alloc(Layout::from_size_align_unchecked(size, align));
        if new.is_null() {
            return if in_place { ptr } else { new };
        }
        new.copy_from_nonoverlapping(ptr, layout.size().min(size));
        SpillAlloc.dealloc(ptr, layout);
        new
    }
}

// SAFETY: blocks do not overlap, since each is mimalloc's or a mapping of its own. The layout, which the caller must
// repeat, says which of the two. `realloc` gives up the old block only when there is a new one. Nothing unwinds.
unsafe impl GlobalAlloc for SpillAlloc {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if may_be_large(layout.size()) {
            return cold_alloc(layout, false);
        }
        // SAFETY: the caller's.
        unsafe { MiMalloc.alloc(layout) }
    }

    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if may_be_large(layout.size()) {
            return cold_alloc(layout, true);
        }
        // SAFETY: the caller's.
        unsafe { MiMalloc.alloc_zeroed(layout) }
    }

    #[inline]
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller's.
        unsafe {
            if may_be_large(layout.size()) {
                cold_dealloc(ptr, layout)
            } else {
                MiMalloc.dealloc(ptr, layout)
            }
        }
    }

    #[inline]
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: the caller's.
        unsafe {
            if may_be_large(layout.size().max(size)) {
                cold_realloc(ptr, layout, size)
            } else {
                MiMalloc.realloc(ptr, layout, size)
            }
        }
    }
}

#[cfg(test)]
mod tests;
