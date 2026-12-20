// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! What a check exports: its exported libraries, without opaque bodies, and what they mention of the
//! others, but for those that later checks share.
//!
//! antt gives a *part* for each module. It reads only what a check needs of a part, so by itself it
//! wouldn't notice a mix of two interfaces' bytes. So the bytes are:
//!
//! 1. A checksum of 2, 3, 4 and 6.
//! 2. The length of 3 and 4 together.
//! 3. The [`Floors`], the [`Homes`] if there are any, and a zero byte.
//! 4. Each part's module and length, and then a checksum of each block of 5.
//! 5. The parts.
//! 6. A hash of 3, 4 and 5, by which antt tells interfaces apart.

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fs::File;
use std::io;
use std::io::Read;
use std::ops::Range;
#[cfg(unix)]
use std::os::unix::fs::FileExt;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::thread::Builder;
use std::thread::JoinHandle;

use antt_elab::session::Archive;
use antt_elab::session::FileBelow;
use antt_elab::session::Lent;
use antt_text::checksum::Xxh64;
use antt_text::hash::Sha256;
use antt_text::show::first_name;

use crate::floors::Floors;
use crate::pieces::homes;
use crate::pieces::homes::Homes;
use crate::shares;
use crate::shares::SHARE;

/// Of the checksum, and of the length after it. Both are in hexadecimal.
const NUMBER_LENGTH: usize = 16;
const HASH_LENGTH: usize = 32;
const BLOCK: usize = 1 << 12;

/// A part up to this length is read at once, since antt would read it in several pieces.
const SMALL: usize = 1 << 17;

fn checksum(pieces: &[&[u8]]) -> u64 {
    let mut sum = Xxh64::new();
    pieces.iter().for_each(|piece| sum.update(piece));
    sum.finish()
}

fn in_hexadecimal(number: u64) -> String {
    format!("{number:0NUMBER_LENGTH$x}")
}

/// By module.
pub(crate) type Parts<'a> = BTreeMap<String, Part<'a>>;

pub(crate) enum Part<'a> {
    Written(Vec<u8>),
    /// This range of an earlier interface's parts.
    PassedOn(&'a Interface, Range<usize>),
}

impl Part<'_> {
    fn len(&self) -> usize {
        match self {
            Part::Written(bytes) => bytes.len(),
            Part::PassedOn(_, place) => place.len(),
        }
    }

    /// If that fails, the earlier interface counts as damaged.
    fn move_to(self, to: &mut [u8]) {
        match self {
            Part::Written(bytes) => to.copy_from_slice(&bytes),
            Part::PassedOn(from, place) => _ = from.reader(place).read_exact(to),
        }
    }
}

/// `homes` is encoded. `records` gives what comes before the interface, from its hash.
pub(crate) fn encode_interface(
    parts: Parts<'_>,
    (floors, homes): (&Floors, &str),
    records: impl Fn(&[u8]) -> Vec<u8>,
) -> Vec<u8> {
    let mut head = (floors.encode() + homes + "\0").into_bytes();
    head.extend((parts.len() as u64).to_le_bytes());
    for (module, part) in &parts {
        head.extend((module.len() as u64).to_le_bytes());
        head.extend(module.as_bytes());
        head.extend((part.len() as u64).to_le_bytes());
    }

    // The parts go straight to their final place, since any hash gives records of one length.
    let length = parts.values().map(|part| part.len()).sum::<usize>();
    let mut sums = vec![[0; 8]; length.div_ceil(BLOCK)];
    let start = records(&[0; HASH_LENGTH]).len() + 2 * NUMBER_LENGTH + head.len() + 8 * sums.len();
    let mut all = vec![0; start + length + HASH_LENGTH];
    let (body, last) = all[start..].split_at_mut(length);
    move_parts(parts, body);

    let mut hashes = vec![[0; HASH_LENGTH]; length.div_ceil(SHARE)];
    let wanted = sums.chunks_mut(SHARE / BLOCK).zip(&mut hashes);
    shares::for_each(body.chunks(SHARE).zip(wanted), |(share, (sums, hash))| {
        for (block, sum) in share.chunks(BLOCK).zip(sums) {
            *sum = checksum(&[block]).to_le_bytes();
        }
        *hash = Sha256::digest(share).0;
    });
    head.extend(sums.as_flattened());

    let mut hash = Sha256::new();
    hash.bytes(&head);
    hash.bytes(hashes.as_flattened());
    let (hash, head_length) = (hash.finish().0, in_hexadecimal(head.len() as u64));
    last.copy_from_slice(&hash);

    let sum = in_hexadecimal(checksum(&[head_length.as_bytes(), &head, &hash]));
    let before = [records(&hash), sum.into(), head_length.into(), head];
    all.splice(..start, before.concat());
    all
}

