//! Accessible primitive components: dialog, popover, menu, tabs,
//! accordion, slider, switch, tooltip, select and toast. Each is a plain
//! state value with a `key` method for the keyboard and a view that builds
//! an element tree with the roles, states and relations a screen reader
//! needs, so an app gets keyboard use, focus and announcements right by
//! default.
//!
//! Owns: each component's state, its keyboard behavior and its markup.
//! Never absorbs: styling or any platform call. Every part carries
//! `data-part` (what it is) and `data-state` (open, closed, on, off,
//! active ...) for any stylesheet to hook, and the views are element trees,
//! so every renderer shows them. Moving focus is the renderer's: a key
//! method says where focus goes and the renderer moves it. Tested in
//! `tests/`, one file per component, through `ui::a11y`'s tree and focus
//! order.

pub mod accordion;
pub mod dialog;
pub mod key;
pub mod menu;
mod part;
pub mod popover;
pub mod roving;
pub mod select;
pub mod slider;
pub mod switch;
pub mod tabs;
pub mod toast;
pub mod tooltip;

pub use key::Key;

/// Where focus goes after a key, for the renderer to move it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// The element that opened the component (a menu's button, a select).
    Trigger,
    /// The item at this index (a menu item, a tab, an accordion header).
    Item(usize),
}

/// What a key did: where focus goes, and the item chosen, if any.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub focus: Option<Target>,
    pub chose: Option<usize>,
}

impl Reply {
    pub(crate) fn focus(target: Target) -> Reply {
        Reply { focus: Some(target), chose: None }
    }
}

#[cfg(test)]
mod tests;
