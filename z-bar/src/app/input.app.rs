//! Pointer and keyboard.
use super::{App, ANIMATE, FRAME_MS};
use crate::core::layout::{edge_near, PillId, Pull, Spots};
use crate::platform::brightness;
use crate::platform::overlay::pointer;
use crate::platform::windows::playing;
use crate::ui::kit::{Act, Hit, Panel};
use crate::ui::model::StartView;
use crate::ui::panel_start;
use smooth_shapes::{rect, Rect};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const DRAG_AFTER: f32 = 6.0;
/// Pulling this far at a locked pill is no slip of the hand.
const ASK_AFTER: f32 = 24.0;
const PEEK_AFTER: Duration = Duration::from_millis(400);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Where {
    Pill(usize),
    Page,
}

pub struct Press {
    from: (f32, f32),
    on: Where,
    act: Option<Act>,
    /// The value being pulled and the line it is pulled along, on the screen.
    pub slide: Option<(Act, Rect)>,
    /// Which pill hangs on the pointer.
    pub dragging: Option<usize>,
    pull: Option<Pull>,
    /// Where the pills go while one is pulled along the edges.
    pub spots: Option<Spots>,
    /// From the pointer to the middle of the pill, and how the pill stood when it was taken.
    grip: (f32, f32),
    stood: bool,
}

impl App {
    fn find(&self, x: f32, y: f32) -> Option<(Where, Option<usize>)> {
        let hit = |hits: &[Hit], x: f32, y: f32| hits.iter().rposition(|h| h.rect.contains(x, y));
        for (i, pill) in self.scene.pills.iter().enumerate() {
            let r = pill.placed.rect;
            if r.contains(x, y) {
                return Some((Where::Pill(i), hit(&pill.hits, x - r.x, y - r.y)));
            }
        }
        let page = self.scene.page.as_ref()?;
        let r = self.scene.panel_at;
        r.contains(x, y)
            .then(|| (Where::Page, hit(&page.hits, x - r.x, y - r.y)))
    }

    fn hit(&self, on: Where, i: usize) -> Option<&Hit> {
        match on {
            Where::Pill(pill) => self.scene.pills[pill].hits.get(i),
            Where::Page => self.scene.page.as_ref()?.hits.get(i),
        }
    }

    /// Something was painted anew under a pointer that rests.
    pub(super) fn point_again(&mut self) {
        if let Some((x, y)) = self.pointer {
            self.light_up(x, y);
        }
    }

    fn light_up(&mut self, x: f32, y: f32) {
        let (pill, page) = match self.find(x, y) {
            Some((Where::Pill(i), Some(hit))) => (Some((i, hit)), None),
            Some((Where::Page, Some(hit))) => (None, Some(hit)),
            _ => (None, None),
        };
        let _ = self.scene.hover(pill, page);
        self.name_tray(page.or(self.focus));
        if self.over_mark() {
            self.start_mark();
        }
    }

    pub(super) fn over_mark(&self) -> bool {
        let Some((x, y)) = self.pointer else {
            return false;
        };
        let Some((on, Some(i))) = self.find(x, y) else {
            return false;
        };
        matches!(on, Where::Pill(_))
            && self
                .hit(on, i)
                .is_some_and(|hit| hit.act == Act::Open(Panel::Start))
    }

    pub(super) fn pointer_moved(&mut self, x: f32, y: f32) {
        self.pointer = Some((x, y));
        if !self.watching_leave {
            self.watching_leave = true;
            self.overlay.tell_when_pointer_leaves();
        }
        if self.tucked {
            self.come_back();
            return;
        }
        let Some(press) = &mut self.press else {
            self.light_up(x, y);
            return;
        };
        if let Some((act, track)) = press.slide.clone() {
            self.slide(&act, track, x);
            return;
        }
        let way = (x - press.from.0).hypot(y - press.from.1);
        let on = press.on;
        if on == Where::Page {
            let taken = press.act.clone().filter(|_| way > DRAG_AFTER);
            let key = match &self.m.carry {
                Some(carry) => Some(carry.key.clone()),
                None => taken.and_then(|act| self.can_carry(&act)),
            };
            if let Some(key) = key {
                let _ = self.scene.hover(None, None);
                self.carry(key, x, y);
            }
            return;
        }
        if self.m.bar.locked {
            // The button that unlocks them is in there.
            if way > ASK_AFTER {
                self.press = None;
                self.overlay.capture(false);
                if self.open != Some(Panel::Quick) {
                    self.open_panel(Panel::Quick);
                }
            }
            return;
        }
        if press.dragging.is_none() && way > DRAG_AFTER {
            if let Where::Pill(i) = on {
                let pull = Pull::new(PillId::ALL[i], &self.spots(), self.scene.area(), |spots| {
                    self.plan(spots).0
                });
                if let Some(press) = &mut self.press {
                    press.dragging = Some(i);
                    press.pull = Some(pull);
                }
                self.close_panel(false);
                let _ = self.scene.hover(None, None);
                let _ = self.scene.raise(i);
            }
        }
        if self.press.as_ref().is_some_and(|p| p.dragging.is_some()) {
            self.drag(x, y);
        }
    }

