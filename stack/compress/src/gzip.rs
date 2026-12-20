//! The gzip member format (RFC 1952): a header, a DEFLATE stream, then the
//! CRC-32 and the length (mod 2^32) of the original bytes.

use crate::crc32::crc32;
use crate::inflate::inflate_prefix;
use crate::{Error, deflate};

const MAGIC: [u8; 2] = [0x1F, 0x8B];
const DEFLATE: u8 = 8;
const FHCRC: u8 = 2;
const FEXTRA: u8 = 4;
const FNAME: u8 = 8;
const FCOMMENT: u8 = 16;
const RESERVED: u8 = 0xE0;

/// `data` as one gzip member, with no name, no time and OS "unknown", so the
/// same bytes always give the same output.
pub fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = vec![MAGIC[0], MAGIC[1], DEFLATE, 0, 0, 0, 0, 0, 0, 255];
    out.extend_from_slice(&deflate(data));
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out
}

/// The bytes of one gzip member, which must be all of `data`, refusing an
/// output longer than `max` bytes.
pub fn gunzip(data: &[u8], max: usize) -> Result<Vec<u8>, Error> {
    let head = data.get(..10).ok_or(Error::Truncated)?;
    if head[..2] != MAGIC || head[2] != DEFLATE || head[3] & RESERVED != 0 {
        return Err(Error::Header);
    }
    let flags = head[3];
    let mut pos = 10;
    if flags & FEXTRA != 0 {
        let len = data.get(pos..pos + 2).ok_or(Error::Truncated)?;
        pos += 2 + u16::from_le_bytes([len[0], len[1]]) as usize;
    }
    for flag in [FNAME, FCOMMENT] {
        if flags & flag != 0 {
            let end = data.get(pos..).ok_or(Error::Truncated)?.iter().position(|&b| b == 0).ok_or(Error::Truncated)?;
            pos += end + 1;
        }
    }
    if flags & FHCRC != 0 {
        let check = data.get(pos..pos + 2).ok_or(Error::Truncated)?;
        if u16::from_le_bytes([check[0], check[1]]) != crc32(&data[..pos]) as u16 {
            return Err(Error::Check);
        }
        pos += 2;
    }
    let (out, used) = inflate_prefix(data.get(pos..).ok_or(Error::Truncated)?, max)?;
    pos += used;
    let tail = data.get(pos..pos + 8).ok_or(Error::Truncated)?;
    let crc = u32::from_le_bytes([tail[0], tail[1], tail[2], tail[3]]);
    let size = u32::from_le_bytes([tail[4], tail[5], tail[6], tail[7]]);
    if crc != crc32(&out) || size != out.len() as u32 {
        return Err(Error::Check);
    }
    if pos + 8 != data.len() {
        return Err(Error::Trailing);
    }
    Ok(out)
}
