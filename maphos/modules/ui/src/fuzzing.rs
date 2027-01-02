//! What must hold for any tree, any screen and any input.
use crate::area::Area;
use crate::draw::{blend, faded};
use crate::layout::{Item, Reacts};
use crate::reach::View;
use crate::rules::contrast;
use crate::*;
use alloc::string::String;
use alloc::vec::Vec;
use sim_api::{Node, Rect, Role, ScreenProblem, Style, Target, Tree};
use wire::chance::Bytes;

#[derive(Clone, Debug, PartialEq)]
enum Action {
    /// The number of a button or field in its tree.
    Tapped(u32),
    Submitted(u32),
    Changed(String),
}

/// Random trees, sizes and inputs. Asserted after each of them:
/// - no element lies outside of its parent, unless that scrolls, and nothing that can be seen lies outside the screen
/// - the described tree has the same elements
/// - a tap by label does what it says, or says why not, and then nothing has changed
/// - a finger and keys only get to what nothing lies on top of. Worked out from the described tree alone
/// - the focus is lost only when it should be
///
/// And at the end:
/// - every pixel tried has the colour that the described tree says, and text that should be there is there
/// - the same again gives the same tree and the same pixels
pub fn fuzz(data: &[u8]) {
    fuzz_with(&mut Ui::new(), data);
}

/// The same with a [`Ui`] that was used before. Much faster, as the font is read only once.
pub fn fuzz_with(ui: &mut Ui, data: &[u8]) {
    ui.forget();
    let mut bytes = Bytes::new(data);
    let bytes = &mut bytes;
    let screen = choose_screen(bytes);
    let mut layers = Layers {
        root: choose_root(bytes),
        stays: bytes.yes(),
        top: None,
    };
    let mut frame = ui.show(&screen, layers.all());
    check(&frame);
    // Whether the last finger was put down next to everything.
    let mut beside = false;
    while !bytes.is_empty() {
        match bytes.below(10) {
            0 => {
                layers.root = choose_root(bytes);
                frame = ui.show(&screen, layers.all());
            }
            9 => {
                layers.top = bytes.yes().then(|| choose_top(bytes));
                frame = ui.show(&screen, layers.all());
            }
            1 | 2 => tap(ui, &mut frame, bytes),
            3 => tap_at(ui, &mut frame, bytes),
            _ => {
                let input = choose_input(bytes, &screen);
                if let Input::Down { x, y } = input {
                    beside = tapped_at(&frame, &frame.tree(true), x, y).is_none();
                }
                give(ui, &mut frame, input, beside);
            }
        }
        check(&frame);
        search(&frame, bytes);
    }
    let again = ui.show(
        &screen,
        frame.root.children.first().cloned().unwrap_or_else(spacer),
    );
    assert_eq!(frame.tree(true), again.tree(true), "the same again");
    if screen.wide() * screen.high() > 60_000 {
        return;
    }
    let picture = ui.draw(&frame);
    assert!(picture == ui.draw(&again), "the same pixels again");
    let bars = frame.items.iter().filter_map(|list| frame.bar_area(list));
    agree(&frame.tree(true), &bars.collect::<Vec<_>>(), &picture, data);
}

/// What is shown: a tree, and maybe something on top that comes and goes while the rest stays the same.
struct Layers {
    root: Element<Action>,
    /// Whether there is a field that is in every tree, so that the focus can outlive the others.
    stays: bool,
    top: Option<Element<Action>>,
}

impl Layers {
    fn all(&self) -> Element<Action> {
        let field = field("stays", "a", Action::Changed).submit(Action::Submitted(u32::MAX));
        let below = [self.root.clone()].into_iter();
        let below = below.chain(self.stays.then_some(field)).collect();
        let layers = [column(below)].into_iter().chain(self.top.clone());
        stack(layers.collect())
    }
}

/// A dialog, a bar or the like.
fn choose_top(bytes: &mut Bytes<'_>) -> Element<Action> {
    let tone = *bytes.pick(&Tone::ALL).unwrap_or(&Tone::Scrim);
    let inside = button(choose_text(bytes), Action::Tapped(u32::MAX));
    let inside = bytes.yes().then_some(inside);
    let top = column(inside.into_iter().collect()).fill(tone);
    let height = match bytes.below(3) {
        0 => Size::Fixed(u16::from(bytes.byte())),
        _ => Size::Fill(1),
    };
    let space = bytes.yes().then(spacer);
    let bar = [top.height(height)];
    column(space.into_iter().chain(bar).collect())
}

