//! Holds the state and decides what happens.
#[path = "act.app.rs"]
mod act;
#[path = "events.app.rs"]
mod events;
#[path = "files.app.rs"]
mod files;
#[path = "go.app.rs"]
mod go;
#[path = "keys.app.rs"]
mod keys;
#[path = "mouse.app.rs"]
mod mouse;
#[path = "window.app.rs"]
mod window;

pub use window::{hand_over, run};

use crate::core::geometry::{Rows, View};
use crate::core::place::Place;
use crate::core::saved::{Habit, Saved, Window};
use crate::core::settings::{manifest, Settings, APP_ID, MANIFEST};
use crate::core::tab::Tab;
use crate::core::undo::History;
use crate::platform::folders::{now, Known};
use crate::platform::{clipboard, window as win};
use crate::services::events::{Event, Outbox};
use crate::services::jobs::Question;
use crate::services::pictures::{Ask, Painters};
use crate::services::search::Search;
use crate::services::watch::Eyes;
use crate::ui::model::{Card, Counts, JobState, Model, Pictures, Wish};
use crate::ui::scene::{Part, Scene};
use mouse::Press;
use smooth_compose::Gfx;
use smooth_motion::Motion;
use std::cell::Cell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};
use windows::core::Interface;
use windows::Win32::Foundation::HWND;
use windows::UI::Composition::CompositionTarget;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use winz_glass::look::Look;
use winz_glass::system::{animations, transparency};
use winz_shared::{
    set_language, ConfigChangeScope, ConfigStore, ConfigWatcher, WinZError, WinZResult,
};

const ANIMATE: usize = 1;
const JOBS: usize = 2;
const REFRESH: usize = 3;
const SEARCH: usize = 4;
const FLOATS: usize = 5;
const SAVE: usize = 6;
const MINUTE: usize = 7;

const DONE_STAYS: Duration = Duration::from_secs(7);

/// What has to be painted again.
#[derive(Default)]
struct Stale {
    top: bool,
    nav: bool,
    main: bool,
    side: bool,
    status: bool,
    dock: bool,
    jobs: bool,
    card: bool,
}

/// Things that wait for the user while Windows keeps sending messages; they run when the app is not busy.
enum Later {
    Drag(Vec<PathBuf>),
    WindowsMenu(Vec<PathBuf>, i32, i32),
    OpenWith(PathBuf),
    Properties(PathBuf),
}

pub struct App {
    win: HWND,
    _target: DesktopWindowTarget,
    scene: Scene,
    m: Model,
    store: ConfigStore,
    saved_at: PathBuf,
    events: Receiver<Event>,
    out: Outbox,
    painters: Painters,
    eyes: Eyes,
    _watcher: Option<ConfigWatcher>,

    stale: Stale,
    later: Vec<Later>,
    rounds: u64,
    search: Option<(u64, Search)>,
    changes: History,
    questions: VecDeque<(u64, Question)>,
    asking: Option<Question>,
    closing: Vec<(u64, Instant)>,
    done_titles: Vec<(u64, String)>,
    /// A new folder gets its name as soon as it is in the list.
    name_next: Option<String>,

    press: Option<Press>,
    pointer: Option<(f32, f32)>,
    watching: bool,
    scroll_to: f32,
    card_at: Option<(f32, f32)>,
    /// Where the right button was pressed.
    menu_at: (f32, f32),
    heard: (String, Instant),
    half: Option<u16>,
    /// The user knows that work is still running.
    warned: bool,
}

fn trouble(err: windows::core::Error) -> WinZError {
    WinZError::Platform(err.to_string())
}

