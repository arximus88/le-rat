// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! The test runs again in a process of its own, under a limit of 1 GiB. Only Linux says through /proc what `ulimit` leaves.
#![cfg(all(target_os = "linux", not(miri)))]

fn is_limited(test: &str) -> bool {
    let inner = std::env::var("LIMITED").is_ok();
    for flag in ["-v", "-d"].into_iter().filter(|_| !inner) {
        let mut sh = std::process::Command::new("sh");
        sh.args([
            "-c",
            &format!("ulimit {flag} 1048576 && LIMITED=1 exec \"$0\" --exact {test}"),
        ]);
        let said = sh.arg(std::env::current_exe().unwrap()).output().unwrap();
        let said = String::from_utf8_lossy(&said.stdout);
        assert!(said.contains("ok. 1 passed"), "{said}");
    }
    inner
}

#[test]
fn a_door_with_no_room_answers_the_limit() {
    if is_limited("a_door_with_no_room_answers_the_limit") {
        let (kernel, mut answer) = (antt_proved::Kernel::open(), Vec::with_capacity(1024));
        let mut ask = |door: &mut antt_proved::Door| {
            answer.clear();
            assert!(door.exchange(b"\0\0\0\0\x0aPrim.Fiber", 0, &mut answer));
            [answer[0], answer[1]]
        };
        let (mut door, mut taken) = (kernel.connect(), Vec::<Vec<u8>>::with_capacity(1 << 14));
        let spare = Vec::from_iter((0..64).map(|_| vec![1u8; 1 << 14]));
        for size in (12..30).rev().map(|k| 1 << k) {
            taken.extend(std::iter::from_fn(|| {
                Some(Vec::new()).and_then(|mut v| v.try_reserve(size).ok().map(|()| v))
            }));
        }
        drop(std::hint::black_box(spare));
        let first = ask(&mut door);
        drop(std::hint::black_box(taken));
        assert_eq!(
            [first, ask(&mut door), ask(&mut kernel.connect())],
            [[3, 7], [3, 7], [0, 0]]
        );
    }
}

#[test]
fn lists_of_far_variables_that_find_no_room_answer_the_limit() {
    if is_limited("lists_of_far_variables_that_find_no_room_answer_the_limit") {
        // a text with 100 far variables, then nodes that are each used twice, under a term and under a dimension
        let mut nodes = vec![vec![4, 0, 0, 0], vec![0, 64], vec![6, 0, 0, 1]];
        nodes.extend((1..=100).flat_map(|k| [vec![0, 64 + k], vec![7, 2, 1]]));
        nodes.extend(vec![vec![3, 1, 1]; 1 << 20]);
        nodes.extend([vec![6, 0, 1], vec![28, 0, 2], vec![7, 2, 1]]);
        nodes.extend(vec![vec![6, 0, 1]; 200]);
        let n = nodes.len() as u64;
        let part = [
            &[1 << 40, 1 << 40, 1, 0, n],
            &nodes.concat()[..],
            &[0, 0, 0, 0, n - 1],
        ];
        let (mut frame, mut answer) = (Vec::new(), Vec::new());
        for mut n in part.concat() {
            while n >= 128 {
                frame.push(n as u8 | 128);
                n >>= 7;
            }
            frame.push(n as u8);
        }
        drop(nodes);
        let taken = Vec::<u8>::with_capacity(1 << 29);
        assert!((antt_proved::Kernel::open().connect()).exchange(&frame, 0, &mut answer));
        assert_eq!(answer[..2], [3, 7]);
        drop(std::hint::black_box(taken));
    }
}
