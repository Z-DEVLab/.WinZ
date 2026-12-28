//! The pointer.
use super::{win, App, Later};
use crate::core::field::Go;
use crate::core::place::Place;
use crate::core::settings::Settings;
use crate::platform::drag::{Pull, Wish};
use crate::services::jobs::Work;
use crate::ui::model::{Act, Card, What};
use crate::ui::scene::{Over, Part, Spot};
use smooth_shapes::rect;
use std::path::PathBuf;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_CONTROL, VK_SHIFT};

const PULL: f32 = 5.0;

pub enum Press {
    Button(Spot, Act),
    /// On a file. `alone` selects only this one when the button comes up again.
    Item {
        i: usize,
        from: (f32, f32),
        alone: bool,
    },
    /// Selecting with a rubber band; `from` is in the coordinates of the whole list.
    Band {
        from: (f32, f32),
        before: Vec<usize>,
    },
    Bar,
    Text,
}

impl App {
    pub(super) fn moved(&mut self, x: f32, y: f32) {
        if !self.watching {
            self.watching = true;
            win::watch_leave(self.win, false);
        }
        self.pointer = Some((x, y));
        match &self.press {
            Some(Press::Item { from, .. }) => {
                let far = (x - from.0).abs() > PULL || (y - from.1).abs() > PULL;
                if far && self.m.here().place != Place::Bin {
                    self.press = None;
                    win::capture(self.win, false);
                    self.later.push(Later::Drag(self.m.here().picked_paths()));
                }
            }
            Some(Press::Band { .. }) => self.stretch_band(x, y),
            Some(Press::Bar) => self.pull_bar(y),
            Some(Press::Text) => self.caret_to(x, true),
            _ => self.light(),
        }
    }

    pub(super) fn left(&mut self) {
        self.watching = false;
        self.pointer = None;
        self.light();
    }

    fn caret_to(&mut self, x: f32, mark: bool) {
        let origin = match self.m.typing.as_ref().map(|typing| &typing.what) {
            Some(What::Rename(_)) => self.scene.places.main.x,
            _ => 0.0,
        };
        let at = x - origin - self.m.text_at.get();
        let shared = self.scene.gfx.shared.clone();
        let rename = self
            .m
            .typing
            .as_ref()
            .is_some_and(|t| matches!(t.what, What::Rename(_)));
        if let Some(typing) = &mut self.m.typing {
            let to = shared.char_at(&typing.field.text(), 14.0, 400, at.max(0.0));
            typing.field.go(Go::To(to), mark);
        }
        if rename {
            self.stale.main = true;
        } else {
            self.stale.top = true;
        }
    }

    pub(super) fn down(&mut self, x: f32, y: f32, twice: bool) {
        win::capture(self.win, true);
        self.pointer = Some((x, y));
        let spot = self.scene.spot(x, y);
        let hit = self.scene.find(x, y);
        let act = hit
            .and_then(|at| self.scene.act(at))
            .map(|hit| hit.act.clone());

        if self.m.card.is_some() && spot != Some(Spot::Over(Over::Card)) {
            // Beside the menu or the settings: they go, and nothing else happens.
            let gear = act == Some(Act::Settings);
            if matches!(self.m.card, Some(Card::Menu(_) | Card::Settings)) && !gear {
                self.close_card();
                return;
            }
            if !gear {
                return;
            }
        }
        if self.in_field(&act, x, y) {
            self.caret_to(x, win::held(VK_SHIFT));
            if twice {
                if let Some(typing) = &mut self.m.typing {
                    typing.field.mark_all();
                }
                self.stale.main = true;
            }
            self.press = Some(Press::Text);
            return;
        }
        self.leave_field();
        match (spot, act) {
            (_, Some(Act::Item(i))) => self.press_item(i, (x, y), twice),
            (Some(spot), Some(act)) => self.press = Some(Press::Button(spot, act)),
            (Some(Spot::Part(Part::Main)), None) if self.m.here().place != Place::Home => {
                self.press_nothing(x, y);
            }
            _ => {}
        }
    }

    fn in_field(&self, act: &Option<Act>, x: f32, y: f32) -> bool {
        match self.m.typing.as_ref().map(|typing| &typing.what) {
            Some(What::Address) => *act == Some(Act::Address),
            Some(What::Search) => *act == Some(Act::Search),
            Some(What::Rename(path)) => {
                let (lx, ly) = self.scene.local(Part::Main, x, y);
                let tab = self.m.here();
                let row = self.m.rows.at(lx, ly, tab.scroll);
                row.and_then(|i| tab.item(i))
                    .is_some_and(|item| item.path() == *path)
            }
            None => false,
        }
    }

