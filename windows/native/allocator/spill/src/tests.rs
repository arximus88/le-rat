//! The allocator called directly, with steps that fail.
use super::*;

const ALL_STEPS: [Step; 5] = [
    Step::Create,
    Step::Lengthen,
    Step::Section,
    Step::View,
    Step::Commit,
];

/// The counters are the process's, and so are the files in the folder.
fn alone() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn refusing<T>(steps: &[Step], work: impl FnOnce() -> T) -> T {
    REFUSED.set(steps.iter().fold(0, |bits, &it| bits | (1 << it as u32)));
    let done = work();
    REFUSED.set(0);
    done
}

fn layout(size: usize, align: usize) -> Layout {
    Layout::from_size_align(size, align).unwrap()
}

/// A word in every page, and the last one.
fn places(size: usize) -> impl Iterator<Item = usize> {
    (0..size - 8).step_by(PAGE).chain([size - 8])
}

unsafe fn fill(p: *mut u8, size: usize) {
    for at in places(size) {
        unsafe { p.add(at).cast::<usize>().write_unaligned(at ^ 0x5aa5) };
    }
}

/// Whether the first `size` bytes are as `fill` left them in a block at least as long.
unsafe fn holds(p: *mut u8, size: usize) -> bool {
    (0..size - 8)
        .step_by(PAGE)
        .all(|at| unsafe { p.add(at).cast::<usize>().read_unaligned() } == at ^ 0x5aa5)
}

unsafe fn is_zero(p: *mut u8, size: usize) -> bool {
    unsafe { std::slice::from_raw_parts(p, size) }
        .iter()
        .all(|&b| b == 0)
}

fn my_files() -> usize {
    let dir = std::env::current_exe()
        .unwrap()
        .with_file_name("antt-spill");
    let mine = format!("antt-{}-", std::process::id());
    let Ok(all) = std::fs::read_dir(dir) else {
        return 0;
    };
    all.filter(|it| {
        let name = it.as_ref().unwrap().file_name();
        name.to_string_lossy().starts_with(&mine)
    })
    .count()
}

#[test]
fn large_blocks_are_zeroed_aligned_and_gone_after() {
    let _alone = alone();
    let before = stats();
    for align in [1, 8, 64, 4096, 8192, 1 << 16] {
        let at = layout(threshold() + 12345, align);
        unsafe {
            let p = SpillAlloc.alloc_zeroed(at);
            assert!(!p.is_null() && p.addr().is_multiple_of(align));
            assert_eq!(my_files(), 1);
            assert!(is_zero(p, at.size()));
            fill(p, at.size());
            assert!(holds(p, at.size()));
            SpillAlloc.dealloc(p, at);
        }
        assert_eq!(my_files(), 0);
    }
    let after = stats();
    assert_eq!(after.files, before.files + 6);
    assert_eq!(after.file_bytes, 0);
    assert_eq!(after.fallbacks, before.fallbacks);
}

#[test]
fn an_alignment_past_a_granule_is_mimallocs() {
    let _alone = alone();
    let (align, size, before) = (1 << 20, threshold(), stats());
    unsafe {
        let p = SpillAlloc.alloc(layout(size, align));
        assert!(!p.is_null() && p.addr().is_multiple_of(align));
        fill(p, size);
        let q = SpillAlloc.realloc(p, layout(size, align), 2 * size);
        assert!(!q.is_null() && q.addr().is_multiple_of(align) && holds(q, size));
        SpillAlloc.dealloc(q, layout(2 * size, align));
    }
    assert_eq!(stats(), before);
}

#[test]
fn a_block_crosses_the_threshold_both_ways() {
    let _alone = alone();
    let (t, before) = (threshold(), stats());
    // around the threshold, past its mapping's end, 8-fold as AnTT's tables grow, and back
    let sizes = [
        1 << 20,
        t - 1,
        t,
        t + 1,
        t + GRANULE,
        8 * t,
        8 * t - 3,
        2 * t - 1,
        t,
        t - 1,
        4096,
    ];
    for align in [8, 1 << 16] {
        unsafe {
            let mut size = 4096;
            let mut p = SpillAlloc.alloc(layout(size, align));
            fill(p, size);
            for new in sizes {
                p = SpillAlloc.realloc(p, layout(size, align), new);
                assert!(!p.is_null() && p.addr().is_multiple_of(align));
                assert!(holds(p, size.min(new)), "{size} -> {new}");
                // (what `fill` wrote last is not at a page's start)
                size = new;
                fill(p, size);
            }
            SpillAlloc.dealloc(p, layout(size, align));
        }
    }
    let after = stats();
    assert!(after.remaps >= before.remaps + 4);
    assert_eq!((after.file_bytes, my_files()), (0, 0));
    assert_eq!(after.fallbacks, before.fallbacks);
}

