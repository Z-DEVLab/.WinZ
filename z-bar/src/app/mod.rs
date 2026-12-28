//! Holds the state and decides what happens.
#[path = "act.app.rs"]
mod act;
#[path = "input.app.rs"]
mod input;
#[path = "shell.app.rs"]
mod shell;
#[path = "start.app.rs"]
mod start;
#[path = "tray.app.rs"]
mod tray;
#[path = "window.app.rs"]
mod window;

pub use window::run;

use crate::core::apps::{first_pins, group, Win};
use crate::core::bar::{manifest, BarSettings, Metric, APP_ID, MANIFEST};
use crate::core::layout::{
    anchor, arrange, hidden_offset, panel_rect, reveal_zone, PillId, Placed, Spots, GAP, MARGIN,
};
use crate::core::look::Look;
use crate::core::machine::{Lines, Machine};
use crate::core::saved::Saved;
use crate::core::start::Start;
use crate::core::usage::{sort, Column, History, Order, Sample};
use crate::platform::overlay::{animations, main_screen, transparency, Overlay, Screen};
use crate::platform::windows::{foreground, fullscreen_app, title, Changes, WinList};
use crate::platform::{audio, brightness, machine, notes, power, weather};
use crate::services::worker::{Event, Latest, Meter, Outbox, Watch, Worker};
use crate::ui::kit::{Act, Panel};
use crate::ui::marks;
use crate::ui::model::{Icons, Model, Shown, StartView, TaskTab, Typing};
use crate::ui::panel_performance::part_of;
use crate::ui::pills::{self, Item};
use crate::ui::scene::Scene;
use input::Press;
use shell::Shell;
use smooth_compose::{Bitmap, Gfx};
use smooth_motion::{Motion, Spring};
use smooth_shapes::Rect;
use std::collections::HashMap;
use std::path::PathBuf;

use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};
use tray::TrayPart;
use windows::core::Interface;
use windows::Win32::Foundation::RECT;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::UI::Composition::CompositionTarget;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use winz_shared::{
    set_language, ConfigChangeScope, ConfigStore, ConfigWatcher, WinZError, WinZResult,
};

pub const TICK: usize = 1;
pub const ANIMATE: usize = 2;
pub const SCENE: usize = 3;
pub const WINDOWS: usize = 4;
pub const TUCK: usize = 5;

const FRAME_MS: u32 = 15;
const NOTES_EVERY: Duration = Duration::from_secs(10);
const WEATHER_EVERY: Duration = Duration::from_secs(30 * 60);
const ICON_SIZE: f32 = 48.0;

pub struct App {
    pub(super) overlay: Overlay,
    target: DesktopWindowTarget,
    scene: Scene,
    m: Model,
    saved: Saved,
    saved_at: PathBuf,
    store: ConfigStore,
    shell: Option<Shell>,
    tray: TrayPart,
    screen: Screen,
    events: Receiver<Event>,
    out: Outbox,
    files: Worker,
    services: Worker,
    meter: Meter,
    list: WinList,
    wins: Vec<Win>,
    _changes: Changes,
    _watcher: Option<ConfigWatcher>,

    open: Option<Panel>,
    /// Who had the keyboard before a panel took it.
    before: isize,
    /// Windows that one click has minimised, by app, from front to back.
    put_away: HashMap<String, Vec<isize>>,
    press: Option<Press>,
    focus: Option<usize>,
    pointer: Option<(f32, f32)>,
    watching_leave: bool,
    scroll_to: f32,
    page_stale: bool,
    pills_stale: bool,
    mark_since: Option<Instant>,
    armed_until: Option<Instant>,
    covered: bool,
    /// Called to the edge over an app that covers the whole screen.
    peek: bool,
    at_edge_since: Option<Instant>,
    tucked: bool,
    outside_since: Option<Instant>,
    notes_at: Instant,
    notes_seen: i64,
    weather_at: Option<Instant>,
    volume: Latest,
    light: Latest,
    /// The meter that has opened the Task Manager.
    asked: Option<Metric>,
    /// Which part it leads to is known with the first measurement.
    find_part: bool,
    measured: Instant,
}

