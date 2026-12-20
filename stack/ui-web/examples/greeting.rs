// One app, compiled twice: the server loads the name, the browser reuses it.
use json::Value;
use ui::element::{Element, Node};
use ui_state::events::{Control, Event};
use ui_state::runtime::{App, Outbox};
use ui_web::hydration::{self, Hydrate};

struct Greeting;

struct Profile {
    name: String,
    count: u32,
    prefix: String,
    draft: String,
}

impl App for Greeting {
    type State = Profile;
    type Msg = ();

    fn update(state: &mut Self::State, _: (), _: &mut Outbox<()>) {
        state.count = state.count.saturating_add(1);
    }

    fn on_event(
        state: &mut Profile,
        name: &str,
        event: Event<'_>,
        _: &mut Control,
        out: &mut Outbox<()>,
    ) {
        match (name, event) {
            ("edit", Event::Input { value }) => state.draft = value.to_owned(),
            ("rename", Event::KeyDown { key: "Enter" }) => state.name.clone_from(&state.draft),
            ("add", Event::Click { .. }) => Self::update(state, (), out),
            _ => {}
        }
    }

    fn view(
        Profile {
            name,
            count,
            prefix,
            ..
        }: &Self::State,
    ) -> Element {
        let title = Node::new("h1").unwrap().child(Element::text(name)).unwrap();
        let field = Node::new("input")
            .unwrap()
            .attr("data-on-input", "edit")
            .unwrap()
            .attr("data-on-keydown", "rename")
            .unwrap()
            .attr("aria-label", "Note")
            .unwrap();
        let mut button = Node::new("button")
            .unwrap()
            .attr("data-on-click", "add")
            .unwrap();
        if !prefix.is_empty() {
            button = button.child(Element::text(prefix)).unwrap();
        }
        let button = button.child(Element::text(&count.to_string())).unwrap();
        Element::node(
            Node::new("section")
                .unwrap()
                .child(Element::node(title))
                .unwrap()
                .child(Element::node(field))
                .unwrap()
                .child(Element::node(button))
                .unwrap(),
        )
    }

    fn message(name: &str) -> Option<()> {
        (name == "add").then_some(())
    }
}

impl Hydrate for Greeting {
    fn save(
        Profile {
            name,
            count,
            prefix,
            ..
        }: &Self::State,
    ) -> Value {
        Value::Array(vec![
            Value::String(name.clone()),
            Value::Number(*count as f64),
            Value::String(prefix.clone()),
        ])
    }

    fn restore(data: &Value) -> Option<Self::State> {
        let Value::Array(fields) = data else {
            return None;
        };
        let [
            Value::String(name),
            Value::Number(count),
            Value::String(prefix),
        ] = fields.as_slice()
        else {
            return None;
        };
        let n = *count as u32;
        (n as f64 == *count).then(|| Profile {
            name: name.clone(),
            count: n,
            prefix: prefix.clone(),
            draft: String::new(),
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    let mut args = std::env::args().skip(1);
    let name = args.next().expect("supply a name on the server");
    let prefix = args.next().unwrap_or_default();
    print!(
        "{}",
        hydration::render::<Greeting>(&Profile {
            name,
            count: 41,
            prefix,
            draft: String::new()
        })
    );
}

#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
pub extern "C" fn ui_hydrate() -> usize {
    hydration::resume::<Greeting>()
}
