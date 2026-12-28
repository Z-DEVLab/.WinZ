//! Everything the window shows, and everything a click can ask for.
use crate::core::field::Field;
use crate::core::geometry::{Rows, View};
use crate::core::item::{Item, Kind, SortKey};
use crate::core::place::Place;
use crate::core::saved::Saved;
use crate::core::settings::Settings;
use crate::core::tab::Tab;
use crate::core::words::Moment;
use crate::platform::folders::Known;
use crate::services::jobs::{Answer, Progress};
use rf_win::drives::Drive;
use serde_json::Value;
use smooth_compose::Bitmap;
use smooth_shapes::Rect;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use winz_glass::look::Look;
use winz_glass::settings::Choice;
use winz_shared::{AppearanceConfig, GlassStyle, SettingValues};

#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Tab(usize),
    CloseTab(usize),
    NewTab,
    Settings,
    Minimize,
    Maximize,
    Close,
    Back,
    Ahead,
    Up,
    Go(Place),
    GoInTab(Place),
    Address,
    Search,
    ClearSearch,
    View(View),
    Preview,
    Sort(SortKey),
    Item(usize),
    Do(Deed),
    Pin(PathBuf),
    /// The right button on a place at the left.
    PlaceMenu(Place),
    Answer(Answer),
    Sure(Vec<PathBuf>, bool),
    SureEmpty,
    Dismiss,
    JobPause(u64),
    JobStop(u64),
    JobUndo(u64),
    JobClose(u64),
    Set(&'static str, Value),
    Sync,
    Preset(usize),
    Glass(GlassStyle),
    Language(winz_shared::Language),
    Hub,
}

/// What can be done with the selection or the folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Deed {
    Open,
    OpenTab,
    OpenWith,
    Copy,
    Cut,
    Paste,
    Rename,
    Pack,
    Unpack,
    Delete,
    Destroy,
    Restore,
    EmptyBin,
    Undo,
    NewFolder,
    NewFile,
    CopyPath,
    Pin,
    Terminal,
    Refresh,
    SelectAll,
    Properties,
    WindowsMenu,
}

impl From<Choice> for Act {
    fn from(choice: Choice) -> Self {
        match choice {
            Choice::Set(key, value) => Act::Set(key, value),
            Choice::Sync => Act::Sync,
            Choice::Preset(i) => Act::Preset(i),
            Choice::Glass(style) => Act::Glass(style),
            Choice::Language(one) => Act::Language(one),
            Choice::Hub => Act::Hub,
        }
    }
}

pub type Hit = winz_glass::kit::Hit<Act>;
pub type Ui<'a, 'p> = winz_glass::kit::Ui<'a, 'p, Act>;

#[derive(Debug, Clone, PartialEq)]
pub enum What {
    Address,
    Search,
    Rename(PathBuf),
}

/// The line that has the keyboard.
pub struct Typing {
    pub what: What,
    pub field: Field,
    pub trouble: Option<String>,
}

pub struct MenuItem {
    pub icon: &'static str,
    pub label: String,
    pub keys: &'static str,
    pub act: Act,
}

pub enum Card {
    Settings,
    /// `None` is a line between two groups.
    Menu(Vec<Option<MenuItem>>),
    Sure {
        title: String,
        words: String,
        button: String,
        act: Act,
    },
    Taken {
        names: Vec<String>,
        folder: String,
    },
}

pub enum JobState {
    Running(Arc<Progress>),
    Done { undo: bool },
    Failed,
}

pub struct Job {
    pub id: u64,
    pub title: String,
    pub state: JobState,
}

