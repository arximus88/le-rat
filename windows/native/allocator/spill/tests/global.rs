//! The allocator as a program's own, under the collections that AnTT uses.
use std::collections::HashMap;

#[global_allocator]
static GLOBAL: spill_alloc::SpillAlloc = spill_alloc::SpillAlloc;

const MIB: usize = 1 << 20;

/// Each thread grows a table as antt-terms' `grow_vec` does (twofold, from 16 MiB on 8-fold), fills a map and shrinks.
#[test]
fn threads_grow_tables_and_maps() {
    let threads: Vec<_> = (0..4u64)
        .map(|seed| {
            std::thread::spawn(move || {
                let mix = move |k: u64| (k ^ seed).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                let mut rows: Vec<[u64; 3]> = Vec::new();
                for k in 0..6_000_000 {
                    if rows.len() == rows.capacity() {
                        let cap = rows.capacity();
                        let times = if cap * 24 >= 16 * MIB { 8 } else { 2 };
                        rows.try_reserve_exact((cap * times).max(4) - cap).unwrap();
                    }
                    rows.push([k, mix(k), !k]);
                }
                let mut map = HashMap::new();
                for k in 0..5_000_000u64 {
                    map.insert(mix(k), k);
                }
                rows.shrink_to_fit();
                assert!((0..).zip(&rows).all(|(k, row)| *row == [k, mix(k), !k]));
                assert!((0..5_000_000).all(|k| map.get(&mix(k)) == Some(&k)));
                rows
            })
        })
        .collect();
    // (blocks of one thread are freed by another)
    let all: Vec<_> = threads.into_iter().map(|it| it.join().unwrap()).collect();
    let it = spill_alloc::stats();
    assert!(it.files >= 8 && it.fallbacks == 0, "{it:?}");
    drop(all);
    assert_eq!(spill_alloc::stats().file_bytes, 0);
    let zeros = vec![0u8; 100 * MIB];
    assert!(zeros.iter().all(|&b| b == 0));
}