impl App {
    pub fn new(window: HWND, first: Option<Place>) -> WinZResult<Self> {
        let store = ConfigStore::for_current_user()?;
        let gfx = Gfx::new().map_err(trouble)?;
        let target = win::target(&gfx, window).map_err(trouble)?;
        let (sender, events) = channel();
        let out = Outbox::new(window.0 as isize, sender);
        set_language(store.load_general().language);
        let stored = store.load_app(APP_ID);
        let config = store.look_of(APP_ID);
        let settings = Settings::from_values(&stored.values);
        let saved_at = store.root_dir().join(APP_ID).join("state.json");
        let saved = Saved::load(&saved_at);
        rf_win::fastcopy::set_journal_dir(store.root_dir().join(APP_ID).join("jobs"));
        rf_win::fileops::set_dialog_owner(window.0 as isize);

        let mut places: Vec<Place> = Vec::new();
        let mut tab = 0;
        if settings.restore_tabs {
            places.extend(saved.tabs.iter().filter_map(|text| Place::read(text)));
            tab = saved.tab.min(places.len().saturating_sub(1));
        }
        if let Some(first) = first {
            tab = places
                .iter()
                .position(|place| *place == first)
                .unwrap_or(places.len());
            if tab == places.len() {
                places.push(first);
            }
        }
        if places.is_empty() {
            places.push(Place::Home);
        }
        let watcher = {
            let out = out.clone();
            ConfigWatcher::start(store.root_dir(), move |scope| {
                let ours = match &scope {
                    ConfigChangeScope::Appearance | ConfigChangeScope::General => true,
                    ConfigChangeScope::App(id) => id == APP_ID,
                    ConfigChangeScope::Other => false,
                };
                if ours {
                    out.send(Event::Config);
                }
            })
            .ok()
        };
        let scene = Scene::new(&gfx, win::scale(window)).map_err(trouble)?;
        let usual = Habit {
            view: settings.open_view,
            sort: Default::default(),
        };
        let m = Model {
            look: Look::new(&config),
            settings,
            values: manifest().resolve(&stored.values),
            config,
            synced: stored.own_appearance.is_none(),
            hub: hub_path(),
            saved,
            known: Known::read(),
            drives: Vec::new(),
            now: now(),
            tabs: places
                .into_iter()
                .map(|place| Tab::new(place, usual))
                .collect(),
            tab,
            rows: Rows::default(),
            typing: None,
            text_at: Cell::new(0.0),
            band: None,
            drop_on: None,
            drop_here: false,
            card: None,
            card_scroll: 0.0,
            nav_scroll: 0.0,
            jobs: Vec::new(),
            clip: None,
            zoomed: false,
            pictures: Pictures::default(),
            counts: Counts::default(),
        };
        let mut app = Self {
            win: window,
            _target: target.clone(),
            scene,
            m,
            store,
            saved_at,
            painters: Painters::start(&out),
            eyes: Eyes::start(&out),
            events,
            out,
            _watcher: watcher,
            stale: Stale::default(),
            later: Vec::new(),
            rounds: 0,
            search: None,
            changes: History::default(),
            questions: VecDeque::new(),
            asking: None,
            closing: Vec::new(),
            done_titles: Vec::new(),
            name_next: None,
            press: None,
            pointer: None,
            watching: false,
            scroll_to: 0.0,
            card_at: None,
            menu_at: (0.0, 0.0),
            heard: (String::new(), Instant::now()),
            half: None,
            warned: false,
        };
        app.write_manifest();
        for i in 0..app.m.tabs.len() {
            let habit = app.habit(&app.m.tabs[i].place);
            app.m.tabs[i].view = habit.view;
            app.m.tabs[i].sort = habit.sort;
        }
        target
            .cast::<CompositionTarget>()
            .and_then(|target| target.SetRoot(&app.scene.root))
            .map_err(trouble)?;
        app.dress();
        app.see_clipboard();
        app.see_drives();
        app.load();
        win::timer(window, MINUTE, Some(30_000));
        Ok(app)
    }