enum Picture {
    OnItsWay,
    Missing,
    Ready(Rc<Bitmap>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    Icon,
    Content,
}

/// Pictures of files. Asking for one that is not there yet puts it on the list to fetch.
#[derive(Default)]
pub struct Pictures {
    known: RefCell<HashMap<String, (Picture, u64)>>,
    wanted: RefCell<Vec<(String, PathBuf, Wish, f32)>>,
    clock: Cell<u64>,
}

const PICTURES: usize = 320;

impl Pictures {
    /// `size` is the longest side it is shown with.
    pub fn get(&self, path: &Path, stamp: u64, wish: Wish, size: f32) -> Option<Rc<Bitmap>> {
        let key = format!("{wish:?}|{size}|{stamp}|{}", path.display());
        let now = self.clock.get() + 1;
        self.clock.set(now);
        let mut known = self.known.borrow_mut();
        if let Some((picture, used)) = known.get_mut(&key) {
            *used = now;
            return match picture {
                Picture::Ready(image) => Some(image.clone()),
                _ => None,
            };
        }
        known.insert(key.clone(), (Picture::OnItsWay, now));
        self.wanted
            .borrow_mut()
            .push((key, path.to_path_buf(), wish, size));
        None
    }
    pub fn put(&self, key: String, image: Option<Rc<Bitmap>>) {
        let picture = image.map_or(Picture::Missing, Picture::Ready);
        let mut known = self.known.borrow_mut();
        if let Some(slot) = known.get_mut(&key) {
            slot.0 = picture;
        }
        if known.len() > PICTURES {
            let mut ages: Vec<u64> = known.values().map(|(_, used)| *used).collect();
            ages.sort_unstable();
            let old = ages[ages.len() / 3];
            known.retain(|_, (picture, used)| *used > old || matches!(picture, Picture::OnItsWay));
        }
    }
    pub fn forget(&self, keys: &[String]) {
        let mut known = self.known.borrow_mut();
        for key in keys {
            known.remove(key);
        }
    }
    pub fn wanted(&self) -> Vec<(String, PathBuf, Wish, f32)> {
        self.wanted.take()
    }
}

/// How many things are in a folder.
#[derive(Default)]
pub struct Counts {
    known: RefCell<HashMap<PathBuf, Option<usize>>>,
    wanted: RefCell<Vec<PathBuf>>,
}

impl Counts {
    pub fn get(&self, path: &Path) -> Option<usize> {
        if let Some(count) = self.known.borrow().get(path) {
            return *count;
        }
        self.known.borrow_mut().insert(path.into(), None);
        self.wanted.borrow_mut().push(path.into());
        None
    }
    pub fn put(&self, path: PathBuf, count: usize) {
        self.known.borrow_mut().insert(path, Some(count));
    }
    pub fn clear(&self) {
        self.known.borrow_mut().clear();
        self.wanted.borrow_mut().clear();
    }
    pub fn wanted(&self) -> Vec<PathBuf> {
        self.wanted.take()
    }
}

pub struct Model {
    pub look: Look,
    pub settings: Settings,
    pub values: SettingValues,
    pub config: AppearanceConfig,
    pub synced: bool,
    pub hub: Option<PathBuf>,
    pub saved: Saved,
    pub known: Known,
    pub drives: Vec<Drive>,
    pub now: Moment,

    pub tabs: Vec<Tab>,
    pub tab: usize,
    pub rows: Rows,
    pub typing: Option<Typing>,
    /// Where the typed text starts, in the region that shows it.
    pub text_at: Cell<f32>,
    pub band: Option<Rect>,
    /// The folder under files that are being dragged.
    pub drop_on: Option<usize>,
    pub drop_here: bool,

    pub card: Option<Card>,
    pub card_scroll: f32,
    pub nav_scroll: f32,
    pub jobs: Vec<Job>,
    /// How many files are on the clipboard, and whether they are to be moved.
    pub clip: Option<(Vec<PathBuf>, bool)>,
    pub zoomed: bool,

    pub pictures: Pictures,
    pub counts: Counts,
}

impl Model {
    pub fn here(&self) -> &Tab {
        &self.tabs[self.tab]
    }
    pub fn here_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.tab]
    }
    pub fn typing(&self, what: &What) -> Option<&Typing> {
        self.typing.as_ref().filter(|typing| typing.what == *what)
    }
    pub fn is_cut(&self, item: &Item) -> bool {
        match &self.clip {
            Some((paths, true)) => paths.contains(&item.path()),
            _ => false,
        }
    }
    /// The picture for a file, when it has one of its own.
    pub fn picture(&self, item: &Item, size: f32) -> Option<Rc<Bitmap>> {
        let wish = match item.kind() {
            Kind::Program => Wish::Icon,
            Kind::Image | Kind::Video if size > 40.0 => Wish::Content,
            Kind::Document if size > 40.0 => Wish::Content,
            _ => return None,
        };
        self.pictures.get(&item.path(), item.modified, wish, size)
    }
}