fn choose_screen(bytes: &mut Bytes<'_>) -> Screen {
    let length = |bytes: &mut Bytes<'_>| match bytes.below(16) {
        0 => 0,
        1 => 1,
        2 => 2400,
        3 => u32::MAX,
        _ => 20 + u32::from(bytes.byte()),
    };
    Screen {
        width: length(bytes),
        height: length(bytes),
        scale: *bytes
            .pick(&[100, 25, 50, 150, 300, 1000, 0, u32::MAX])
            .unwrap_or(&100),
        theme: if bytes.yes() {
            Theme::LIGHT
        } else {
            Theme::DARK
        },
        on: bytes.below(16) != 1,
    }
}

const TEXTS: [&str; 15] = [
    "stays",
    "Answer",
    "Hang up",
    "Ķēniņš ģībst",
    "a",
    "",
    " ",
    "two\nlines",
    "Kad būsi mājās? Es nopirku maizi un pienu, bet aizmirsu sviestu.",
    "Averyveryveryverylongwordwithoutanyspaces",
    "\u{202e}turned",
    "שלום, مرحبا",
    "👩‍👩‍👧 日本",
    "e\u{301}\u{200d}\u{0}\t\u{7f}",
    "\n\n\n",
];
/// Labels that differ from what is shown.
const OTHER: &str = "named";

fn choose_text(bytes: &mut Bytes<'_>) -> String {
    if bytes.below(10) == 0 {
        let count = usize::from(bytes.below(12));
        return String::from_utf8_lossy(bytes.take(count)).into_owned();
    }
    (*bytes.pick(&TEXTS).unwrap_or(&"")).into()
}

fn choose_root(bytes: &mut Bytes<'_>) -> Element<Action> {
    let mut left = 40;
    let mut root = choose(bytes, &mut left, 0);
    if bytes.below(20) == 0 {
        for _ in 0..bytes.below(70) {
            root = match bytes.below(4) {
                0 => row([root].into()),
                1 => list([root].into()),
                2 => stack([root].into()),
                _ => column([root].into()).padding(1, 0),
            };
        }
    }
    root
}

/// `left` is how many more there may be.
fn choose(bytes: &mut Bytes<'_>, left: &mut u32, depth: u8) -> Element<Action> {
    let number = *left;
    let kind = bytes.below(if depth > 6 { 6 } else { 12 });
    let mut children = Vec::new();
    if kind >= 5 {
        for _ in 0..bytes.below(7) {
            if *left > 0 {
                *left -= 1;
                children.push(choose(bytes, left, depth + 1));
            }
        }
    }
    let mut element = match kind {
        0 | 1 => text(choose_text(bytes)),
        2 => button(choose_text(bytes), Action::Tapped(number)),
        3 => field(choose_text(bytes), choose_text(bytes), Action::Changed)
            .submit(Action::Submitted(number)),
        4 => spacer(),
        5 => button_with(choose_text(bytes), row(children), Action::Tapped(number)),
        6 | 7 => list(children),
        8 => stack(children),
        9 => row(children),
        _ => column(children),
    };
    while bytes.below(3) > 0 {
        element = change(bytes, element);
    }
    element
}

fn change(bytes: &mut Bytes<'_>, element: Element<Action>) -> Element<Action> {
    let small = u16::from(bytes.byte() >> 3);
    let tone = *bytes.pick(&Tone::ALL).unwrap_or(&Tone::Text);
    let size = match bytes.below(5) {
        0 => Size::Fit,
        1 => Size::Fill(small),
        2 => Size::Fixed(u16::MAX),
        _ => Size::Fixed(small * 8),
    };
    match bytes.below(18) {
        0 | 1 => element.width(size),
        2 | 3 => element.height(size),
        4 => element.align(
            *bytes
                .pick(&[Align::Start, Align::Center, Align::End, Align::Stretch])
                .unwrap_or(&Align::Start),
        ),
        5 => element.gap(small),
        6 => element.padding(small, small / 2),
        7 | 8 => element.fill(tone),
        9 => element.border(small / 4, tone),
        10 => element.radius(small * small),
        11 => element.opacity(bytes.byte()),
        12 if small == 31 => element.text_size(u16::MAX),
        12 => element.text_size(small * 2).weight(small * 40),
        13 => element.text_align(if bytes.yes() {
            TextAlign::Center
        } else {
            TextAlign::Right
        }),
        14 => element.shorten(small / 8),
        15 => element.enabled(false),
        16 => element.key("the same"),
        _ => element.label(OTHER).value("on"),
    }
}

