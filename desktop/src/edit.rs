//! Annotations in source image pixels, and their undo history.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Area {
    pub fn of(width: u32, height: u32) -> Self {
        Self {
            x: 0.,
            y: 0.,
            width: width as f32,
            height: height as f32,
        }
    }

    /// The rectangle spanned by two corners in any order.
    pub fn between(a: Point, b: Point) -> Self {
        Self {
            x: a.x.min(b.x),
            y: a.y.min(b.y),
            width: (a.x - b.x).abs(),
            height: (a.y - b.y).abs(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0. || self.height == 0.
    }

    pub fn pixels(&self) -> (u32, u32) {
        (self.width as u32, self.height as u32)
    }

    /// Maps a position given as fractions of the displayed canvas to a whole
    /// source pixel. Positions outside the canvas stop at its edge.
    pub fn locate(&self, x: f32, y: f32) -> Point {
        Point {
            x: self.x + (x.clamp(0., 1.) * self.width).round(),
            y: self.y + (y.clamp(0., 1.) * self.height).round(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Arrow,
    Rect,
    Ellipse,
    Pen,
    Text,
    Cover,
    Crop,
}

impl Tool {
    pub const ALL: [Self; 7] = [
        Self::Arrow,
        Self::Rect,
        Self::Ellipse,
        Self::Pen,
        Self::Text,
        Self::Cover,
        Self::Crop,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Arrow => "箭头",
            Self::Rect => "矩形",
            Self::Ellipse => "椭圆",
            Self::Pen => "画笔",
            Self::Text => "文字",
            Self::Cover => "遮挡",
            Self::Crop => "裁切",
        }
    }
}

/// Part of the exported image, so these do not follow the interface theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Red,
    Orange,
    Green,
    Blue,
    Black,
    White,
}

impl Color {
    pub const ALL: [Self; 6] = [
        Self::Red,
        Self::Orange,
        Self::Green,
        Self::Blue,
        Self::Black,
        Self::White,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Red => "红色",
            Self::Orange => "橙色",
            Self::Green => "绿色",
            Self::Blue => "蓝色",
            Self::Black => "黑色",
            Self::White => "白色",
        }
    }

    pub const fn rgb(self) -> u32 {
        match self {
            Self::Red => 0xed3946,
            Self::Orange => 0xffae16,
            Self::Green => 0x00a570,
            Self::Blue => 0x2676f5,
            Self::Black => 0x17191c,
            Self::White => 0xffffff,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    pub color: Color,
    pub size: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Crop(Area),
    Cover(Area),
    Arrow {
        start: Point,
        end: Point,
        ink: Ink,
    },
    Rect(Area, Ink),
    Ellipse(Area, Ink),
    Pen(Vec<Point>, Ink),
    Text {
        at: Point,
        text: String,
        /// The visible area when the label was placed. The label stays inside it.
        area: Area,
        ink: Ink,
    },
}

/// The visible part of the source after every applied crop.
pub fn frame(source: Area, edits: &[Edit]) -> Area {
    edits
        .iter()
        .rev()
        .find_map(|edit| match edit {
            Edit::Crop(area) => Some(*area),
            _ => None,
        })
        .unwrap_or(source)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    done: Vec<Edit>,
    undone: Vec<Edit>,
}

impl History {
    pub fn done(&self) -> &[Edit] {
        &self.done
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn push(&mut self, edit: Edit) {
        self.done.push(edit);
        self.undone.clear();
    }

    pub fn undo(&mut self) {
        self.undone.extend(self.done.pop());
    }

    pub fn redo(&mut self) {
        self.done.extend(self.undone.pop());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: Area = Area {
        x: 0.,
        y: 0.,
        width: 2400.,
        height: 1200.,
    };
    const CROPPED: Area = Area {
        x: 200.,
        y: 100.,
        width: 1200.,
        height: 600.,
    };

    fn arrow() -> Edit {
        Edit::Arrow {
            start: Point { x: 200., y: 300. },
            end: Point { x: 600., y: 400. },
            ink: Ink {
                color: Color::Red,
                size: 4.,
            },
        }
    }

    #[test]
    fn drag_direction_does_not_change_the_area() {
        let (a, b) = (Point { x: 1400., y: 100. }, Point { x: 200., y: 700. });
        assert_eq!(Area::between(a, b), CROPPED);
        assert_eq!(Area::between(b, a), CROPPED);
    }

    #[test]
    fn a_second_crop_uses_source_pixels_and_stops_at_the_edge() {
        // A 600 × 300 canvas scrolled to (-80, 20), dragged past its corner.
        let locate = |x: f32, y: f32| CROPPED.locate((x + 80.) / 600., (y - 20.) / 300.);
        let (start, end) = (locate(70., 70.), locate(950., 500.));
        assert_eq!(start, Point { x: 500., y: 200. });
        assert_eq!(end, Point { x: 1400., y: 700. });
        assert_eq!(Area::between(start, end).pixels(), (900, 500));
    }

    #[test]
    fn undoing_a_crop_keeps_earlier_marks() {
        let mut history = History::default();
        history.push(arrow());
        history.push(Edit::Crop(CROPPED));
        let before = history.clone();
        assert_eq!(frame(SOURCE, history.done()), CROPPED);
        history.undo();
        assert_eq!(frame(SOURCE, history.done()), SOURCE);
        assert_eq!(history.done(), [arrow()]);
        history.redo();
        assert_eq!(history, before);
    }

    #[test]
    fn a_new_mark_discards_the_redo_branch() {
        let mut history = History::default();
        history.undo();
        assert_eq!(history, History::default());
        history.push(Edit::Crop(CROPPED));
        history.undo();
        history.push(arrow());
        assert!(!history.can_redo());
        history.redo();
        assert_eq!(history.done(), [arrow()]);
    }
}