    /// The pill runs along the edges of the screen and the others give way.
    fn drag(&mut self, x: f32, y: f32) {
        let Some(press) = &self.press else { return };
        let (mut at, grip) = ((x, y), press.grip);
        let screen = self.scene.area();
        let upright = edge_near(x, y, screen).vertical();
        // A pill that has turned hangs on the pointer by its middle.
        if upright == press.stood {
            if upright {
                at.1 += grip.1;
            } else {
                at.0 += grip.0;
            }
        }
        let Some(spots) = press.pull.as_ref().map(|pull| pull.to(at, screen)) else {
            return;
        };
        if let Some(press) = &mut self.press {
            if press.spots.as_ref() == Some(&spots) {
                return;
            }
            press.spots = Some(spots);
        }
        self.lay_out(self.scene.motion.follow());
    }

    fn slide(&mut self, act: &Act, track: Rect, x: f32) {
        let value = ((x - track.x) / track.w).clamp(0.0, 1.0);
        match act {
            Act::Volume => self.set_audio(value),
            Act::Brightness => {
                self.m.brightness = Some(value);
                if self.light.put(value) {
                    let newest = self.light.clone();
                    self.services.run(move |_| {
                        if let Some(value) = newest.take() {
                            brightness::set(value);
                        }
                    });
                }
                self.page_stale = true;
            }
            _ => {}
        }
    }

    pub(super) fn pointer_down(&mut self, x: f32, y: f32) {
        self.pointer = Some((x, y));
        let Some((on, hit)) = self.find(x, y) else {
            return;
        };
        self.overlay.capture(true);
        let origin = match on {
            Where::Pill(i) => self.scene.pills[i].placed.rect,
            Where::Page => self.scene.panel_at,
        };
        let hit = hit.and_then(|i| self.hit(on, i)).cloned();
        let slide = hit
            .as_ref()
            .and_then(|h| Some((h.act.clone(), h.track?.offset(origin.x, origin.y))));
        self.press = Some(Press {
            from: (x, y),
            on,
            act: hit.map(|h| h.act),
            slide: slide.clone(),
            dragging: None,
            pull: None,
            spots: None,
            grip: (origin.cx() - x, origin.cy() - y),
            stood: matches!(on, Where::Pill(i) if self.scene.pills[i].placed.vertical()),
        });
        if let Some((act, track)) = slide {
            self.slide(&act, track, x);
        }
    }

    pub(super) fn pointer_up(&mut self, x: f32, y: f32) {
        self.pointer = Some((x, y));
        let Some(press) = self.press.take() else {
            return;
        };
        self.overlay.capture(false);
        if self.m.carry.is_some() {
            self.put_down();
            return;
        }
        if press.dragging.is_some() {
            if let Some(spots) = press.spots {
                self.drop_pill(spots);
            }
            return;
        }
        if press.slide.is_some() {
            return;
        }
        let under = self.find(x, y);
        let same = under
            .and_then(|(on, hit)| self.hit(on, hit?))
            .map(|hit| hit.act.clone())
            .filter(|act| Some(act) == press.act.as_ref());
        if let Some(act) = same {
            self.act(act);
        }
    }

    fn drop_pill(&mut self, spots: Spots) {
        let free = !spots.is_empty();
        self.saved.spots = spots;
        self.save_state();
        self.set_layout(free);
        self.lay_out(self.scene.motion.panel());
        self.point_again();
    }