    fn press_item(&mut self, i: usize, from: (f32, f32), twice: bool) {
        let (ctrl, shift) = (win::held(VK_CONTROL), win::held(VK_SHIFT));
        let Settings { single_click, .. } = self.m.settings;
        let picks = &mut self.m.here_mut().picks;
        if twice && !ctrl && !shift && !single_click {
            picks.only(i);
            self.press = None;
            self.list_stale();
            self.open_picked();
            return;
        }
        let mut alone = false;
        if ctrl {
            picks.toggle(i);
        } else if shift {
            picks.reach(i);
        } else if picks.has(i) {
            alone = true;
        } else {
            picks.only(i);
            alone = single_click;
        }
        self.press = Some(Press::Item { i, from, alone });
        self.list_stale();
    }

    fn press_nothing(&mut self, x: f32, y: f32) {
        let (lx, ly) = self.scene.local(Part::Main, x, y);
        if lx > self.m.rows.w - 13.0 && self.m.rows.room() > 0.0 {
            self.press = Some(Press::Bar);
            self.pull_bar(y);
            return;
        }
        if ly < self.m.rows.top() {
            return;
        }
        let keep = win::held(VK_CONTROL);
        let tab = self.m.here_mut();
        let before = if keep {
            tab.picks.iter().collect()
        } else {
            tab.picks.clear();
            Vec::new()
        };
        let from = (lx, ly + tab.scroll);
        self.press = Some(Press::Band { from, before });
        self.list_stale();
    }

    fn pull_bar(&mut self, y: f32) {
        let (_, ly) = self.scene.local(Part::Main, 0.0, y);
        let top = self.m.rows.top();
        let part = ((ly - top) / (self.m.rows.h - top).max(1.0)).clamp(0.0, 1.0);
        self.scroll_to = part * self.m.rows.room();
        self.m.here_mut().scroll = self.scroll_to;
        self.stale.main = true;
    }

    fn stretch_band(&mut self, x: f32, y: f32) {
        let Some(Press::Band { from, before }) = &self.press else {
            return;
        };
        let (from, before) = (*from, before.clone());
        let (lx, ly) = self.scene.local(Part::Main, x, y);
        let rows = self.m.rows;
        // Beyond the edge the list comes along.
        let over = (ly - rows.h).max(0.0) + (ly - rows.top()).min(0.0);
        if over != 0.0 {
            self.scroll_to = (self.m.here().scroll + over * 0.4).clamp(0.0, rows.room());
            self.m.here_mut().scroll = self.scroll_to;
        }
        let to = (
            lx.clamp(0.0, rows.w),
            ly.clamp(rows.top(), rows.h) + self.m.here().scroll,
        );
        let band = rect(
            from.0.min(to.0),
            from.1.min(to.1),
            (from.0 - to.0).abs(),
            (from.1 - to.1).abs(),
        );
        self.m.band = Some(band);
        let picks = &mut self.m.here_mut().picks;
        picks.set(before.into_iter().chain(rows.touched(band)));
        self.list_stale();
    }

    pub(super) fn up(&mut self, x: f32, y: f32) {
        let press = self.press.take();
        win::capture(self.win, false);
        self.pointer = Some((x, y));
        match press {
            Some(Press::Button(spot, act)) => {
                let now = self.scene.find(x, y);
                let same = now.is_some_and(|at| {
                    at.0 == spot && self.scene.act(at).is_some_and(|hit| hit.act == act)
                });
                if same {
                    self.act(act);
                }
            }
            Some(Press::Item { i, alone: true, .. }) => {
                self.m.here_mut().picks.only(i);
                self.list_stale();
                if self.m.settings.single_click {
                    self.open_picked();
                }
            }
            Some(Press::Band { .. }) => {
                self.m.band = None;
                self.list_stale();
            }
            _ => self.light(),
        }
    }

    pub(super) fn press_lost(&mut self) {
        if matches!(self.press, Some(Press::Band { .. })) {
            self.m.band = None;
            self.stale.main = true;
        }
        self.press = None;
    }

    pub(super) fn right_click(&mut self, x: f32, y: f32) {
        if self.asking.is_some() || matches!(self.m.card, Some(Card::Sure { .. })) {
            return;
        }
        self.leave_field();
        self.close_card();
        self.menu_at = (x, y);
        let hit = self.scene.find(x, y).and_then(|at| self.scene.act(at));
        let hit = hit.map(|hit| (hit.act.clone(), hit.alt.clone()));
        match hit {
            Some((Act::Item(i), _)) => {
                if !self.m.here().picks.has(i) {
                    self.m.here_mut().picks.only(i);
                    self.list_stale();
                }
                self.list_menu();
            }
            Some((_, Some(alt))) => self.act(alt),
            // A full list leaves no empty room, so the header has the menu of the folder too.
            Some((Act::Sort(_), _)) => self.folder_menu(),
            None if self.scene.spot(x, y) == Some(Spot::Part(Part::Main)) => self.folder_menu(),
            _ => {}
        }
    }

