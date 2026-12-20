//! The calls of kernel32 and ntdll, declared by hand so that there is no dependency beyond AnTT's own.
//! None uses Rust's allocator.
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub type Handle = *mut c_void;

const INVALID: Handle = -1isize as Handle;
/// GENERIC_READ, GENERIC_WRITE and DELETE
const ACCESS: u32 = 0xC001_0000;
const CREATE_NEW: u32 = 1;
const TEMPORARY: u32 = 0x100;
const NOT_INDEXED: u32 = 0x2000;
const DELETE_ON_CLOSE: u32 = 0x0400_0000;
const ERROR_FILE_EXISTS: u32 = 80;
const PAGE_READWRITE: u32 = 4;
const FILE_MAP_READ_WRITE: u32 = 4 | 2;
const RESERVE_COMMIT: u32 = 0x3000;
const RELEASE: u32 = 0x8000;
/// classes of SetFileInformationByHandle and its like
const FILE_STANDARD_INFO: i32 = 1;
const FILE_END_OF_FILE_INFO: i32 = 6;
/// a class of NtQueryVolumeInformationFile
const FILE_FS_FULL_SIZE_INFORMATION: i32 = 7;
const STDERR: u32 = -12i32 as u32;

#[repr(C)]
#[derive(Default)]
struct StandardInfo {
    allocated: i64,
    end: i64,
    links: u32,
    delete_pending: u8,
    directory: u8,
}

/// FILE_FS_FULL_SIZE_INFORMATION
#[repr(C)]
#[derive(Default)]
struct FullSize {
    total: i64,
    /// what the caller's quota leaves
    available: i64,
    actually_available: i64,
    sectors_per_unit: u32,
    bytes_per_sector: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLastError() -> u32;
    fn SetLastError(code: u32);
    fn GetCurrentProcessId() -> u32;
    fn GetTickCount64() -> u64;
    fn GetEnvironmentVariableW(name: *const u16, to: *mut u16, size: u32) -> u32;
    fn GetModuleFileNameW(module: Handle, to: *mut u16, size: u32) -> u32;
    fn CreateDirectoryW(path: *const u16, security: *const c_void) -> i32;
    fn CreateFileW(
        path: *const u16,
        access: u32,
        share: u32,
        security: *const c_void,
        how: u32,
        flags: u32,
        template: Handle,
    ) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn SetFileInformationByHandle(file: Handle, class: i32, info: *const c_void, size: u32) -> i32;
    fn GetFileInformationByHandleEx(file: Handle, class: i32, to: *mut c_void, size: u32) -> i32;
    fn GetVolumeInformationByHandleW(
        file: Handle,
        name: *mut u16,
        name_size: u32,
        serial: *mut u32,
        longest: *mut u32,
        flags: *mut u32,
        system: *mut u16,
        system_size: u32,
    ) -> i32;
    fn CreateFileMappingW(
        file: Handle,
        security: *const c_void,
        protect: u32,
        high: u32,
        low: u32,
        name: *const u16,
    ) -> Handle;
    fn MapViewOfFile(section: Handle, access: u32, high: u32, low: u32, len: usize) -> *mut c_void;
    fn UnmapViewOfFile(base: *const c_void) -> i32;
    fn VirtualAlloc(at: *mut c_void, len: usize, how: u32, access: u32) -> *mut c_void;
    fn VirtualFree(at: *mut c_void, len: usize, how: u32) -> i32;
    fn GetStdHandle(which: u32) -> Handle;
    fn WriteFile(file: Handle, from: *const u8, len: u32, done: *mut u32, over: *mut c_void) -> i32;
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryVolumeInformationFile(
        file: Handle,
        status: *mut [usize; 2],
        to: *mut c_void,
        size: u32,
        class: i32,
    ) -> i32;
}

/// An ASCII literal as UTF-16, with a zero.
macro_rules! w {
    ($text:literal) => {{
        const WIDE: [u16; $text.len() + 1] = {
            let (mut out, mut k) = ([0; $text.len() + 1], 0);
            while k < $text.len() {
                out[k] = $text.as_bytes()[k] as u16;
                k += 1;
            }
            out
        };
        &WIDE
    }};
}
pub(crate) use w;

pub fn last_error() -> u32 {
    // SAFETY: it reads a number of this thread's.
    unsafe { GetLastError() }
}

pub fn set_last_error(code: u32) {
    // SAFETY: it writes that number.
    unsafe { SetLastError(code) }
}

