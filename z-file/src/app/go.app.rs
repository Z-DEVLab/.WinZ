//! Tabs, folders and search.
use super::{win, App, SEARCH};
use crate::core::item::SortKey;
use crate::core::place::Place;
use crate::core::saved::Habit;
use crate::core::tab::{State, Tab};
use crate::platform::{folders, recycle};
use crate::services::events::Event;
use crate::services::jobs::explain;
use crate::services::search;
use crate::ui::model::What;

impl App {
    pub(super) fn go(&mut self, place: Place) {
        if self.m.here().place == place {
            return self.refresh();
        }
        let habit = self.habit(&place);
        self.m.here_mut().go(place, habit);
        self.load();
    }
    pub(super) fn go_back(&mut self) {
        if let Some(place) = self.m.here().previous().cloned() {
            let habit = self.habit(&place);
            self.m.here_mut().go_back(habit);
            self.load();
        }
    }
    pub(super) fn go_ahead(&mut self) {
        if let Some(place) = self.m.here().next().cloned() {
            let habit = self.habit(&place);
            self.m.here_mut().go_ahead(habit);
            self.load();
        }
    }
    pub(super) fn go_up(&mut self) {
        if let Some(up) = self.m.here().place.up() {
            self.go(up);
        }
    }

    pub(super) fn open_tab(&mut self, place: Place) {
        let habit = self.habit(&place);
        let at = self.m.tab + 1;
        self.m.tabs.insert(at, Tab::new(place, habit));
        self.m.tab = at;
        self.load();
    }
    /// In the tab that has it already, or in a new one.
    pub(super) fn show(&mut self, place: Place) {
        match self.m.tabs.iter().position(|tab| tab.place == place) {
            Some(i) => self.switch(i),
            None => self.open_tab(place),
        }
    }
    pub(super) fn switch(&mut self, i: usize) {
        if i == self.m.tab || i >= self.m.tabs.len() {
            return;
        }
        self.m.tab = i;
        self.load();
    }
    pub(super) fn close_tab(&mut self, i: usize) {
        if self.m.tabs.len() == 1 {
            win::command(self.win, windows::Win32::UI::WindowsAndMessaging::SC_CLOSE);
            return;
        }
        self.m.tabs.remove(i);
        let was_here = i == self.m.tab;
        if self.m.tab > i || self.m.tab == self.m.tabs.len() {
            self.m.tab -= 1;
        }
        if was_here {
            self.load();
        }
        self.stale.top = true;
        self.save_soon();
    }

    /// Another place is on the screen now.
    pub(super) fn load(&mut self) {
        self.m.typing = None;
        self.m.band = None;
        self.m.drop_on = None;
        self.press = None;
        self.name_next = None;
        self.search = None;
        self.m.here_mut().searching = false;
        self.m.now = folders::now();
        self.m.pictures.forget(&self.painters.clear());
        self.m.counts.clear();
        self.scroll_to = self.m.here().scroll;
        self.eyes.on(self.m.here().place.folder().map(Into::into));
        self.refresh();
        if self.m.here().is_search() {
            self.look_below();
        }
        win::title(
            self.win,
            &format!("{} - Z File", self.m.here().place.title()),
        );
        self.arrange();
        self.all_stale();
        self.save_soon();
    }

    /// Reads the same place again. What is on the screen stays until the answer is there.
    pub(super) fn refresh(&mut self) {
        self.rounds += 1;
        let round = self.rounds;
        let hidden = self.m.settings.hidden;
        let tab = self.m.here_mut();
        tab.round = round;
        match tab.place.clone() {
            Place::Home => {
                tab.state = State::Ready;
                self.see_drives();
                self.list_stale();
            }
            Place::Folder(path) => self.out.run("list", move |out| {
                let list = folders::read(&path, hidden).map_err(|err| folders::trouble(&err));
                out.send(Event::Listed(round, list));
            }),
            Place::Bin => self.out.run("list", move |out| {
                let list = recycle::list().map_err(|err| explain(&err.into()));
                out.send(Event::Listed(round, list));
            }),
        }
    }

    pub(super) fn listed(
        &mut self,
        round: u64,
        list: Result<Vec<crate::core::item::Item>, String>,
    ) {
        let Some(i) = self.m.tabs.iter().position(|tab| tab.round == round) else {
            return;
        };
        let here = i == self.m.tab;
        let found = match list {
            Ok(items) => self.m.tabs[i].fill(items),
            Err(why) => {
                self.m.tabs[i].fail(why);
                None
            }
        };
        if !here {
            return;
        }
        self.measure_rows();
        if found.is_some() || self.scroll_to != self.m.here().scroll {
            self.scroll_to = self.m.here().scroll;
        }
        self.keep_scroll();
        if let Some(i) = found {
            self.reveal(i);
        }
        self.list_stale();
        if let Some(name) = self.name_next.take() {
            if self.m.here().main().is_some_and(|item| item.name == name) {
                self.start_rename();
            }
        }
    }

    /// Without a glide: the list has just come up.
    pub(super) fn reveal(&mut self, i: usize) {
        let to = self.m.rows.reveal(i, self.m.here().scroll);
        self.scroll_to = to;
        self.m.here_mut().scroll = to;
        self.stale.main = true;
    }

    pub(super) fn sort(&mut self, key: SortKey) {
        let sort = self.m.here().sort.clicked(key);
        self.m.here_mut().sort_by(sort);
        self.learn();
        self.list_stale();
    }

    pub(super) fn view(&mut self, view: crate::core::geometry::View) {
        self.m.here_mut().view = view;
        self.learn();
        self.measure_rows();
        self.keep_scroll();
        if let Some(i) = self.m.here().picks.main() {
            self.reveal(i);
        }
        self.stale.top = true;
        self.list_stale();
    }

    fn learn(&mut self) {
        let tab = self.m.here();
        let habit = Habit {
            view: tab.view,
            sort: tab.sort,
        };
        let place = tab.place.clone();
        let usual = self.usual(&place);
        self.m.saved.learn(&place.text(), habit, usual);
        self.save_soon();
    }

    /// The text in the search field is another one now.
    pub(super) fn search_changed(&mut self) {
        let field = match &self.m.typing {
            Some(typing) if typing.what == What::Search => typing.field.clone(),
            _ => Default::default(),
        };
        self.search = None;
        let tab = self.m.here_mut();
        tab.query = field;
        tab.searched();
        tab.searching = tab.is_search();
        let below = tab.searching;
        self.scroll_to = 0.0;
        self.measure_rows();
        self.stale.top = true;
        self.list_stale();
        win::timer(self.win, SEARCH, below.then_some(200));
    }

    pub(super) fn look_below(&mut self) {
        win::timer(self.win, SEARCH, None);
        let text = self.m.here().query.text();
        let Some(from) = self
            .m
            .here()
            .place
            .folder()
            .map(std::path::Path::to_path_buf)
        else {
            return;
        };
        if !self.m.here().is_search() {
            return;
        }
        // Whatever an earlier search has found is not wanted twice.
        self.m.here_mut().searched();
        self.m.here_mut().searching = true;
        self.rounds += 1;
        let look = search::start(&self.out, self.rounds, from, &text, self.m.settings.hidden);
        self.search = Some((self.rounds, look));
        self.measure_rows();
        self.list_stale();
    }

    pub(super) fn end_search(&mut self) {
        self.m.typing = None;
        self.search_changed();
    }
}