fn choose_input(bytes: &mut Bytes<'_>, screen: &Screen) -> Input {
    let place = |bytes: &mut Bytes<'_>, size: i32| match bytes.below(32) {
        0 => i32::MIN,
        1 => i32::MAX,
        _ => size * i32::from(bytes.byte()) / 250,
    };
    let (x, y) = (place(bytes, screen.wide()), place(bytes, screen.high()));
    match bytes.below(10) {
        0 | 1 => Input::Down { x, y },
        2 | 3 => Input::Move { x, y },
        4 | 5 => Input::Up { x, y },
        6 => Input::Wheel { x, y, by: y },
        7 => Input::Text(choose_text(bytes)),
        8 => Input::Cancel,
        _ => {
            let keys = [
                Key::Tab,
                Key::BackTab,
                Key::Enter,
                Key::Backspace,
                Key::Escape,
            ];
            Input::Key(*bytes.pick(&keys).unwrap_or(&Key::Tab))
        }
    }
}

/// Whether a finger can't go through it.
fn stops(node: &Node) -> bool {
    let style = node.style.as_ref().expect("it was asked for");
    style.opacity > 0 && (style.background.is_some() || reacts(node))
}

/// No role is changed here, so it says what something is.
fn reacts(node: &Node) -> bool {
    let style = node.style.as_ref().expect("it was asked for");
    style.opacity > 0 && matches!(node.role, Role::Button | Role::TextField)
}

fn visible(node: &Node) -> Option<Rect> {
    node.style.as_ref()?.visible
}

/// The number of what a tap here goes to, whether enabled or not. Only from the described tree.
fn hit(tree: &Tree, x: i32, y: i32) -> Option<usize> {
    let nodes = tree.nodes();
    let at = nodes.iter().rposition(|(_, node)| {
        stops(node) && visible(node).is_some_and(|visible| visible.contains(x, y))
    })?;
    // Up through what is around it.
    let mut depth = usize::MAX;
    for (index, (its, node)) in nodes.iter().enumerate().take(at + 1).rev() {
        if *its < depth {
            depth = *its;
            if reacts(node) {
                return Some(index);
            }
        }
    }
    None
}

/// The same, if it is enabled.
fn tapped_at(frame: &Frame<Action>, tree: &Tree, x: i32, y: i32) -> Option<usize> {
    hit(tree, x, y).filter(|index| frame.items[*index].enabled)
}

/// Whether one single thing that isn't inside it lies over all of it.
fn buried(tree: &Tree, index: usize) -> bool {
    let nodes = tree.nodes();
    let (depth, node) = nodes[index];
    let Some(seen) = visible(node).map(Area::from) else {
        return false;
    };
    let later = nodes.iter().skip(index + 1);
    later
        .skip_while(|(its, _)| *its > depth)
        .filter(|(_, other)| stops(other))
        .filter_map(|(_, other)| visible(other))
        .any(|other| Area::from(other).holds(seen))
}

