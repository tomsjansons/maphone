//! What must hold for any tree, any screen and any input.
use crate::area::Area;
use crate::draw::{blend, faded};
use crate::rules::contrast;
use crate::*;
use alloc::string::String;
use alloc::vec::Vec;
use sim_api::{Node, ScreenProblem, Style, Target, Tree};
use wire::chance::Bytes;

#[derive(Clone, Debug, PartialEq)]
enum Action {
    Tapped,
    Submitted,
    Changed(String),
}

/// Random trees, sizes and inputs. Asserted after each of them:
/// - no element lies outside of its parent, unless that scrolls, and nothing that can be seen lies outside the screen
/// - the described tree has the same elements
/// - a tap by label does what it says, or says why not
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
    let mut frame = ui.show(&screen, choose_root(bytes));
    check(&frame);
    while !bytes.is_empty() {
        match bytes.below(8) {
            0 => frame = ui.show(&screen, choose_root(bytes)),
            1 | 2 => tap(ui, &mut frame, bytes),
            _ => {
                let input = choose_input(bytes, &screen);
                ui.input(&mut frame, input);
            }
        }
        check(&frame);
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
    agree(&frame.tree(true), &picture, data);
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

const TEXTS: [&str; 14] = [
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
        2 => button(choose_text(bytes), Action::Tapped),
        3 => {
            field(choose_text(bytes), choose_text(bytes), Action::Changed).submit(Action::Submitted)
        }
        4 => spacer(),
        5 => button_with(choose_text(bytes), row(children), Action::Tapped),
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

fn tap(ui: &mut Ui, frame: &mut Frame<Action>, bytes: &mut Bytes<'_>) {
    let label = choose_text(bytes);
    let found = frame.search(&label);
    let result = ui.tap(frame, &Target::Label(label.clone()));
    match (found, result) {
        (Err(why), Err(same)) => assert_eq!(why, same),
        (Err(why), Ok(_)) => panic!("tapped, although {why}"),
        (Ok(index), Ok(tapped)) => {
            assert!(screen_area(frame).has(tapped.x, tapped.y));
            let item = &frame.items[index];
            // Text alone lets the tap through to what is below.
            if item.reacts() {
                assert!(item.enabled);
                assert_eq!(tapped.label.as_ref(), Some(&item.label));
                assert!(
                    tapped.action.is_some() || item.focused,
                    "a tap does something"
                );
            }
        }
        (Ok(index), Err(why)) => {
            let item = &frame.items[index];
            match why {
                ScreenProblem::Disabled { .. } => assert!(!item.enabled),
                ScreenProblem::Covered { .. } => assert!(item.visible.is_some()),
                ScreenProblem::Outside { .. } => assert!(item.visible.is_none()),
                other => panic!("{label:?} was found, and then: {other}"),
            }
        }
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

/// Works out some pixels from nothing but the described tree, and looks for them in the picture.
fn agree(tree: &Tree, picture: &Picture, data: &[u8]) {
    let nodes: Vec<(&Node, &Style)> = tree
        .nodes()
        .into_iter()
        .filter_map(|(_, node)| Some((node, node.style.as_ref()?)))
        .collect();
    let mut places = Bytes::new(data);
    for _ in 0..50 {
        let x = u32::try_from(places.number() % u64::from(tree.width)).unwrap_or(0);
        let y = u32::try_from(places.number() % u64::from(tree.height)).unwrap_or(0);
        if let Some(expected) = expected(&nodes, x.cast_signed(), y.cast_signed()) {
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
