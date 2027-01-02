//! Rectangles to calculate with. Sizes are never negative, and nothing overflows.
use sim_api::Rect;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Area {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Area {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        let (w, h) = (w.max(0), h.max(0));
        Self { x, y, w, h }
    }

    pub fn pixel(x: i32, y: i32) -> Self {
        Self::new(x, y, 1, 1)
    }

    pub fn right(self) -> i32 {
        self.x.saturating_add(self.w)
    }

    pub fn bottom(self) -> i32 {
        self.y.saturating_add(self.h)
    }

    /// Without this much at the top, right, bottom and left. If that is too much, nothing is left, but it
    /// still lies inside.
    pub fn without(self, [top, right, bottom, left]: [i32; 4]) -> Self {
        let (left, top) = (left.min(self.w), top.min(self.h));
        Self::new(
            self.x.saturating_add(left),
            self.y.saturating_add(top),
            self.w.saturating_sub(left).saturating_sub(right),
            self.h.saturating_sub(top).saturating_sub(bottom),
        )
    }

    /// What both have. `None` if that isn't even one pixel.
    pub fn meet(self, other: Self) -> Option<Self> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let w = self.right().min(other.right()).saturating_sub(x);
        let h = self.bottom().min(other.bottom()).saturating_sub(y);
        (w > 0 && h > 0).then_some(Self { x, y, w, h })
    }

    /// The same, moved down.
    pub fn lower(self, by: i32) -> Self {
        let y = self.y.saturating_add(by);
        Self { y, ..self }
    }

    /// How many pixels it has.
    pub fn size(self) -> i64 {
        i64::from(self.w) * i64::from(self.h)
    }

    /// What is left of it without `hole`: above, below, left and right of it.
    pub fn around(self, hole: Self) -> impl Iterator<Item = Self> {
        let whole = |x: i32, y: i32, right: i32, bottom: i32| {
            Self::new(x, y, right.saturating_sub(x), bottom.saturating_sub(y))
        };
        let parts = match self.meet(hole) {
            None => [self, Self::default(), Self::default(), Self::default()],
            Some(hole) => [
                whole(self.x, self.y, self.right(), hole.y),
                whole(self.x, hole.bottom(), self.right(), self.bottom()),
                whole(self.x, hole.y, hole.x, hole.bottom()),
                whole(hole.right(), hole.y, self.right(), hole.bottom()),
            ],
        };
        parts.into_iter().filter(|part| part.size() > 0)
    }

    pub fn holds(self, other: Self) -> bool {
        self.x <= other.x
            && self.y <= other.y
            && other.right() <= self.right()
            && other.bottom() <= self.bottom()
    }

    pub fn has(self, x: i32, y: i32) -> bool {
        (self.x..self.right()).contains(&x) && (self.y..self.bottom()).contains(&y)
    }

    pub fn middle(self) -> (i32, i32) {
        Rect::from(self).middle()
    }
}

impl From<Area> for Rect {
    fn from(area: Area) -> Self {
        Self {
            x: area.x,
            y: area.y,
            width: area.w.unsigned_abs(),
            height: area.h.unsigned_abs(),
        }
    }
}

impl From<Rect> for Area {
    fn from(rect: Rect) -> Self {
        let size = |n: u32| i32::try_from(n).unwrap_or(i32::MAX);
        Self::new(rect.x, rect.y, size(rect.width), size(rect.height))
    }
}