/// One input, and what must hold for it.
fn give(ui: &mut Ui, frame: &mut Frame<Action>, input: Input, beside: bool) {
    let tree = frame.tree(true);
    let before = frame.focus();
    let hidden = before.is_some_and(|index| buried(&tree, index));
    let named = |node: &(usize, &Node)| node.1.focused;
    let ready = tree.nodes().iter().position(named);
    assert!(ready.is_none() || ready == before);
    assert!(ready.is_none() || !hidden, "covered, and still ready");
    if let Some(index) = before {
        // Keys get to it at least if its middle is free.
        let middle = visible(tree.nodes()[index].1).map(|visible| visible.middle());
        let free = middle.is_some_and(|(x, y)| hit(&tree, x, y) == Some(index));
        assert!(!free || ready == before, "free, and not ready");
    }
    let would = match input {
        Input::Up { x, y } => ui.would_tap(frame, x, y),
        _ => None,
    };
    let action = ui.input(frame, input.clone());
    let after = frame.focus();
    match input {
        Input::Up { x, y } => {
            let on = tapped_at(frame, &tree, x, y);
            match would {
                None => assert!(action.is_none() && after == before, "that was no tap"),
                Some(would) => {
                    let would = would.and_then(|id| usize::try_from(id.0).ok());
                    assert!(would.is_none() || would == on, "it would tap this");
                    let reacts = would.and_then(|index| action_of(frame, index));
                    let reacts = reacts.filter(|_| !is_field(frame, would.unwrap_or(0)));
                    assert_eq!(action.as_ref(), reacts, "as it said before");
                }
            }
            if action.is_some() {
                let on = on.expect("something was tapped");
                assert_eq!(action.as_ref(), action_of(frame, on), "the one on top");
            }
            if after != before {
                let lost = after.is_none() && beside && !hidden;
                assert!(lost || (after.is_some() && after == on), "the focus moved");
            }
        }
        Input::Text(text) => {
            assert_eq!(
                action.is_some(),
                ready.is_some_and(|at| is_field(frame, at))
            );
            if let Some(Action::Changed(value)) = &action {
                let old = tree.nodes()[before.expect("it was ready")].1;
                assert!(value.starts_with(old.value.as_deref().unwrap_or("")));
                assert!(text.len() >= value.len() - old.value.as_ref().map_or(0, String::len));
            }
            assert_eq!(after, before);
        }
        Input::Key(Key::Enter) => {
            assert_eq!(action.as_ref(), ready.and_then(|at| action_of(frame, at)));
            assert_eq!(after, before);
        }
        Input::Key(Key::Backspace) => {
            assert!(action.is_none() || ready.is_some_and(|at| is_field(frame, at)));
            assert_eq!(after, before);
        }
        Input::Key(Key::Escape) => {
            assert_eq!(action, None);
            assert_eq!(after, before.filter(|_| ready.is_none()));
        }
        Input::Key(Key::Tab | Key::BackTab) => {
            assert_eq!(action, None);
            assert!(after == before || frame.ready() == after, "Tab shows it");
        }
        _ => {
            assert_eq!(action, None);
            assert_eq!(after, before);
        }
    }
}

fn is_field(frame: &Frame<Action>, index: usize) -> bool {
    matches!(frame.items[index].reacts, Reacts::Field { .. })
}

/// What the owner hears when it is tapped, or for a field when it is submitted.
fn action_of(frame: &Frame<Action>, index: usize) -> Option<&Action> {
    match &frame.items[index].reacts {
        Reacts::Button(action) => Some(action),
        Reacts::Field { submit, .. } => submit.as_ref(),
        Reacts::No => None,
    }
}

/// A tap at a position gets what is on top there, or nothing.
fn tap_at(ui: &mut Ui, frame: &mut Frame<Action>, bytes: &mut Bytes<'_>) {
    let x = frame.screen.wide() * i32::from(bytes.byte()) / 256;
    let y = frame.screen.high() * i32::from(bytes.byte()) / 256;
    let on = tapped_at(frame, &frame.tree(true), x, y);
    let tapped = ui.tap(frame, &Target::At { x, y }).expect("on the screen");
    assert_eq!((tapped.x, tapped.y), (x, y));
    assert_eq!(tapped.label.as_ref(), on.map(|on| &frame.items[on].label));
    match on {
        Some(on) if is_field(frame, on) => {
            assert_eq!((tapped.action, frame.focus()), (None, Some(on)))
        }
        Some(on) => assert_eq!(tapped.action.as_ref(), action_of(frame, on)),
        None => assert_eq!(tapped.action, None),
    }
}