/// Each is freed once it is copied.
fn move_parts(parts: Parts<'_>, mut to: &mut [u8]) {
    let mut moves = Vec::new();
    for part in parts.into_values() {
        let (first, rest) = to.split_at_mut(part.len());
        moves.push((first, part));
        to = rest;
    }
    shares::for_each(moves.into_iter(), |(to, part)| part.move_to(to));
}

/// Where an interface's bytes are.
pub(crate) trait Bytes: Sync {
    fn length(&self) -> usize;

    /// Fills `to` from that position on.
    fn read(&self, to: &mut [u8], at: usize) -> io::Result<()>;
}

impl Bytes for &[u8] {
    fn length(&self) -> usize {
        self.len()
    }

    fn read(&self, to: &mut [u8], at: usize) -> io::Result<()> {
        let from = self.get(at..).and_then(|rest| rest.get(..to.len()));
        to.copy_from_slice(from.ok_or(io::ErrorKind::UnexpectedEof)?);
        Ok(())
    }
}

/// A range of a file.
pub(crate) struct Stored {
    file: File,
    start: u64,
    length: usize,
}

impl Stored {
    pub(crate) fn open(path: &str, start: u64, length: u64) -> Option<Stored> {
        let file = File::open(path).ok()?;
        let is_within = start.checked_add(length)? <= file.metadata().ok()?.len();
        let length = usize::try_from(length).ok()?;
        is_within.then_some(Stored {
            file,
            start,
            length,
        })
    }
}

impl Bytes for Stored {
    fn length(&self) -> usize {
        self.length
    }

    fn read(&self, to: &mut [u8], at: usize) -> io::Result<()> {
        self.file.read_exact_at(to, self.start + at as u64)
    }
}

/// Fills `to` from position `at` on, by calls of `read_at`. A call may give fewer bytes than `to` has room for, and gives 0 at
/// the end of the file, which is an error here since `to` is not full.
#[cfg(any(windows, test))]
fn read_exact_with(
    mut read_at: impl FnMut(&mut [u8], u64) -> io::Result<usize>,
    mut to: &mut [u8],
    mut at: u64,
) -> io::Result<()> {
    while !to.is_empty() {
        match read_at(to, at)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            n => (to, at) = (&mut to[n..], at + n as u64),
        }
    }
    Ok(())
}

/// What `std::os::unix::fs::FileExt` has, for Windows. A read there moves the file's own place too, by which nothing goes here.
#[cfg(windows)]
trait ReadAt {
    fn read_exact_at(&self, to: &mut [u8], at: u64) -> io::Result<()>;
}

#[cfg(windows)]
impl ReadAt for File {
    fn read_exact_at(&self, to: &mut [u8], at: u64) -> io::Result<()> {
        read_exact_with(|part, at| std::os::windows::fs::FileExt::seek_read(self, part, at), to, at)
    }
}

/// All of an interface but its floors, homes and parts.
pub(crate) struct Head {
    /// Where each module's part is among the parts.
    places: BTreeMap<String, Range<usize>>,
    /// Where the parts are in the interface.
    body: Range<usize>,
    sums: Vec<[u8; 8]>,
    hash: [u8; HASH_LENGTH],
}

