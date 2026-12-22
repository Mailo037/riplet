//! Where the pill rests on the screen: at an edge or in a corner.
//! `src/Overlay.tsx` draws the pill at the same spot inside its window.

/// The pill grows and is dragged inside a see-through window of one fixed size. The resting
/// pill is always exactly in the middle of it, for every place on the screen. So the window
/// and the page never have to jump at the same moment when the place changes.
/// Large enough for the stage in every direction.
pub const WINDOW: (f64, f64) = (840.0, 480.0);
/// The part of the window for the grown pill and its menu, on the side away from the edge.
/// Keep it big enough for the widest and highest pill in `src/Overlay.tsx`.
const STAGE: (f64, f64) = (440.0, 260.0);
/// Space between the pill and the edge of the screen.
const EDGE: f64 = 8.0;
/// Room around the pill for its small overshoot and its shadow.
const ROOM: f64 = 8.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Dock {
    TopLeft,
    Top,
    TopRight,
    Left,
    Right,
    BottomLeft,
    #[default]
    Bottom,
    BottomRight,
}

const ALL: [(Dock, &str, (f64, f64)); 8] = [
    (Dock::TopLeft, "top-left", (0.0, 0.0)),
    (Dock::Top, "top", (0.5, 0.0)),
    (Dock::TopRight, "top-right", (1.0, 0.0)),
    (Dock::Left, "left", (0.0, 0.5)),
    (Dock::Right, "right", (1.0, 0.5)),
    (Dock::BottomLeft, "bottom-left", (0.0, 1.0)),
    (Dock::Bottom, "bottom", (0.5, 1.0)),
    (Dock::BottomRight, "bottom-right", (1.0, 1.0)),
];

impl Dock {
    pub fn parse(name: &str) -> Option<Self> {
        ALL.iter()
            .find(|entry| entry.1 == name)
            .map(|entry| entry.0)
    }

