//! Where everything in the window is. All numbers are independent of the scale.
use serde::{Deserialize, Serialize};
use smooth_shapes::{rect, Rect};
use std::ops::Range;

pub const TITLE: f32 = 54.0;
pub const TOP: f32 = 108.0;
pub const STATUS: f32 = 36.0;
const NAV: f32 = 224.0;
const SIDE: f32 = 304.0;
pub const RADIUS: f32 = 18.0;
pub const SMALLEST: (f32, f32) = (640.0, 420.0);

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Frame {
    pub top: Rect,
    pub nav: Rect,
    pub main: Rect,
    pub side: Rect,
    pub status: Rect,
}

impl Frame {
    /// Narrow windows give up the preview first, then the places on the left.
    pub fn of(w: f32, h: f32, preview: bool) -> Self {
        let body = (h - TOP - STATUS).max(0.0);
        let nav = if w >= 760.0 { NAV } else { 0.0 };
        let side = if preview && w - nav >= SIDE + 420.0 {
            SIDE
        } else {
            0.0
        };
        Self {
            top: rect(0.0, 0.0, w, TOP),
            nav: rect(0.0, TOP, nav, body),
            main: rect(nav, TOP, (w - nav - side).max(0.0), body),
            side: rect(w - side, TOP, side, body),
            status: rect(0.0, h - STATUS, w, STATUS),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum View {
    #[default]
    List,
    Grid,
}

/// The rows or tiles of a list, seen through a window of `w` × `h`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rows {
    pub view: View,
    pub w: f32,
    pub h: f32,
    pub count: usize,
}

const PAD: f32 = 14.0;
pub const HEADER: f32 = 44.0;
const ROW: f32 = 44.0;
const ROW_STEP: f32 = 46.0;
const TILE_H: f32 = 158.0;
const TILE_GAP: f32 = 6.0;
/// Room for the bar with the actions, so it never hides the last file.
const BELOW: f32 = 86.0;

impl Rows {
    pub fn columns(&self) -> usize {
        match self.view {
            View::List => 1,
            View::Grid => (((self.w - 2.0 * PAD + TILE_GAP) / 146.0).floor() as usize).max(2),
        }
    }
    /// The part that does not scroll.
    pub fn top(&self) -> f32 {
        match self.view {
            View::List => HEADER,
            View::Grid => 0.0,
        }
    }
    fn step(&self) -> f32 {
        match self.view {
            View::List => ROW_STEP,
            View::Grid => TILE_H + TILE_GAP,
        }
    }
    fn lead(&self) -> f32 {
        match self.view {
            View::List => HEADER,
            View::Grid => PAD,
        }
    }
    pub fn room(&self) -> f32 {
        let lines = self.count.div_ceil(self.columns()) as f32;
        (self.lead() + lines * self.step() + BELOW - self.h).max(0.0)
    }
    pub fn place(&self, i: usize, scroll: f32) -> Rect {
        let columns = self.columns();
        let y = self.lead() + (i / columns) as f32 * self.step() - scroll;
        let w = self.w - 2.0 * PAD;
        match self.view {
            View::List => rect(PAD, y, w, ROW),
            View::Grid => {
                let tile = (w - (columns - 1) as f32 * TILE_GAP) / columns as f32;
                rect(
                    PAD + (i % columns) as f32 * (tile + TILE_GAP),
                    y,
                    tile,
                    TILE_H,
                )
            }
        }
    }
    pub fn seen(&self, scroll: f32) -> Range<usize> {
        self.between(scroll + self.top(), scroll + self.h)
    }
    fn between(&self, from: f32, to: f32) -> Range<usize> {
        let line = |y: f32| ((y - self.lead()) / self.step()).floor().max(0.0) as usize;
        let columns = self.columns();
        let first = (line(from) * columns).min(self.count);
        let last = ((line(to) + 1) * columns).min(self.count);
        first..last
    }
    pub fn at(&self, x: f32, y: f32, scroll: f32) -> Option<usize> {
        if y < self.top() || y >= self.h {
            return None;
        }
        self.between(y + scroll, y + scroll)
            .find(|i| self.place(*i, scroll).contains(x, y))
    }
    /// Everything a rubber band touches; it is given in the coordinates of the whole list.
    pub fn touched(&self, band: Rect) -> Vec<usize> {
        self.between(band.y, band.bottom())
            .filter(|i| {
                let r = self.place(*i, 0.0);
                r.x < band.right()
                    && r.right() > band.x
                    && r.y < band.bottom()
                    && r.bottom() > band.y
            })
            .collect()
    }
    /// Scrolls just far enough to show an entry.
    pub fn reveal(&self, i: usize, scroll: f32) -> f32 {
        let r = self.place(i, 0.0);
        let low = r.y - self.top() - 4.0;
        let high = r.bottom() - self.h + 4.0;
        // The action bar may lie over the last lines.
        let high = high + if self.h > 320.0 { BELOW - 12.0 } else { 0.0 };
        scroll.max(high).min(low).clamp(0.0, self.room())
    }
    pub fn page(&self) -> usize {
        let lines = ((self.h - self.top()) / self.step()).floor().max(1.0) as usize;
        lines * self.columns()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: Rows = Rows {
        view: View::List,
        w: 832.0,
        h: 684.0,
        count: 1000,
    };
    const GRID: Rows = Rows {
        view: View::Grid,
        w: 832.0,
        h: 684.0,
        count: 23,
    };

    #[test]
    fn narrow_windows_drop_the_sides() {
        let wide = Frame::of(1360.0, 828.0, true);
        assert_eq!(
            (wide.nav.w, wide.main.w, wide.side.w),
            (224.0, 832.0, 304.0)
        );
        assert_eq!(wide.status.bottom(), 828.0);
        assert_eq!(Frame::of(1360.0, 828.0, false).side.w, 0.0);
        assert_eq!(Frame::of(900.0, 600.0, true).side.w, 0.0);
        assert_eq!(Frame::of(640.0, 420.0, true).nav.w, 0.0);
    }

    #[test]
    fn a_point_finds_the_entry_drawn_there() {
        for rows in [LIST, GRID] {
            for scroll in [0.0, 37.0] {
                for i in rows.seen(scroll) {
                    let r = rows.place(i, scroll);
                    if r.cy() > rows.top() && r.cy() < rows.h {
                        assert_eq!(rows.at(r.cx(), r.cy(), scroll), Some(i));
                    }
                }
            }
        }
        assert_eq!(LIST.at(100.0, 20.0, 500.0), None, "the header");
        assert_eq!(LIST.at(2.0, 60.0, 0.0), None, "beside the rows");
    }

    #[test]
    fn only_what_is_seen_is_drawn() {
        let seen = LIST.seen(4600.0);
        assert!(seen.len() <= 16, "{seen:?}");
        assert!(seen.contains(&100));
        assert_eq!(GRID.columns(), 5);
        assert_eq!(GRID.seen(0.0), 0..23);
        assert!(Rows { count: 0, ..LIST }.seen(0.0).is_empty());
    }

    #[test]
    fn an_entry_is_brought_into_view() {
        assert_eq!(LIST.reveal(3, 0.0), 0.0, "already there");
        for i in [0, 40, 999] {
            let scroll = LIST.reveal(i, 2000.0);
            let r = LIST.place(i, scroll);
            assert!(r.y >= HEADER - 0.01 && r.bottom() <= LIST.h, "{i}: {r:?}");
        }
        assert_eq!(Rows { count: 3, ..LIST }.room(), 0.0);
    }

    #[test]
    fn a_rubber_band_takes_what_it_touches() {
        let band = rect(20.0, HEADER + ROW_STEP * 2.0 + 5.0, 50.0, ROW_STEP);
        assert_eq!(LIST.touched(band), [2, 3]);
        assert_eq!(GRID.touched(rect(0.0, 0.0, 180.0, 200.0)), [0, 1, 5, 6]);
    }
}