    fn folder_menu(&mut self) {
        self.m.here_mut().picks.clear();
        self.list_stale();
        self.list_menu();
    }

    pub(super) fn middle_click(&mut self, x: f32, y: f32) {
        let hit = self.scene.find(x, y).and_then(|at| self.scene.act(at));
        match hit.map(|hit| hit.act.clone()) {
            Some(Act::Tab(i) | Act::CloseTab(i)) if self.m.tabs.len() > 1 => self.close_tab(i),
            Some(Act::Go(place)) => self.open_tab(place),
            Some(Act::Item(i)) => {
                let item = self.m.here().item(i).filter(|item| item.is_folder);
                if let Some(path) = item.map(|item| item.path()) {
                    self.open_tab(Place::Folder(path));
                }
            }
            _ => {}
        }
    }

    pub(super) fn wheel(&mut self, x: f32, y: f32, notches: f32) {
        let by = -notches * win::wheel_lines() * 34.0;
        match self.scene.spot(x, y) {
            Some(Spot::Over(Over::Card)) => {
                let shown = self.scene.size.1 - 24.0;
                let room = (self.scene.card_high - shown).max(0.0);
                self.m.card_scroll = (self.m.card_scroll + by).clamp(0.0, room);
                self.stale.card = room > 0.0;
            }
            _ if self.m.card.is_some() => {}
            Some(Spot::Part(Part::Nav)) => {
                let room = (self.scene.nav_high - self.scene.places.nav.h).max(0.0);
                self.m.nav_scroll = (self.m.nav_scroll + by).clamp(0.0, room);
                self.stale.nav = true;
            }
            _ => self.scroll_by(by),
        }
    }

    /// Where files that are let go here would end up.
    fn target(&self, x: f32, y: f32) -> Option<(Place, Option<usize>)> {
        let hit = self.scene.find(x, y).and_then(|at| self.scene.act(at));
        match hit.map(|hit| &hit.act) {
            Some(Act::Go(place)) => return Some((place.clone(), None)),
            Some(Act::Tab(i)) => return Some((self.m.tabs[*i].place.clone(), None)),
            Some(Act::Item(i)) => {
                let item = self.m.here().item(*i).filter(|item| item.is_folder);
                if let (Some(item), true) = (item, self.m.here().place != Place::Bin) {
                    return Some((Place::Folder(item.path()), Some(*i)));
                }
            }
            _ => {}
        }
        let main = self.scene.spot(x, y) == Some(Spot::Part(Part::Main));
        main.then(|| (self.m.here().place.clone(), None))
    }

    /// Files are pulled over the window. Says whether they would be moved.
    pub(super) fn pulled(&mut self, pull: Pull) -> Option<bool> {
        let (x, y, wish, files, dropped) = match pull {
            Pull::Left => {
                self.pull_mark(None, false);
                return None;
            }
            Pull::Over(x, y, wish, files) => (x, y, wish, files, false),
            Pull::Dropped(x, y, wish, files) => (x, y, wish, files, true),
        };
        let (cx, cy) = win::to_client(self.win, x, y);
        let scale = self.scene.scale;
        let found = self.target(cx as f32 / scale, cy as f32 / scale);
        let answer = found.as_ref().and_then(|(place, _)| match place {
            Place::Folder(to) => self.would_move(&files, to, wish),
            Place::Bin if wish != Wish::Copy => Some(true),
            _ => None,
        });
        match (&found, answer, dropped) {
            (Some((_, row)), Some(_), false) => {
                let whole = row.is_none()
                    && self.scene.spot(cx as f32 / scale, cy as f32 / scale)
                        == Some(Spot::Part(Part::Main));
                self.pull_mark(*row, whole);
            }
            _ => self.pull_mark(None, false),
        }
        if let (Some((place, _)), Some(moving), true) = (found, answer, dropped) {
            self.let_go(files, place, moving);
        }
        answer
    }

    fn let_go(&mut self, files: Vec<PathBuf>, place: Place, moving: bool) {
        match place {
            Place::Folder(to) => self.bring(files, to, moving),
            Place::Bin => self.start(Work::Recycle(files)),
            Place::Home => {}
        }
    }

    fn pull_mark(&mut self, row: Option<usize>, whole: bool) {
        if self.m.drop_on != row || self.m.drop_here != whole {
            self.m.drop_on = row;
            self.m.drop_here = whole;
            self.stale.main = true;
        }
    }
}