#[test]
fn where_there_is_no_file_there_is_committed_memory() {
    let _alone = alone();
    for step in &ALL_STEPS[..4] {
        let (size, before) = (threshold(), stats());
        unsafe {
            let p = refusing(&[*step], || SpillAlloc.alloc_zeroed(layout(size, 4096)));
            assert!(!p.is_null(), "{step:?}");
            assert_eq!(my_files(), 0, "{step:?}");
            assert_eq!(stats().fallbacks, before.fallbacks + 1);
            assert!(is_zero(p, size));
            fill(p, size);
            // what is committed moves to a file when it grows
            let q = SpillAlloc.realloc(p, layout(size, 4096), 2 * size);
            assert!(!q.is_null() && holds(q, size));
            assert_eq!((my_files(), stats().files), (1, before.files + 1));
            SpillAlloc.dealloc(q, layout(2 * size, 4096));
        }
        assert_eq!((my_files(), stats().file_bytes), (0, 0));
    }
}

#[test]
fn a_growth_that_fails_leaves_the_block_as_it_was() {
    let _alone = alone();
    let at = layout(threshold() + 777, 8);
    let more = 3 * at.size();
    for step in [Step::Lengthen, Step::Section, Step::View] {
        unsafe {
            let p = SpillAlloc.alloc(at);
            fill(p, at.size());
            let before = stats();
            let none = refusing(&[step, Step::Create, Step::Commit], || {
                SpillAlloc.realloc(p, at, more)
            });
            assert!(none.is_null(), "{step:?}");
            assert!(holds(p, at.size()) && stats() == before && my_files() == 1);
            // only the growth in place fails: it is copied to committed memory
            let q = refusing(&[step, Step::Create], || SpillAlloc.realloc(p, at, more));
            assert!(!q.is_null() && holds(q, at.size()) && my_files() == 0);
            SpillAlloc.dealloc(q, layout(more, 8));

            // a block that could not grow can grow later
            let p = SpillAlloc.alloc(at);
            fill(p, at.size());
            let none = refusing(&[step, Step::Create, Step::Commit], || {
                SpillAlloc.realloc(p, at, more)
            });
            assert!(none.is_null());
            let q = SpillAlloc.realloc(p, at, more);
            assert!(!q.is_null() && holds(q, at.size()) && my_files() == 1);
            fill(q, more);
            assert!(holds(q, more));
            SpillAlloc.dealloc(q, layout(more, 8));
        }
        assert_eq!((my_files(), stats().file_bytes), (0, 0));
    }
}

#[test]
fn a_shrink_that_cannot_move_stays() {
    let _alone = alone();
    let (from, to) = (layout(8 * threshold(), 8), layout(threshold(), 8));
    unsafe {
        let p = SpillAlloc.alloc(from);
        fill(p, from.size());
        let q = refusing(&ALL_STEPS, || SpillAlloc.realloc(p, from, to.size()));
        assert!(q == p && holds(q, to.size()));
        let r = SpillAlloc.realloc(q, to, 2 * to.size());
        assert!(r == p && holds(r, to.size()));
        SpillAlloc.dealloc(r, layout(2 * to.size(), 8));
    }
    assert_eq!((my_files(), stats().file_bytes), (0, 0));
}

#[test]
fn what_no_machine_has_is_refused() {
    let _alone = alone();
    unsafe {
        assert!(SpillAlloc.alloc(layout(1 << 50, 8)).is_null());
        assert!(SpillAlloc.alloc(layout(isize::MAX as usize - 7, 8)).is_null());
        let at = layout(threshold(), 8);
        let p = SpillAlloc.alloc(at);
        fill(p, at.size());
        assert!(SpillAlloc.realloc(p, at, 1 << 50).is_null());
        assert!(holds(p, at.size()));
        SpillAlloc.dealloc(p, at);
    }
    assert_eq!(my_files(), 0);
}

#[test]
fn the_last_error_stays() {
    let _alone = alone();
    let at = layout(threshold(), 8);
    let last = unsafe {
        sys::set_last_error(1234);
        let p = refusing(&[Step::View], || SpillAlloc.alloc(at));
        let q = SpillAlloc.realloc(p, at, 2 * at.size());
        SpillAlloc.dealloc(q, layout(2 * at.size(), 8));
        sys::last_error()
    };
    assert_eq!(last, 1234);
}