fn tap(ui: &mut Ui, frame: &mut Frame<Action>, bytes: &mut Bytes<'_>) {
    let label = choose_text(bytes);
    let found = frame.search_to_tap(&label, None);
    let before = frame.tree(true);
    let result = ui.tap(frame, &Target::Label(label.clone()));
    if result.is_err() {
        assert_eq!(before, frame.tree(true), "nothing has changed");
    }
    match (found, result) {
        (Err(why), Err(same)) => {
            let only_text = || {
                let mut items = frame.items.iter().enumerate();
                let named = |item: &Item<Action>| item.label == label && item.opacity > 0;
                items.all(|(at, item)| !named(item) || frame.reacting(at).is_none())
            };
            if let ScreenProblem::NotTappable { .. } = why {
                assert!(only_text());
            }
            assert_eq!(why, same);
        }
        (Err(why), Ok(_)) => panic!("tapped, although {why}"),
        (Ok(index), Ok(tapped)) => {
            let item = &frame.items[index];
            assert!(item.enabled);
            assert_eq!(hit(&frame.tree(true), tapped.x, tapped.y), Some(index));
            assert_eq!(tapped.label.as_ref(), Some(&item.label));
            if is_field(frame, index) {
                assert!(tapped.action.is_none() && item.focused);
            } else {
                assert_eq!(tapped.action.as_ref(), action_of(frame, index));
            }
        }
        (Ok(index), Err(why)) => match why {
            ScreenProblem::Disabled { .. } => assert!(!frame.items[index].enabled),
            ScreenProblem::Covered { .. } | ScreenProblem::Outside { .. } => {
                assert!(frame.items[index].enabled);
                nowhere(ui, frame, index, bytes);
            }
            other => panic!("{label:?} was found, and then: {other}"),
        },
    }
}

/// It was said that this can't be tapped. So its middle isn't free at some random place either.
fn nowhere(ui: &mut Ui, frame: &mut Frame<Action>, index: usize, bytes: &mut Bytes<'_>) {
    let lists = frame.around(index).skip(1);
    let lists: Vec<usize> = lists
        .filter(|at| frame.items[*at].scroll.is_some())
        .collect();
    // With lists inside each other not every combination is tried.
    if let [list] = lists[..] {
        let range = frame.items[list].scroll.map_or(0, |scroll| scroll.range);
        let part = i64::from(range) * i64::from(bytes.byte()) / 255;
        ui.scroll_to(frame, list, i32::try_from(part).unwrap_or(0));
        *frame = ui.show(
            &frame.screen.clone(),
            frame.root.children.first().cloned().unwrap_or_else(spacer),
        );
    }
    let tree = frame.tree(true);
    if let Some(visible) = visible(tree.nodes()[index].1) {
        let (x, y) = visible.middle();
        assert_ne!(
            hit(&tree, x, y),
            Some(index),
            "it could be tapped at {x},{y}"
        );
    }
}

/// The quick search finds the same as looking at each element, at any place and however the lists are scrolled.
fn search(frame: &Frame<Action>, bytes: &mut Bytes<'_>) {
    let (wide, high) = (frame.screen.wide(), frame.screen.high());
    let mut part = |of: i32| of * i32::from(bytes.byte()) / 250;
    let place = Area::new(part(wide), part(high), part(wide).max(1), part(high).max(1));
    let index = frame.items.len() * usize::from(bytes.byte()) / 256;
    for view in [View::default(), frame.look(index)] {
        let all = 0..frame.items.len();
        let each = all.filter_map(|index| Some((index, frame.seen(index, &view)?.meet(place)?)));
        assert_eq!(frame.within(place, &view), each.collect::<Vec<_>>());
    }
}

fn screen_area(frame: &Frame<Action>) -> Area {
    Area::new(0, 0, frame.screen.wide(), frame.screen.high())
}

