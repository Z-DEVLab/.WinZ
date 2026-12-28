//! Pins, folders and tags of Start.
use super::input::write;
use super::App;
use crate::core::start::{aim, folder_id, folder_key, NAME_ROOM, TAG_ROOM};
use crate::ui::kit::{Act, Panel};
use crate::ui::model::{Carry, StartView, Typing};

impl App {
    pub(super) fn arrange_start(&mut self, act: Act) {
        let start = &mut self.m.start;
        let mut keep = true;
        match act {
            Act::PinStart(id) => {
                if start.home_of(&id).is_some() {
                    start.take_out(&id);
                }
                start.toggle_pin(&id);
            }
            Act::NewFolder(app) => {
                let id = start.new_folder("", app.as_deref());
                self.m.view = StartView::Edit(folder_key(id));
                self.m.typing = Typing::Name;
                self.m.query.clear();
                self.turn_page();
            }
            Act::PutIn(app, id) => {
                if start.home_of(&app) == Some(id) {
                    start.take_out(&app);
                } else {
                    start.put_in(&app, id);
                }
            }
            Act::TakeOut(app) => start.take_out(&app),
            Act::RemoveFolder(id) => {
                start.remove_folder(id);
                self.m.view = StartView::Home;
                self.m.typing = Typing::Query;
                self.turn_page();
            }
            Act::Shift(key, by) => start.shift(&key, by),
            Act::TagColor(key, color) => start.tag_mut(&key).color = color,
            Act::FolderIcon(id, icon) => {
                if let Some(folder) = start.folder_mut(id) {
                    folder.icon = icon.to_string();
                }
            }
            Act::FolderColor(id, color) => {
                if let Some(folder) = start.folder_mut(id) {
                    folder.color = color;
                }
            }
            Act::AllApps => {
                start.hide_all_apps = !start.hide_all_apps;
                self.turn_page();
            }
            Act::Edit(key) => {
                self.m.typing = Typing::Tag;
                self.m.view = StartView::Edit(key);
                keep = false;
                self.turn_page();
            }
            Act::OpenFolder(id) => {
                self.m.view = StartView::Folder(id);
                self.m.query.clear();
                keep = false;
                self.turn_page();
            }
            Act::Fill(id) => {
                self.m.view = StartView::Fill(id);
                self.m.typing = Typing::Query;
                self.m.query.clear();
                keep = false;
                self.turn_page();
            }
            Act::Type(what) => {
                self.m.typing = what;
                keep = false;
            }
            Act::Back => {
                self.start_back();
                keep = false;
            }
            _ => keep = false,
        }
        if keep {
            self.keep_start();
        }
        self.set_focus(None);
        self.page_stale = true;
    }

    /// Pinned tiles and apps of the list can be pulled to another place.
    pub(super) fn can_carry(&self, act: &Act) -> Option<String> {
        let home = self.open == Some(Panel::Start) && self.m.view == StartView::Home;
        if !home || !self.m.query.trim().is_empty() {
            return None;
        }
        match act {
            Act::Launch(key) => Some(key.clone()),
            Act::OpenFolder(id) => Some(folder_key(*id)),
            _ => None,
        }
    }

    pub(super) fn carry(&mut self, key: String, x: f32, y: f32) {
        let page = self.scene.panel_at;
        let at = (x - page.x, y - page.y);
        let to = aim(&self.m.tiles.borrow(), &key, at);
        self.m.carry = Some(Carry { key, at, to });
        self.page_stale = true;
    }

    pub(super) fn put_down(&mut self) {
        self.page_stale = true;
        let Some(Carry { key, to, .. }) = self.m.carry.take() else {
            return;
        };
        if let Some(to) = to {
            self.m.start.drop_at(&key, &to);
            self.keep_start();
        }
    }

    fn keep_start(&mut self) {
        self.saved.start = self.m.start.tidy();
        self.save_state();
    }

    /// From an edited thing to where it lies, from a folder to the first page.
    pub(super) fn start_back(&mut self) -> bool {
        if self.open != Some(Panel::Start) {
            return false;
        }
        self.m.view = match &self.m.view {
            StartView::Home => return false,
            StartView::Folder(_) => StartView::Home,
            StartView::Fill(id) => StartView::Folder(*id),
            StartView::Edit(key) => self
                .m
                .start
                .home_of(key)
                .map_or(StartView::Home, StartView::Folder),
        };
        self.m.typing = Typing::Query;
        self.m.query.clear();
        self.set_focus(None);
        self.turn_page();
        true
    }

    /// Returns false when the character belongs to the search.
    pub(super) fn typed_in_start(&mut self, c: char) -> bool {
        let key = match &self.m.view {
            StartView::Home | StartView::Fill(_) => return false,
            StartView::Folder(_) => {
                // Typing always searches everything.
                self.m.view = StartView::Home;
                self.m.typing = Typing::Query;
                return false;
            }
            StartView::Edit(key) => key.clone(),
        };
        let start = &mut self.m.start;
        let changed = match (self.m.typing, folder_id(&key)) {
            (Typing::Name, Some(id)) => start
                .folder_mut(id)
                .is_some_and(|folder| write(&mut folder.name, c, NAME_ROOM)),
            _ => write(&mut start.tag_mut(&key).text, c, TAG_ROOM),
        };
        if changed {
            self.keep_start();
            self.page_stale = true;
        }
        true
    }
}
