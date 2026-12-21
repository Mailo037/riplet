//! Where the pill rests on the screen: at an edge or in a corner.
//! `src/Overlay.tsx` draws the pill at the same spot inside its window.

/// The pill grows inside a see-through window of one fixed size, so nothing jumps.
/// Keep it big enough for the widest and highest pill in `src/Overlay.tsx`.
pub const WINDOW: (f64, f64) = (440.0, 260.0);
/// Space between the pill and the edge of the screen.
const EDGE: f64 = 8.0;
/// While it is dragged the pill turns on the spot. Its centre needs this much room.
const TURN: f64 = 44.0;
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

    /// The left top corner of the window, in real pixels.
    pub fn window_position(self, area: (i32, i32, i32, i32), scale: f64) -> (f64, f64) {
        let (x, y) = self.entry().2;
        (
            f64::from(area.0) + (f64::from(area.2) - (WINDOW.0 * scale).round()) * x,
            f64::from(area.1) + (f64::from(area.3) - (WINDOW.1 * scale).round()) * y,
        )
    }

    /// The pill inside its window: left, top, right, bottom.
    fn pill(self, size: (f64, f64)) -> (f64, f64, f64, f64) {
        let (x, y) = self.entry().2;
        let left = EDGE + (WINDOW.0 - 2.0 * EDGE - size.0) * x;
        let top = EDGE + (WINDOW.1 - 2.0 * EDGE - size.1) * y;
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

    pub fn pill_centre(self, size: (f64, f64)) -> (f64, f64) {
        let (left, top, right, bottom) = self.pill(size);
        ((left + right) / 2.0, (top + bottom) / 2.0)
    }

    /// Where the page draws the centre of the pill while it is dragged.
    pub fn drag_centre(self, size: (f64, f64)) -> (f64, f64) {
        let (x, y) = self.pill_centre(size);
        (
            x.clamp(TURN, WINDOW.0 - TURN),
            y.clamp(TURN, WINDOW.1 - TURN),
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
                let size = if dock.upright() {
                    (24.0, 64.0)
                } else {
                    (64.0, 24.0)
                };
                let window = dock.window_position(SCREEN, scale);
                let pill = dock.pill(size);
                let gap = EDGE * scale;
                if x == 0.0 {
                    assert!((window.0 + pill.0 * scale - 1920.0 - gap).abs() < 1.0);
                }
                if x == 1.0 {
                    assert!((window.0 + pill.2 * scale - 4480.0 + gap).abs() < 1.0);
                }
                if y == 0.0 {
                    assert!((window.1 + pill.1 * scale - gap).abs() < 1.0);
                }
                if y == 1.0 {
                    assert!((window.1 + pill.3 * scale - 1400.0 + gap).abs() < 1.0);
                }
            }
        }
    }

    #[test]
    fn a_dragged_pill_has_room_to_turn() {
        assert_eq!(Dock::Bottom.drag_centre((64.0, 24.0)), (220.0, 216.0));
        assert_eq!(Dock::Left.drag_centre((24.0, 64.0)), (44.0, 130.0));
        assert_eq!(Dock::TopRight.drag_centre((64.0, 24.0)), (396.0, 44.0));
    }

    #[test]
    fn the_click_area_stays_inside_the_window() {
        for (dock, _, _) in ALL {
            let area = dock.click_area(WINDOW);
            assert_eq!(area, (0.0, 0.0, WINDOW.0, WINDOW.1));
        }
    }
}