    /// The pointer was taken away while a button was down.
    pub(super) fn press_lost(&mut self) {
        self.page_stale |= self.m.carry.take().is_some();
        if self.press.take().is_some_and(|p| p.dragging.is_some()) {
            self.lay_out(self.scene.motion.panel());
        }
    }

    pub(super) fn right_click(&mut self, x: f32, y: f32) {
        let Some((on, hit)) = self.find(x, y) else {
            return;
        };
        let alt = hit
            .and_then(|i| self.hit(on, i))
            .and_then(|hit| hit.alt.clone());
        match (alt, on) {
            (Some(act), _) => self.act(act),
            (None, Where::Pill(_)) => self.act(Act::Open(Panel::Settings)),
            (None, Where::Page) => {}
        }
    }

    pub(super) fn pointer_left(&mut self) {
        self.watching_leave = false;
        self.pointer = None;
        let _ = self.scene.hover(None, None);
        self.name_tray(self.focus);
    }

    /// `notches`: up is positive.
    pub(super) fn wheel(&mut self, x: f32, y: f32, notches: f32) {
        match self.find(x, y) {
            Some((Where::Page, _)) => {
                let room = self.m.scroll_room.get();
                self.scroll_to = (self.scroll_to - notches * 108.0).clamp(0.0, room);
                self.overlay.timer(ANIMATE, Some(FRAME_MS));
            }
            Some((Where::Pill(i), _)) => match PillId::ALL[i] {
                PillId::Main => {
                    let last = self.m.apps.len().saturating_sub(1);
                    let next = self.m.first_app as f32 - notches.signum();
                    self.m.first_app = (next.max(0.0) as usize).min(last);
                    self.pills_stale = true;
                }
                PillId::Controls => {
                    if let Some(audio) = self.m.audio {
                        self.set_audio((audio.level + notches * 0.02).clamp(0.0, 1.0));
                    }
                }
                PillId::Usage => {}
            },
            None => {}
        }
    }

    fn come_back(&mut self) {
        self.tucked = false;
        self.outside_since = None;
        self.overlay.stay_on_top();
        self.lay_out(self.scene.motion.emerge(1.0));
    }

    /// Over a film or a game the pointer has to stay at the edge for a moment.
    fn peek(&mut self, at_edge: bool) {
        if !at_edge || playing() {
            self.at_edge_since = None;
            return;
        }
        let since = *self.at_edge_since.get_or_insert_with(Instant::now);
        if since.elapsed() >= PEEK_AFTER {
            self.at_edge_since = None;
            self.peek = true;
            self.overlay.show(true);
            self.watch();
            self.come_back();
        }
    }

    /// Slides away when nobody needs it, and comes back when the pointer is at its edge.
    pub(super) fn maybe_tuck(&mut self) {
        let area = self.area();
        let (px, py) = pointer();
        let x = (px - area.left) as f32 / self.scene.scale;
        let y = (py - area.top) as f32 / self.scene.scale;
        let at_edge = self.edge_zone().contains(x, y);
        if self.away() {
            self.peek(at_edge);
            return;
        }
        if self.tucked {
            if at_edge {
                self.come_back();
            }
            return;
        }
        let stays = !self.m.bar.auto_hide && !self.peek;
        if stays || self.open.is_some() || self.press.is_some() {
            self.outside_since = None;
            return;
        }
        let near = self.scene.pills.iter().any(|pill| {
            let r = pill.placed.rect.inset(-14.0, -14.0);
            r.contains(x, y)
        });
        if near || at_edge {
            self.outside_since = None;
            return;
        }
        let since = *self.outside_since.get_or_insert_with(Instant::now);
        if since.elapsed() >= self.m.bar.hide_after {
            self.outside_since = None;
            self.tucked = self.m.bar.auto_hide;
            self.lay_out(self.scene.motion.sink());
            if std::mem::take(&mut self.peek) {
                self.overlay.show(false);
                self.watch();
            }
        }
    }

    pub(super) fn typed(&mut self, c: char) {
        let Some(kind) = self.open.filter(|kind| kind.has_field()) else {
            return;
        };
        if kind == Panel::Start && self.typed_in_start(c) {
            return;
        }
        if !write(&mut self.m.query, c, 60) {
            return;
        }
        self.m.scroll = 0.0;
        self.scroll_to = 0.0;
        self.set_focus(None);
        self.page_stale = true;
    }

