// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

// Writes what Rust's `std::path` answers on Windows for each line of `cases.txt`, in the format that `main.rt` writes,
// so that `expected.txt` is not the author's idea of the rules but the standard library's answer. It is not part of
// the test: it runs on Windows, in the folder of `cases.txt` (`rustc table.rs && table.exe > expected.txt`, Rust 1.94.1
// or later).
use std::cmp::Ordering;
use std::ffi::OsStr;
use std::path::{absolute, Component, Path, PathBuf, Prefix};

fn text(s: &OsStr) -> String {
    s.to_string_lossy().into_owned()
}

fn component(c: Component) -> String {
    match c {
        Component::Prefix(p) => match p.kind() {
            Prefix::Disk(l) => format!("disk:{}", l as char),
            Prefix::VerbatimDisk(l) => format!("vdisk:{}", l as char),
            Prefix::UNC(s, h) => format!("unc:{}|{}", text(s), text(h)),
            Prefix::VerbatimUNC(s, h) => format!("vunc:{}|{}", text(s), text(h)),
            Prefix::Verbatim(n) => format!("verb:{}", text(n)),
            Prefix::DeviceNS(n) => format!("dev:{}", text(n)),
        },
        Component::RootDir => "\\".to_string(),
        Component::CurDir => ".".to_string(),
        Component::ParentDir => "..".to_string(),
        Component::Normal(n) => text(n),
    }
}

/// `cases.txt` writes an empty field as `<empty>`.
fn field_of(s: &str) -> &str {
    if s == "<empty>" { "" } else { s }
}

fn shown(s: String) -> String {
    if s.is_empty() { "<empty>".to_string() } else { s }
}

fn opt(o: Option<String>) -> String {
    o.unwrap_or_else(|| "<none>".to_string())
}

fn path_text(p: &Path) -> String {
    text(p.as_os_str())
}

fn order(o: Ordering) -> &'static str {
    match o {
        Ordering::Less => "less",
        Ordering::Equal => "equal",
        Ordering::Greater => "greater",
    }
}

fn main() {
    let input = std::fs::read_to_string("cases.txt").unwrap();
    // The working directory that the test gives the twin's `absolute` (`working_dir` in `queries.windows.rt`).
    std::fs::create_dir_all("C:\\work\\dir").unwrap();
    std::env::set_current_dir("C:\\work\\dir").unwrap();
    for line in input.split('\n') {
        if line.is_empty() {
            continue;
        }
        let raw: Vec<&str> = line.split('\t').collect();
        let f: Vec<&str> = raw.iter().map(|x| field_of(x)).collect();
        match f[0] {
            "p" => {
                let p = Path::new(f[1]);
                let comps: Vec<String> = p.components().map(component).collect();
                let back: Vec<String> = p.components().rev().map(|c| text(c.as_os_str())).collect();
                let anc: Vec<String> = p.ancestors().map(path_text).collect();
                let mut b = PathBuf::from(f[1]);
                let mut pops: Vec<String> = Vec::new();
                while b.pop() {
                    pops.push(path_text(&b));
                }
                println!(
                    "p\t{}\tcomps={}\tback={}\troot={}\tabs={}\tparent={}\tname={}\tstem={}\text={}\tanc={}\tpops={}",
                    raw[1],
                    comps.join(","),
                    back.join(","),
                    p.has_root(),
                    p.is_absolute(),
                    opt(p.parent().map(path_text)),
                    opt(p.file_name().map(text)),
                    opt(p.file_stem().map(text)),
                    opt(p.extension().map(text)),
                    anc.join("|"),
                    pops.join("|")
                );
            }
            "j" => println!("j\t{}\t{}\t{}", raw[1], raw[2], shown(path_text(&Path::new(f[1]).join(f[2])))),
            "r" => {
                let (a, b) = (Path::new(f[1]), Path::new(f[2]));
                println!(
                    "r\t{}\t{}\teq={}\tcmp={}\tstarts={}\tends={}\tstrip={}",
                    raw[1],
                    raw[2],
                    a == b,
                    order(a.cmp(b)),
                    a.starts_with(b),
                    a.ends_with(b),
                    match a.strip_prefix(b) {
                        Ok(r) => path_text(r),
                        Err(_) => "<err>".to_string(),
                    }
                );
            }
            "e" => {
                let p = Path::new(f[1]);
                let mut set = PathBuf::from(f[1]);
                let set_ok = set.set_extension(f[2]);
                let mut add = PathBuf::from(f[1]);
                let add_ok = add.add_extension(f[2]);
                println!(
                    "e\t{}\t{}\tname={}\twith_ext={}\tset_ext={}\tadd_ext={}\t{}",
                    raw[1],
                    raw[2],
                    path_text(&p.with_file_name(f[2])),
                    path_text(&set),
                    set_ok,
                    path_text(&add),
                    add_ok
                );
            }
            "a" => println!(
                "a\t{}\t{}",
                raw[1],
                match absolute(f[1]) {
                    Ok(r) => path_text(&r),
                    Err(e) => format!("<err {}>", e.kind()),
                }
            ),
            _ => panic!("bad line {}", line),
        }
    }
}
