//! The keyboard.
use super::{clipboard, win, App};
use crate::core::field::Go;
use crate::core::geometry::View;
use crate::core::item::Item;
use crate::core::place::Place;
use crate::ui::model::{Act, Card, Deed, What};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use winz_glass::text::fold;

const WORD_ENDS: Duration = Duration::from_millis(900);

impl App {
    /// Returns true when the key has been used.
    pub(super) fn key(&mut self, key: VIRTUAL_KEY, alt: bool) -> bool {
        let ctrl = win::held(VK_CONTROL);
        let shift = win::held(VK_SHIFT);
        if self.m.card.is_some() {
            return self.card_key(key);
        }
        if alt {
            match key {
                VK_LEFT => self.go_back(),
                VK_RIGHT => self.go_ahead(),
                VK_UP => self.go_up(),
                VK_D => self.type_address(),
                VK_RETURN => self.deed(Deed::Properties),
                _ => return false,
            }
            return true;
        }
        if ctrl && self.window_key(key, shift) {
            return true;
        }
        if self.m.typing.is_some() {
            return self.type_key(key, ctrl, shift);
        }
        self.list_key(key, ctrl, shift)
    }

    fn card_key(&mut self, key: VIRTUAL_KEY) -> bool {
        match key {
            VK_ESCAPE => self.dismiss(),
            VK_RETURN => {
                if let Some(Card::Sure { act, .. }) = &self.m.card {
                    let act = act.clone();
                    self.act(act);
                }
            }
            _ => return false,
        }
        true
    }

    /// Keys that work wherever the caret is.
    fn window_key(&mut self, key: VIRTUAL_KEY, shift: bool) -> bool {
        let count = self.m.tabs.len();
        match key {
            VK_T => self.open_tab(Place::Home),
            VK_W => self.close_tab(self.m.tab),
            VK_TAB if shift => self.switch((self.m.tab + count - 1) % count),
            VK_TAB => self.switch((self.m.tab + 1) % count),
            VK_L => self.type_address(),
            VK_F => self.type_search(),
            VK_N if shift => self.deed(Deed::NewFolder),
            VK_1 => self.view(View::List),
            VK_2 => self.view(View::Grid),
            VK_OEM_COMMA => self.act(Act::Settings),
            _ => return false,
        }
        true
    }

    fn list_key(&mut self, key: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let columns = self.m.rows.columns() as isize;
        let page = self.m.rows.page() as isize;
        let far = self.m.here().len() as isize;
        let step = match key {
            VK_UP => -columns,
            VK_DOWN => columns,
            VK_LEFT if columns > 1 => -1,
            VK_RIGHT if columns > 1 => 1,
            VK_PRIOR => -page,
            VK_NEXT => page,
            VK_HOME => -far,
            VK_END => far,
            _ => 0,
        };
        if step != 0 {
            let count = self.m.here().len();
            if self.m.here().place == Place::Home {
                self.scroll_by(step.signum() as f32 * 90.0);
                return true;
            }
            self.m.here_mut().picks.step(step, count, shift);
            if let Some(i) = self.m.here().picks.focus {
                self.reveal(i);
            }
            self.list_stale();
            return true;
        }
        match key {
            VK_RETURN => self.deed(Deed::Open),
            VK_BACK => self.go_back(),
            VK_F2 => self.deed(Deed::Rename),
            VK_F5 => self.deed(Deed::Refresh),
            VK_DELETE if shift => self.deed(Deed::Destroy),
            VK_DELETE => self.deed(Deed::Delete),
            VK_ESCAPE => {
                if self.m.here().is_search() {
                    self.end_search();
                } else {
                    self.m.here_mut().picks.clear();
                    self.list_stale();
                }
            }
            VK_A if ctrl => self.deed(Deed::SelectAll),
            VK_C if ctrl && shift => self.deed(Deed::CopyPath),
            VK_C if ctrl => self.deed(Deed::Copy),
            VK_X if ctrl => self.deed(Deed::Cut),
            VK_V if ctrl => self.deed(Deed::Paste),
            VK_Z if ctrl => self.deed(Deed::Undo),
            VK_APPS => {
                let i = self.m.here().picks.main();
                let hit = i.and_then(|i| self.scene.where_is(&Act::Item(i)));
                let main = self.scene.places.main;
                self.menu_at = hit.map_or((main.x + 40.0, main.y + 60.0), |r| {
                    (r.x + 60.0, r.bottom() - 6.0)
                });
                self.list_menu();
            }
            _ => return false,
        }
        true
    }

