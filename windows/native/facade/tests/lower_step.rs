//! On Windows too, a check notices that a folder below it was replaced meanwhile, even by the same bytes.

use std::path::{Path as File, PathBuf};

use antt_facade::{Files, Path, Project, Report};

fn room(name: &str) -> PathBuf {
    let room = std::env::temp_dir().join(format!("lower-{}-{name}", std::process::id()));
    std::fs::create_dir_all(room.join("low")).unwrap();
    std::fs::write(room.join("low/Lib.antt"), "pub low : Type 1\nlow = Type 0\n").unwrap();
    room
}

fn project(room: &File) -> Project {
    let mut project = Project::default();
    project.add_folder("Low", room.join("low").to_str().unwrap());
    project
}

/// Checks all of `Low` into `whole`, as a lower step does.
fn check_low(room: &File) {
    let mut whole = project(room);
    whole.check_whole("Low");
    let report = antt_facade::check(whole, room.join("whole").to_str().unwrap(), 2);
    assert!(report.is_accepted());
    assert!(room.join("whole/carried").is_dir(), "the lower step left no folder of parts");
}

fn check_over_low(room: &File) -> Report {
    let mut over = project(room);
    over.add_cache(room.join("whole").to_str().unwrap());
    let (mut path, mut files) = (Path::default(), Files::default());
    path.push("User");
    files.add("Lib.antt", "from Low use low\npub again : Type 1\nagain = low\n", 0);
    over.add_files(&path, files);
    over.export(&path);
    antt_facade::check(over, room.join("over").to_str().unwrap(), 2)
}

fn copy(from: &File, to: &File) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let to = to.join(entry.file_name());
        match entry.file_type().unwrap().is_dir() {
            true => copy(&entry.path(), &to),
            false => _ = std::fs::copy(entry.path(), to).unwrap(),
        }
    }
}

/// The check waits at the text of `Low` while `meanwhile` runs.
fn check_while(room: &File, meanwhile: impl FnOnce() + Send + 'static) -> Report {
    let held = oplock::hold_as_it_is(&room.join("low/Lib.antt")).unwrap();
    let other = std::thread::spawn(move || {
        let _open = held.wait_for_another().unwrap();
        meanwhile();
    });
    let report = check_over_low(room);
    other.join().unwrap();
    report
}

#[test]
fn a_folder_that_stayed_is_taken() {
    let room = room("stayed");
    check_low(&room);
    let report = check_while(&room, || {});
    assert!(report.is_accepted(), "{:?}", (report.error_count() > 0).then(|| report.error(0)));
}

#[test]
fn a_folder_that_was_replaced_by_the_same_bytes_is_refused() {
    let room = room("replaced");
    check_low(&room);
    let whole = room.join("whole");
    copy(&whole.join("carried"), &whole.join("later"));
    let report = check_while(&room, move || {
        std::fs::rename(whole.join("carried"), whole.join("gone")).unwrap();
        std::fs::rename(whole.join("later"), whole.join("carried")).unwrap();
    });
    assert!(!report.is_accepted());
    let error = report.error(0);
    assert!(error.message().contains("changed during this check"), "{error:?}");
}
