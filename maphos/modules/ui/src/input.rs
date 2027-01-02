//! Fingers and keys: what they do to the screen, and what the owner of the tree hears of it.
use crate::draw::{Picture, draw};
use crate::element::Element;
use crate::frame::{Frame, Screen, number, whole};
use crate::layout::{Id, Reacts, layout};
use crate::text::Fonts;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use sim_api::{NodeId, ScreenProblem, Target};

/// A finger that moves further than this scrolls, and doesn't tap.
const SLOP: u16 = 8;

/// Something done to the screen. Positions are in pixels from the top left.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(missing_docs)] // The names say it.
pub enum Input {
    Down {
        x: i32,
        y: i32,
    },
    Move {
        x: i32,
        y: i32,
    },
    Up {
        x: i32,
        y: i32,
    },
    /// The finger is gone without being lifted, for example as the window lost the mouse.
    Cancel,
    /// A mouse wheel. Positive shows what is further down.
    Wheel {
        x: i32,
        y: i32,
        by: i32,
    },
    /// Goes into the field that is ready for it.
    Text(String),
    Key(Key),
}

/// A key that isn't text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(missing_docs)] // The names say it.
pub enum Key {
    /// Taps the button that has the focus, or submits the field.
    Enter,
    Backspace,
    /// The focus goes to the next thing that can be tapped.
    Tab,
    /// To the one before.
    BackTab,
    /// Nothing has the focus any more. But what is covered keeps it, as no key gets there.
    Escape,
}

/// What a tap did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tapped<A> {
    /// The label of what was tapped. `None` if nothing there can be tapped.
    pub label: Option<String>,
    /// Where, after scrolling.
    pub x: i32,
    /// Where, after scrolling.
    pub y: i32,
    /// For the owner.
    pub action: Option<A>,
}

/// What typing did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typed<A> {
    /// The label of the field.
    pub into: String,
    /// What it will hold when the owner has done `action`.
    pub value: String,
    /// For the owner.
    pub action: A,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Press {
    /// What will be tapped. `None` also if it is gone by now.
    on: Option<Id>,
    /// Whether there was nothing to tap from the start.
    beside: bool,
    /// Where it started.
    from: i32,
    /// Where it is.
    at: i32,
    /// The list that is being scrolled. Then nothing is tapped.
    list: Option<Id>,
}

/// What stays when the tree is built anew.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Memory {
    pub focus: Option<Id>,
    scrolled: BTreeMap<Id, i32>,
    press: Option<Press>,
}

impl Memory {
    pub fn pressed(&self) -> Option<Id> {
        self.press.as_ref().filter(|press| press.list.is_none())?.on
    }

    pub fn scrolled(&self, id: Id) -> i32 {
        self.scrolled.get(&id).copied().unwrap_or(0)
    }

    /// Forgets what isn't there any more, or can't be used.
    fn settle<A>(&mut self, frame: &Frame<A>) {
        let usable = |id: Id| {
            let mut items = frame.items.iter();
            items.any(|item| item.id == id && item.reacts() && item.enabled)
        };
        self.focus = self.focus.filter(|id| usable(*id));
        if let Some(press) = &mut self.press {
            press.on = press.on.filter(|id| usable(*id));
        }
        self.scrolled = frame
            .items
            .iter()
            .filter_map(|item| Some((item.id, item.scroll?.offset)))
            .filter(|(_, offset)| *offset > 0)
            .collect();
    }
}

/// Lays out, draws and takes input. Keeps the font, the focus and how far lists are scrolled. One for each screen.
#[derive(Debug)]
pub struct Ui {
    fonts: Fonts,
    memory: Memory,
}

impl Default for Ui {
    fn default() -> Self {
        Self::new()
    }
}

impl Ui {
    /// Reads the font, so better not one for each frame.
    pub fn new() -> Self {
        Self {
            fonts: Fonts::new(),
            memory: Memory::default(),
        }
    }

    /// Forgets the focus and how far lists are scrolled. The font stays.
    pub fn forget(&mut self) {
        self.memory = Memory::default();
    }

    /// Lays out a new tree. Do so whenever the state has changed.
    pub fn show<A: Clone>(&mut self, screen: &Screen, root: Element<A>) -> Frame<A> {
        let mut frame = Frame {
            screen: *screen,
            root: whole(screen, root),
            items: Vec::new(),
        };
        self.again(&mut frame);
        frame
    }

    fn again<A: Clone>(&mut self, frame: &mut Frame<A>) {
        frame.items = layout(&mut self.fonts, &self.memory, &frame.screen, &frame.root);
        self.memory.settle(frame);
    }