    fn type_key(&mut self, key: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        let owner = self.win.0 as isize;
        let Some(typing) = &mut self.m.typing else {
            return false;
        };
        let field = &mut typing.field;
        let before = field.text();
        match key {
            VK_LEFT if ctrl => field.go(Go::WordLeft, shift),
            VK_RIGHT if ctrl => field.go(Go::WordRight, shift),
            VK_LEFT => field.go(Go::Left, shift),
            VK_RIGHT => field.go(Go::Right, shift),
            VK_HOME => field.go(Go::Start, shift),
            VK_END => field.go(Go::End, shift),
            VK_BACK => field.backspace(ctrl),
            VK_DELETE => field.delete(),
            VK_A if ctrl => field.mark_all(),
            VK_C | VK_X if ctrl => {
                if let Some((_, marked)) = field.marked() {
                    let copied = clipboard::put_text(owner, &marked).is_ok();
                    if key == VK_X && copied {
                        field.insert("");
                    }
                }
            }
            VK_V if ctrl => {
                if let Some(text) = clipboard::text(owner) {
                    field.insert(&text);
                }
            }
            VK_RETURN => {
                self.typed_enough();
                return true;
            }
            VK_ESCAPE => {
                match typing.what {
                    What::Search => self.end_search(),
                    _ => self.m.typing = None,
                }
                self.stale.top = true;
                self.list_stale();
                return true;
            }
            VK_DOWN if typing.what == What::Search => {
                self.m.typing = None;
                self.stale.top = true;
                return self.list_key(key, false, false);
            }
            _ => return ctrl,
        }
        let changed = field.text() != before;
        self.field_changed(changed);
        true
    }

    fn field_changed(&mut self, text: bool) {
        let Some(typing) = &mut self.m.typing else {
            return;
        };
        if text {
            typing.trouble = None;
            self.stale.status = true;
        }
        match typing.what {
            What::Search if text => self.search_changed(),
            What::Search | What::Address => self.stale.top = true,
            What::Rename(_) => self.stale.main = true,
        }
    }

    fn typed_enough(&mut self) {
        let Some(typing) = &self.m.typing else { return };
        let text = typing.field.text();
        match typing.what.clone() {
            What::Address => {
                self.try_address(&text);
            }
            What::Search => {
                self.m.typing = None;
                self.stale.top = true;
                if self.m.here().len() > 0 {
                    self.m.here_mut().picks.only(0);
                    self.list_stale();
                }
            }
            What::Rename(path) => {
                self.end_rename(path, &text, false);
            }
        }
    }

    /// The pointer or another window takes over from the keyboard.
    pub(super) fn leave_field(&mut self) {
        let Some(typing) = &self.m.typing else { return };
        let text = typing.field.text();
        match typing.what.clone() {
            What::Rename(path) => {
                self.end_rename(path, &text, true);
            }
            _ => self.m.typing = None,
        }
        self.stale.top = true;
        self.stale.status = true;
        self.stale.dock = true;
    }

    pub(super) fn letter(&mut self, unit: u16) {
        let c = match (self.half.take(), unit) {
            (None, 0xd800..=0xdbff) => {
                self.half = Some(unit);
                return;
            }
            (Some(high), low) => char::decode_utf16([high, low]).next().and_then(Result::ok),
            (None, unit) => char::from_u32(u32::from(unit)),
        };
        let Some(c) = c.filter(|c| !c.is_control()) else {
            return;
        };
        if self.m.card.is_some() {
            return;
        }
        if let Some(typing) = &mut self.m.typing {
            typing.field.insert(c.encode_utf8(&mut [0; 4]));
            self.field_changed(true);
        } else {
            self.jump_to(c);
        }
    }

    /// Typing in the list goes to the next file that starts like this.
    fn jump_to(&mut self, c: char) {
        let fresh = self.heard.1.elapsed() > WORD_ENDS;
        if fresh {
            self.heard.0.clear();
        }
        self.heard.1 = Instant::now();
        self.heard.0.push(c);
        let word = fold(&self.heard.0);
        let tab = self.m.here();
        let count = tab.len();
        if count == 0 || word.trim().is_empty() {
            return;
        }
        let from = tab.picks.focus.unwrap_or(0) + usize::from(fresh && !tab.picks.is_empty());
        let starts = |item: &Item| fold(&item.name).starts_with(&word);
        let next = (0..count)
            .map(|i| (from + i) % count)
            .find(|i| tab.item(*i).is_some_and(starts));
        if let Some(i) = next {
            self.m.here_mut().picks.only(i);
            self.reveal(i);
            self.list_stale();
        }
    }
}
