// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! A checked file in part (docs/packaging.md §4.3a) under the command itself: a project with one failing proof, checked run after run over one cache directory. The
//! planted cases are in antt-elab's own `tests/standing/in_part.rs`. Here: that what the command PRINTS and COUNTS of a module which it takes from such a file is what it prints and counts where it
//! elaborates the module; that `antt report` tells such a file apart; that threads change nothing; and that the check of one file, and a print, go over such files as over no cache.

mod common;

use serde_json::Value;
use std::process::Command;

/// A project of one library `l` in a folder of its own, with cache directories in it, removed on drop.
struct Project(std::path::PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What a run of the command gave: the exit status, stdout, and stderr without the seconds.
type Said = (Option<i32>, String, String);

impl Project {
    fn new(tag: &str, files: &[(&str, &str)]) -> Project {
        let dir = option_env!("CARGO_TARGET_TMPDIR")
            .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
            .join(format!("antt-in-part-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).expect("a directory");
        let project = r#"{"name": "l"}"#;
        std::fs::write(dir.join("antt-project.json"), project).expect("a file");
        let p = Project(dir);
        let mods: String = (files.iter())
            .map(|(name, _)| format!("pub mod {name}\n"))
            .collect();
        p.write("Lib", &mods);
        for (name, text) in files {
            p.write(name, text);
        }
        p
    }

    fn write(&self, module: &str, text: &str) {
        std::fs::write(self.0.join(format!("src/{module}.antt")), text).expect("a file");
    }

    /// `antt ARGS` in the project's folder, over its cache directory `cache`; with none, `--no-cache`.
    fn antt(&self, cache: Option<&str>, args: &[&str]) -> Said {
        let mut c = Command::new(common::antt_program());
        c.args(args)
            .current_dir(&self.0)
            .env_remove("ANTT_CACHE_DEBUG");
        match cache {
            Some(dir) => c.env("ANTT_CACHE_DIR", self.0.join(dir)),
            None => c.arg("--no-cache"),
        };
        let out = c.output().expect("antt runs");
        let text = |bytes: &[u8]| common::said(bytes);
        let timeless = (text(&out.stderr).lines())
            .map(|l| l.rsplit_once(", in ").map_or(l, |(before, _)| before))
            .collect::<Vec<_>>()
            .join("\n");
        (out.status.code(), text(&out.stdout), timeless)
    }

    /// The document of `antt report . -j 1`.
    fn report(&self, cache: Option<&str>) -> Value {
        let (_, stdout, stderr) = self.antt(cache, &["report", ".", "-j", "1"]);
        serde_json::from_str(&stdout)
            .unwrap_or_else(|e| panic!("no JSON ({e}):\n{stdout}\n{stderr}"))
    }
}

const FAILS: &str = "abbrev pub good : Type 1\ngood = Type 0\n\nabbrev pub bad : Type 0\nbad = Type 0\n\nabbrev pub worse : Type 1\nworse = bad\n";
const MENDED: &str = "abbrev pub good : Type 1\ngood = Type 0\n\nabbrev pub bad : Type 1\nbad = Type 0\n\nabbrev pub worse : Type 1\nworse = bad\n";

/// One module with a failing proof; modules that use what is admitted of it, that wait for the proof, that wait for one that waits, and that stand whole above one that waits; and one by itself.
const LOOP: [(&str, &str); 7] = [
    ("A", FAILS),
    (
        "Q",
        "from l.A use good\n\nabbrev pub q : Type 1\nq = good\n",
    ),
    (
        "S",
        "from l.A use good, bad\n\nabbrev pub fine : Type 1\nfine = good\n\nabbrev pub waits : Type 1\nwaits = bad\n",
    ),
    (
        "S1",
        "from l.A use good, bad\n\nabbrev pub x : Type 1\nx = good\n\nabbrev pub y : Type 1\ny = bad\n\nabbrev pub z : Type 1\nz = y\n",
    ),
    (
        "K",
        "from l.S use fine\n\nabbrev pub k : Type 1\nk = fine\n",
    ),
    (
        "K2",
        "from l.S use waits\n\nabbrev pub further : Type 1\nfurther = waits\n",
    ),
    ("D", "pub data U : Type 0 where\n  u : U\n"),
];

/// What the library's summary line counts: its modules, the declarations admitted and not, the modules with errors, and of these those that only wait for other modules.
fn counts(stderr: &str) -> (usize, usize, usize, usize, usize) {
    let sums = common::lib_summary(stderr, "l");
    (
        sums.modules,
        sums.admitted,
        sums.rejected,
        common::summary_num(stderr, " with errors"),
        common::summary_num(stderr, " with no error of their own"),
    )
}

const CHECK: [&str; 4] = ["check", ".", "-j", "1"];

/// What `antt check DIR` prints of the declarations that were not admitted, its exit status and the sums of its last line are the same in every run: over no cache; from nothing; with nothing
/// edited, where only the failing module is made again and what waits for it stands as judged; without the record, where those modules are visited and left unopened; with a comment in
/// the modules above one that waits, which are then made from their texts, so that it is loaded; after a comment
/// in the failing module. (Until a module could be taken from a file in part, "taken from its file" meant "nothing to count but what was admitted".) The mend is taken up at once.
#[test]
fn the_command_prints_and_counts_the_same_in_every_run() {
    let p = Project::new("loop", &LOOP);
    let fresh = p.antt(None, &CHECK);
    assert_eq!(fresh.0, Some(1), "{}", fresh.2);
    assert_eq!(counts(&fresh.2), (8, 6, 6, 4, 3), "PREMISE: {}", fresh.2);
    let as_fresh = |what: &str| {
        let said = p.antt(Some("cache"), &CHECK);
        assert_eq!((said.0, &said.1), (fresh.0, &fresh.1), "{what}: {}", said.2);
        assert_eq!(counts(&said.2), counts(&fresh.2), "{what}: {}", said.2);
        said.2
    };
    as_fresh("from nothing");
    let second = as_fresh("the second run");
    assert_eq!(as_fresh("the third run"), second);
    // a module that waits says in its own line what was admitted of it and what was not
    let own_line = |stderr: &str, file: &str| -> String {
        let mut lines = stderr.lines().filter(|l| l.contains(file));
        lines
            .next_back()
            .unwrap_or_else(|| panic!("no line of {file} in:\n{stderr}"))
            .to_string()
    };
    let line = own_line(&second, "src/S1.antt");
    assert!(
        line.contains("1 declaration(s) admitted, 2 rejected")
            && line.contains("unchanged since it was last checked"),
        "{line}"
    );
    std::fs::remove_file(p.0.join("cache/judged")).expect("a record lay there");
    as_fresh("without the record");
    for (name, text) in LOOP.iter().filter(|(name, _)| ["K", "K2"].contains(name)) {
        p.write(name, &format!("{text}-- a comment\n"));
    }
    let opened = as_fresh("what stands above a module that waits is made again");
    assert!(
        own_line(&opened, "src/S.antt").contains("loaded from the cache"),
        "PREMISE: it is loaded: {opened}"
    );
    p.write("A", &format!("{FAILS}-- a comment\n"));
    as_fresh("a comment in the failing module");
    p.write("A", MENDED);
    let mended = p.antt(Some("cache"), &CHECK);
    assert_eq!(mended.0, Some(0), "{}{}", mended.1, mended.2);
    assert_eq!(counts(&mended.2), (8, 12, 0, 0, 0), "{}", mended.2);
}

/// `antt report DIR`: of every module the same verdict, the same counts and the same rows for what was not admitted, over no cache and over files in part, on each road. And it tells such a file
/// apart: where it is written, and of every module whether its own file rests on one.
#[test]
fn the_report_has_the_same_rows_and_tells_a_file_in_part_apart() {
    let p = Project::new("report", &LOOP);
    let fresh = p.report(None);
    let module = |doc: &Value, name: &str| -> Value {
        (doc["modules"].as_array().expect("modules").iter())
            .find(|m| m["name"] == name)
            .unwrap_or_else(|| panic!("{name} is not reported"))
            .clone()
    };
    // (a module's "declaration_reports" are of its declarations that are not simply admitted)
    let amiss =
        |m: &Value| -> Vec<Value> { m["declaration_reports"].as_array().expect("a list").clone() };
    let names = ["l.A", "l.Q", "l.S", "l.S1", "l.K", "l.K2", "l.D"];
    let mut found = Vec::new();
    for run in 1..=3 {
        let doc = p.report(Some("cache"));
        assert_eq!(
            (&doc["verdict"], &doc["exit_status"]),
            (&fresh["verdict"], &fresh["exit_status"]),
            "run {run}"
        );
        for sum in [
            "admitted",
            "not_admitted",
            "modules_with_errors",
            "modules_only_waiting",
        ] {
            let of = |doc: &Value| doc["libraries"][0]["sums"][sum].clone();
            assert!(of(&fresh).is_u64(), "PREMISE: {sum}");
            assert_eq!(of(&doc), of(&fresh), "{sum}, run {run}");
        }
        for name in names {
            let (now, first) = (module(&doc, name), module(&fresh, name));
            assert_eq!(now["verdict"], first["verdict"], "{name}, run {run}");
            assert_eq!(now["counts"], first["counts"], "{name}, run {run}");
            assert_eq!(amiss(&now), amiss(&first), "{name}, run {run}");
            assert!(
                name != "l.S1" || amiss(&now).len() == 2,
                "PREMISE: there are rows to hold"
            );
            // (what a run comes to where the very bytes lie already is not written again)
            assert_eq!(
                now["checked_file"]["file_written"],
                run == 1,
                "{name}, run {run}"
            );
            let rests = !["l.A", "l.D"].contains(&name);
            let in_part = ["l.A", "l.S", "l.S1", "l.K2"].contains(&name);
            assert_eq!(now["checked_file"]["in_part"], in_part, "{name}, run {run}");
            assert_eq!(
                now["checked_file"]["over_a_file_in_part"], rests,
                "{name}, run {run}"
            );
        }
        let of = |key: &str| -> Vec<String> {
            (names.iter())
                .map(|name| {
                    module(&doc, name)["checked_file"][key]
                        .as_str()
                        .expect("a word")
                        .to_string()
                })
                .collect()
        };
        found.push((of("found"), of("wrote")));
    }
    let (whole, part) = ("a-checked-file", "a-checked-file-in-part");
    assert_eq!(found[0].1, [part, whole, part, part, whole, part, whole]);
    for later in &found[1..] {
        assert_eq!(later.0, ["stands-as-judged"; 7]);
        assert_eq!(later.1, ["nothing"; 7]);
    }
}

/// THREADS change nothing: `-j 4` prints what `-j 1` prints, on both streams, from nothing and over the files that either has left. The directories are
/// held to one another too.
#[test]
fn with_threads_the_command_says_the_same() {
    let mut files: Vec<(String, String)> = LOOP
        .iter()
        .map(|(name, text)| (name.to_string(), text.to_string()))
        .collect();
    for k in 0..12 {
        files.push((format!("W{k}"), format!("from l.A use good, bad\n\nabbrev pub fine{k} : Type 1\nfine{k} = good\n\nabbrev pub waits{k} : Type 1\nwaits{k} = bad\n")));
        files.push((
            format!("V{k}"),
            format!("from l.W{k} use fine{k}\n\nabbrev pub v{k} : Type 1\nv{k} = fine{k}\n"),
        ));
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(name, text)| (&name[..], &text[..]))
        .collect();
    let p = Project::new("copies", &files);
    let with = |cache: &str, jobs: &str| p.antt(Some(cache), &["check", ".", "-j", jobs]);
    let left = |cache: &str| -> Vec<(String, Vec<u8>)> {
        let mut all: Vec<_> = (std::fs::read_dir(p.0.join(cache))
            .expect("a directory")
            .flatten())
        .filter(|e| e.path().is_file())
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read(e.path()).expect("read"),
            )
        })
        .collect();
        all.sort();
        all
    };
    for run in 1..=3 {
        let (one, four) = (with("one", "1"), with("four", "4"));
        assert_eq!(one.0, Some(1), "run {run}");
        assert_eq!(four, one, "run {run}");
        let (one, four) = (left("one"), left("four"));
        let differ: Vec<&String> = (one.iter().zip(&four))
            .filter(|(a, b)| a != b)
            .map(|(a, _)| &a.0)
            .collect();
        assert!(
            one.len() == four.len() && differ.is_empty(),
            "run {run}: {differ:?}"
        );
    }
    // (the failing module's file in part is there)
    let bytes = std::fs::read(p.0.join("four/l.A.oantt")).expect("a file");
    let head = antt_elab::artifact::Header::parse(&bytes).expect("a head");
    assert_eq!(head.refused, ["bad"]);
    // and each over what the other has left
    assert_eq!(with("one", "4"), with("four", "1"));
    // an edit to every module that waits, so that there is work above the refusal
    for (name, text) in files.iter().filter(|(name, _)| name.starts_with('W')) {
        p.write(name, &format!("{text}-- a comment\n"));
    }
    let (one, four) = (with("one", "1"), with("four", "4"));
    assert_eq!(four, one);
}