fn trouble(err: windows::core::Error) -> WinZError {
    WinZError::Platform(err.to_string())
}

impl App {
    pub fn new(overlay: Overlay, try_mode: bool) -> WinZResult<Self> {
        let store = ConfigStore::for_current_user()?;
        let screen = main_screen();
        let area = if try_mode { screen.work } else { screen.full };
        let gfx = Gfx::new().map_err(trouble)?;
        // SAFETY: the window lives as long as the target; both belong to this thread.
        let target = unsafe {
            gfx.compositor
                .cast::<ICompositorDesktopInterop>()
                .and_then(|interop| interop.CreateDesktopWindowTarget(overlay.glass, false))
                .map_err(trouble)?
        };
        let (sender, events) = channel();
        let out = Outbox::new(overlay.input.0 as isize, sender);
        let files = Worker::start("files", true, out.clone())?;
        let services = Worker::start("services", false, out.clone())?;

        set_language(store.load_general().language);
        let stored = store.load_app(APP_ID);
        let config = store.look_of(APP_ID);
        let bar = BarSettings::from_values(&stored.values);
        let meter = Meter::start(
            Watch {
                gpu: bar.usage.contains(&Metric::Gpu),
                ..Watch::default()
            },
            out.clone(),
        )?;
        let saved_at = store.root_dir().join(APP_ID).join("state.json");
        let saved = Saved::load(&saved_at);
        let now = power::now();
        let look = Look::new(&config);
        let size = (
            (area.right - area.left) as f32,
            (area.bottom - area.top) as f32,
        );
        let window = overlay.glass.0 as isize;
        let scene = Scene::new(&gfx, window, size, screen.scale, &look).map_err(trouble)?;
        let changes = Changes::listen(overlay.input);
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
        let m = Model {
            values: manifest().resolve(&stored.values),
            synced: stored.own_appearance.is_none(),
            look,
            bar,
            config,
            try_mode,
            notice: None,
            hub: hub_path(),
            now,
            sample: Sample::default(),
            history: History::default(),
            rows: Vec::new(),
            machine: Machine::default(),
            lines: Lines::default(),
            tab: TaskTab::Processes,
            order: Order::new(Column::Cpu),
            shown: Shown::All,
            unfolded: Vec::new(),
            part: "cpu".to_string(),
            battery: power::battery(),
            weather: None,
            audio: None,
            brightness: None,
            notes: Some(Vec::new()),
            unread: false,
            apps: Vec::new(),
            active: 0,
            active_title: String::new(),
            entries: Vec::new(),
            start: Start::default(),
            view: StartView::Home,
            typing: Typing::Query,
            carry: None,
            tiles: Default::default(),
            icons: Icons::default(),
            first_app: 0,
            tray: Vec::new(),
            tray_over: None,
            panel_app: String::new(),
            month: (now.year, now.month),
            query: String::new(),
            scroll: 0.0,
            scroll_room: std::cell::Cell::new(0.0),
            armed: None,
        };
        let mut app = Self {
            overlay,
            target,
            scene,
            m,
            saved,
            saved_at,
            store,
            shell: None,
            tray: TrayPart::new(),
            screen,
            events,
            out,
            files,
            services,
            meter,
            list: WinList::default(),
            wins: Vec::new(),
            _changes: changes,
            _watcher: watcher,
            open: None,
            before: 0,
            put_away: HashMap::new(),
            press: None,
            focus: None,
            pointer: None,
            watching_leave: false,
            scroll_to: 0.0,
            page_stale: false,
            pills_stale: false,
            mark_since: None,
            armed_until: None,
            covered: false,
            peek: false,
            at_edge_since: None,
            tucked: false,
            outside_since: None,
            notes_at: Instant::now(),
            notes_seen: notes::now(),
            weather_at: None,
            volume: Latest::default(),
            light: Latest::default(),
            asked: None,
            find_part: false,
            measured: Instant::now(),
        };
        app.write_manifest();
        app.files
            .run(|out| out.send(Event::Entries(crate::platform::apps::entries())));
        app.services
            .run(|out| out.send(Event::Notes(notes::list(false))));
        app.dress();
        app.refresh_windows();
        if !try_mode {
            app.take_over();
        }
        app.lay_out(None);
        app.overlay.show(true);
        app.overlay.timer(TICK, Some(1000));
        app.watch_edge();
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

    fn area(&self) -> RECT {
        if self.m.try_mode {
            self.screen.work
        } else {
            self.screen.full
        }
    }

    fn dress(&mut self) {
        self.scene.motion = Motion {
            reduced: self.m.look.reduce_motion || !animations(),
            ..Motion::default()
        };
        let _ = self.scene.dress(&self.m.look, transparency());
        let root = self.target.cast::<CompositionTarget>();
        let _ = root.and_then(|target| target.SetRoot(&self.scene.root));
    }

    /// The screen has another size or scale, or the graphics device is gone.
    fn rebuild(&mut self) {
        self.close_panel(false);
        self.screen = main_screen();
        let area = self.area();
        self.overlay.place(area);
        let size = (
            (area.right - area.left) as f32,
            (area.bottom - area.top) as f32,
        );
        self.scene.gfx.recover();
        let window = self.overlay.glass.0 as isize;
        let gfx = self.scene.gfx.clone();
        if let Ok(scene) = Scene::new(&gfx, window, size, self.screen.scale, &self.m.look) {
            self.scene = scene;
        }
        self.dress();
        self.lay_out(None);
    }

    fn spots(&self) -> Spots {
        if let Some(spots) = self.press.as_ref().and_then(|press| press.spots.clone()) {
            spots
        } else if self.m.bar.free {
            self.saved.spots.clone()
        } else {
            Spots::new()
        }
    }

    /// Where every pill stands and what is on it.
    fn plan(&self, spots: &Spots) -> ([Placed; 3], [Vec<Item>; 3]) {
        let words = self.scene.gfx.shared.clone();
        let screen = self.scene.area();
        let upright = |id: PillId| {
            let edge = spots.get(&id).map_or(self.m.bar.edge, |spot| spot.edge);
            edge.vertical()
        };
        let long = |id: PillId, items: &[Item]| pills::total(items, upright(id), &words);
        let controls = pills::items(&self.m, PillId::Controls, 0);
        let usage = pills::items(&self.m, PillId::Usage, 0);

        let standing = upright(PillId::Main);
        let edge = |id: PillId| spots.get(&id).map_or(self.m.bar.edge, |spot| spot.edge);
        let bare = long(PillId::Main, &pills::items(&self.m, PillId::Main, 0));
        // The apps stay in the middle, so the longer neighbour counts for both sides.
        let beside = [(PillId::Controls, &controls), (PillId::Usage, &usage)]
            .into_iter()
            .filter(|(id, _)| edge(*id) == edge(PillId::Main))
            .map(|(id, items)| long(id, items) + GAP)
            .fold(0.0, f32::max)
            * 2.0;
        let whole = if standing { screen.1 } else { screen.0 };
        // The "+n" item is already part of `bare` whenever there are apps.
        let fits = ((whole - 2.0 * MARGIN - beside - bare) / 42.0)
            .floor()
            .max(3.0) as usize;
        let main = pills::items(&self.m, PillId::Main, fits);

        let all = [controls, main, usage];
        let thick = self.m.bar.thickness;
        let placed = arrange(screen, self.m.bar.edge, spots, |id, standing| {
            let items = &all[id as usize];
            let long = pills::total(items, standing, &words);
            if standing {
                (pills::UPRIGHT, long)
            } else {
                (long, thick)
            }
        });
        (placed, all)
    }

    fn lay_out(&mut self, on: Option<Spring>) {
        self.pills_stale = false;
        let (placed, items) = self.plan(&self.spots());
        for (i, items) in items.into_iter().enumerate() {
            let mut at = placed[i];
            if self.tucked {
                let (dx, dy) = hidden_offset(&at, self.scene.area());
                at.rect = at.rect.offset(dx, dy);
            }
            let _ = self.scene.set_pill(i, items, at, &self.m, on);
        }
        self.fetch_icons();
        self.touchable();
    }

    /// The pointer only belongs to us where something can be clicked.
    fn touchable(&self) {
        let scale = self.scene.scale;
        let pills = &self.scene.pills;
        let mut areas: Vec<Rect> = if self.tucked {
            vec![self.edge_zone()]
        } else {
            pills.iter().map(|pill| pill.placed.rect).collect()
        };
        if self.open.is_some() {
            areas.push(self.scene.panel_at);
        }
        let areas: Vec<Rect> = areas.into_iter().map(|r| r.scale(scale)).collect();
        self.overlay.touchable(&areas);
    }

    fn edge_zone(&self) -> Rect {
        let pills = PillId::ALL.map(|id| self.scene.pills[id as usize].placed);
        reveal_zone(&pills, self.scene.area())
    }

    /// Another window may lie above ours at the edge, so the pointer is looked at as well.
    fn watch_edge(&self) {
        let needed = self.m.bar.auto_hide || self.covered;
        self.overlay.timer(TUCK, needed.then_some(100));
    }

    /// Nothing of the bar can be seen.
    fn away(&self) -> bool {
        self.covered && !self.peek
    }

    fn fetch_icons(&self) {
        let px = (ICON_SIZE * self.scene.scale).round() as i32;
        for key in self.m.icons.wanted() {
            self.files.run(move |out| {
                let image = crate::platform::apps::icon(&key, px);
                out.send(Event::Icon(key, image));
            });
        }
    }

    fn refresh_windows(&mut self) {
        Changes::seen();
        self.keep_shell();
        let own = self.overlay.both();
        let front = foreground();
        if !own.contains(&front) {
            self.m.active = front;
            if self.open.is_some() && front != self.before && front != 0 && !self.overlay.focused()
            {
                self.close_panel(false);
            }
        }
        self.wins = self.list.list();
        self.group_apps();
        self.check_cover();
    }

    /// Windows takes a moment to put windows away or bring them back.
    fn look_again(&self) {
        self.overlay.timer(WINDOWS, Some(300));
    }

    fn group_apps(&mut self) {
        let apps = group(
            &self.wins,
            &self.saved.bar_pins,
            &self.m.entries,
            &self.m.apps,
        );
        self.m.active_title = title_of(&self.wins, self.m.active);
        let changed = apps != self.m.apps;
        self.m.apps = apps;
        self.pills_stale = true;
        if changed && self.open == Some(Panel::Window) {
            if self.m.panel_app().is_none() {
                self.close_panel(false);
            } else {
                self.fit_panel();
            }
        }
    }

    /// Games and films get the whole screen for themselves.
    fn check_cover(&mut self) {
        let covered = fullscreen_app(&self.overlay.both());
        if covered != self.covered {
            self.covered = covered;
            self.peek = false;
            self.at_edge_since = None;
            if covered {
                self.close_panel(false);
            }
            self.overlay.show(!covered);
            self.watch();
            self.watch_edge();
        } else if !self.away() && self.may_rise() {
            self.overlay.stay_on_top();
        }
    }

    fn watch(&self) {
        self.meter.watch(Watch {
            gpu: self.m.bar.usage.contains(&Metric::Gpu),
            table: self.open == Some(Panel::Tasks),
            paused: self.away(),
        });
    }

    /// Once a second.
    fn tick(&mut self) {
        let now = power::now();
        if now != self.m.now {
            let was_today = self.m.month == (self.m.now.year, self.m.now.month);
            if was_today {
                self.m.month = (now.year, now.month);
            }
            self.m.now = now;
            self.m.battery = power::battery();
            self.pills_stale = true;
            self.page_stale |= self.open == Some(Panel::Day);
        }
        self.keep_shell();
        if self.covered {
            self.check_cover();
        }
        if self.away() {
            return;
        }
        let words = title(self.m.active);
        if self.m.active_app().is_some() && words != self.m.active_title {
            self.m.active_title = words;
            self.pills_stale = true;
        }
        if self
            .armed_until
            .is_some_and(|until| until <= Instant::now())
        {
            self.armed_until = None;
            self.m.armed = None;
            self.page_stale = true;
        }
        if self.notes_at.elapsed() >= NOTES_EVERY {
            self.notes_at = Instant::now();
            self.services
                .run(|out| out.send(Event::Notes(notes::list(false))));
        }
        self.ask_weather();
    }

    /// Only with the switch on, and never while trying the bar out.
    fn ask_weather(&mut self) {
        if !self.m.bar.weather || self.m.try_mode {
            return;
        }
        if self
            .weather_at
            .is_some_and(|at| at.elapsed() < WEATHER_EVERY)
        {
            return;
        }
        self.weather_at = Some(Instant::now());
        self.services
            .run(|out| out.send(Event::Weather(weather::fetch())));
    }

    fn take_events(&mut self) {
        let events: Vec<Event> = self.events.try_iter().collect();
        let mut icons = false;
        for event in events {
            match event {
                Event::Stats(sample, rows) => {
                    let passed = self.measured.elapsed().as_secs_f32().round() as usize;
                    self.measured = Instant::now();
                    self.m.history.push(&sample, passed);
                    if let Some(details) = &sample.details {
                        self.m.lines.push(details, passed);
                    }
                    self.m.sample = *sample;
                    self.pills_stale = true;
                    if self.m.sample.details.is_some() && std::mem::take(&mut self.find_part) {
                        self.m.part = part_of(&self.m, Metric::Net);
                    }
                    if let Some(mut rows) = rows {
                        sort(&mut rows, self.m.order);
                        self.m.rows = rows;
                    }
                    self.page_stale |=
                        matches!(self.open, Some(Panel::Tasks | Panel::Quick)) && !self.sliding();
                }
                Event::Entries(entries) => {
                    self.m.start = self.saved.start.clone();
                    self.m
                        .start
                        .pins
                        .get_or_insert_with(|| first_pins(&entries));
                    self.m.entries = entries;
                    self.group_apps();
                    self.page_stale |= self.open == Some(Panel::Start);
                }
                Event::Icon(key, image) => {
                    let image = image.map(|i| Bitmap::new(i.w, i.h, i.bgra));
                    self.m.icons.put(key, image);
                    icons = true;
                }
                Event::Machine(machine) => {
                    self.m.machine = *machine;
                    self.page_stale |= self.open == Some(Panel::Tasks);
                }
                Event::Audio(audio) => {
                    if !self.sliding() {
                        self.m.audio = audio;
                        self.pills_stale = true;
                        self.page_stale |= self.open == Some(Panel::Quick);
                    }
                }
                Event::Brightness(level) => {
                    self.m.brightness = level;
                    if self.open == Some(Panel::Quick) {
                        self.fit_panel();
                    }
                }
                Event::Notes(list) => self.take_notes(list),
                Event::Weather(now) => {
                    self.m.weather = now.or(self.m.weather);
                    self.pills_stale = true;
                }
                Event::Tray(icons) => self.take_tray(icons),
                Event::Config => self.reload(),
                Event::GuardGone => self.guard_gone(),
            }
        }
        if icons {
            let _ = self.scene.refresh_icons(&self.m);
            self.page_stale = self.open.is_some();
        }
    }

    fn take_notes(&mut self, list: Option<Vec<notes::Note>>) {
        let same = self.m.notes == list;
        self.m.notes = list;
        let newest = self.m.notes.iter().flatten().map(|note| note.at).max();
        if self.open == Some(Panel::Day) {
            self.notes_seen = self.notes_seen.max(newest.unwrap_or(0));
            if !same {
                self.fit_panel();
            }
        }
        let unread = newest.is_some_and(|at| at > self.notes_seen);
        if unread != self.m.unread {
            self.m.unread = unread;
            self.pills_stale = true;
        }
    }

    /// Settings may have been changed here, in Z Hub or by hand.
    pub(super) fn reload(&mut self) {
        set_language(self.store.load_general().language);
        self.page_stale = true;
        let stored = self.store.load_app(APP_ID);
        let config = self.store.look_of(APP_ID);
        let bar = BarSettings::from_values(&stored.values);
        self.m.values = manifest().resolve(&stored.values);
        self.m.synced = stored.own_appearance.is_none();
        let look = Look::new(&config);
        self.m.config = config;
        let restyle = look != self.m.look || bar.mark != self.m.bar.mark;
        let moved = bar != self.m.bar;
        self.m.look = look;
        self.m.bar = bar;
        if !self.m.bar.weather {
            self.m.weather = None;
            self.weather_at = None;
        }
        if restyle {
            self.dress();
        }
        if moved {
            self.watch();
            if !self.m.bar.auto_hide {
                self.tucked = false;
            }
            self.watch_edge();
        }
        self.lay_out(self.scene.motion.panel());
        self.fit_panel();
    }

    /// After every message: paint what has changed, once.
    fn settle(&mut self) {
        if self.pills_stale && !self.away() {
            self.lay_out(self.scene.motion.panel());
        }
        if std::mem::take(&mut self.page_stale) && self.open.is_some() {
            let _ = self.scene.paint_page(&self.m);
            self.point_again();
            self.fetch_icons();
        }
        let due = self.scene.next().map(|at| {
            at.saturating_duration_since(Instant::now())
                .as_millis()
                .clamp(10, 10_000) as u32
        });
        self.overlay.timer(SCENE, due);
    }

    fn panel_place(&self, kind: Panel) -> Option<(Rect, f32)> {
        let screen = self.scene.area();
        let pill = &self.scene.pills[kind.owner() as usize].placed;
        let most = (screen.0 - 2.0 * MARGIN, self.panel_room(pill, screen));
        let (w, h, full) = self.scene.measure(kind, &self.m, most).ok()?;
        Some((panel_rect(pill, (w, h), screen), full))
    }

    fn panel_room(&self, pill: &Placed, screen: (f32, f32)) -> f32 {
        use crate::core::bar::Edge;
        use crate::core::layout::PANEL_GAP;
        let room = match pill.edge {
            Edge::Bottom => pill.rect.y - PANEL_GAP - MARGIN,
            Edge::Top => screen.1 - pill.rect.bottom() - PANEL_GAP - MARGIN,
            Edge::Left | Edge::Right => screen.1 - 2.0 * MARGIN,
        };
        room.max(200.0)
    }

    fn open_panel(&mut self, kind: Panel) {
        if self.open.is_none() {
            self.before = self.m.active;
        }
        self.tucked = false;
        self.m.query.clear();
        self.m.view = StartView::Home;
        self.m.typing = Typing::Query;
        self.m.scroll = 0.0;
        self.scroll_to = 0.0;
        self.m.armed = None;
        self.focus = None;
        self.prepare(kind);
        self.open = Some(kind);
        self.lay_out(self.scene.motion.panel());
        let Some((to, full)) = self.panel_place(kind) else {
            self.open = None;
            return;
        };
        let pill = self.scene.pills[kind.owner() as usize].placed;
        let grow_from = anchor(pill.edge);
        let _ = self
            .scene
            .open(kind, pill.rect, to, full, grow_from, &self.m);
        self.touchable();
        self.watch();
        self.fetch_icons();
        self.overlay.focus();
        if kind == Panel::Start {
            self.start_mark();
        }
    }

    fn prepare(&mut self, kind: Panel) {
        match kind {
            Panel::Day => {
                self.m.month = (self.m.now.year, self.m.now.month);
                self.m.unread = false;
                let newest = self.m.notes.iter().flatten().map(|note| note.at).max();
                self.notes_seen = self.notes_seen.max(newest.unwrap_or(0));
                self.services
                    .run(|out| out.send(Event::Notes(notes::list(true))));
            }
            Panel::Quick => {
                self.services
                    .run(|out| out.send(Event::Brightness(brightness::get())));
            }
            Panel::Tasks => {
                self.m.rows.clear();
                self.m.lines.clear();
                if self.m.machine.cpu.is_empty() {
                    self.services.run(|out| {
                        out.send(Event::Machine(Box::new(machine::read())));
                    });
                }
            }
            Panel::Settings => self.m.hub = hub_path(),
            Panel::Tray => {
                self.m.tray_over = None;
                self.listen_to_tray();
            }
            Panel::Start | Panel::Window => {}
        }
    }

    /// What is on the open panel may need more or less room now.
    fn fit_panel(&mut self) {
        let Some(kind) = self.open else { return };
        if let Some((to, full)) = self.panel_place(kind) {
            let _ = self.scene.resize(to, full, &self.m);
            self.touchable();
            self.point_again();
            self.fetch_icons();
        }
    }

    fn close_panel(&mut self, give_back: bool) {
        let Some(kind) = self.open.take() else { return };
        self.m.armed = None;
        self.m.carry = None;
        self.armed_until = None;
        self.focus = None;
        let pill = self.scene.pills[kind.owner() as usize].placed;
        let into = anchor(pill.edge);
        let _ = self.scene.close(pill.rect, into, self.m.bar.radius());
        self.touchable();
        self.watch();
        self.m.rows = Vec::new();
        self.asked = None;
        if kind == Panel::Start || kind == Panel::Tasks {
            let keep: Vec<String> = self.m.apps.iter().map(|app| self.m.source(app)).collect();
            self.m.icons.keep(&keep);
        }
        if give_back && self.before != 0 && self.overlay.focused() {
            crate::platform::windows::activate(self.before);
        }
    }

    fn save_state(&self) {
        let _ = self.saved.save(&self.saved_at);
    }

    fn start_mark(&mut self) {
        if !self.scene.motion.reduced && self.mark_since.is_none() {
            self.mark_since = Some(Instant::now());
            self.overlay.timer(ANIMATE, Some(FRAME_MS));
        }
    }

    fn animate(&mut self) {
        let mut busy = false;
        if let Some(since) = self.mark_since {
            let round = marks::period(self.m.bar.mark);
            let passed = since.elapsed().as_secs_f32() / round;
            let wanted = self.open == Some(Panel::Start) || self.over_mark();
            if passed >= 1.0 && !wanted {
                self.mark_since = None;
                let _ = self.scene.paint_mark(&self.m, 0.0);
            } else {
                if passed >= 1.0 {
                    self.mark_since = Some(since + Duration::from_secs_f32(round));
                }
                let _ = self.scene.paint_mark(&self.m, passed.fract());
                busy = true;
            }
        }
        let way = self.scroll_to - self.m.scroll;
        if way != 0.0 && self.open.is_some() {
            if way.abs() < 0.6 || self.scene.motion.reduced {
                self.m.scroll = self.scroll_to;
            } else {
                self.m.scroll += way * 0.32;
                busy = true;
            }
            self.page_stale = true;
        }
        if !busy {
            self.overlay.timer(ANIMATE, None);
        }
    }

    fn sliding(&self) -> bool {
        self.press
            .as_ref()
            .is_some_and(|press| press.slide.is_some())
    }

    fn set_audio(&mut self, level: f32) {
        self.m.audio = Some(audio::Audio {
            level,
            muted: level <= 0.0,
        });
        if self.volume.put(level) {
            let newest = self.volume.clone();
            self.services.run(move |_| {
                if let (Some(level), Ok(speaker)) = (newest.take(), audio::Speaker::current()) {
                    let _ = speaker.set(level);
                }
            });
        }
        self.pills_stale = true;
        self.page_stale = true;
    }

    fn arm(&mut self, act: Act) -> bool {
        if self.m.is_armed(&act) {
            self.m.armed = None;
            self.armed_until = None;
            return true;
        }
        self.m.armed = Some(act);
        self.armed_until = Some(Instant::now() + Duration::from_secs(3));
        self.page_stale = true;
        false
    }
}

fn title_of(wins: &[Win], id: isize) -> String {
    wins.iter()
        .find(|win| win.hwnd == id)
        .map(|win| win.title.clone())
        .unwrap_or_default()
}

/// `<Z Hub>\.data\.app\Z Bar\z-bar.exe` knows its way back.
fn hub_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let hub = exe.ancestors().nth(4)?.join("z-hub.exe");
    hub.is_file().then_some(hub)
}
