//! `stress grow MIB`: under a job that lets this process commit 1 GiB, a table grows past MIB in AnTT's manner, is
//! filled and read back. Exit status 0: done; 7: a growth was refused, and the table was whole.
//! `stress scatter MIB`: under the same limit, words are written all over a table, as in a hash table; its pages are
//! taken out of the working set, it grows twofold, and all is read back.
//! `stress hold`: maps a block, says so, and waits to be killed.
use std::ffi::c_void;
use std::time::Instant;

#[global_allocator]
static GLOBAL: spill_alloc::SpillAlloc = spill_alloc::SpillAlloc;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(security: *const c_void, name: *const u16) -> *mut c_void;
    fn SetInformationJobObject(job: *mut c_void, class: i32, info: *const c_void, size: u32) -> i32;
    fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
    fn GetCurrentProcess() -> *mut c_void;
    fn K32EmptyWorkingSet(process: *mut c_void) -> i32;
    fn K32GetProcessMemoryInfo(process: *mut c_void, to: *mut Counters, size: u32) -> i32;
}

/// PROCESS_MEMORY_COUNTERS
#[repr(C)]
#[derive(Default)]
struct Counters {
    size: u32,
    faults: u32,
    peak_set: usize,
    set: usize,
    pools: [usize; 4],
    commit: usize,
    peak_commit: usize,
}

/// JOBOBJECT_EXTENDED_LIMIT_INFORMATION
#[repr(C)]
#[derive(Default)]
struct Limits {
    times: [i64; 2],
    flags: u32,
    sets: [usize; 2],
    active: u32,
    affinity: usize,
    classes: [u32; 2],
    io: [u64; 6],
    process_memory: usize,
    job_memory: usize,
    peaks: [usize; 2],
}

const EXTENDED_LIMITS: i32 = 9;
const PROCESS_MEMORY: u32 = 0x100;

fn counters() -> Counters {
    let mut it = Counters::default();
    let size = size_of::<Counters>() as u32;
    // SAFETY: it writes to `it`, whose size it is told.
    let done = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut it, size) };
    assert_ne!(done, 0);
    it
}

fn limit_commit(bytes: usize) {
    let limits = Limits {
        flags: PROCESS_MEMORY,
        process_memory: bytes,
        ..Limits::default()
    };
    let (info, size) = ((&raw const limits).cast(), size_of::<Limits>() as u32);
    assert_eq!(size, 144);
    // SAFETY: the class takes this struct; the job is this process's alone, and ends with it.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        assert_ne!(SetInformationJobObject(job, EXTENDED_LIMITS, info, size), 0);
        assert_ne!(AssignProcessToJobObject(job, GetCurrentProcess()), 0);
    }
}

fn row(k: usize) -> [u64; 2] {
    [k as u64, (k as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)]
}

fn scatter(mib: usize) {
    let len = (mib << 17).next_power_of_two();
    // (an odd factor, so that every place comes once)
    let place = |k: usize| k.wrapping_mul(0x9e37_79b9_7f4a_7c15) & (len - 1);
    let begun = Instant::now();
    let mut table = vec![0usize; len];
    (0..len).for_each(|k| table[place(k)] = !k);
    let filled = begun.elapsed();
    // SAFETY: it takes this process's handle.
    assert_ne!(unsafe { K32EmptyWorkingSet(GetCurrentProcess()) }, 0);
    let trimmed = counters().set >> 20;
    table.try_reserve_exact(len).unwrap();
    table.resize(2 * len, 0);
    assert!((0..len).all(|k| table[place(k)] == !k), "damaged");
    assert!(table[len..].iter().all(|&it| it == 0), "not zero");
    println!(
        "{} MiB scattered in {filled:.1?}, trimmed to {trimmed} MiB, grown and read in {:.1?}; commit at most {} MiB; {:?}",
        len >> 17,
        begun.elapsed() - filled,
        counters().peak_commit >> 20,
        spill_alloc::stats()
    );
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args[0] == "hold" {
        let block = vec![1u8; 80 << 20];
        println!("held {}", block.len());
        std::thread::sleep(std::time::Duration::from_secs(60));
        return;
    }
    if args[0] == "scatter" {
        limit_commit(1 << 30);
        return scatter(args[1].parse().unwrap());
    }
    let mib = |rows: usize| (16 * rows) >> 20;
    let rows = args[1].parse::<usize>().unwrap() << 16;
    limit_commit(1 << 30);
    let begun = Instant::now();
    let mut table: Vec<[u64; 2]> = Vec::new();
    let mut refused = false;
    while table.len() < rows {
        if table.len() == table.capacity() {
            let (cap, at) = (table.capacity(), Instant::now());
            let more = if cap < 1 << 20 {
                cap.max(1 << 10)
            } else {
                7 * cap
            };
            if table.try_reserve_exact(more).is_err() && table.try_reserve_exact(cap).is_err() {
                println!("refused at {} MiB", mib(cap));
                refused = true;
                break;
            }
            if mib(cap) > 0 {
                let room = mib(table.capacity());
                println!("{room} MiB of room after {:.1?}", at.elapsed());
            }
        }
        table.push(row(table.len()));
    }
    let filled = begun.elapsed();
    let whole = table.iter().enumerate().all(|(k, it)| *it == row(k));
    assert!(whole, "the table is damaged");
    let read = begun.elapsed() - filled;
    let it = counters();
    // AnTT's limit on the process (antt-meter) reads the working set: what is mapped from a file is in it
    assert!(it.peak_set >= 16 * table.len(), "mapped pages are not counted");
    println!(
        "{} MiB filled in {filled:.1?}, read in {read:.1?}; working set {} MiB, commit at most {} MiB; {:?}",
        mib(table.len()),
        it.set >> 20,
        it.peak_commit >> 20,
        spill_alloc::stats()
    );
    drop(table);
    assert_eq!(spill_alloc::stats().file_bytes, 0);
    std::process::exit(if refused { 7 } else { 0 });
}
