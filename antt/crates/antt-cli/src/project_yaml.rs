// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

//! The project notes a repository written in Rattle or AnTT keeps at its root: what is
//! open (TODO), what went wrong and the check that stops it coming back (MISTAKES),
//! the development checklist (REDTEST-CHECKLIST) and the rest. `antt check` of a
//! project writes each one that is missing at the root of the project's Git
//! repository, never over a file that is there, and says so on stderr. Setting
//! ANTT_NO_PROJECT_YAML to anything turns it off.
//!
//! The text of each file is docs/templates/project-yaml in the Open Rattle repository;
//! a test keeps the two the same.

use std::path::{Path, PathBuf};

/// The environment variable that turns the files off.
pub const OFF: &str = "ANTT_NO_PROJECT_YAML";

/// Each file's name and its text.
pub const FILES: &[(&str, &str)] = &[
    (
        "AUDIT-LOCK.yaml",
        r####"# Release readiness. Set status to ready only when a release audit passed for
# the exact commit being released.
schema: audit-lock
document: AUDIT-LOCK
release_readiness:
  status: not-ready
  reason: No release audit has run yet.
# When ready:
#   status: ready
#   commit: the released commit
#   audited_by: the reviewer and date
"####,
    ),
    (
        "AUDIT.yaml",
        r####"# Audit lanes over every source area, and open findings only. Every tracked
# source path belongs to one lane.
schema: audit
document: AUDIT
purpose: Lanes over every source area with what each lane inspects; open findings only, each bound to TODO, MISTAKES
  and a lane.
lanes: []
# Lane shape:
# - id: app
#   paths: [src]
#   inspect:
#   - what a reviewer checks in this area
findings: []
# Finding shape:
# - id: kebab-case-id
#   lane: app
#   summary: the defect, with file references
#   todo: the TODO.yaml id that fixes it
"####,
    ),
    (
        "DOCUMENTATION.yaml",
        r####"# Every root document of this repository, exactly, with what it owns.
# Add each new root document here in the same change that adds it.
schema: documentation
document: DOCUMENTATION
body:
  ownership:
    README.md: What the project is and how to build it.
    TODO.yaml: Open work only.
    MISTAKES.yaml: Lessons, each bound to its check.
    MYTHOS-QUESTIONS.yaml: Open questions batched for one consultation.
    AUDIT.yaml: Lanes over every source area; open findings only.
    AUDIT-LOCK.yaml: Release readiness.
    OPTIMIZE.yaml: /optimize rulings, one status each.
    REDTEST-CHECKLIST.yaml: Every module mapped to its checks, with status.
    FUNCTIONALITY-CHECKLIST.yaml: Every feature, Yes or No; the only ledger of missing features.
"####,
    ),
    (
        "FUNCTIONALITY-CHECKLIST.yaml",
        r####"# Every feature your project has or owes, one row each, next to what the
# reference you compare with has for it (another app, a spec, an older
# version). Append-only: change a row's state in place, never delete a row.
# "No" is the only open state and this file is its only ledger; do not copy a
# No row into TODO.yaml. Flip No to Yes only when the whole feature works and
# a test proves it; partial work stays No with a reason. The owner states need
# the owner's own words in owner_decision. Keep row_count and the counts equal
# to the rows; see .github/scripts/functionality_checklist.py in the Open
# Rattles repository for a checker you can copy.
schema: functionality-checklist-v1
document: FUNCTIONALITY-CHECKLIST
meta:
  implementation_column: openrattle
  reference_column: rust
  allowed_states:
    - "Yes"
    - "No"
    - "Owner don't need it"
    - "Owner added function"
    - "Owner override"
    - "Others"
  sole_open_state: "No"
  areas: []
  row_count: 0
  openrattle_state_counts:
    "Yes": 0
    "No": 0
    "Owner don't need it": 0
    "Owner added function": 0
    "Owner override": 0
    "Others": 0
rows: []
# Row shape (block style, one field per line):
# - id: kebab-case-id
#   area: one of meta.areas
#   feature: "one behavior a user can test"
#   rust: "what the reference has for it"
#   openrattle: "No"          # one of meta.allowed_states
#   issue: 1                   # required for No
#   reason: "what is missing"  # required for Others; say it for partial work
#   origin: fork               # for Yes: fork (built here) or upstream
#   evidence: [src/feature.rs] # for Yes: tracked paths
#   test_file: src/tests.rs    # for a fork Yes: the test that proves it
#   test_name: the_test_name
#   achieved_at: YYYY-MM-DD    # when it became Yes
#   owner_decision: "the owner's words"  # for the owner states
"####,
    ),
    (
        "MISTAKES.yaml",
        r####"# Lessons from real mistakes, each bound to a check that fails if it returns.
# A fix commit names its lesson with a "Mistake: KEY" trailer.
schema: mistakes
document: MISTAKES
# key -> the checks that fail if the mistake returns
# (test:PATH::NAME, gate:PATH, lint:PATH, workflow:PATH)
enforcement: {}
# key -> cause, prevention, guards
lessons: {}
# Example of one filled lesson:
# enforcement:
#   stale-generated-file:
#   - workflow:.github/workflows/ci.yml
# lessons:
#   stale-generated-file:
#     cause: A generated table was edited by hand and drifted from its source
#     prevention: Regenerate it; CI runs the generator in --check mode
#     guards: [tools/gen_table.py --check]
"####,
    ),
    (
        "MYTHOS-QUESTIONS.yaml",
        r####"# Open design questions, batched for one consultation with the strongest
# reviewer model you have (Mythos on Claude). Fold each answer into its owning
# document (OPTIMIZE, TODO, MISTAKES) and delete the row.
schema: mythos-questions
document: MYTHOS-QUESTIONS
rule: Add a question here instead of asking it piecemeal. When the open questions reach batch_size, or one is
  urgent, ask once with the whole list in one self-contained brief.
row_shape:
  id: kebab-case, unique in this file
  question: the question, answerable without this session's context
  context: files, commits and constraints the answer depends on
  urgent: true only when work is blocked on the answer
  blocks: optional; the TODO id waiting on the answer
batch_size: 5
questions: []
"####,
    ),
    (
        "OPTIMIZE.yaml",
        r####"# The one ledger for /optimize rulings (see skills/optimize). Each finding gets
# exactly one final status: implemented, kept or rejected.
schema: optimize
document: OPTIMIZE
about: >-
  /optimize rulings for this project. A finding is implemented only when its
  change is merged with its test passing.
rulings: []
# Ruling shape:
# - id: area-YYYY-MM-DD
#   reviewer: the model that ruled
#   repo_commit_read: the commit the reviewer read
#   findings:
#     - id: OPT-XX-001
#       ruling: change | keep | reject
#       status: implemented | kept | rejected
#       summary: what and why, with file references
#       enforced_by: the test or gate, or "judgment"
#       revisit_when: the change that would reopen it
"####,
    ),
    (
        "REDTEST-CHECKLIST.yaml",
        r####"# Every production module mapped to the checks that test it (see skills/redtest).
# Generate this file with a script committed in your repository, and fail CI
# when the committed file differs from what the script produces.
schema: redtest-checklist-v1
project:
  name: owner/repo
  scope: what this checklist covers
generator:
  path: tools/redtest_checklist.py
  regenerate: "python3 tools/redtest_checklist.py"
  check: "python3 tools/redtest_checklist.py --check"
inventory:
  discovery: git ls-files
  tracked_files: 0
  # every tracked file in exactly one class
  classes: {production: 0, test: 0, vendored: 0, tooling: 0, docs: 0}
  exclusions: {}
test_inventory:
  harnesses: []
  # - harness: "rattle tests"
  #   files: 0
  gaps: []
modules: []
# - id: app-core
#   production_files: 0
#   check_ids: [unit-tests]
checks: []
# - id: unit-tests
#   labels: {en: "what the check proves"}
#   production_refs: [app-core]
#   automatic_entry: "the command CI runs"
#   implementation: {product: implemented, test: implemented}
#   execution: {state: not_run, evidence: null, blocked_reason: null}
#   environment: {minimum: host}
#   negative_control: {required: true, detection: null, note: "a plausible wrong change this check must catch"}
#   freshness: {state: missing}
#   status: Not tested   # Pass | Fail | Not coded | Not tested | Needs device
summary:
  checks: 0
  status: {pass: 0, fail: 0, not_coded: 0, not_tested: 0, needs_device: 0}
  modules: 0
  modules_without_a_check: 0
  unmapped: []
  limits: Mapped is not tested; a module with a check but no current receipt is untested.
"####,
    ),
    (
        "TODO.yaml",
        r####"# Open work only. Delete a row when its done_when command succeeds.
schema: todo
document: TODO
rule: Each row is open work with one done_when probe and live refs.
items: []
# Row shape:
# - id: kebab-case-id
#   task: what to do, readable without this session's context
#   done_when:
#     command: a shell command that exits 0 once the work is done
#   refs: [paths, issue links]
"####,
    ),
];

