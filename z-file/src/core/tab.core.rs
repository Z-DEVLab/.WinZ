//! One tab: where it is, where it was, and the list it shows.
use super::field::Field;
use super::geometry::View;
use super::item::{arrange, Item, Query, Sort};
use super::picks::Picks;
use super::place::Place;
use super::saved::Habit;
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
struct Stop {
    place: Place,
    scroll: f32,
    focus: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum State {
    #[default]
    Loading,
    Ready,
    Failed(String),
}

#[derive(Debug, Clone, Copy)]
enum Row {
    Here(usize),
    Below(usize),
}

pub struct Tab {
    pub place: Place,
    back: Vec<Stop>,
    ahead: Vec<Stop>,
    pub view: View,
    pub sort: Sort,
    pub state: State,
    pub query: Field,
    /// Folders below are still being searched.
    pub searching: bool,
    all: Vec<Item>,
    below: Vec<Item>,
    rows: Vec<Row>,
    pub picks: Picks,
    pub scroll: f32,
    /// Counts the questions, so late answers can be told apart.
    pub round: u64,
    want: Option<(Vec<String>, f32)>,
}

impl Tab {
    pub fn new(place: Place, habit: Habit) -> Self {
        Self {
            place,
            back: Vec::new(),
            ahead: Vec::new(),
            view: habit.view,
            sort: habit.sort,
            state: State::Loading,
            query: Field::default(),
            searching: false,
            all: Vec::new(),
            below: Vec::new(),
            rows: Vec::new(),
            picks: Picks::default(),
            scroll: 0.0,
            round: 0,
            want: None,
        }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }
    pub fn item(&self, i: usize) -> Option<&Item> {
        match *self.rows.get(i)? {
            Row::Here(at) => self.all.get(at),
            Row::Below(at) => self.below.get(at),
        }
    }
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        (0..self.len()).filter_map(|i| self.item(i))
    }
    pub fn main(&self) -> Option<&Item> {
        self.picks.main().and_then(|i| self.item(i))
    }
    pub fn picked(&self) -> Vec<&Item> {
        self.picks.iter().filter_map(|i| self.item(i)).collect()
    }
    pub fn picked_paths(&self) -> Vec<PathBuf> {
        self.picked().into_iter().map(Item::path).collect()
    }
    pub fn is_search(&self) -> bool {
        !Query::new(&self.query.text()).is_empty()
    }

    fn here(&self) -> Stop {
        Stop {
            place: self.place.clone(),
            scroll: self.scroll,
            focus: self.main().map(|item| item.name.clone()),
        }
    }
    fn enter(&mut self, stop: Stop, habit: Habit) {
        let Stop {
            place,
            scroll,
            focus,
        } = stop;
        self.place = place;
        self.view = habit.view;
        self.sort = habit.sort;
        self.want = Some((focus.into_iter().collect(), scroll));
        self.state = State::Loading;
        self.query = Field::default();
        self.searching = false;
        self.all.clear();
        self.below.clear();
        self.rows.clear();
        self.picks = Picks::default();
        self.scroll = 0.0;
    }
    /// Going up lights up the folder one came from.
    pub fn go(&mut self, place: Place, habit: Habit) {
        let from = self.here();
        let focus = (from.place.up().as_ref() == Some(&place)).then(|| from.place.title());
        self.back.push(from);
        self.ahead.clear();
        self.enter(
            Stop {
                place,
                scroll: 0.0,
                focus,
            },
            habit,
        );
    }
    pub fn previous(&self) -> Option<&Place> {
        self.back.last().map(|stop| &stop.place)
    }
    pub fn next(&self) -> Option<&Place> {
        self.ahead.last().map(|stop| &stop.place)
    }
    pub fn go_back(&mut self, habit: Habit) {
        if let Some(stop) = self.back.pop() {
            self.ahead.push(self.here());
            self.enter(stop, habit);
        }
    }
    pub fn go_ahead(&mut self, habit: Habit) {
        if let Some(stop) = self.ahead.pop() {
            self.back.push(self.here());
            self.enter(stop, habit);
        }
    }

    /// Select these names as soon as the list shows them.
    pub fn expect(&mut self, names: Vec<String>) {
        self.want = Some((names, self.scroll));
    }

    /// The folder has been read. Returns the entry to bring into view.
    pub fn fill(&mut self, mut items: Vec<Item>) -> Option<usize> {
        arrange(&mut items, self.sort);
        self.replace(items);
        self.state = State::Ready;
        let (names, scroll) = self.want.take()?;
        self.scroll = scroll;
        let found: Vec<usize> = (0..self.len())
            .filter(|i| self.item(*i).is_some_and(|item| names.contains(&item.name)))
            .collect();
        if found.is_empty() {
            return None;
        }
        self.picks.only(found[0]);
        self.picks.set(found.iter().copied());
        Some(found[0])
    }
    pub fn fail(&mut self, why: String) {
        self.all.clear();
        self.below.clear();
        self.rows.clear();
        self.picks = Picks::default();
        self.state = State::Failed(why);
    }