impl Head {
    /// Its checksum has to be `expected`, if that is given.
    pub(crate) fn read(
        bytes: &impl Bytes,
        expected: Option<&[u8]>,
    ) -> Option<(Head, Floors, Homes)> {
        let (mut numbers, mut hash) = ([0; 2 * NUMBER_LENGTH], [0; HASH_LENGTH]);
        let end = bytes.length().checked_sub(HASH_LENGTH)?;
        bytes.read(&mut numbers, 0).ok()?;
        bytes.read(&mut hash, end).ok()?;

        let (sum, head_length) = numbers.split_at(NUMBER_LENGTH);
        let length = usize::from_str_radix(str::from_utf8(head_length).ok()?, 16).ok()?;
        let body = numbers.len().checked_add(length).filter(|it| *it <= end)?..end;
        let mut head = vec![0; length];
        bytes.read(&mut head, numbers.len()).ok()?;
        let found = in_hexadecimal(checksum(&[head_length, &head, &hash]));
        if sum != found.as_bytes() || expected.is_some_and(|it| it != sum) {
            return None;
        }

        let mut halves = head.splitn(2, |&byte| byte == 0);
        let text = str::from_utf8(halves.next()?).ok()?;
        let (floors, homes) = text.split_at(text.find(homes::START).unwrap_or(text.len()));
        let (floors, homes) = (Floors::decode(floors)?, Homes::decode(homes)?);
        let (mut rest, mut places, mut at) = (halves.next()?, BTreeMap::new(), 0usize);
        for _ in 0..take_number(&mut rest)? {
            let length = take_number(&mut rest)?;
            let module = str::from_utf8(rest.split_off(..length)?).ok()?;
            let next = at.checked_add(take_number(&mut rest)?)?;
            places.insert(module.to_string(), at..next);
            at = next;
        }

        let sums = rest.as_chunks().0.to_vec();
        let fits = at == body.len() && sums.len() == at.div_ceil(BLOCK);
        let head = Head {
            places,
            body,
            sums,
            hash,
        };
        fits.then_some((head, floors, homes))
    }

    /// The libraries of whose modules it has parts.
    pub(crate) fn libraries(&self) -> BTreeSet<&str> {
        self.places.keys().map(|it| first_name(it)).collect()
    }

    /// Returns nothing if a block isn't as it was written.
    pub(crate) fn with_all_parts(self, bytes: &[u8]) -> Option<Interface> {
        let (mut body, is_damaged) = (vec![0; self.body.len()], AtomicBool::new(false));
        shares::for_each(body.chunks_mut(SHARE).enumerate(), |(index, share)| {
            if !self.read_blocks(&bytes, share, index * (SHARE / BLOCK)) {
                is_damaged.store(true, Ordering::Relaxed);
            }
        });

        let body = Body::Whole(Arc::new(body));
        (!is_damaged.into_inner()).then_some(Interface { head: self, body })
    }

    /// Leaves each block in the file until it is needed.
    pub(crate) fn over(self, stored: Stored) -> Interface {
        let body = Body::ByNeed(stored, AtomicBool::new(false));
        Interface { head: self, body }
    }

    /// Fills `to` with whole blocks from that one on. Returns whether they are as they were written.
    fn read_blocks(&self, bytes: &impl Bytes, to: &mut [u8], first: usize) -> bool {
        let was_read = bytes.read(to, self.body.start + first * BLOCK).is_ok();
        let mut blocks = to.chunks(BLOCK).zip(&self.sums[first..]);
        was_read && blocks.all(|(block, sum)| checksum(&[block]).to_le_bytes() == *sum)
    }
}

fn take_number(bytes: &mut &[u8]) -> Option<usize> {
    let number = bytes.split_off(..8)?.first_chunk()?;
    usize::try_from(u64::from_le_bytes(*number)).ok()
}

