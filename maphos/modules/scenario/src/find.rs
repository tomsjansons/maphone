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
    /// All elements to tap that can be meant. Those that something lies on, or that are scrolled away, only if there are no others.
    /// Only a tree with style tells which these are.
    pub(crate) fn find<'a>(&self, tree: &'a Tree) -> Vec<&'a Node> {
        free_first(self.all(tree))
    }

    /// All elements that can be meant and that somebody can see now, at least partly. What nothing lies on comes first here too.
    pub(crate) fn seen<'a>(&self, tree: &'a Tree) -> Vec<&'a Node> {
        let mut found = self.all(tree);
        found.retain(|node| unseen(tree, node).is_none());
        free_first(found)
    }

    /// Everything called that, seen or not.
    pub(crate) fn all<'a>(&self, tree: &'a Tree) -> Vec<&'a Node> {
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
        found
    }

    /// Why nothing was found, to follow "but", and the labels that are the most like this one.
    pub(crate) fn why_not(&self, tree: &Tree) -> (String, Vec<String>) {
        if !tree.on {
            return ("the screen is off".into(), Vec::new());
        }
        let hidden = self.all(tree);
        if !hidden.is_empty() {
            let why = format!(
                "it is in the tree, but can't be seen: {}",
                why_unseen(tree, &hidden)
            );
            return (why, Vec::new());
        }
        let anything = Self {
            role: None,
            label: self.label.clone(),
        };
        let others = anything.seen(tree);
        if !others.is_empty() {
            return (format!("there is only {}", list(&others)), Vec::new());
        }
        let others = anything.all(tree);
        if !others.is_empty() {
            let why = format!(
                "there is only something else called that, which can't be seen: {}",
                why_unseen(tree, &others)
            );
            return (why, Vec::new());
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

fn free_first(mut found: Vec<&Node>) -> Vec<&Node> {
    if found.iter().any(|node| is_free(node)) {
        found.retain(|node| is_free(node));
    }
    found
}

/// Whether nothing lies on it, and it can be seen.
pub(crate) fn is_free(node: &Node) -> bool {
    node.style.as_ref().is_none_or(|style| {
        style.opacity > 0 && style.visible.is_some() && style.covered_by.is_empty()
    })
}

/// Why nobody can see it, to follow its name. `None` if at least a part of it can be seen.
fn unseen(tree: &Tree, node: &Node) -> Option<String> {
    let Some(style) = &node.style else {
        return Some("came without its style".into());
    };
    if node.rect.width == 0 || node.rect.height == 0 {
        return Some("has no size".into());
    }
    if style.opacity == 0 {
        return Some("is there with opacity 0".into());
    }
    let Some(area) = style
        .visible
        .filter(|area| area.width > 0 && area.height > 0)
    else {
        return Some("is scrolled away, or cut off by what is around it".into());
    };
    let covers: Vec<(&Node, Rect)> = tree
        .nodes()
        .into_iter()
        .filter(|(_, other)| style.covered_by.contains(&other.id) && other.id != node.id)
        .filter_map(|(_, other)| Some((other, hides(other)?)))
        .collect();
    // Mostly it is one large thing, with many others on it that don't matter.
    let alone = covers
        .iter()
        .find(|(_, cover)| are_over(&mut [*cover], area));
    if let Some((cover, _)) = alone {
        return Some(format!("is covered by {}", called(cover)));
    }
    let mut areas: Vec<Rect> = covers.iter().map(|(_, cover)| *cover).collect();
    are_over(&mut areas, area).then(|| {
        let all: Vec<String> = covers.iter().map(|(cover, _)| called(cover)).collect();
        format!("is covered by {}", several(&all, " and "))
    })
}

fn why_unseen(tree: &Tree, nodes: &[&Node]) -> String {
    let each: Vec<String> = nodes
        .iter()
        .filter_map(|node| Some(format!("{} {}", describe(node), unseen(tree, node)?)))
        .collect();
    several(&each, "; ")
}

/// Where nobody can see what lies below. Nowhere if one can see through it. Round corners count as if they weren't round.
fn hides(node: &Node) -> Option<Rect> {
    let style = node.style.as_ref()?;
    let filled = style.background.as_ref()?.color.a == u8::MAX;
    style.visible.filter(|_| filled && style.opacity == u8::MAX)
}

/// Whether these together hide each pixel of an area.
fn are_over(covers: &mut [Rect], area: Rect) -> bool {
    let ends = |from: i32, size: u32| (i64::from(from), i64::from(from) + i64::from(size));
    let ((left, right), (top, bottom)) = (ends(area.x, area.width), ends(area.y, area.height));
    covers.sort_unstable_by_key(|cover| cover.x);
    // If any pixel is free, then so is one in the first row, or in one right below a cover.
    let below = covers.iter().map(|cover| ends(cover.y, cover.height).1);
    let mut rows = below.filter(|y| (top..bottom).contains(y)).chain([top]);
    rows.all(|y| {
        // From the left to the right, as far as there is no gap.
        let mut hidden = left;
        for cover in &*covers {
            let ((from, to), (above, below)) =
                (ends(cover.x, cover.width), ends(cover.y, cover.height));
            if (above..below).contains(&y) && from <= hidden {
                hidden = hidden.max(to);
            }
        }
        hidden >= right
    })
}

/// An element, and all that is around it, from the outside in. Empty if it isn't in this tree.
pub(crate) fn around<'a>(tree: &'a Tree, node: &Node) -> Vec<&'a Node> {
    let mut path = Vec::new();
    for (depth, one) in tree.nodes() {
        path.truncate(depth);
        path.push(one);
        if core::ptr::eq(one, node) {
            return path;
        }
    }
    Vec::new()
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

/// The same, with its label.
fn called(node: &Node) -> String {
    let Rect {
        x,
        y,
        width,
        height,
    } = node.rect;
    let what = Named {
        role: Some(node.role),
        label: node.label.clone(),
    };
    if node.label.is_empty() {
        describe(node)
    } else {
        format!("{what} at {x},{y} {width}x{height}")
    }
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
