//! A boundary renders either a complete subtree or its placeholder.
//! Resource polling belongs to the renderer. A view only reads snapshots,
//! so a pending sibling never prevents other loads from starting.

use crate::resource::State;
use std::task::Poll;
use ui::element::{Element, Node};
use ui::render::render_to_string;

impl<T, E> State<T, E> {
    /// Use `ready!(snapshot.settled())` inside a view returning
    /// `Poll<Element>`. Failures are settled too, so the component can
    /// show the error instead of leaving the placeholder up indefinitely.
    pub fn settled(&self) -> Poll<Result<&T, &E>> {
        match self {
            Self::Pending => Poll::Pending,
            Self::Ready(value) => Poll::Ready(Ok(value)),
            Self::Failed(error) => Poll::Ready(Err(error)),
        }
    }
}

/// Finish a view at its nearest boundary. A nested boundary returns an
/// element even when pending, so it never suspends the outer view.
pub fn suspense(view: Poll<Element>, fallback: impl FnOnce() -> Element) -> Element {
    match view {
        Poll::Ready(content) => content,
        Poll::Pending => fallback(),
    }
}

/// One suspended region in a server response. Give each region a unique
/// name within the page. Send the shell first, then call `resume` on wakes.
pub struct Region {
    name: String,
    sent: bool,
}

impl Region {
    /// Return the initial HTML and a slot only if the view is pending.
    /// The wrapper is a div, for use where flow content is allowed.
    pub fn shell(
        name: &str,
        view: Poll<Element>,
        fallback: impl FnOnce() -> Element,
    ) -> (String, Option<Self>) {
        let (element, region) = Self::element(name, view, fallback);
        (render_to_string(&element), region)
    }

    /// Compose a slot inside a parent view before serializing it. Send its
    /// update after the parent exposes the slot, or buffer it in the host.
    pub fn element(
        name: &str,
        view: Poll<Element>,
        fallback: impl FnOnce() -> Element,
    ) -> (Element, Option<Self>) {
        if let Poll::Ready(content) = view {
            return (content, None);
        }
        // HTML normalizes CR to LF and NUL to the replacement character.
        // Protect both and the escape prefix so distinct slots stay distinct.
        let marker = name
            .replace('%', "%25")
            .replace('\r', "%0D")
            .replace('\0', "%00");
        let slot = wrapper("div", "data-suspense", &marker, fallback());
        (
            slot,
            Some(Self {
                name: marker,
                sent: false,
            }),
        )
    }

    /// Emit one inert template as soon as this region settles. The host
    /// pairs data-resume with data-suspense and installs its content.
    pub fn resume(&mut self, render: impl FnOnce() -> Poll<Element>) -> Option<String> {
        if self.sent {
            return None;
        }
        let Poll::Ready(content) = render() else {
            return None;
        };
        self.sent = true;
        let template = wrapper("template", "data-resume", &self.name, content);
        Some(render_to_string(&template))
    }
}

// Use the ordinary element renderer for both sides of the marker pair,
// so their attribute values always have identical escaping.
fn wrapper(tag: &str, attr: &str, name: &str, child: Element) -> Element {
    let node = Node::new(tag)
        .and_then(|node| node.attr(attr, name))
        .and_then(|node| node.child(child))
        .expect("the fixed div and template wrappers accept a marker and child");
    Element::node(node)
}
