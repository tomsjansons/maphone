//! Elements by what people call them.
use crate::closest::closest;
use crate::words::Quoted;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use sim_api::{Node, Rect, Role, Tree};

/// How many labels are named when one isn't there.
const MOST_CLOSEST: usize = 5;
/// How many elements are described when there are more than one.
const MOST_DESCRIBED: usize = 5;

/// An element, as people call it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    /// What it is. `None` for anything with this label.
    pub role: Option<Role>,
    /// Its whole label. Or what somebody has typed into it, if it is a field for text.
    pub label: String,
}

/// As in JSON. Somebody who has read the text of a tree writes `TextField`, and that is understood too.
pub(crate) const ROLES: [(&str, Role); 12] = [
    ("window", Role::Window),
    ("group", Role::Group),
    ("label", Role::Label),
    ("heading", Role::Heading),
    ("button", Role::Button),
    ("switch", Role::Switch),
    ("slider", Role::Slider),
    ("text_field", Role::TextField),
    ("list", Role::List),
    ("list_item", Role::ListItem),
    ("image", Role::Image),
    ("alert", Role::Alert),
];

pub(crate) fn role(word: &str) -> Option<Role> {
    let plain = |text: &str| text.replace(['_', '-'], "").to_ascii_lowercase();
    let word = plain(word);
    let found = ROLES.iter().find(|(name, _)| plain(name) == word);
    found.map(|(_, role)| *role)
}

impl fmt::Display for Named {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(role) = &self.role {
            write!(f, "{} ", crate::command::word_for(&ROLES, role))?;
        }
        write!(f, "{}", Quoted(&self.label))
    }
}

impl Named {
    /// All elements that can be meant. Those that something lies on, or that are scrolled away, only if there are no others.
    /// Only a tree with style tells which these are.
    pub(crate) fn find<'a>(&self, tree: &'a Tree) -> Vec<&'a Node> {
        let mut found = Vec::new();
        // Inside of an element with this label, such as the text of a button, it is the outer one that is meant.
        let mut inside_of = None;
        for (depth, node) in shown(tree) {
            if inside_of.is_some_and(|outer| depth > outer) {
                continue;
            }
            inside_of = None;
            let role = self.role.is_none_or(|role| role == node.role);
            if role && (node.label == self.label || typed(node) == Some(self.label.as_str())) {
                found.push(node);
                inside_of = Some(depth);
            }
        }
        if found.iter().any(|node| is_free(node)) {
            found.retain(|node| is_free(node));
        }
        found
    }

    /// Why nothing was found, to follow "but", and the labels that are the most like this one.
    pub(crate) fn why_not(&self, tree: &Tree) -> (String, Vec<String>) {
        if !tree.on {
            return ("the screen is off".into(), Vec::new());
        }
        let anything = Self {
            role: None,
            label: self.label.clone(),
        };
        let others = anything.find(tree);
        if !others.is_empty() {
            return (format!("there is only {}", list(&others)), Vec::new());
        }
        let nodes = shown(tree);
        let labels = nodes
            .iter()
            .flat_map(|(_, node)| [Some(node.label.as_str()), typed(node)])
            .flatten()
            .filter(|label| !label.is_empty());
        let closest = closest(&self.label, labels, MOST_CLOSEST);
        let why = if closest.is_empty() {
            "there is no text on the screen"
        } else {
            "nothing is called that"
        };
        (why.into(), closest.into_iter().map(String::from).collect())
    }
}

/// Whether nothing lies on it, and it can be seen.
pub(crate) fn is_free(node: &Node) -> bool {
    node.style.as_ref().is_none_or(|style| {
        style.opacity > 0 && style.visible.is_some() && style.covered_by.is_empty()
    })
}

/// What is off shows nothing, whatever the tree says.
fn shown(tree: &Tree) -> Vec<(usize, &Node)> {
    if tree.on { tree.nodes() } else { Vec::new() }
}

/// What somebody has typed into it.
fn typed(node: &Node) -> Option<&str> {
    let value = node.value.as_deref();
    value.filter(|_| node.role == Role::TextField)
}

/// Where it is, in pixels of the screen, as `tap X,Y` wants them.
pub(crate) fn describe(node: &Node) -> String {
    let Rect {
        x,
        y,
        width,
        height,
    } = node.rect;
    let role = crate::command::word_for(&ROLES, &node.role);
    format!("{role} at {x},{y} {width}x{height}")
}

pub(crate) fn list(nodes: &[&Node]) -> String {
    let all: Vec<String> = nodes.iter().map(|node| describe(node)).collect();
    several(&all, "; ")
}

/// The first of them, and dots if there are more.
pub(crate) fn several(all: &[String], between: &str) -> String {
    let shown = all.get(..MOST_DESCRIBED).unwrap_or(all);
    let mut text = shown.join(between);
    if shown.len() < all.len() {
        text.push_str(between);
        text.push_str("...");
    }
    text
}