    /// The pixels of a frame.
    pub fn draw<A>(&mut self, frame: &Frame<A>) -> Picture {
        let (width, height) = (frame.screen.wide(), frame.screen.high());
        let (width, height) = (width.unsigned_abs(), height.unsigned_abs());
        draw(&mut self.fonts, width, height, &frame.draws())
    }

    /// Takes one input. The frame changes with it, for example when it scrolls, so draw it again. If there is an
    /// action, let the owner do it and show the new tree before the next input.
    pub fn input<A: Clone>(&mut self, frame: &mut Frame<A>, input: Input) -> Option<A> {
        let before = self.memory.clone();
        let action = match input {
            Input::Down { x, y } => {
                let on = self.target(frame, x, y);
                self.memory.press = Some(Press {
                    on,
                    beside: on.is_none(),
                    from: y,
                    at: y,
                    list: None,
                });
                None
            }
            Input::Move { x, y } => {
                self.drag(frame, x, y);
                None
            }
            Input::Up { x, y } => self.up(frame, x, y),
            Input::Cancel => {
                self.memory.press = None;
                None
            }
            Input::Wheel { x, y, by } => {
                if let Some(list) = frame.hit(x, y).and_then(|hit| list_around(frame, hit)) {
                    self.scroll(frame, list, by);
                }
                None
            }
            Input::Text(text) => self.type_text(frame, &text).ok().map(|typed| typed.action),
            Input::Key(key) => self.key(frame, key),
        };
        if self.memory != before {
            self.again(frame);
        }
        action
    }

    /// Taps in one go, and scrolls to the element first if it has to. If it can't be tapped, nothing has changed. By
    /// position, a tap next to everything is fine. The answer has no label then.
    pub fn tap<A: Clone>(
        &mut self,
        frame: &mut Frame<A>,
        target: &Target,
    ) -> Result<Tapped<A>, ScreenProblem> {
        let (x, y) = match target {
            Target::Label(label) | Target::WithRole { label, .. } => {
                let role = match target {
                    Target::WithRole { role, .. } => Some(*role),
                    _ => None,
                };
                let index = frame.search_to_tap(label, role)?;
                if frame.items.get(index).is_some_and(|item| !item.enabled) {
                    return Err(ScreenProblem::Disabled {
                        label: label.clone(),
                    });
                }
                self.reach(frame, index)?
            }
            Target::At { x, y } => {
                if !(0..frame.screen.wide()).contains(x) || !(0..frame.screen.high()).contains(y) {
                    return Err(ScreenProblem::Outside {
                        width: frame.screen.wide().unsigned_abs(),
                        height: frame.screen.high().unsigned_abs(),
                    });
                }
                (*x, *y)
            }
        };
        let on = self.target(frame, x, y);
        let on = on.and_then(|id| frame.items.iter().find(|item| item.id == id));
        let label = on.map(|item| item.label.clone());
        self.input(frame, Input::Down { x, y });
        let action = self.input(frame, Input::Up { x, y });
        Ok(Tapped {
            label,
            x,
            y,
            action,
        })
    }

    /// What is tapped if the finger that is down goes up here. `None` if that is no tap, as it scrolled, or no finger is
    /// down. `Some(None)` is a tap on nothing. For whoever tells others of each tap: ask before [`Input::Up`].
    pub fn would_tap<A>(&self, frame: &Frame<A>, x: i32, y: i32) -> Option<Option<NodeId>> {
        let press = self.memory.press.as_ref()?;
        if press.list.is_some() {
            return None;
        }
        if press.beside {
            return Some(None);
        }
        let id = press
            .on
            .filter(|id| self.target(frame, x, y) == Some(*id))?;
        let index = frame.items.iter().position(|item| item.id == id)?;
        Some(Some(number(index)))
    }

    /// Types into the field that is ready for it. While something lies on top of it, it takes nothing, but keeps the
    /// focus.
    pub fn type_text<A>(&self, frame: &Frame<A>, text: &str) -> Result<Typed<A>, ScreenProblem> {
        let index = frame.focus().ok_or(ScreenProblem::NoField)?;
        let item = frame.items.get(index).ok_or(ScreenProblem::NoField)?;
        let Reacts::Field { change, .. } = &item.reacts else {
            return Err(ScreenProblem::NoField);
        };
        if !frame.takes_keys(index) {
            return Err(frame.why_not(index, &frame.look(index)));
        }
        let mut value = item.value.clone().unwrap_or_default();
        value.extend(text.chars().filter(|c| !c.is_control()));
        Ok(Typed {
            into: item.label.clone(),
            action: change(value.clone()),
            value,
        })
    }