fn check(frame: &Frame<Action>) {
    let screen = screen_area(frame);
    let mut ids: Vec<_> = frame.items.iter().map(|item| item.id).collect();
    for (index, item) in frame.items.iter().enumerate() {
        assert!(item.end > index);
        assert!(
            item.visible
                .is_none_or(|area| screen.holds(area) && item.area.holds(area))
        );
        if let Some(scroll) = item.scroll {
            assert!((0..=scroll.range).contains(&scroll.offset));
        }
        if let Some(parent) = item.parent {
            let parent = &frame.items[parent];
            assert!(item.end <= parent.end);
            assert!(
                parent.scroll.is_some() || parent.area.holds(item.area),
                "{:?} isn't in {:?}",
                item.area,
                parent.area
            );
        }
    }
    ids.sort();
    ids.dedup();
    assert_eq!(
        ids.len(),
        frame.items.len(),
        "each has an identity of its own"
    );
    assert!(frame.items.iter().filter(|item| item.focused).count() <= 1);

    let tree = frame.tree(true);
    let nodes = tree.nodes();
    assert_eq!(nodes.len(), frame.items.len());
    for (index, (depth, node)) in nodes.into_iter().enumerate() {
        let item = &frame.items[index];
        assert_eq!(node.id.0 as usize, index);
        assert_eq!(frame.around(index).count(), depth + 1);
        assert!(depth < Tree::MAX_DEPTH);
        assert_eq!(Area::from(node.rect), item.area);
    }
    for broken in frame.violations() {
        assert_ne!(broken.rule, Rule::Outside, "{broken}");
    }
}

/// Works out some pixels from nothing but the described tree, and looks for them in the picture. But the bars of lists
/// aren't described.
fn agree(tree: &Tree, bars: &[Area], picture: &Picture, data: &[u8]) {
    let nodes: Vec<(&Node, &Style)> = tree
        .nodes()
        .into_iter()
        .filter_map(|(_, node)| Some((node, node.style.as_ref()?)))
        .collect();
    let mut places = Bytes::new(data);
    for _ in 0..50 {
        let x = u32::try_from(places.number() % u64::from(tree.width)).unwrap_or(0);
        let y = u32::try_from(places.number() % u64::from(tree.height)).unwrap_or(0);
        let (left, down) = (x.cast_signed(), y.cast_signed());
        if bars.iter().any(|bar| bar.has(left, down)) {
            continue;
        }
        if let Some(expected) = expected(&nodes, left, down) {
            let got = picture.pixel(x, y).expect("it is in the picture");
            let near = |one: u8, other: u8| one.abs_diff(other) <= 4;
            assert!(
                near(got.r, expected.r) && near(got.g, expected.g) && near(got.b, expected.b),
                "{got} instead of {expected} at {x},{y} in {tree}"
            );
        }
    }
    for (node, style) in nodes {
        let (Some(color), Some(behind), Some(visible)) =
            (&style.color, style.behind, style.visible)
        else {
            continue;
        };
        let simple = node.label.chars().any(|c| c.is_ascii_alphanumeric()) && node.label != OTHER;
        let whole = visible == node.rect && !style.text_cut_off && style.covered_by.is_empty();
        let clear = contrast(blend(behind, faded(color.color, style.opacity)), behind) > 200;
        if simple && node.value.is_none() && whole && clear && style.font_size >= Some(8) {
            let mut inside = (visible.y..visible.y + visible.height.cast_signed()).flat_map(|y| {
                let row = visible.x..visible.x + visible.width.cast_signed();
                row.map(move |x| (x.cast_unsigned(), y.cast_unsigned()))
            });
            let border = style.border.as_ref().map(|border| border.paint.color);
            let text = inside.any(|(x, y)| {
                let pixel = picture.pixel(x, y).expect("it is on the screen");
                Some(pixel) != border && contrast(pixel, behind) > 130
            });
            assert!(text, "{:?} can't be seen in {tree}", node.label);
        }
    }
}

/// `None` where text or a round corner makes it hard to say.
fn expected(nodes: &[(&Node, &Style)], x: i32, y: i32) -> Option<sim_api::Color> {
    let mut color = sim_api::Color::rgb(0, 0, 0);
    for (node, style) in nodes {
        if !style.visible.is_some_and(|visible| visible.contains(x, y)) {
            continue;
        }
        let area = Area::from(node.rect);
        let radius = style.radius.cast_signed();
        let on_cross = area.without([0, radius, 0, radius]).has(x, y)
            || area.without([radius, 0, radius, 0]).has(x, y);
        if style.color.is_some() || (radius > 0 && !on_cross) {
            return None;
        }
        if let Some(paint) = &style.background {
            color = blend(color, faded(paint.color, style.opacity));
        }
        if let Some(border) = &style.border
            && !area.without([border.width.cast_signed(); 4]).has(x, y)
        {
            color = blend(color, faded(border.paint.color, style.opacity));
        }
    }
    Some(color)
}
