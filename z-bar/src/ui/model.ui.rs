//! Everything the pills and panels show.
use super::kit::Act;
use crate::core::apps::{BarApp, Entry};
use crate::core::bar::BarSettings;
use crate::core::look::Look;
use crate::core::machine::{Lines, Machine};
use crate::core::start::{Drop, Start};
use crate::core::text::Moment;
use crate::core::tray::Id as TrayId;
use crate::core::usage::{History, Order, ProcRow, Sample};
use crate::platform::audio::Audio;
use crate::platform::notes::Note;
use crate::platform::power::Battery;
use crate::platform::weather::Weather;
use smooth_compose::Bitmap;
use smooth_shapes::Rect;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use winz_shared::{AppearanceConfig, SettingValues};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskTab {
    Processes,
    Performance,
}

/// Which processes the Task Manager lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    All,
    Apps,
    Background,
}

/// What Start shows. A key is the id of an app or "folder:<id>".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartView {
    Home,
    Folder(u32),
    /// All apps, to choose what lies in the folder.
    Fill(u32),
    /// Name, icon, tag and place of one thing.
    Edit(String),
}

/// Where typed text goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Typing {
    Query,
    Name,
    Tag,
}

/// Something of Start that hangs on the pointer.
#[derive(Debug, Clone, PartialEq)]
pub struct Carry {
    pub key: String,
    pub at: (f32, f32),
    pub to: Option<Drop>,
}

enum Picture {
    OnItsWay,
    Missing,
    Ready(Rc<Bitmap>),
}

/// Icons of apps. Asking for one that is not there yet puts it on the list to fetch.
#[derive(Default)]
pub struct Icons {
    known: RefCell<HashMap<String, Picture>>,
    wanted: RefCell<Vec<String>>,
}

impl Icons {
    pub fn get(&self, key: &str) -> Option<Rc<Bitmap>> {
        match self.known.borrow().get(key) {
            Some(Picture::Ready(icon)) => return Some(icon.clone()),
            Some(_) => return None,
            None => {}
        }
        self.known
            .borrow_mut()
            .insert(key.to_string(), Picture::OnItsWay);
        self.wanted.borrow_mut().push(key.to_string());
        None
    }
    /// It was looked for and is not there.
    pub fn missing(&self, key: &str) -> bool {
        matches!(self.known.borrow().get(key), Some(Picture::Missing))
    }
    pub fn put(&self, key: String, image: Option<Rc<Bitmap>>) {
        let picture = image.map_or(Picture::Missing, Picture::Ready);
        self.known.borrow_mut().insert(key, picture);
    }
    pub fn wanted(&self) -> Vec<String> {
        self.wanted.take()
    }
    pub fn keep(&self, keys: &[String]) {
        self.known.borrow_mut().retain(|key, _| keys.contains(key));
    }
}

pub struct TrayItem {
    pub id: TrayId,
    pub name: String,
    pub more: String,
    pub picture: Option<Rc<Bitmap>>,
}

pub struct Model {
    pub look: Look,
    pub bar: BarSettings,
    /// Settings as they are stored, for the settings panel.
    pub values: SettingValues,
    pub config: AppearanceConfig,
    pub synced: bool,
    pub try_mode: bool,
    /// Shown in Start when something needs to be known.
    pub notice: Option<String>,
    pub hub: Option<std::path::PathBuf>,

    pub now: Moment,
    pub sample: Sample,
    pub history: History,
    pub rows: Vec<ProcRow>,
    pub machine: Machine,
    /// The last minute of every disk, network card and graphics card.
    pub lines: Lines,
    pub tab: TaskTab,
    pub order: Order,
    pub shown: Shown,
    /// Apps whose processes are listed one by one, by exe.
    pub unfolded: Vec<String>,
    /// What the Performance page shows.
    pub part: String,
    pub battery: Option<Battery>,
    pub weather: Option<Weather>,
    pub audio: Option<Audio>,
    pub brightness: Option<f32>,
    /// `None`: Windows does not let us read them.
    pub notes: Option<Vec<Note>>,
    pub unread: bool,

    pub apps: Vec<BarApp>,
    pub active: isize,
    pub active_title: String,
    pub entries: Vec<Entry>,
    pub start: Start,
    pub view: StartView,
    pub typing: Typing,
    pub carry: Option<Carry>,
    /// The pinned tiles as they were painted last.
    pub tiles: RefCell<Vec<(String, Rect)>>,
    pub icons: Icons,
    pub first_app: usize,
    pub tray: Vec<TrayItem>,
    pub tray_over: Option<TrayId>,

    pub panel_app: String,
    pub month: (i32, u32),
    pub query: String,
    pub scroll: f32,
    /// How far the open panel can scroll; told by the panel when it is painted.
    pub scroll_room: std::cell::Cell<f32>,
    /// Pressed once; the second press does it.
    pub armed: Option<Act>,
}

impl Model {
    pub fn active_app(&self) -> Option<&BarApp> {
        self.apps
            .iter()
            .find(|app| app.wins.iter().any(|win| win.hwnd == self.active))
    }
    pub fn panel_app(&self) -> Option<&BarApp> {
        self.apps.iter().find(|app| app.key == self.panel_app)
    }
    pub fn entry(&self, key: &str) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|entry| entry.id.eq_ignore_ascii_case(key))
    }
    /// What its icon is taken from and what starts it: some windows go by a name that the Start menu
    /// does not know.
    pub fn source(&self, app: &BarApp) -> String {
        if self.entry(&app.key).is_some() || app.key.contains(":\\") {
            return app.key.clone();
        }
        app.wins
            .first()
            .map(|win| win.exe.clone())
            .filter(|exe| !exe.is_empty())
            .unwrap_or_else(|| app.key.clone())
    }
    pub fn is_armed(&self, act: &Act) -> bool {
        self.armed.as_ref() == Some(act)
    }
    pub fn scroll_by(&self, room: f32) -> f32 {
        let room = room.max(0.0);
        self.scroll_room.set(room);
        self.scroll.clamp(0.0, room)
    }
}