/// The root of the Git repository that holds `start`: the nearest folder at or above it
/// with a `.git`. `None` outside a repository, where nothing is written.
pub fn repository_root(start: &Path) -> Option<PathBuf> {
    let start = std::fs::canonicalize(start).ok()?;
    let mut at = if start.is_dir() {
        start.as_path()
    } else {
        start.parent()?
    };
    loop {
        if at.join(".git").exists() {
            return Some(at.to_path_buf());
        }
        at = at.parent()?;
    }
}

/// Write each file that `root` lacks, and return the names written. A file that cannot be
/// written is skipped: the notes are a help, never a reason for a check to fail.
pub fn write_missing(root: &Path) -> Vec<&'static str> {
    let mut written = Vec::new();
    for (name, text) in FILES {
        let path = root.join(name);
        if path.exists() {
            continue;
        }
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()));
        if made.is_ok() {
            written.push(*name);
        }
    }
    written
}

/// What `antt check` of the project file `project` does: unless turned off, write the
/// missing files at its repository's root and say which.
pub fn ensure_for(project: &Path) {
    if std::env::var_os(OFF).is_some() {
        return;
    }
    let Some(root) = repository_root(project) else {
        return;
    };
    let written = write_missing(&root);
    if !written.is_empty() {
        crate::say(format_args!(
            "antt: added the project notes {} at {} (fill them in as you work; \
             see https://github.com/openrattleorg/rattle/tree/main/docs/templates/project-yaml; \
             set {OFF}=1 to stop this)",
            written.join(", "),
            root.display()
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("antt-project-yaml-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_missing_file_is_written_and_none_is_overwritten() {
        let dir = scratch("write");
        std::fs::write(dir.join("TODO.yaml"), "mine\n").unwrap();
        let written = write_missing(&dir);
        assert!(!written.contains(&"TODO.yaml"));
        assert_eq!(written.len(), FILES.len() - 1);
        assert_eq!(
            std::fs::read_to_string(dir.join("TODO.yaml")).unwrap(),
            "mine\n"
        );
        for (name, text) in FILES {
            if *name != "TODO.yaml" {
                assert_eq!(&std::fs::read_to_string(dir.join(name)).unwrap(), text);
            }
        }
        assert!(write_missing(&dir).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_root_is_the_nearest_folder_with_git_and_none_outside_one() {
        let dir = scratch("root");
        let inner = dir.join("a/b");
        std::fs::create_dir_all(&inner).unwrap();
        assert_eq!(
            repository_root(&inner).filter(|r| r.starts_with(std::fs::canonicalize(&dir).unwrap())),
            None
        );
        std::fs::create_dir(dir.join(".git")).unwrap();
        assert_eq!(
            repository_root(&inner),
            Some(std::fs::canonicalize(&dir).unwrap())
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The text here is the text of docs/templates/project-yaml, when that folder is there
    /// (it is in a checkout of the whole repository, not in every build).
    #[test]
    fn the_files_are_the_templates() {
        let docs =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../docs/templates/project-yaml");
        if !docs.is_dir() {
            return;
        }
        let mut on_disk: Vec<String> = std::fs::read_dir(&docs)
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".yaml"))
            .collect();
        on_disk.sort();
        let here: Vec<&str> = FILES.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            on_disk, here,
            "a template was added or removed: update project_yaml.rs"
        );
        for (name, text) in FILES {
            assert_eq!(
                &std::fs::read_to_string(docs.join(name)).unwrap(),
                text,
                "{name} differs from its template"
            );
        }
    }
}