/// The length of the variable's text, written to `to`; `None` if it is unset, empty or too long. `name` ends with a zero.
fn env(name: &[u16], to: &mut [u16]) -> Option<usize> {
    debug_assert_eq!(name.last(), Some(&0));
    // SAFETY: the name ends with a zero, and the call writes at most `to.len()` units.
    let len = unsafe { GetEnvironmentVariableW(name.as_ptr(), to.as_mut_ptr(), to.len() as u32) };
    Some(len as usize).filter(|len| (1..to.len()).contains(len))
}

pub fn env_is_set(name: &[u16]) -> bool {
    env(name, &mut [0; 64]).is_some()
}

/// `None` unless it is decimal digits alone.
pub fn env_number(name: &[u16]) -> Option<u64> {
    let mut text = [0; 24];
    let len = env(name, &mut text)?;
    text[..len].iter().try_fold(0u64, |n, &c| {
        let digit = u64::from(c).checked_sub(48).filter(|&d| d < 10)?;
        n.checked_mul(10)?.checked_add(digit)
    })
}

const LONGEST: usize = 1024;

/// A path under construction: so many units, with a zero behind them.
struct Path([u16; LONGEST], usize);

impl Path {
    fn push(&mut self, unit: u16) -> Option<()> {
        if self.1 + 1 >= LONGEST {
            return None;
        }
        self.0[self.1] = unit;
        self.1 += 1;
        self.0[self.1] = 0;
        Some(())
    }

    fn ascii(&mut self, text: &str) -> Option<()> {
        text.bytes().try_for_each(|b| self.push(b.into()))
    }

    fn number(&mut self, mut n: u64) -> Option<()> {
        let (mut digits, mut k) = ([0u8; 20], 20);
        loop {
            k -= 1;
            digits[k] = b'0' + (n % 10) as u8;
            n /= 10;
            if n == 0 {
                break;
            }
        }
        digits[k..].iter().try_for_each(|&b| self.push(b.into()))
    }
}

/// The folder for the files, which is made if its parent is there.
fn folder() -> Option<Path> {
    let mut path = Path([0; LONGEST], 0);
    if env_is_there(w!("ANTT_SPILL_DIR")) {
        // (one that cannot be used is not replaced by the other)
        path.1 = env(w!("ANTT_SPILL_DIR"), &mut path.0)?;
        // absolute: `C:\...` or `\\...`
        let p = &path.0;
        let slash = |u: u16| u == u16::from(b'\\') || u == u16::from(b'/');
        let drive = path.1 > 2 && p[1] == u16::from(b':') && slash(p[2]);
        if !(drive || slash(p[0]) && slash(p[1])) {
            return None;
        }
    } else {
        // SAFETY: it writes at most so many units; a null module is the executable.
        let len = unsafe { GetModuleFileNameW(null_mut(), path.0.as_mut_ptr(), LONGEST as u32) };
        let name = path.0.get(..len as usize).filter(|it| it.len() < LONGEST)?;
        path.1 = name.iter().rposition(|&u| u == u16::from(b'\\'))?;
        path.ascii("\\antt-spill")?;
    }
    // SAFETY: the path ends with a zero. It is no matter if the folder is there already; any other failure shows
    // when the file is made.
    unsafe { CreateDirectoryW(path.0.as_ptr(), null()) };
    Some(path)
}

/// Whether the variable is set to a text of any length but 0.
fn env_is_there(name: &[u16]) -> bool {
    // SAFETY: the name ends with a zero; with no place to write to, it gives the length.
    unsafe { GetEnvironmentVariableW(name.as_ptr(), null_mut(), 0) > 1 }
}

/// A new empty file on NTFS that nobody else can open, deleted when its handle is closed, however the process ends.
pub fn temporary_file() -> Result<Handle, (&'static str, u32)> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let mut path = folder().ok_or(("folder", 0))?;
    let stem = path.1;
    for _ in 0..16 {
        path.1 = stem;
        // SAFETY: both take nothing and give numbers.
        let (process, tick) = unsafe { (GetCurrentProcessId(), GetTickCount64()) };
        let mut name = || {
            path.ascii("\\antt-")?;
            path.number(process.into())?;
            path.ascii("-")?;
            path.number(NEXT.fetch_add(1, Relaxed).into())?;
            path.ascii("-")?;
            path.number(tick)?;
            path.ascii(".spill")
        };
        name().ok_or(("path", 0))?;
        // SAFETY: the path ends with a zero. With no security attributes children do not inherit the handle.
        let file = unsafe {
            CreateFileW(
                path.0.as_ptr(),
                ACCESS,
                0,
                null(),
                CREATE_NEW,
                TEMPORARY | NOT_INDEXED | DELETE_ON_CLOSE,
                null_mut(),
            )
        };
        if file != INVALID {
            if is_ntfs(file) {
                return Ok(file);
            }
            close(file);
            return Err(("not on NTFS", 0));
        }
        if last_error() != ERROR_FILE_EXISTS {
            break;
        }
    }
    Err(("create", last_error()))
}