/// The check of ONE FILE, and a print, over a directory that a check of the whole project has filled: they say what they say over no cache. `K2` waits for a name that was itself skipped; `K` is admitted
/// whole over a module that is not; `S` has a skip of its own.
#[test]
fn the_check_of_one_file_and_a_print_go_over_files_in_part_as_over_no_cache() {
    let p = Project::new("one-file", &LOOP);
    p.antt(Some("cache"), &CHECK);
    p.antt(Some("cache"), &CHECK);
    // (what is said of the cache itself is a note of its own, or stands behind the first semicolon of a line of stderr)
    let of_the_text = |said: Said| -> Said {
        let lines: Vec<&str> = (said.2.lines())
            .filter(|l| !l.contains("admitted on trust, from the cache"))
            .map(|l| l.split_once("; ").map_or(l, |(before, _)| before))
            .collect();
        (said.0, said.1, lines.join("\n"))
    };
    for file in [
        "src/K2.antt",
        "src/K.antt",
        "src/S.antt",
        "src/A.antt",
        "src/Q.antt",
    ] {
        for command in ["check", "print"] {
            let args = [command, file, "-j", "1"];
            let (cached, fresh) = (p.antt(Some("cache"), &args), p.antt(None, &args));
            assert_eq!(of_the_text(cached), of_the_text(fresh), "{command} {file}");
        }
    }
}