pub(crate) struct Interface {
    head: Head,
    body: Body,
}

enum Body {
    Whole(Arc<Vec<u8>>),
    /// With whether some read failed.
    ByNeed(Stored, AtomicBool),
}

impl Interface {
    pub(crate) fn parts(&self) -> impl Iterator<Item = (String, Part<'_>)> {
        let places = self.head.places.iter();
        places.map(|(module, at)| (module.clone(), Part::PassedOn(self, at.clone())))
    }

    /// Goes through all its parts on another thread, and keeps nothing. So damage is found even where
    /// no check looks.
    pub(crate) fn look_for_damage(self: &Arc<Self>) -> Option<JoinHandle<()>> {
        let go_through = |it: Arc<Interface>| {
            let (mut all, mut share) = (it.reader(0..it.head.body.len()), vec![0; SHARE]);
            while let Ok(1..) = all.read(&mut share) {}
        };
        let shared = self.clone();
        let thread = Builder::new().spawn(move || go_through(shared));
        thread.inspect_err(|_| go_through(self.clone())).ok()
    }

    /// Nothing that was made from it counts then.
    pub(crate) fn was_found_damaged(&self) -> bool {
        matches!(&self.body, Body::ByNeed(_, has_failed) if has_failed.load(Ordering::Relaxed))
    }

    /// Of a range of its parts.
    fn reader(&self, left: Range<usize>) -> Box<dyn Read + '_> {
        match &self.body {
            Body::Whole(body) => Box::new(&body[left]),
            Body::ByNeed(stored, has_failed) => Box::new(Blocks {
                head: &self.head,
                stored,
                has_failed,
                left,
            }),
        }
    }

    fn place_of(&self, module: &str) -> io::Result<Range<usize>> {
        let place = self.head.places.get(module).cloned();
        place.ok_or(io::ErrorKind::NotFound.into())
    }
}

struct Blocks<'a> {
    head: &'a Head,
    stored: &'a Stored,
    has_failed: &'a AtomicBool,
    left: Range<usize>,
}

impl Blocks<'_> {
    fn read_blocks(&self, to: &mut [u8], first: usize) -> io::Result<()> {
        if self.head.read_blocks(self.stored, to, first) {
            return Ok(());
        }
        self.has_failed.store(true, Ordering::Relaxed);
        Err(io::ErrorKind::InvalidData.into())
    }
}

impl Read for Blocks<'_> {
    fn read(&mut self, to: &mut [u8]) -> io::Result<usize> {
        let length = to.len().min(self.left.len()).min(SHARE);
        let (first, offset) = (self.left.start / BLOCK, self.left.start % BLOCK);
        let whole = (offset + length).next_multiple_of(BLOCK);
        let whole = whole.min(self.head.body.len() - first * BLOCK);
        if whole == length {
            self.read_blocks(&mut to[..length], first)?;
        } else if length > 0 {
            let mut blocks = vec![0; whole];
            self.read_blocks(&mut blocks, first)?;
            to[..length].copy_from_slice(&blocks[offset..offset + length]);
        }
        self.left.start += length;
        Ok(length)
    }
}

impl std::fmt::Debug for Interface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "an interface of {} parts", self.head.places.len())
    }
}

impl Archive for Interface {
    fn open(&self, file: FileBelow<'_>) -> io::Result<(u64, Box<dyn Read + '_>)> {
        match file {
            FileBelow::Part(module) => {
                let place = self.place_of(module)?;
                Ok((place.len() as u64, self.reader(place)))
            }
            FileBelow::Sum => Ok((HASH_LENGTH as u64, Box::new(&self.head.hash[..]))),
            _ => Err(io::ErrorKind::NotFound.into()),
        }
    }