    fn entry(self) -> &'static (Dock, &'static str, (f64, f64)) {
        ALL.iter()
            .find(|entry| entry.0 == self)
            .expect("every dock is listed")
    }

    pub fn name(self) -> &'static str {
        self.entry().1
    }

    /// The pill stands upright at the left and right edge.
    pub fn upright(self) -> bool {
        matches!(self, Dock::Left | Dock::Right)
    }

    fn resting(self) -> (f64, f64) {
        if self.upright() {
            (24.0, 64.0)
        } else {
            (64.0, 24.0)
        }
    }

    /// The left top corner of the pill inside the stage.
    fn corner(self, size: (f64, f64)) -> (f64, f64) {
        let (x, y) = self.entry().2;
        (
            EDGE + (STAGE.0 - 2.0 * EDGE - size.0) * x,
            EDGE + (STAGE.1 - 2.0 * EDGE - size.1) * y,
        )
    }

    /// The left top corner of the stage inside the window.
    fn stage(self) -> (f64, f64) {
        let size = self.resting();
        let corner = self.corner(size);
        (
            (WINDOW.0 - size.0) / 2.0 - corner.0,
            (WINDOW.1 - size.1) / 2.0 - corner.1,
        )
    }

    /// The left top corner of the window, in real pixels. Part of it can lie beside the screen.
    pub fn window_position(self, area: (i32, i32, i32, i32), scale: f64) -> (i32, i32) {
        let (x, y) = self.entry().2;
        let stage = self.stage();
        let place = |start: i32, length: i32, own: f64, along: f64, inside: f64| {
            let room = f64::from(length) - own * scale;
            (f64::from(start) + room * along - inside * scale).round() as i32
        };
        (
            place(area.0, area.2, STAGE.0, x, stage.0),
            place(area.1, area.3, STAGE.1, y, stage.1),
        )
    }

    /// The pill inside its window: left, top, right, bottom.
    fn pill(self, size: (f64, f64)) -> (f64, f64, f64, f64) {
        let (stage, corner) = (self.stage(), self.corner(size));
        let (left, top) = (stage.0 + corner.0, stage.1 + corner.1);
        (left, top, left + size.0, top + size.1)
    }

    /// The part of the window that takes clicks.
    pub fn click_area(self, size: (f64, f64)) -> (f64, f64, f64, f64) {
        let (left, top, right, bottom) = self.pill(size);
        (
            (left - ROOM).max(0.0),
            (top - ROOM).max(0.0),
            (right + ROOM).min(WINDOW.0),
            (bottom + ROOM).min(WINDOW.1),
        )
    }

    /// The edge or corner that is closest to a point on the screen.
    pub fn nearest(area: (i32, i32, i32, i32), point: (i32, i32)) -> Self {
        let distance = |(x, y): (f64, f64)| {
            let dx = f64::from(area.0) + f64::from(area.2) * x - f64::from(point.0);
            let dy = f64::from(area.1) + f64::from(area.3) * y - f64::from(point.1);
            dx * dx + dy * dy
        };
        ALL.iter()
            .min_by(|a, b| distance(a.2).total_cmp(&distance(b.2)))
            .map(|entry| entry.0)
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (i32, i32, i32, i32) = (1920, 0, 2560, 1400);

    #[test]
    fn names_round_trip() {
        for (dock, name, _) in ALL {
            assert_eq!(Dock::parse(name), Some(dock));
            assert_eq!(dock.name(), name);
        }
        assert_eq!(Dock::parse("middle"), None);
    }

    #[test]
    fn a_drop_lands_on_the_closest_edge_or_corner() {
        assert_eq!(Dock::nearest(SCREEN, (3200, 1390)), Dock::Bottom);
        assert_eq!(Dock::nearest(SCREEN, (1930, 650)), Dock::Left);
        assert_eq!(Dock::nearest(SCREEN, (4470, 760)), Dock::Right);
        assert_eq!(Dock::nearest(SCREEN, (3300, 5)), Dock::Top);
        assert_eq!(Dock::nearest(SCREEN, (4400, 60)), Dock::TopRight);
        assert_eq!(Dock::nearest(SCREEN, (1950, 1380)), Dock::BottomLeft);
    }

    #[test]
    fn the_pill_keeps_the_same_space_to_every_edge() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            for (dock, _, (x, y)) in ALL {
                let size = dock.resting();
                let window = dock.window_position(SCREEN, scale);
                let pill = dock.pill(size);
                let gap = EDGE * scale;
                if x == 0.0 {
                    assert!((f64::from(window.0) + pill.0 * scale - 1920.0 - gap).abs() < 1.0);
                }
                if x == 1.0 {
                    assert!((f64::from(window.0) + pill.2 * scale - 4480.0 + gap).abs() < 1.0);
                }
                if y == 0.0 {
                    assert!((f64::from(window.1) + pill.1 * scale - gap).abs() < 1.0);
                }
                if y == 1.0 {
                    assert!((f64::from(window.1) + pill.3 * scale - 1400.0 + gap).abs() < 1.0);
                }
            }
        }
    }

    #[test]
    fn the_resting_pill_is_always_in_the_middle_of_the_window() {
        for (dock, _, _) in ALL {
            let (left, top, right, bottom) = dock.pill(dock.resting());
            assert_eq!(((left + right) / 2.0, (top + bottom) / 2.0), (420.0, 240.0));
        }
    }

    #[test]
    fn the_largest_pill_fits_into_the_window() {
        let largest = (STAGE.0 - 2.0 * EDGE, STAGE.1 - 2.0 * EDGE);
        for (dock, _, _) in ALL {
            let (left, top, right, bottom) = dock.pill(largest);
            assert!(left >= EDGE && top >= EDGE);
            assert!(right <= WINDOW.0 - EDGE && bottom <= WINDOW.1 - EDGE);
        }
    }
}