/// `antt print --json` of files in part: the two lines are given under the keys `skipped_declarations` and `refused_declarations` (docs/tooling.md, "A checked file as JSON"; the key `refused` is that of a file which could not be read). Of a skipped declaration: its name, kind and place, what
/// it waits for, and its report as the file has it. A whole file has two empty lists.
#[test]
fn a_file_in_part_as_json_lists_what_was_skipped_and_what_was_refused() {
    let p = Project::new("json", &LOOP);
    p.antt(Some("cache"), &CHECK);
    let of = |module: &str| -> Value {
        let file = format!("cache/l.{module}.oantt");
        let (code, stdout, stderr) = p.antt(Some("cache"), &["print", "--json", &file]);
        assert_eq!((code, stderr.as_str()), (Some(0), ""), "{module}: {stdout}");
        serde_json::from_str(stdout.trim()).unwrap_or_else(|e| panic!("no JSON ({e}): {stdout}"))
    };
    let listed = |doc: &Value| -> Vec<(String, Vec<String>)> {
        (doc["skipped_declarations"]
            .as_array()
            .expect("a list")
            .iter())
        .map(|row| {
            assert!(
                row["report"].is_object() && row["span"]["bytes"].is_array(),
                "{row}"
            );
            assert_eq!(row["kind"], "definition", "{row}");
            let waits_for = row["depends_on_unadmitted"].as_array().expect("a list");
            let word = |v: &Value| v.as_str().expect("a name").to_string();
            (word(&row["name"]), waits_for.iter().map(word).collect())
        })
        .collect()
    };
    let row = |name: &str, waits_for: &str| (name.to_string(), vec![waits_for.to_string()]);
    let a = of("A");
    assert_eq!(
        (&a["kind"], &a["refused_declarations"]),
        (&serde_json::json!("module"), &serde_json::json!(["bad"]))
    );
    assert_eq!(listed(&a), [row("worse", "bad")]);
    let s1 = of("S1");
    assert_eq!(s1["refused_declarations"], serde_json::json!([]));
    assert_eq!(listed(&s1), [row("y", "bad"), row("z", "y")]);
    assert_eq!(s1["declarations"], 1);
    let k = of("K");
    assert_eq!(
        (&k["refused_declarations"], &k["skipped_declarations"]),
        (&serde_json::json!([]), &serde_json::json!([]))
    );
}