    fn open_from(&self, file: FileBelow<'_>, from: u64) -> io::Result<Box<dyn Read + '_>> {
        let FileBelow::Part(module) = file else {
            return Err(io::ErrorKind::NotFound.into());
        };
        let place = self.place_of(module)?;
        let skipped = usize::try_from(from).map_or(place.len(), |it| it.min(place.len()));
        Ok(self.reader(place.start + skipped..place.end))
    }

    fn lend(&self, module: &str) -> Option<Lent> {
        let place = self.place_of(module).ok()?;
        match &self.body {
            Body::Whole(body) => Lent::new(body.clone(), place),
            Body::ByNeed(..) if place.len() <= SMALL => {
                let mut part = vec![0; place.len()];
                self.reader(place).read_exact(&mut part).ok()?;
                Some(part.into())
            }
            Body::ByNeed(..) => None,
        }
    }

    fn begins_anywhere(&self) -> bool {
        true
    }

    fn parts(&self) -> Vec<String> {
        self.head.places.keys().cloned().collect()
    }

    fn has_rests(&self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{Bytes, Stored, read_exact_with};
    use std::io;

    /// A reader of `data` that gives at most `most` bytes a call, as Windows may, and notes where each call read.
    fn pieces(data: &[u8], most: usize, places: &mut Vec<u64>) -> impl FnMut(&mut [u8], u64) -> io::Result<usize> {
        move |to: &mut [u8], at: u64| {
            places.push(at);
            let rest = data.get(at as usize..).unwrap_or(&[]);
            let n = rest.len().min(to.len()).min(most);
            to[..n].copy_from_slice(&rest[..n]);
            Ok(n)
        }
    }

    #[test]
    fn a_read_in_pieces_goes_on_where_the_last_one_stopped() {
        let data: Vec<u8> = (0..20).collect();
        let (mut to, mut places) = ([0u8; 8], Vec::new());
        read_exact_with(pieces(&data, 3, &mut places), &mut to, 5).unwrap();
        assert_eq!(to, [5, 6, 7, 8, 9, 10, 11, 12]);
        assert_eq!(places, [5, 8, 11]);
    }

    #[test]
    fn a_short_read_is_not_the_end() {
        let data: Vec<u8> = (0..20).collect();
        let (mut to, mut places) = ([0u8; 4], Vec::new());
        read_exact_with(pieces(&data, 1, &mut places), &mut to, 16).unwrap();
        assert_eq!(to, [16, 17, 18, 19]);
        assert_eq!(places, [16, 17, 18, 19]);
    }

    #[test]
    fn the_end_of_the_file_before_the_buffer_is_full_is_an_error() {
        let data: Vec<u8> = (0..10).collect();
        let (mut to, mut places) = ([0u8; 8], Vec::new());
        let error = read_exact_with(pieces(&data, 3, &mut places), &mut to, 6).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn an_empty_buffer_reads_nothing() {
        let mut places = Vec::new();
        read_exact_with(pieces(&[], 3, &mut places), &mut [], 7).unwrap();
        assert!(places.is_empty());
    }

    #[test]
    fn a_stored_range_of_a_real_file_reads_its_own_bytes() {
        let path = std::env::temp_dir().join(format!("antt-facade-stored-{}", std::process::id()));
        let data: Vec<u8> = (0..100).collect();
        std::fs::write(&path, &data).unwrap();
        let name = path.to_str().unwrap();

        let stored = Stored::open(name, 10, 50).unwrap();
        let mut to = [0u8; 20];
        stored.read(&mut to, 5).unwrap();
        assert_eq!(to.to_vec(), data[15..35]);

        // The range may reach the last byte of the file.
        let mut last = [0u8; 1];
        Stored::open(name, 10, 90).unwrap().read(&mut last, 89).unwrap();
        assert_eq!(last, [99]);
        // Past the end of the file, the read fails and does not give zeros.
        let mut beyond = [0u8; 4];
        let error = Stored::open(name, 10, 90).unwrap().read(&mut beyond, 88).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
        std::fs::remove_file(&path).unwrap();
    }
}
