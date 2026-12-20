// Copyright 2026 Open Rattle contributors
// SPDX-License-Identifier: Apache-2.0

//! `app`: the command that creates, serves and bundles a web app. Issue #264.
//!
//! `app new NAME` writes a starter app into the folder NAME; `app serve
//! [DIR] [--port N]` serves DIR on this machine while it is written; `app
//! bundle [DIR] [--out OUT]` writes the files to put on a host, the assets
//! under their hashed names.
//!
//! Owns: reading the command line (`args`), the starter app (`template`),
//! pointing a page at the hashed assets (`page`), what a change in the
//! folder means for the open page (`watch`), and doing each command on
//! the disk and the socket (`run`). Never absorbs: hashing and copying the
//! assets (`assets`), serving files (`files`), or the socket (`server`).
//!
//! An app's folder has its pages at the top (`index.html` and any other
//! `.html`) and everything they load under `assets/`.
//!
//! The properties it keeps, tested in `tests.rs`:
//! - a command line means one command or is refused with the reason: an
//!   unknown command or option, a missing or repeated value, a port that is
//!   not 1 to 65535, and an extra word are all errors, never ignored;
//! - an app's name is lowercase letters, digits and inner hyphens, starts
//!   with a letter and is at most 64 long, so it is safe as a folder name and
//!   in the page's HTML; any other name is refused;
//! - `new` never writes into a folder that is already there, and writes
//!   nothing at all for a refused name; the app it writes bundles cleanly;
//! - `serve` answers a path that ends in `/` with that folder's `index.html`,
//!   and leaves every other path to `files`, which keeps requests inside
//!   the folder;
//! - `serve` reloads hot (`watch`, issue #263): each page it sends carries
//!   the reload script and can't be kept by the browser; `/__app/changes`
//!   streams one event per change: `style` for a style sheet, `markup` for
//!   a page, and `reload` for anything else or a file that came or went;
//!   dot files and the `dist` folder are not watched;
//! - `bundle` rewrites each `src` and `href` of a page that names a file of
//!   `assets/` (with or without a leading `/` or `./`) to its hashed name, and
//!   nothing else: not other attributes, other folders, longer names, nor
//!   text outside a tag; a page that names an asset the folder does not have
//!   is an error rather than a broken page;
//! - `bundle` puts the import map before the page's first script, so a
//!   module's own imports reach the hashed files too;
//! - `bundle` refuses to write into the app's own folder, and writes the
//!   pages only after every asset is in place.

pub mod args;
pub mod page;
pub mod run;
pub mod template;
pub mod watch;

#[cfg(test)]
mod tests;