    /// Z Hub builds its settings page from this file.
    fn write_manifest(&self) {
        let file = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.parent()?.join(winz_shared::APP_MANIFEST_FILE)));
        if let Some(file) = file {
            if std::fs::read_to_string(&file).ok().as_deref() != Some(MANIFEST) {
                let _ = std::fs::write(file, MANIFEST);
            }
        }
    }

    fn dress(&mut self) {
        self.scene.motion = Motion {
            reduced: self.m.look.reduce_motion || !animations(),
            ..Motion::default()
        };
        let _ = self.scene.dress(&self.m.look, transparency());
        self.all_stale();
    }

    fn all_stale(&mut self) {
        self.stale = Stale {
            top: true,
            nav: true,
            main: true,
            side: true,
            status: true,
            dock: true,
            jobs: true,
            card: true,
        };
    }

    /// The list and everything that speaks about it.
    fn list_stale(&mut self) {
        self.stale.main = true;
        self.stale.side = true;
        self.stale.status = true;
        self.stale.dock = true;
    }

    fn resized(&mut self, w: i32, h: i32) {
        if w <= 0 || h <= 0 {
            return;
        }
        self.scene.scale = win::scale(self.win);
        self.m.zoomed = win::zoomed(self.win);
        let _ = self
            .scene
            .resize((w as f32, h as f32), self.m.zoomed, self.shows_preview());
        self.measure_rows();
        self.keep_scroll();
        self.all_stale();
    }

    fn shows_preview(&self) -> bool {
        self.m.settings.preview && self.m.here().place != Place::Home
    }

    /// Another place or setting may show or hide the preview.
    fn arrange(&mut self) {
        let size = self.scene.size;
        let scale = self.scene.scale;
        let shown = self.scene.places.side.w > 0.0;
        if shown != self.shows_preview() && size.0 > 0.0 {
            let px = ((size.0 * scale).round(), (size.1 * scale).round());
            let _ = self.scene.resize(px, self.m.zoomed, self.shows_preview());
            self.all_stale();
        }
        self.measure_rows();
    }

    fn measure_rows(&mut self) {
        let main = self.scene.places.main;
        self.m.rows = Rows {
            view: self.m.here().view,
            w: main.w,
            h: main.h,
            count: self.m.here().len(),
        };
    }

    fn room(&self) -> f32 {
        if self.m.here().place == Place::Home {
            (self.scene.start_high - self.scene.places.main.h).max(0.0)
        } else {
            self.m.rows.room()
        }
    }

    fn keep_scroll(&mut self) {
        let room = self.room();
        self.scroll_to = self.scroll_to.clamp(0.0, room);
        let tab = self.m.here_mut();
        tab.scroll = tab.scroll.clamp(0.0, room);
    }

    /// After every message: paint what has changed, once.
    fn settle(&mut self) {
        let stale = std::mem::take(&mut self.stale);
        let paint = [
            (stale.top, Part::Top),
            (stale.nav, Part::Nav),
            (stale.main, Part::Main),
            (stale.side, Part::Side),
            (stale.status, Part::Status),
        ];
        let any = paint.iter().any(|(on, _)| *on);
        for (_, part) in paint.into_iter().filter(|(on, _)| *on) {
            if let Err(err) = self.scene.paint(part, &self.m) {
                if self.scene.gfx.recover() {
                    self.all_stale();
                }
                eprintln!("z-file: {part:?}: {err}");
            }
        }
        if stale.dock || stale.main {
            let _ = self.scene.dock(&self.m);
        }
        if stale.jobs {
            let _ = self.scene.jobs(&self.m);
        }
        if stale.card {
            let _ = self.scene.card(&self.m, self.card_at);
        }
        if any {
            let _ = self.scene.place_caret(&self.m);
        }
        if any || stale.dock || stale.jobs || stale.card {
            self.light();
        }
        self.fetch();
        let due = self.scene.tick(Instant::now()).map(|at| {
            at.saturating_duration_since(Instant::now())
                .as_millis()
                .clamp(10, 1000) as u32
        });
        win::timer(self.win, FLOATS, due);
        if !self.later.is_empty() {
            win::post(self.win, window::WM_LATER);
        }
    }

    fn light(&self) {
        let at = self
            .pointer
            .filter(|_| !matches!(self.press, Some(Press::Band { .. } | Press::Bar)))
            .and_then(|(x, y)| self.scene.find(x, y));
        let _ = self.scene.hover(at);
    }

    fn fetch(&self) {
        let scale = self.scene.scale;
        for (key, path, wish, size) in self.m.pictures.wanted() {
            let px = (size * scale).round() as i32;
            let ask = match wish {
                Wish::Icon => Ask::Icon(path, px),
                Wish::Content => Ask::Content(path, px),
            };
            self.painters.ask(key, ask);
        }
        let hidden = self.m.settings.hidden;
        for path in self.m.counts.wanted() {
            self.painters.ask(String::new(), Ask::Count(path, hidden));
        }
    }

    fn see_clipboard(&mut self) {
        let clip = if clipboard::has_files() {
            clipboard::files(self.win.0 as isize)
        } else {
            None
        };
        if clip != self.m.clip {
            self.m.clip = clip;
            self.stale.main = true;
            self.stale.dock = true;
        }
    }

    fn see_drives(&self) {
        self.out.run("drives", |out| {
            out.send(Event::Drives(rf_win::drives::visible_drives()));
        });
    }

    fn save_soon(&self) {
        win::timer(self.win, SAVE, Some(800));
    }

    fn save(&mut self) {
        win::timer(self.win, SAVE, None);
        self.m.saved.tabs = self.m.tabs.iter().map(|tab| tab.place.text()).collect();
        self.m.saved.tab = self.m.tab;
        if let Some(window) = win::normal_place(self.win) {
            self.m.saved.window = Some(window);
        }
        let _ = self.m.saved.save(&self.saved_at);
    }

    /// Settings may have been changed here, in Z Hub or by hand.
    pub(super) fn reload_settings(&mut self) {
        set_language(self.store.load_general().language);
        let stored = self.store.load_app(APP_ID);
        let config = self.store.look_of(APP_ID);
        let settings = Settings::from_values(&stored.values);
        self.m.values = manifest().resolve(&stored.values);
        self.m.synced = stored.own_appearance.is_none();
        self.m.hub = hub_path();
        let look = Look::new(&config);
        self.m.config = config;
        if look != self.m.look {
            self.m.look = look;
            self.dress();
        }
        let old = std::mem::replace(&mut self.m.settings, settings);
        if old.open_view != settings.open_view {
            let habit = self.habit(&self.m.here().place);
            self.m.here_mut().view = habit.view;
        }
        if old.hidden != settings.hidden {
            self.m.counts.clear();
            self.refresh();
        }
        self.arrange();
        self.keep_scroll();
        self.all_stale();
    }

    fn close_card(&mut self) {
        if self.m.card.take().is_some() {
            self.stale.card = true;
        }
        self.card_at = None;
        self.ask_next();
    }

    fn open_card(&mut self, card: Card, at: Option<(f32, f32)>) {
        // A question that waits for its answer stays.
        if self.asking.is_some() {
            return;
        }
        self.m.card = Some(card);
        self.m.card_scroll = 0.0;
        self.card_at = at;
        self.stale.card = true;
    }

    fn ask_next(&mut self) {
        let free = matches!(self.m.card, None | Some(Card::Menu(_)));
        if self.asking.is_some() || !free {
            return;
        }
        if let Some((_, question)) = self.questions.pop_front() {
            self.m.card = Some(Card::Taken {
                names: question.names.clone(),
                folder: question.folder.clone(),
            });
            self.card_at = None;
            self.stale.card = true;
            self.asking = Some(question);
        }
    }

    fn busy(&self) -> bool {
        self.m
            .jobs
            .iter()
            .any(|job| matches!(job.state, JobState::Running(_)))
    }

    fn usual(&self, place: &Place) -> Habit {
        let mut habit = Habit {
            view: self.m.settings.open_view,
            sort: Default::default(),
        };
        if *place == Place::Bin {
            habit.view = View::List;
            habit.sort = habit.sort.clicked(crate::core::item::SortKey::Modified);
        }
        habit
    }
    fn habit(&self, place: &Place) -> Habit {
        self.m
            .saved
            .habit(&place.text())
            .unwrap_or_else(|| self.usual(place))
    }
}

/// Z Hub keeps its apps in `.data\.app\<name>` next to itself.
fn hub_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let hub = exe.ancestors().nth(4)?.join("z-hub.exe");
    hub.is_file().then_some(hub)
}

/// Where the window was, unless that screen is gone.
fn remembered(saved: &Saved) -> Option<Window> {
    saved.window.filter(|w| w.w >= 300 && w.h >= 200)
}
