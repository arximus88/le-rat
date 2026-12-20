//! Calls the DLL's shims as compiled Rattle does: by name, in the System V convention, with boxes and slices.
//!
//! `host DLL SYMBOLS FOLDER [panic]`. Each line of SYMBOLS has a function's path below `antt::facade` and its symbol.

use std::collections::HashMap;
use std::ffi::{CString, c_void};
use std::os::windows::ffi::OsStrExt;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(library: *mut c_void, name: *const i8) -> *const c_void;
}

/// What Rattle holds for an opaque value: the address of its box.
type Opaque = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy)]
struct Slice(*const u8, usize);

impl Slice {
    fn get(self) -> &'static [u8] {
        // SAFETY: a shim gave them, and the owner outlives each use below.
        unsafe { std::slice::from_raw_parts(self.0, self.1) }
    }

    fn text(self) -> &'static str {
        std::str::from_utf8(self.get()).unwrap()
    }
}

struct Library {
    handle: *mut c_void,
    symbols: HashMap<String, String>,
}

impl Library {
    fn find(&self, name: &str) -> *const c_void {
        let symbol = self.symbols.get(name).unwrap_or_else(|| panic!("no shim of {name}"));
        let symbol = CString::new(symbol.as_str()).unwrap();
        // SAFETY: a loaded library and a string that ends in a zero.
        let found = unsafe { GetProcAddress(self.handle, symbol.as_ptr()) };
        assert!(!found.is_null(), "the DLL lacks {name}");
        found
    }
}

/// `call!(library, "name" (argument => type, ..) -> type)`
macro_rules! call {
    ($library:expr, $name:literal ($($value:expr => $ty:ty),* $(,)?) $(-> $result:ty)?) => {{
        type Shim = unsafe extern "sysv64" fn($($ty),*) $(-> $result)?;
        // SAFETY: the types are those of the shim.
        unsafe { std::mem::transmute::<*const c_void, Shim>($library.find($name))($($value),*) }
    }};
}

fn path(library: &Library, name: &str) -> Opaque {
    let mut path = call!(library, "new_path" () -> Opaque);
    call!(library, "push_name" (
        &mut path => *mut Opaque,
        name.as_ptr() => *const u8,
        name.len() => usize,
    ));
    path
}

struct Outcome {
    interface: Vec<u8>,
    errors: Vec<(u32, String)>,
}

/// The location id of each file.
const FILE: u32 = 7;

/// Checks a library of one file, over an interface that lies in the middle of a file.
fn check(
    library: &Library,
    name: &str,
    text: &str,
    below: Option<&[u8]>,
    folder: &str,
) -> Outcome {
    let mut project = call!(library, "new_project" () -> Opaque);
    if let Some(interface) = below {
        let first = call!(library, "records_length" (
            interface.as_ptr() => *const u8,
            interface.len() => usize,
        ) -> usize);
        let (records, rest) = interface.split_at(first);
        let stored = format!("{folder}/{name}.stored");
        std::fs::write(&stored, [b"before", rest, b"after"].concat()).unwrap();
        // Eleven words, so five of them cross on the stack.
        call!(library, "add_stored_interface" (
            &mut project => *mut Opaque,
            records.as_ptr() => *const u8,
            records.len() => usize,
            stored.as_ptr() => *const u8,
            stored.len() => usize,
            6 => u64,
            rest.len() as u64 => u64,
            rest.as_ptr() => *const u8,
            16 => usize,
            true => bool,
            false => bool,
        ));
    }

    let own = path(library, name);
    let mut files = call!(library, "new_files" () -> Opaque);
    let file = "Lib.antt";
    call!(library, "add_file" (
        &mut files => *mut Opaque,
        file.as_ptr() => *const u8,
        file.len() => usize,
        text.as_ptr() => *const u8,
        text.len() => usize,
        FILE => u32,
    ));
    call!(library, "add_files" (
        &mut project => *mut Opaque,
        &own => *const Opaque,
        files => Opaque,
    ));
    call!(library, "export" (&mut project => *mut Opaque, &own => *const Opaque));
    call!(library, "Path::drop" (&own => *const Opaque));

    let cache = format!("{folder}/cache-{name}");
    let report = call!(library, "check" (
        project => Opaque,
        cache.as_ptr() => *const u8,
        cache.len() => usize,
        2 => usize,
    ) -> Opaque);

    let mut errors = Vec::new();
    for index in 0..call!(library, "error_count" (&report => *const Opaque) -> usize) {
        let error = call!(library, "error_at" (
            &report => *const Opaque,
            index => usize,
        ) -> Opaque);
        let at = call!(library, "location_id" (&error => *const Opaque) -> u32);
        let message = call!(library, "message" (&error => *const Opaque) -> Slice).text();
        errors.push((at, message.to_string()));
        call!(library, "Error::drop" (&error => *const Opaque));
    }
    let is_accepted = call!(library, "is_accepted" (&report => *const Opaque) -> bool);
    assert_eq!(is_accepted, errors.is_empty());
    let interface = call!(library, "interface" (&report => *const Opaque) -> Slice).get().to_vec();
    call!(library, "Report::drop" (&report => *const Opaque));
    Outcome { interface, errors }
}

