//! For one test: holds back whoever opens a file next.

use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

const FILE_FLAG_OVERLAPPED: u32 = 0x4000_0000;
const FSCTL_REQUEST_BATCH_OPLOCK: u32 = 0x0009_0008;
const ERROR_IO_PENDING: i32 = 997;

/// `OVERLAPPED` of minwinbase.h. With no event, the system signals the file itself.
#[repr(C)]
struct Overlapped {
    internal: usize,
    internal_high: usize,
    offset: u64,
    event: *mut c_void,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn DeviceIoControl(
        file: *mut c_void,
        code: u32,
        input: *const c_void,
        input_size: u32,
        output: *mut c_void,
        output_size: u32,
        returned: *mut u32,
        overlapped: *mut Overlapped,
    ) -> i32;
    fn GetOverlappedResult(
        file: *mut c_void,
        overlapped: *mut Overlapped,
        count: *mut u32,
        wait: i32,
    ) -> i32;
}

pub struct Held {
    file: File,
    request: *mut Overlapped,
}

// SAFETY: the request is a heap block that only `Held` and the system name.
unsafe impl Send for Held {}

/// Makes an empty file at `path`, with a batch oplock on it.
pub fn hold(path: &Path) -> io::Result<Held> {
    std::fs::write(path, [])?;
    hold_as_it_is(path)
}

/// The same, with a file that is there.
pub fn hold_as_it_is(path: &Path) -> io::Result<Held> {
    let mut options = OpenOptions::new();
    let file = options.read(true).custom_flags(FILE_FLAG_OVERLAPPED).open(path)?;
    // It is never freed: the system may write to it until the request ends.
    let request = Box::into_raw(Box::new(Overlapped {
        internal: 0,
        internal_high: 0,
        offset: 0,
        event: std::ptr::null_mut(),
    }));
    // SAFETY: the code takes no buffers, and `request` lives on.
    let done = unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_REQUEST_BATCH_OPLOCK,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            request,
        )
    };
    let error = io::Error::last_os_error();
    // It stays pending for as long as the oplock is held.
    if done != 0 || error.raw_os_error() != Some(ERROR_IO_PENDING) {
        return Err(error);
    }
    Ok(Held { file, request })
}

impl Held {
    /// Returns once another handle is being opened. That open waits until the result is dropped.
    pub fn wait_for_another(self) -> io::Result<File> {
        let mut count = 0;
        // SAFETY: `request` is the pending one of this file.
        let done = unsafe {
            GetOverlappedResult(self.file.as_raw_handle(), self.request, &mut count, 1)
        };
        if done == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(self.file)
    }
}
