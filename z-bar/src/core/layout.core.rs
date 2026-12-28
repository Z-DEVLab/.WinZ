use super::bar::Edge;
use serde::{Deserialize, Serialize};
use smooth_shapes::{rect, Rect};
use std::collections::BTreeMap;

pub const GAP: f32 = 10.0;
pub const MARGIN: f32 = 12.0;
pub const PANEL_GAP: f32 = 12.0;
/// How close to its place in the row a pill is drawn into it.
const MAGNET: f32 = 20.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PillId {
    Controls,
    Main,
    Usage,
}

impl PillId {
    pub const ALL: [PillId; 3] = [PillId::Controls, PillId::Main, PillId::Usage];
}

/// Where the user has put a pill: its middle, as a share of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(from = "StoredSpot")]
pub struct Spot {
    pub edge: Edge,
    pub x: f32,
    pub y: f32,
}

/// Pills could once float, without an edge.
#[derive(Deserialize)]
struct StoredSpot {
    edge: Option<Edge>,
    x: f32,
    y: f32,
}

impl From<StoredSpot> for Spot {
    fn from(StoredSpot { edge, x, y }: StoredSpot) -> Self {
        Self {
            edge: edge.unwrap_or_else(|| edge_near(x, y, (1.0, 1.0))),
            x,
            y,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub rect: Rect,
    pub edge: Edge,
}

impl Placed {
    pub fn vertical(&self) -> bool {
        self.edge.vertical()
    }
}

pub type Spots = BTreeMap<PillId, Spot>;

/// The place nearest to `want` where `len` fits between what is taken already.
pub fn free_start(want: f32, len: f32, taken: &[(f32, f32)], lo: f32, hi: f32) -> f32 {
    let last = (hi - len).max(lo);
    let fits = |at: f32| {
        at >= lo - 0.01
            && at <= last + 0.01
            && taken
                .iter()
                .all(|&(a, b)| at + len + GAP <= a + 0.01 || at >= b + GAP - 0.01)
    };
    let want = want.clamp(lo, last);
    taken
        .iter()
        .flat_map(|&(a, b)| [a - GAP - len, b + GAP])
        .chain([want])
        .filter(|&at| fits(at))
        .min_by(|a, b| (a - want).abs().total_cmp(&(b - want).abs()))
        .unwrap_or(want)
}

/// Pills without a spot stand in a row at `edge` with the apps in its middle; the others stand
/// where they were put and give way to what is there.
pub fn arrange(
    screen: (f32, f32),
    edge: Edge,
    spots: &Spots,
    size: impl Fn(PillId, bool) -> (f32, f32),
) -> [Placed; 3] {
    let mut out = [Placed {
        rect: Rect::default(),
        edge,
    }; 3];
    let along = |v: bool, (w, h): (f32, f32)| if v { h } else { w };

    let row: Vec<usize> = (0..3)
        .filter(|&i| !spots.contains_key(&PillId::ALL[i]))
        .collect();
    let v = edge.vertical();
    let sizes: Vec<_> = row.iter().map(|&i| size(PillId::ALL[i], v)).collect();
    let total: f32 =
        sizes.iter().map(|&s| along(v, s)).sum::<f32>() + GAP * row.len().saturating_sub(1) as f32;
    let full = if v { screen.1 } else { screen.0 };
    let last = (full - MARGIN - total).max(MARGIN);
    let mut at = match row.iter().position(|&i| PillId::ALL[i] == PillId::Main) {
        Some(main) => {
            let before: f32 = sizes[..main].iter().map(|&s| along(v, s) + GAP).sum();
            let start = (full - along(v, sizes[main])) / 2.0 - before;
            start.clamp(MARGIN, last)
        }
        None => (full - total) / 2.0,
    };
    for (&i, &(w, h)) in row.iter().zip(&sizes) {
        out[i].rect = on_edge(edge, at, (w, h), screen);
        at += along(v, (w, h)) + GAP;
    }

    let mut done: Vec<Rect> = row.iter().map(|&i| out[i].rect).collect();
    // The apps choose first, the others give way.
    for id in [PillId::Main, PillId::Controls, PillId::Usage] {
        let Some(spot) = spots.get(&id) else {
            continue;
        };
        let i = id as usize;
        out[i] = settle(spot, size(id, spot.edge.vertical()), screen, &done);
        done.push(out[i].rect);
    }
    out
}

fn on_edge(edge: Edge, at: f32, (w, h): (f32, f32), (sw, sh): (f32, f32)) -> Rect {
    match edge {
        Edge::Bottom => rect(at, sh - h - MARGIN, w, h),
        Edge::Top => rect(at, MARGIN, w, h),
        Edge::Left => rect(MARGIN, at, w, h),
        Edge::Right => rect(sw - w - MARGIN, at, w, h),
    }
}

fn settle(spot: &Spot, (w, h): (f32, f32), screen: (f32, f32), done: &[Rect]) -> Placed {
    let (cx, cy) = (spot.x * screen.0, spot.y * screen.1);
    let v = spot.edge.vertical();
    let along = if v { cy - h / 2.0 } else { cx - w / 2.0 };
    let start = on_edge(spot.edge, along, (w, h), screen);
    let taken: Vec<(f32, f32)> = done
        .iter()
        .filter(|d| {
            if v {
                start.x < d.right() + GAP && start.right() + GAP > d.x
            } else {
                start.y < d.bottom() + GAP && start.bottom() + GAP > d.y
            }
        })
        .map(|d| {
            if v {
                (d.y, d.bottom())
            } else {
                (d.x, d.right())
            }
        })
        .collect();
    let rect = if v {
        Rect {
            y: free_start(start.y, h, &taken, MARGIN, screen.1 - MARGIN),
            ..start
        }
    } else {
        Rect {
            x: free_start(start.x, w, &taken, MARGIN, screen.0 - MARGIN),
            ..start
        }
    };
    Placed {
        rect,
        edge: spot.edge,
    }
}

pub fn edge_near(x: f32, y: f32, (w, h): (f32, f32)) -> Edge {
    [
        (h - y, Edge::Bottom),
        (y, Edge::Top),
        (x, Edge::Left),
        (w - x, Edge::Right),
    ]
    .into_iter()
    .min_by(|a, b| a.0.total_cmp(&b.0))
    .map_or(Edge::Bottom, |(_, edge)| edge)
}

fn spot_at((x, y): (f32, f32), edge: Edge, screen: (f32, f32)) -> Spot {
    Spot {
        edge,
        x: (x / screen.0).clamp(0.0, 1.0),
        y: (y / screen.1).clamp(0.0, 1.0),
    }
}

/// How the pills stood when one of them was taken.
#[derive(Debug, Clone, PartialEq)]
pub struct Pull {
    id: PillId,
    others: Spots,
    /// Used once the apps leave the row: the others stay where they are instead of closing up.
    frozen: Spots,
    home: Placed,
}

impl Pull {
    pub fn new(
        id: PillId,
        spots: &Spots,
        screen: (f32, f32),
        place: impl Fn(&Spots) -> [Placed; 3],
    ) -> Self {
        let mut others = spots.clone();
        others.remove(&id);
        let home = place(&others)[id as usize];
        let mut frozen = others.clone();
        if id == PillId::Main {
            let now = place(spots);
            for other in [PillId::Controls, PillId::Usage] {
                let at = now[other as usize];
                frozen
                    .entry(other)
                    .or_insert_with(|| spot_at(at.rect.center_point(), at.edge, screen));
            }
        }
        Self {
            id,
            others,
            frozen,
            home,
        }
    }

    /// Where everything goes with the pill pulled to `at`: always to an edge, and back into the
    /// row when it is let go close to its place there.
    pub fn to(&self, at: (f32, f32), screen: (f32, f32)) -> Spots {
        let edge = edge_near(at.0, at.1, screen);
        let home = self.home.rect.center_point();
        let off = if edge.vertical() {
            at.1 - home.1
        } else {
            at.0 - home.0
        };
        if edge == self.home.edge && off.abs() < MAGNET {
            return self.others.clone();
        }
        let mut spots = self.frozen.clone();
        spots.insert(self.id, spot_at(at, edge, screen));
        spots
    }
}

/// A panel stands beside its pill, on the side away from the edge, and always on the screen.
pub fn panel_rect(pill: &Placed, (w, h): (f32, f32), (sw, sh): (f32, f32)) -> Rect {
    let r = pill.rect;
    let (w, h) = (w.min(sw - 2.0 * MARGIN), h.min(sh - 2.0 * MARGIN));
    let within = |v: f32, len: f32, full: f32| v.clamp(MARGIN, (full - len - MARGIN).max(MARGIN));
    let (x, y) = match pill.edge {
        Edge::Bottom => (r.cx() - w / 2.0, r.y - PANEL_GAP - h),
        Edge::Top => (r.cx() - w / 2.0, r.bottom() + PANEL_GAP),
        Edge::Left => (r.right() + PANEL_GAP, r.cy() - h / 2.0),
        Edge::Right => (r.x - PANEL_GAP - w, r.cy() - h / 2.0),
    };
    rect(within(x, w, sw), within(y, h, sh), w, h)
}

/// The point of the glass that stays while it grows out of its pill.
pub fn anchor(edge: Edge) -> (f32, f32) {
    match edge {
        Edge::Bottom => (0.5, 1.0),
        Edge::Top => (0.5, 0.0),
        Edge::Left => (0.0, 0.5),
        Edge::Right => (1.0, 0.5),
    }
}

/// How far a hidden pill slides to be past its edge.
pub fn hidden_offset(pill: &Placed, screen: (f32, f32)) -> (f32, f32) {
    const PAST: f32 = 6.0;
    let r = pill.rect;
    match pill.edge {
        Edge::Bottom => (0.0, screen.1 + PAST - r.y),
        Edge::Top => (0.0, -(r.bottom() + PAST)),
        Edge::Left => (-(r.right() + PAST), 0.0),
        Edge::Right => (screen.0 + PAST - r.x, 0.0),
    }
}

/// The line at the edge of the screen where the pointer calls a hidden bar back: along the apps
/// and what stands next to them, and a bit further so that nobody has to aim.
pub fn reveal_zone(pills: &[Placed; 3], (sw, sh): (f32, f32)) -> Rect {
    const STRIP: f32 = 3.0;
    const MORE: f32 = 120.0;
    let edge = pills[PillId::Main as usize].edge;
    let (mut from, mut to) = (f32::MAX, f32::MIN);
    for pill in pills.iter().filter(|pill| pill.edge == edge) {
        let r = pill.rect;
        let (a, b) = if edge.vertical() {
            (r.y, r.bottom())
        } else {
            (r.x, r.right())
        };
        (from, to) = (from.min(a), to.max(b));
    }
    let from = (from - MORE).max(0.0);
    let to = (to + MORE).min(if edge.vertical() { sh } else { sw });
    match edge {
        Edge::Bottom => rect(from, sh - STRIP, to - from, STRIP),
        Edge::Top => rect(from, 0.0, to - from, STRIP),
        Edge::Left => rect(0.0, from, STRIP, to - from),
        Edge::Right => rect(sw - STRIP, from, STRIP, to - from),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (f32, f32) = (1600.0, 900.0);

    fn size(id: PillId, vertical: bool) -> (f32, f32) {
        let long = match id {
            PillId::Controls => 400.0,
            PillId::Main => 500.0,
            PillId::Usage => 220.0,
        };
        if vertical {
            (60.0, long * 0.6)
        } else {
            (long, 50.0)
        }
    }

    fn apart(all: &[Placed; 3]) -> bool {
        let r: Vec<Rect> = all.iter().map(|p| p.rect).collect();
        [(0, 1), (0, 2), (1, 2)].iter().all(|&(a, b)| {
            r[a].right() + GAP <= r[b].x + 0.1
                || r[b].right() + GAP <= r[a].x + 0.1
                || r[a].bottom() + GAP <= r[b].y + 0.1
                || r[b].bottom() + GAP <= r[a].y + 0.1
        })
    }

    fn inside(all: &[Placed; 3]) -> bool {
        all.iter().all(|p| {
            p.rect.x >= 0.0
                && p.rect.y >= 0.0
                && p.rect.right() <= SCREEN.0
                && p.rect.bottom() <= SCREEN.1
        })
    }

    #[test]
    fn the_apps_stand_in_the_middle_of_every_edge() {
        for edge in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right] {
            let all = arrange(SCREEN, edge, &Spots::new(), size);
            assert!(apart(&all) && inside(&all), "{edge:?} {all:?}");
            let apps = all[PillId::Main as usize].rect;
            let off = if edge.vertical() {
                apps.cy() - SCREEN.1 / 2.0
            } else {
                apps.cx() - SCREEN.0 / 2.0
            };
            assert!(off.abs() < 0.1, "{edge:?} {off}");
            assert_eq!(all[0].vertical(), edge.vertical());
        }
    }

    #[test]
    fn the_apps_only_leave_the_middle_when_the_others_need_the_room() {
        let wide = |id: PillId, _: bool| match id {
            PillId::Controls => (700.0, 50.0),
            PillId::Main => (500.0, 50.0),
            PillId::Usage => (200.0, 50.0),
        };
        let all = arrange(SCREEN, Edge::Bottom, &Spots::new(), wide);
        assert!(apart(&all) && inside(&all), "{all:?}");
        assert!((all[0].rect.x - MARGIN).abs() < 0.1, "{all:?}");
    }

    #[test]
    fn moving_another_pill_away_leaves_the_apps_in_the_middle() {
        let spots = Spots::from([(
            PillId::Controls,
            Spot {
                edge: Edge::Top,
                x: 0.1,
                y: 0.0,
            },
        )]);
        let all = arrange(SCREEN, Edge::Bottom, &spots, size);
        assert!((all[1].rect.cx() - SCREEN.0 / 2.0).abs() < 0.1, "{all:?}");
        assert!(apart(&all));
    }

    #[test]
    fn pills_put_on_the_same_spot_make_room() {
        for edge in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right] {
            let spot = Spot {
                edge,
                x: 0.5,
                y: 0.5,
            };
            let spots = Spots::from([(PillId::Controls, spot), (PillId::Usage, spot)]);
            let all = arrange(SCREEN, Edge::Bottom, &spots, size);
            assert!(apart(&all) && inside(&all), "{edge:?} {all:?}");
        }
    }

    #[test]
    fn a_pill_in_a_corner_does_not_cover_the_row() {
        let spots = Spots::from([(
            PillId::Usage,
            Spot {
                edge: Edge::Left,
                x: 0.0,
                y: 1.0,
            },
        )]);
        let wide = |id: PillId, v: bool| {
            if id == PillId::Main && !v {
                (1130.0, 50.0)
            } else {
                size(id, v)
            }
        };
        let all = arrange(SCREEN, Edge::Bottom, &spots, wide);
        assert!(apart(&all), "{all:?}");
    }

    #[test]
    fn a_pill_always_goes_to_the_nearest_edge() {
        assert_eq!(edge_near(800.0, 880.0, SCREEN), Edge::Bottom);
        assert_eq!(edge_near(5.0, 450.0, SCREEN), Edge::Left);
        assert_eq!(edge_near(800.0, 449.0, SCREEN), Edge::Top);
        for x in (0..=1600).step_by(40) {
            for y in (0..=900).step_by(30) {
                let spots = pull(PillId::Main).to((x as f32, y as f32), SCREEN);
                let r = arrange(SCREEN, Edge::Bottom, &spots, size)[1].rect;
                let gaps = [r.x, r.y, SCREEN.0 - r.right(), SCREEN.1 - r.bottom()];
                assert!(
                    gaps.iter().any(|gap| (gap - MARGIN).abs() < 0.1),
                    "{x},{y} leaves the pill at {r:?}"
                );
            }
        }
    }

    fn row(spots: &Spots) -> [Placed; 3] {
        arrange(SCREEN, Edge::Bottom, spots, size)
    }

    fn pull(id: PillId) -> Pull {
        Pull::new(id, &Spots::new(), SCREEN, row)
    }

    #[test]
    fn a_pulled_pill_stays_under_the_pointer() {
        let apps = pull(PillId::Main);
        for x in 270..=1330 {
            let x = x as f32;
            let all = row(&apps.to((x, 870.0), SCREEN));
            assert!(apart(&all) && inside(&all), "{x} {all:?}");
            let at = all[PillId::Main as usize].rect.cx();
            let drawn_in = (x - 800.0).abs() < MAGNET;
            let want = if drawn_in { 800.0 } else { x };
            assert!((at - want).abs() < 0.1, "{x} leaves the apps at {at}");
        }
        for y in 165..=735 {
            let all = row(&apps.to((10.0, y as f32), SCREEN));
            assert!((all[1].rect.cy() - y as f32).abs() < 0.1, "{y}");
        }
    }

    #[test]
    fn the_others_stay_when_the_apps_leave_and_all_is_as_before_when_they_return() {
        let before = row(&Spots::new());
        let away = row(&pull(PillId::Main).to((800.0, 10.0), SCREEN));
        assert!((away[0].rect.x - before[0].rect.x).abs() < 0.1);
        assert!((away[2].rect.x - before[2].rect.x).abs() < 0.1);
        assert_eq!(pull(PillId::Main).to((805.0, 870.0), SCREEN), Spots::new());
    }

    #[test]
    fn pulling_another_pill_never_moves_the_apps() {
        for id in [PillId::Controls, PillId::Usage] {
            for x in (0..=1600).step_by(7) {
                let all = row(&pull(id).to((x as f32, 880.0), SCREEN));
                assert!(apart(&all) && inside(&all), "{x} {all:?}");
                assert!((all[1].rect.cx() - 800.0).abs() < 0.1, "{id:?} {x}");
            }
        }
    }

    #[test]
    fn a_pill_that_was_left_floating_comes_to_an_edge() {
        let read = |raw: &str| serde_json::from_str::<Spot>(raw).expect("spot");
        assert_eq!(
            read(r#"{"edge":null,"x":0.68,"y":0.85}"#).edge,
            Edge::Bottom
        );
        assert_eq!(read(r#"{"edge":null,"x":0.1,"y":0.4}"#).edge, Edge::Left);
        assert_eq!(read(r#"{"edge":"top","x":0.1,"y":0.4}"#).edge, Edge::Top);
    }

    #[test]
    fn a_hidden_bar_is_off_the_screen_and_called_back_at_its_own_edge() {
        for edge in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right] {
            let pills = arrange(SCREEN, edge, &Spots::new(), size);
            let hidden = pills.map(|pill| {
                let (dx, dy) = hidden_offset(&pill, SCREEN);
                Placed {
                    rect: pill.rect.offset(dx, dy),
                    ..pill
                }
            });
            for r in hidden.map(|pill| pill.rect) {
                assert!(
                    r.x >= SCREEN.0 || r.right() <= 0.0 || r.y >= SCREEN.1 || r.bottom() <= 0.0,
                    "{edge:?} can still be seen"
                );
            }
            let zone = reveal_zone(&hidden, SCREEN);
            assert_eq!(zone, reveal_zone(&pills, SCREEN));
            assert!(zone.x >= 0.0 && zone.right() <= SCREEN.0);
            assert!(zone.y >= 0.0 && zone.bottom() <= SCREEN.1);
            for r in pills.map(|pill| pill.rect) {
                let above = if edge.vertical() {
                    zone.y <= r.y && zone.bottom() >= r.bottom()
                } else {
                    zone.x <= r.x && zone.right() >= r.right()
                };
                assert!(above, "{edge:?} {zone:?} misses {r:?}");
            }
        }
    }

    #[test]
    fn pills_at_other_edges_do_not_call_the_bar_back() {
        let aside = Spot {
            edge: Edge::Left,
            x: 0.0,
            y: 0.5,
        };
        let spots = Spots::from([(PillId::Usage, aside)]);
        let pills = arrange(SCREEN, Edge::Bottom, &spots, size);
        let zone = reveal_zone(&pills, SCREEN);
        let last = pills[PillId::Main as usize].rect.right();
        assert!((zone.right() - last - 120.0).abs() < 0.1, "{zone:?}");
        assert!(zone.y > SCREEN.1 - 4.0);
    }

    #[test]
    fn panels_stay_on_the_screen_and_off_their_pill() {
        for edge in [Edge::Bottom, Edge::Top, Edge::Left, Edge::Right] {
            for pill in arrange(SCREEN, edge, &Spots::new(), size) {
                let r = panel_rect(&pill, (800.0, 560.0), SCREEN);
                assert!(
                    r.x >= 0.0 && r.right() <= SCREEN.0 && r.y >= 0.0 && r.bottom() <= SCREEN.1
                );
                let p = pill.rect;
                assert!(
                    r.bottom() <= p.y || r.y >= p.bottom() || r.x >= p.right() || r.right() <= p.x,
                    "{edge:?} covers its pill"
                );
            }
        }
        let small = panel_rect(
            &arrange((800.0, 500.0), Edge::Bottom, &Spots::new(), size)[1],
            (900.0, 700.0),
            (800.0, 500.0),
        );
        assert!(small.w <= 800.0 && small.h <= 500.0);
    }
}
