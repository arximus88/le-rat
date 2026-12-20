"""The only differences between the isolated sources and repo. Each old text has to occur exactly once."""

# Positional reads. `seek_read` also moves the file's cursor, which nothing here uses.
INTERFACE = [
    ("use std::os::unix::fs::FileExt;\n", "use std::os::windows::fs::FileExt;\n"),
    ("        self.file.read_exact_at(to, self.start + at as u64)\n", """\
        let (mut to, mut at) = (to, self.start + at as u64);
        while !to.is_empty() {
            match self.file.seek_read(to, at) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(count) => {
                    to = &mut to[count..];
                    at += count as u64;
                }
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
"""),
]

# antt marks its cache with the build id of the program that it is linked into. Upstream reads the id of the
# process's .exe. In a DLL that is the host's, so two DLLs with other kernels would share a cache, and a host
# without /Brepro would have none. This reads the module that holds this very code. In an .exe nothing changes.
OWN_IMAGE = [
    ("        fn GetModuleHandleW(name: *const u16) -> *const c_void;\n",
     "        fn GetModuleHandleExW(flags: u32, address: *const u8, module: *mut *const c_void) -> i32;\n"),
    ("""\
    // SAFETY: with no name it gives the address of the program's own image, and counts no use of it.
    let base = unsafe { GetModuleHandleW(std::ptr::null()) };
    if base.is_null() {
""", """\
    const UNCHANGED_REFCOUNT: u32 = 2;
    const FROM_ADDRESS: u32 = 4;
    static HERE: u8 = 1;
    let mut base = std::ptr::null();
    // SAFETY: it writes the base of the module that holds `HERE`, which is loaded while this runs, and counts no use of it.
    let found = unsafe { GetModuleHandleExW(FROM_ADDRESS | UNCHANGED_REFCOUNT, &HERE, &mut base) };
    if found == 0 || base.is_null() {
"""),
]

# For FOLDERS below. If the system doesn't tell, the folder counts as another, and the check is refused.
OWN_IMAGE += [
    ("/// What Windows says of the machine's memory, in bytes ([`machine_memory`]).\n", """\
/// Whether both are one file or folder: the same volume and the same file ID, which no other has while either is open.
/// `false` if the system doesn't tell.
#[cfg(windows)]
pub fn are_one_file(a: &std::fs::File, b: &std::fs::File) -> bool {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle as _;
    /// `FILE_ID_INFO` of winbase.h
    #[repr(C)]
    #[derive(PartialEq, Eq)]
    struct Id {
        volume: u64,
        file: [u8; 16],
    }
    const FILE_ID_INFO: i32 = 18;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandleEx(file: *mut c_void, class: i32, to: *mut Id, size: u32) -> i32;
    }
    let id = |it: &std::fs::File| {
        let mut id = Id { volume: 0, file: [0; 16] };
        // SAFETY: the handle is open, and `id` is a valid place of the size that the call is told.
        let done = unsafe {
            GetFileInformationByHandleEx(it.as_raw_handle(), FILE_ID_INFO, &mut id, size_of::<Id>() as u32)
        };
        (done != 0).then_some(id)
    };
    id(a).is_some_and(|it| id(b) == Some(it))
}

/// What Windows says of the machine's memory, in bytes ([`machine_memory`]).
"""),
]

# `File::open` opens no folder on Windows, so upstream refuses every check over a lower step's folder there, as
# `--checked-logic` gives one. With this flag a folder can be held open, and its ID compared, as on Unix.
FOLDERS = [
    ("            let open = || (room.next()).and_then(|_| std::fs::File::open(b.dir.join(CARRIED)).ok());\n",
     "            let open = || (room.next()).and_then(|_| open_folder(&b.dir.join(CARRIED)).ok());\n"),
    ("""\
        // (`File::open` opens no folder on Windows, so none is held open there)
        #[cfg(windows)]
        let stayed = |_: &Below, _: &std::fs::File| false;
""", """\
        #[cfg(windows)]
        let stayed = |b: &Below, open: &std::fs::File| {
            open_folder(&b.dir.join(CARRIED)).is_ok_and(|now| antt_process_sys::are_one_file(open, &now))
        };
"""),
    ("/// What lay in the folders of parts when they were listed.\n", """\
/// A step can still rename and remove the folder while it is open.
fn open_folder(at: &std::path::Path) -> std::io::Result<std::fs::File> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt as _;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        let mut options = std::fs::OpenOptions::new();
        options.read(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(at)
    }
    #[cfg(not(windows))]
    std::fs::File::open(at)
}

/// What lay in the folders of parts when they were listed.
"""),
]

# Windows has no FIFO in a folder. A batch oplock also makes antt wait as it opens the file: the system holds
# that open back until the test lets go. The empty file is no artifact, so antt writes its own over it.
CACHE_TEST = [
    ("""\
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().unwrap().success());
""", """\
    let held = oplock::hold(&pipe).unwrap();
"""),
    ("        let _open = std::fs::OpenOptions::new().write(true).open(&pipe).unwrap();\n",
     "        let _open = held.wait_for_another().unwrap();\n"),
    ("        std::fs::remove_file(pipe).unwrap();\n", ""),
    ('    cache.join("Base.Gate.oantt").is_file()\n',
     '    std::fs::metadata(cache.join("Base.Gate.oantt")).is_ok_and(|it| it.len() > 0)\n'),
]

CHANGES = {
    "facade/src/interface.rs": INTERFACE,
    "facade/tests/cache.rs": CACHE_TEST,
    "antt/crates/antt-process-sys/src/lib.rs": OWN_IMAGE,
    "antt/crates/antt-elab/src/session/below.rs": FOLDERS,
}
