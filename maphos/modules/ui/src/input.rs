//! Fingers and keys: what they do to the screen, and what the owner of the tree hears of it.
use crate::draw::{Picture, draw};
use crate::element::Element;
use crate::frame::{Frame, Screen, whole};
use crate::layout::{Id, Reacts, layout};
use crate::text::Fonts;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use sim_api::{ScreenProblem, Target};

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
    /// Nothing has the focus any more.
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
    /// What will be tapped.
    on: Option<Id>,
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

    /// Taps in one go, and scrolls to the element first if it has to.
    pub fn tap<A: Clone>(
        &mut self,
        frame: &mut Frame<A>,
        target: &Target,
    ) -> Result<Tapped<A>, ScreenProblem> {
        let outside = ScreenProblem::Outside {
            width: frame.screen.wide().unsigned_abs(),
            height: frame.screen.high().unsigned_abs(),
        };
        let (x, y) = match target {
            Target::Label(label) => self.reach(frame, label, outside)?,
            Target::At { x, y } => {
                if !(0..frame.screen.wide()).contains(x) || !(0..frame.screen.high()).contains(y) {
                    return Err(outside);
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

    /// Types into the field that is ready for it.
    pub fn type_text<A>(&self, frame: &Frame<A>, text: &str) -> Result<Typed<A>, ScreenProblem> {
        let item = frame.field().ok_or(ScreenProblem::NoField)?;
        let Reacts::Field { change, .. } = &item.reacts else {
            return Err(ScreenProblem::NoField);
        };
        let mut value = item.value.clone().unwrap_or_default();
        value.extend(text.chars().filter(|c| !c.is_control()));
        Ok(Typed {
            into: item.label.clone(),
            action: change(value.clone()),
            value,
        })
    }

    /// Where to tap for this label. Scrolls there if it is in a list.
    fn reach<A: Clone>(
        &mut self,
        frame: &mut Frame<A>,
        label: &str,
        outside: ScreenProblem,
    ) -> Result<(i32, i32), ScreenProblem> {
        let index = frame.search(label)?;
        let label: String = label.into();
        if frame.items.get(index).is_some_and(|item| !item.enabled) {
            return Err(ScreenProblem::Disabled { label });
        }
        self.scroll_to(frame, index);
        // Scrolling moves elements, but their number stays.
        if let Some(cover) = frame
            .covered(index)
            .and_then(|cover| frame.items.get(cover))
        {
            let by = if cover.label.is_empty() {
                alloc::format!("{:?}", cover.role).to_lowercase()
            } else {
                cover.label.clone()
            };
            return Err(ScreenProblem::Covered { label, by });
        }
        let visible = frame.items.get(index).and_then(|item| item.visible);
        visible.map(|area| area.middle()).ok_or(outside)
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
        let Some(id) = press.on else {
            // Next to everything.
            self.memory.focus = None;
            return None;
        };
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
        if let Some(item) = frame.items.get(list)
            && let Some(scroll) = item.scroll
        {
            let offset = scroll.offset.saturating_add(by).clamp(0, scroll.range);
            self.memory.scrolled.insert(item.id, offset);
        }
    }

    /// Scrolls all lists around an element so that it can be seen, the innermost first.
    fn scroll_to<A: Clone>(&mut self, frame: &mut Frame<A>, index: usize) {
        let lists: Vec<usize> = frame
            .around(index)
            .skip(1)
            .filter(|index| {
                frame
                    .items
                    .get(*index)
                    .is_some_and(|item| item.scroll.is_some())
            })
            .collect();
        for list in lists {
            let (Some(item), Some(around)) = (frame.items.get(index), frame.items.get(list)) else {
                return;
            };
            let below = item.area.bottom().saturating_sub(around.area.bottom());
            let above = item.area.y.saturating_sub(around.area.y);
            // If it is higher than the list, its top counts.
            let by = below.max(0).min(above);
            if by != 0 {
                self.scroll(frame, list, by);
                self.again(frame);
            }
        }
    }

    fn key<A: Clone>(&mut self, frame: &mut Frame<A>, key: Key) -> Option<A> {
        let focused = frame.items.iter().position(|item| item.focused);
        match key {
            Key::Escape => self.memory.focus = None,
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
                    self.scroll_to(frame, *next);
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
                let item = frame.field()?;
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