fn is_ntfs(file: Handle) -> bool {
    let mut system = [0u16; 16];
    // SAFETY: what is not asked for may be null; it writes at most 16 units.
    let done = unsafe {
        GetVolumeInformationByHandleW(
            file,
            null_mut(),
            0,
            null_mut(),
            null_mut(),
            null_mut(),
            system.as_mut_ptr(),
            16,
        )
    };
    done != 0 && system.starts_with(w!("NTFS"))
}

/// The bytes that this user can still take on the file's volume.
pub fn disk_free(file: Handle) -> Option<u64> {
    let (mut status, mut info) = ([0usize; 2], FullSize::default());
    // SAFETY: it writes to the two places, whose sizes are right.
    let code = unsafe {
        NtQueryVolumeInformationFile(
            file,
            &mut status,
            (&raw mut info).cast(),
            size_of::<FullSize>() as u32,
            FILE_FS_FULL_SIZE_INFORMATION,
        )
    };
    let unit = u64::from(info.sectors_per_unit) * u64::from(info.bytes_per_sector);
    (code >= 0).then(|| (info.available.max(0) as u64).saturating_mul(unit))
}

pub fn set_len(file: Handle, len: usize) -> bool {
    let end = len as i64;
    let info = (&raw const end).cast();
    // SAFETY: the class takes one 64-bit number.
    unsafe { SetFileInformationByHandle(file, FILE_END_OF_FILE_INFO, info, 8) != 0 }
}

/// The bytes of disk that the file has.
pub fn allocated(file: Handle) -> Option<u64> {
    let mut info = StandardInfo::default();
    // SAFETY: it writes to `info` alone, whose size it is told.
    let done = unsafe {
        GetFileInformationByHandleEx(
            file,
            FILE_STANDARD_INFO,
            (&raw mut info).cast(),
            size_of::<StandardInfo>() as u32,
        )
    };
    (done != 0).then_some(info.allocated.max(0) as u64)
}

/// Null if there can be none. No part of it can be made executable.
pub fn section(file: Handle, len: usize) -> Handle {
    let (high, low) = ((len as u64 >> 32) as u32, len as u32);
    // SAFETY: an open file, and numbers.
    unsafe { CreateFileMappingW(file, null(), PAGE_READWRITE, high, low, null()) }
}

pub fn view(section: Handle, len: usize) -> *mut u8 {
    // SAFETY: a view at a free address of the system's choosing.
    unsafe { MapViewOfFile(section, FILE_MAP_READ_WRITE, 0, 0, len).cast() }
}

/// # Safety
/// `view` gave it, and nothing uses it after.
pub unsafe fn unmap(base: *mut u8) {
    // SAFETY: the caller's.
    if unsafe { UnmapViewOfFile(base.cast()) } == 0 {
        die("antt-spill: a view could not be unmapped\r\n");
    }
}

pub fn commit(len: usize) -> *mut u8 {
    // SAFETY: fresh zeroed memory at an address of the system's choosing, or null.
    unsafe { VirtualAlloc(null_mut(), len, RESERVE_COMMIT, PAGE_READWRITE).cast() }
}

/// # Safety
/// `commit` gave it, and nothing uses it after.
pub unsafe fn release(base: *mut u8) {
    // SAFETY: the caller's.
    if unsafe { VirtualFree(base.cast(), 0, RELEASE) } == 0 {
        die("antt-spill: memory could not be released\r\n");
    }
}

/// Of handles that this crate opened, each once.
pub fn close(handle: Handle) {
    // SAFETY: as said.
    unsafe { CloseHandle(handle) };
}

pub struct Line([u8; 256], usize);

impl Default for Line {
    fn default() -> Line {
        Line([0; 256], 0)
    }
}

impl std::fmt::Write for Line {
    /// (what does not fit is left out)
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        for &byte in text.as_bytes() {
            if let Some(to) = self.0.get_mut(self.1) {
                *to = byte;
                self.1 += 1;
            }
        }
        Ok(())
    }
}

impl Line {
    pub fn print(&self) {
        print(&self.0[..self.1]);
    }
}

fn print(text: &[u8]) {
    let (mut done, len) = (0, text.len() as u32);
    // SAFETY: it reads so many bytes of `text` and writes `done`; a handle that is none makes it fail.
    unsafe { WriteFile(GetStdHandle(STDERR), text.as_ptr(), len, &mut done, null_mut()) };
}

/// An allocator must not unwind.
pub fn die(says: &str) -> ! {
    print(says.as_bytes());
    std::process::abort()
}