    /// Scrolls to an element and says where to tap it. Scrolls nothing if that wouldn't help.
    fn reach<A: Clone>(
        &mut self,
        frame: &mut Frame<A>,
        index: usize,
    ) -> Result<(i32, i32), ScreenProblem> {
        let view = frame.look(index);
        let spot = frame.spot(index, &view);
        let spot = spot.ok_or_else(|| frame.why_not(index, &view))?;
        let offsets = frame.offsets(&view);
        if !offsets.is_empty() {
            for (list, offset) in offsets {
                self.scroll_to(frame, list, offset);
            }
            self.again(frame);
        }
        Ok(spot)
    }

    /// What can be tapped at this position now.
    fn target<A>(&self, frame: &Frame<A>, x: i32, y: i32) -> Option<Id> {
        let item = frame.items.get(frame.reacting(frame.hit(x, y)?)?)?;
        item.enabled.then_some(item.id)
    }

    fn up<A: Clone>(&mut self, frame: &Frame<A>, x: i32, y: i32) -> Option<A> {
        let press = self.memory.press.take()?;
        if press.list.is_some() {
            return None;
        }
        if press.beside {
            self.leave(frame);
            return None;
        }
        let id = press.on?;
        if self.target(frame, x, y) != Some(id) {
            return None;
        }
        let item = frame.items.iter().find(|item| item.id == id)?;
        match &item.reacts {
            Reacts::Button(action) => Some(action.clone()),
            Reacts::Field { .. } => {
                self.memory.focus = Some(id);
                None
            }
            Reacts::No => None,
        }
    }

    /// Takes the focus away, unless it is covered. Then it waits until what lies on top is gone.
    fn leave<A>(&mut self, frame: &Frame<A>) {
        if frame.ready().is_some() {
            self.memory.focus = None;
        }
    }

    fn drag<A>(&mut self, frame: &Frame<A>, x: i32, y: i32) {
        let Some(press) = &mut self.memory.press else {
            return;
        };
        if press.list.is_none()
            && i64::from(y).abs_diff(i64::from(press.from))
                > u64::from(frame.screen.px(SLOP).unsigned_abs())
        {
            let list = frame
                .hit(x, press.from)
                .and_then(|hit| list_around(frame, hit));
            press.list = list.and_then(|list| Some(frame.items.get(list)?.id));
        }
        let by = press.at.saturating_sub(y);
        press.at = y;
        if let Some(id) = press.list
            && let Some(list) = frame.items.iter().position(|item| item.id == id)
        {
            self.scroll(frame, list, by);
        }
    }

    fn scroll<A>(&mut self, frame: &Frame<A>, list: usize, by: i32) {
        if let Some(scroll) = frame.items.get(list).and_then(|item| item.scroll) {
            self.scroll_to(frame, list, scroll.offset.saturating_add(by));
        }
    }

    pub(crate) fn scroll_to<A>(&mut self, frame: &Frame<A>, list: usize, offset: i32) {
        if let Some(item) = frame.items.get(list)
            && let Some(scroll) = item.scroll
        {
            let offset = offset.clamp(0, scroll.range);
            self.memory.scrolled.insert(item.id, offset);
        }
    }

    fn key<A: Clone>(&mut self, frame: &mut Frame<A>, key: Key) -> Option<A> {
        let focused = frame.ready();
        match key {
            Key::Escape => self.leave(frame),
            Key::Tab | Key::BackTab => {
                let can = frame.can_be_used();
                let at = focused.and_then(|index| can.iter().position(|other| *other == index));
                let next = match (key, at) {
                    (Key::Tab, Some(at)) => can.get(at + 1).or(can.first()),
                    (Key::Tab, None) => can.first(),
                    (_, Some(at)) => at.checked_sub(1).and_then(|at| can.get(at)).or(can.last()),
                    (_, None) => can.last(),
                };
                if let Some(next) = next {
                    self.memory.focus = frame.items.get(*next).map(|item| item.id);
                    // Only what can be reached is among them.
                    self.reach(frame, *next).ok();
                }
            }
            Key::Enter => {
                return match &frame.items.get(focused?)?.reacts {
                    Reacts::Button(action) => Some(action.clone()),
                    Reacts::Field { submit, .. } => submit.clone(),
                    Reacts::No => None,
                };
            }
            Key::Backspace => {
                let item = frame.items.get(focused?)?;
                let Reacts::Field { change, .. } = &item.reacts else {
                    return None;
                };
                let mut value = item.value.clone()?;
                value.pop()?;
                return Some(change(value));
            }
        }
        None
    }
}

/// The nearest list around this that can be scrolled.
fn list_around<A>(frame: &Frame<A>, index: usize) -> Option<usize> {
    frame.around(index).find(|index| {
        let item = frame.items.get(*index);
        item.and_then(|item| item.scroll)
            .is_some_and(|scroll| scroll.range > 0)
    })
}