    fn replace(&mut self, items: Vec<Item>) {
        let before: Vec<PathBuf> = self.items().map(Item::path).collect();
        self.all = items;
        self.choose_rows();
        self.keep_picks(&before);
    }
    fn keep_picks(&mut self, before: &[PathBuf]) {
        if self.picks.is_empty() && self.picks.focus.is_none() {
            return;
        }
        let now: HashMap<PathBuf, usize> = self
            .items()
            .enumerate()
            .map(|(i, item)| (item.path(), i))
            .collect();
        self.picks
            .follow(|i| before.get(i).and_then(|path| now.get(path)).copied());
    }
    fn choose_rows(&mut self) {
        let query = Query::new(&self.query.text());
        let below = if query.is_empty() {
            0
        } else {
            self.below.len()
        };
        self.rows = (0..self.all.len())
            .filter(|i| query.finds(&self.all[*i].name))
            .map(Row::Here)
            .chain((0..below).map(Row::Below))
            .collect();
    }

    pub fn sort_by(&mut self, sort: Sort) {
        self.sort = sort;
        let mut items = std::mem::take(&mut self.all);
        let before: Vec<PathBuf> = {
            let all = &items;
            let below = &self.below;
            self.rows
                .iter()
                .filter_map(|row| match row {
                    Row::Here(i) => all.get(*i),
                    Row::Below(i) => below.get(*i),
                })
                .map(Item::path)
                .collect()
        };
        arrange(&mut items, sort);
        arrange(&mut self.below, sort);
        self.all = items;
        self.choose_rows();
        self.keep_picks(&before);
    }

    /// The text of the search has changed.
    pub fn searched(&mut self) {
        self.below.clear();
        self.picks = Picks::default();
        self.scroll = 0.0;
        self.choose_rows();
    }
    pub fn found(&mut self, items: Vec<Item>) {
        let from = self.below.len();
        self.rows.extend((from..from + items.len()).map(Row::Below));
        self.below.extend(items);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::item::SortKey;
    use std::path::Path;

    const USUAL: Habit = Habit {
        view: View::List,
        sort: Sort {
            key: SortKey::Name,
            down: false,
        },
    };

    fn items(folder: &str, names: &[&str]) -> Vec<Item> {
        names
            .iter()
            .map(|name| Item {
                name: name.to_string(),
                folder: Path::new(folder).into(),
                real: None,
                is_folder: !name.contains('.'),
                size: name.len() as u64,
                modified: 0,
                hidden: false,
            })
            .collect()
    }
    fn at(path: &str) -> Place {
        Place::Folder(path.into())
    }
    fn names(tab: &Tab) -> Vec<&str> {
        tab.items().map(|item| item.name.as_str()).collect()
    }

    #[test]
    fn going_up_and_back_finds_the_old_spot() {
        let mut tab = Tab::new(at(r"C:\Test"), USUAL);
        tab.fill(items(r"C:\Test", &["b", "a", "x.txt"]));
        tab.picks.only(1);
        tab.scroll = 40.0;
        tab.go(at(r"C:\Test\b"), USUAL);
        assert_eq!(tab.state, State::Loading);
        assert_eq!(tab.len(), 0, "never the old files under the new name");
        tab.go(at(r"C:\Test"), USUAL);
        assert_eq!(tab.fill(items(r"C:\Test", &["a", "b"])), Some(1));
        assert_eq!(tab.main().map(|i| i.name.as_str()), Some("b"));
        tab.go_back(USUAL);
        tab.go_back(USUAL);
        tab.fill(items(r"C:\Test", &["a", "b"]));
        assert_eq!((tab.scroll, tab.picks.main()), (40.0, Some(1)));
        assert_eq!(tab.previous(), None);
        assert_eq!(tab.next(), Some(&at(r"C:\Test\b")));
    }

    #[test]
    fn a_new_reading_keeps_the_selection() {
        let mut tab = Tab::new(at(r"C:\Test"), USUAL);
        tab.fill(items(r"C:\Test", &["b.txt", "c.txt"]));
        tab.picks.only(1);
        tab.fill(items(r"C:\Test", &["a.txt", "b.txt", "c.txt"]));
        assert_eq!(tab.main().map(|i| i.name.as_str()), Some("c.txt"));
        tab.sort_by(Sort {
            key: SortKey::Name,
            down: true,
        });
        assert_eq!(names(&tab), ["c.txt", "b.txt", "a.txt"]);
        assert_eq!(tab.picks.main(), Some(0));
    }

    #[test]
    fn search_shows_this_folder_first_then_those_below() {
        let mut tab = Tab::new(at(r"C:\Test"), USUAL);
        tab.fill(items(r"C:\Test", &["Ảnh.png", "note.txt"]));
        tab.query = Field::new("anh");
        tab.searched();
        tab.found(items(r"C:\Test\sub", &["ảnh cũ.png"]));
        assert_eq!(names(&tab), ["Ảnh.png", "ảnh cũ.png"]);
        assert_eq!(
            tab.item(1).map(Item::path),
            Some(r"C:\Test\sub\ảnh cũ.png".into())
        );
        tab.query = Field::default();
        tab.searched();
        assert_eq!(
            names(&tab),
            ["note.txt", "Ảnh.png"]
                .iter()
                .rev()
                .copied()
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn new_things_are_selected_when_they_arrive() {
        let mut tab = Tab::new(at(r"C:\Test"), USUAL);
        tab.fill(items(r"C:\Test", &["a.txt"]));
        tab.expect(vec!["new".into()]);
        assert_eq!(tab.fill(items(r"C:\Test", &["a.txt", "new"])), Some(0));
        assert_eq!(tab.main().map(|i| i.name.as_str()), Some("new"));
    }
}
