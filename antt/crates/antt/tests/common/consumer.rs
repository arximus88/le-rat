// Copyright 2026 Anthropic PBC
// SPDX-License-Identifier: Apache-2.0

//! For a test over a consumer's project. A consumer's project lives outside
//! antt's folder, and its project file names antt's libraries as `../antt/…` or `../../../../antt/…`. So its texts are copied into a scratch
//! folder with a link `antt` to this tree at both places, and this build's `antt check` runs there. Nothing outside that folder is written.
#![allow(dead_code)] // (each test crate uses some of these)

use super::{num_before, unique};
use std::path::{Path, PathBuf};
use std::process::Command;

/// antt's own folder: the tree that this build was made from.
fn antt_folder() -> PathBuf {
    std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .expect("antt's own folder")
}

/// The folder that `variable` names. A variable that is set to nothing counts as unset. A relative path is read from the folder in
/// which the test runs, `crates/antt`, and is returned whole, so that a message shows where it led.
fn named_by(variable: &str) -> Option<PathBuf> {
    let named = std::env::var_os(variable).filter(|v| !v.is_empty())?;
    Some(std::path::absolute(&named).unwrap_or_else(|e| panic!("{variable}: {e}")))
}

/// A consumer's project, and what its gate asks of it.
pub struct Consumer<'a> {
    /// What the messages call the texts, as in "antt does not admit all of …".
    pub what: &'a str,
    /// The variable that names the folder of the project's `antt-project.json`.
    pub variable: &'a str,
    /// Where that folder usually is, for the message that asks for the variable.
    pub usually: &'a str,
    /// The project's own files must hold at least this many admitted declarations; antt's libraries do not count. Without it the
    /// gate would pass where the variable names some other, smaller project.
    pub fewest_of_its_own: usize,
    /// What the message ends with where antt refuses something: what its reader is to do.
    pub advice: &'a str,
}

/// Copies the project file and every `.antt` file under `from` to the same place under `to`. Links are not followed.
fn copy_texts(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap_or_else(|e| panic!("{}: {e}", to.display()));
    for entry in std::fs::read_dir(from).unwrap_or_else(|e| panic!("{}: {e}", from.display())) {
        let entry = entry.unwrap_or_else(|e| panic!("{}: {e}", from.display()));
        let (path, name) = (entry.path(), entry.file_name());
        let kind = entry
            .file_type()
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        if kind.is_dir() {
            copy_texts(&path, &to.join(&name));
        } else if kind.is_file()
            && (name == "antt-project.json" || path.extension().is_some_and(|e| e == "antt"))
        {
            std::fs::copy(&path, to.join(&name))
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        }
    }
}

impl Consumer<'_> {
    /// Checks the texts as one project, from an empty cache, over this tree's libraries. Panics unless the variable leads to a project,
    /// antt admits every declaration, and the project's own files hold as many as are expected.
    pub fn every_declaration_is_admitted(&self) {
        let Consumer {
            what,
            variable,
            usually,
            fewest_of_its_own,
            advice,
        } = self;
        let what_to_set = format!(
            "Set {variable} to the whole path of the folder that holds the antt-project.json of {what}, usually {usually}."
        );
        let folder =
            named_by(variable).unwrap_or_else(|| panic!("{variable} is not set. {what_to_set}"));
        assert!(
            folder.join("antt-project.json").is_file(),
            "There is no antt-project.json in {}. {what_to_set}",
            folder.display()
        );
        let antt = antt_folder();
        let scratch = option_env!("CARGO_TARGET_TMPDIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join(format!("antt-test-consumer-{}", unique()));
        let texts = scratch.join("a/b/c/texts");
        copy_texts(&folder, &texts);
        for link in ["antt", "a/b/c/antt"] {
            #[cfg(unix)]
            std::os::unix::fs::symlink(&antt, scratch.join(link)).expect("a link to this tree");
            // (needs the right to make links)
            #[cfg(windows)]
            std::os::windows::fs::symlink_dir(&antt, scratch.join(link))
                .expect("a link to this tree");
        }
        let out = Command::new(super::antt_program())
            .env("ANTT_CACHE_DIR", scratch.join("cache"))
            .env_remove("ANTT_CACHE_DEBUG")
            .args(["check", "."])
            .current_dir(&texts)
            .output()
            .expect("antt runs");
        let _ = std::fs::remove_dir_all(&scratch);

        let (stdout, stderr) = (
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        // What a failure shows: antt's refusals (stdout, without its notes and warnings) and whatever it says on stderr besides its
        // line for each file that is admitted whole; the first 60 lines of that.
        let mut aside = false;
        let said: Vec<&str> = stdout
            .lines()
            .filter(|l| {
                // (a long note or warning goes on in lines that are two spaces in)
                aside = l.contains(": note: ")
                    || l.contains(": warning: ")
                    || (aside && l.starts_with("  "));
                !aside
            })
            .chain(
                stderr
                    .lines()
                    .filter(|l| !l.contains(" 0 rejected, 0 with holes")),
            )
            .take(60)
            .collect();
        let not_admitted = stderr
            .lines()
            .rev()
            .find(|l| l.contains(" checked together: "))
            .and_then(|l| num_before(l, " not,"));
        let counted = not_admitted.map_or_else(
            || "printed no line that sums up the project".to_string(),
            |n| format!("counts {n} declaration(s) as not admitted"),
        );
        assert!(
            out.status.code() == Some(0) && not_admitted == Some(0),
            "antt does not admit all of {what}: it ended with {} and {counted}. What it said, 60 lines at most:\n{}\n\
             To see it by hand: copy {} to a new folder, put a link `antt` to {} where its project file looks for antt, and run `{} check --no-cache .` in \
             the copy.\n\
             {advice}",
            out.status,
            said.join("\n"),
            folder.display(),
            antt.display(),
            super::antt_program()
        );
        // antt prints a line for each file. One of the project's own is named from the folder that antt ran in (`./Lib/…antt: `), one
        // of antt's libraries through the link (`./../antt/…`). The lines that sum up a library begin `./antt-project.json: `.
        let own: usize = stderr
            .lines()
            .filter(|l| l.starts_with("./") && !l.starts_with("./../") && l.contains(".antt: "))
            .filter_map(|l| num_before(l, " declaration(s) admitted"))
            .sum();
        assert!(
            own >= *fewest_of_its_own,
            "All is admitted, but the files under {} hold only {own} declaration(s), and at least {fewest_of_its_own} are expected. \
             Either {variable} names another project, or {what} has shrunk and the number in this test is out of date, \
             or antt's line for each file has changed its form and this test no longer finds those lines.",
            folder.display()
        );
    }
}