    pub(super) fn set_focus(&mut self, hit: Option<usize>) {
        self.focus = hit;
        let _ = self.scene.focus(hit);
        self.name_tray(hit);
    }

    /// Returns false for keys that mean nothing here.
    pub(super) fn key(&mut self, key: VIRTUAL_KEY) -> bool {
        if self.open.is_none() {
            return false;
        }
        match key {
            VK_ESCAPE if self.start_back() => {}
            VK_ESCAPE if !self.m.query.is_empty() => {
                self.m.query.clear();
                self.set_focus(None);
                self.page_stale = true;
            }
            VK_ESCAPE => self.close_panel(true),
            VK_TAB if crate::platform::keys::down(VK_SHIFT) => self.step(-1),
            VK_TAB => self.step(1),
            VK_DOWN => self.walk(0.0, 1.0),
            VK_UP => self.walk(0.0, -1.0),
            VK_RIGHT => self.walk(1.0, 0.0),
            VK_LEFT => self.walk(-1.0, 0.0),
            VK_RETURN => self.enter(),
            VK_APPS => {
                let chosen = self.focus.and_then(|i| self.hits().get(i));
                if let Some(act) = chosen.and_then(|hit| hit.alt.clone()) {
                    self.act(act);
                }
            }
            _ => return false,
        }
        true
    }

    fn hits(&self) -> &[Hit] {
        self.scene.page.as_ref().map_or(&[], |page| &page.hits)
    }

    fn step(&mut self, by: isize) {
        let n = self.hits().len() as isize;
        if n > 0 {
            let start = if by > 0 { -1 } else { 0 };
            let at = self.focus.map_or(start, |i| i as isize);
            self.set_focus(Some((at + by).rem_euclid(n) as usize));
        }
    }

    /// To the nearest thing in a direction. On a slider, left and right change the value.
    fn walk(&mut self, dx: f32, dy: f32) {
        let Some(at) = self.focus.and_then(|i| self.hits().get(i)).cloned() else {
            self.step(1);
            return;
        };
        if at.track.is_some() && dx != 0.0 {
            self.nudge(&at.act, dx * 0.02);
            return;
        }
        let (x, y) = at.rect.center_point();
        let next = self
            .hits()
            .iter()
            .enumerate()
            .filter_map(|(i, hit)| {
                let (hx, hy) = hit.rect.center_point();
                let along = (hx - x) * dx + (hy - y) * dy;
                let across = ((hx - x) * dy).abs() + ((hy - y) * dx).abs();
                (along > 4.0).then_some((i, along + across * 2.5))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, _)) = next {
            self.set_focus(Some(i));
        } else if dy != 0.0 && self.m.scroll_room.get() > 0.0 {
            let room = self.m.scroll_room.get();
            self.scroll_to = (self.scroll_to + dy * 108.0).clamp(0.0, room);
            self.overlay.timer(ANIMATE, Some(FRAME_MS));
        }
    }

    fn nudge(&mut self, act: &Act, by: f32) {
        let now = match act {
            Act::Volume => self.m.audio.map(|audio| audio.level),
            _ => self.m.brightness,
        };
        if let Some(now) = now {
            let line = rect(0.0, 0.0, 1.0, 1.0);
            self.slide(act, line, (now + by).clamp(0.0, 1.0));
        }
    }

    fn enter(&mut self) {
        let chosen = self.focus.and_then(|i| self.hits().get(i));
        if let Some(act) = chosen.map(|hit| hit.act.clone()) {
            self.act(act);
            return;
        }
        if self.open == Some(Panel::Start) && !self.m.query.trim().is_empty() {
            let first = panel_start::found(&self.m.entries, &self.m.query)
                .first()
                .map(|entry| entry.id.clone());
            if let Some(id) = first {
                self.act(match self.m.view {
                    StartView::Fill(folder) => Act::PutIn(id, folder),
                    _ => Act::Launch(id),
                });
            }
        }
    }
}

/// One typed character. Returns false when it changes nothing.
pub(super) fn write(text: &mut String, c: char, room: usize) -> bool {
    match c {
        '\u{8}' => text.pop().is_some(),
        // Ctrl+Backspace
        '\u{7f}' => {
            let kept = text.trim_end().rfind(' ').map_or(0, |at| at + 1);
            text.truncate(kept);
            true
        }
        c if !c.is_control() && text.chars().count() < room => {
            text.push(c);
            true
        }
        _ => false,
    }
}