/// What the command says of a skip's cause goes by the declaration that was not admitted, not by whichever declaration has its name. `C` declares a `bad` of its own, which is admitted, and its `y` rests
/// on `l.A.bad`, which is refused. A run that takes `C` from its file has no row of the admitted one, and a run that elaborates it has: both print the same.
#[test]
fn a_skips_cause_is_not_taken_for_a_declaration_of_the_same_name() {
    let clash = "abbrev pub bad : Type 1\nbad = Type 0\n\nabbrev pub y : Type 1\ny = l.A.bad\n";
    let p = Project::new("clash", &[("A", FAILS), ("C", clash)]);
    let fresh = p.antt(None, &CHECK);
    assert!(
        fresh.1.contains(
            "1 declaration that depends on `bad`, which was not admitted, was not checked: y"
        ),
        "{}",
        fresh.1
    );
    for run in 1..=3 {
        let said = p.antt(Some("cache"), &CHECK);
        assert_eq!(
            (said.0, &said.1),
            (fresh.0, &fresh.1),
            "run {run}: {}",
            said.2
        );
    }
}

/// A kept refusal at the step limit is told with its verdict's line. What waits on it has its class, also where an axiom that was not accepted gave the class in the run before.
#[test]
fn a_kept_refusal_at_the_step_limit_has_its_class() {
    let many = format!("{}s z{}", "dbl (".repeat(20), ")".repeat(20));
    let a = format!(
        "pub data N : Type 0 where\n  z : N\n  s : N → N\n\nabbrev dbl : N → N\ndbl z = z\ndbl (s n) = s (s (dbl n))\n\n\
         abbrev spin : N → N\nspin z = z\nspin (s n) = spin n\n\naxiom pub ax : N\n\npub dear : Id N (spin ({many})) z\ndear = refl\n"
    );
    let w = "from l.A use dear\n\nabbrev same : {A : Type 0} → A → Type 1\nsame _ = Type 0\n\npub w : Type 1\nw = same dear\n";
    let p = Project::new("step-limit", &[("A", &a), ("W", w)]);
    let run = |verb, more: &[&str]| {
        let args = [&[verb, ".", "--step-limit", "100000"][..], more].concat();
        p.antt(Some("cache"), &args)
    };
    for _ in 0..2 {
        let said = run("check", &[]).2;
        assert!(said.contains("A.antt: verdict step-limit"), "{said}");
    }
    let report = run("report", &["--allow-axioms", "l.A.ax"]).1;
    let report: Value = serde_json::from_str(&report).expect("JSON");
    let text = report.to_string();
    assert!(text.contains("an earlier check met this limit"), "{text}");
    assert!(!text.contains("rejected:user"), "{text}");
}

/// Under `--allow-holes` one check tells the errors of a chain of proofs, from nothing, on threads and over the cache.
#[test]
fn one_check_tells_the_errors_of_a_chain() {
    let files = [
        ("A", "pub a : Type 0 → Type 0\na t = Type 0\n"),
        (
            "B",
            "from l.A use a\n\npub b : Type 0 → Type 0\nb t = a a\n",
        ),
        (
            "C",
            "from l.B use b\n\npub c : Type 0 → Type 0\nc t = b b\n",
        ),
    ];
    let p = Project::new("chain", &files);
    let skipped = |cache, args: &[&str]| {
        let (code, out, err) = p.antt(cache, &[&["check", "."], args].concat());
        assert_eq!(code, Some(1), "{out}{err}");
        format!("{out}{err}").matches("DependsOnUnadmitted").count()
    };
    assert_eq!(skipped(None, &[]), 2);
    for (cache, jobs) in [(None, "4"), (Some("c"), "4"), (Some("c"), "1")] {
        assert_eq!(skipped(cache, &["--allow-holes", "-j", jobs]), 0);
    }
    assert_eq!(skipped(Some("c"), &[]), 2);
}