fn main() {
    let arguments = Vec::from_iter(std::env::args().skip(1));
    let [dll, symbols, folder, mode @ ..] = &arguments[..] else {
        panic!("host DLL SYMBOLS FOLDER [panic]");
    };
    let lines = std::fs::read_to_string(symbols).unwrap();
    let pairs = lines.lines().map(|it| it.split_once(' ').unwrap());
    let symbols = HashMap::from_iter(pairs.map(|it| (it.0.to_string(), it.1.to_string())));

    let dll = std::path::Path::new(dll).as_os_str();
    let wide = Vec::from_iter(dll.encode_wide().chain([0]));
    // SAFETY: a wide string that ends in a zero. It is never unloaded, since antt keeps threads.
    let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
    assert!(!handle.is_null(), "{}", std::io::Error::last_os_error());
    let library = Library { handle, symbols };
    for name in library.symbols.keys() {
        library.find(name);
    }

    let text = "pub mod One\npub mod Two\n";
    let names = call!(library, "public_modules" (
        text.as_ptr() => *const u8,
        text.len() => usize,
    ) -> Opaque);
    assert_eq!(call!(library, "name_count" (&names => *const Opaque) -> usize), 2);
    let name = |index: usize| {
        call!(library, "name_at" (&names => *const Opaque, index => usize) -> Slice).text()
    };
    assert_eq!((name(0), name(1)), ("One", "Two"));
    if mode.first().is_some_and(|it| it == "panic") {
        name(2);
        println!("a panic came back");
        return;
    }
    call!(library, "Names::drop" (&names => *const Opaque));

    let low = check(&library, "Low", "pub it : Unit {0}\nit = tt\n", None, folder);
    assert!(low.errors.is_empty() && !low.interface.is_empty(), "{:?}", low.errors);
    let text = "from Low use it\npub again : Unit {0}\nagain = it\n";
    let high = check(&library, "High", text, Some(&low.interface), folder);
    assert!(high.errors.is_empty(), "{:?}", high.errors);
    let bad = check(&library, "Bad", "pub it : Unit {0}\nit = Type 0\n", None, folder);
    assert!(!bad.errors.is_empty(), "a wrong definition was accepted");
    assert_eq!(bad.errors[0].0, FILE, "{:?}", bad.errors);
    assert!(!bad.errors[0].1.is_empty());

    let mut damaged = low.interface.clone();
    *damaged.last_mut().unwrap() ^= 1;
    let refused = check(&library, "Over", text, Some(&damaged), folder);
    assert!(!refused.errors.is_empty(), "a damaged interface was accepted");
    assert_eq!(refused.errors[0].1, "an interface is damaged");
    println!("host: {} shims found, 2 checks accepted, 2 refused", library.symbols.len());
}
