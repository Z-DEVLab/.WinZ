//! What a click does.
use super::App;
use crate::core::apps::{click, Click};
use crate::core::bar::{manifest, Metric, APP_ID};
use crate::core::saved::toggle;
use crate::core::text::shift_month;
use crate::core::usage::{sort, Column, Order, ProcRow};
use crate::platform::power::Power;
use crate::platform::{apps, audio, keys, notes, power, process, windows};
use crate::ui::kit::{Act, Panel, Tool};
use crate::ui::model::TaskTab;
use crate::ui::panel_performance::part_of;
use serde_json::{json, Value};
use std::time::Duration;
use winz_shared::{theme_preset, AppearanceConfig, GeneralSettings, ThemeMode, THEME_PRESETS};

impl App {
    pub(super) fn act(&mut self, act: Act) {
        match act {
            Act::Open(panel) if self.open == Some(panel) => self.close_panel(true),
            Act::Open(panel) => self.open_panel(panel),
            Act::Tasks(metric) => self.show_tasks(metric),
            Act::Close => self.close_panel(true),
            Act::Light => self.switch_light(),
            Act::MoreApps => {
                self.m.first_app = if self.m.first_app + 5 >= self.m.apps.len() {
                    0
                } else {
                    self.m.first_app + 5
                };
                self.pills_stale = true;
            }
            Act::App(key) => self.click_app(&key),
            Act::AppPanel(key) => self.show_windows(key),
            Act::ActiveApp => {
                if let Some(key) = self.m.active_app().map(|app| app.key.clone()) {
                    self.show_windows(key);
                }
            }
            Act::TrayIcon(id) => self.press_tray(id, false),
            Act::TrayMenu(id) => self.press_tray(id, true),
            Act::Launch(key) => self.launch(key),
            Act::PinStart(_)
            | Act::Edit(_)
            | Act::OpenFolder(_)
            | Act::Fill(_)
            | Act::Back
            | Act::AllApps
            | Act::NewFolder(_)
            | Act::PutIn(..)
            | Act::TakeOut(_)
            | Act::RemoveFolder(_)
            | Act::Shift(..)
            | Act::Type(_)
            | Act::TagColor(..)
            | Act::FolderIcon(..)
            | Act::FolderColor(..) => self.arrange_start(act),
            Act::PinBar(key) => {
                toggle(&mut self.saved.bar_pins, &key);
                self.save_state();
                self.group_apps();
                self.page_stale = true;
            }
            Act::Activate(id) => {
                self.close_panel(false);
                windows::activate(id);
            }
            Act::Minimize(id) => {
                self.close_panel(false);
                windows::minimize(id);
            }
            Act::CloseWindows(ids) => {
                let all = self.m.panel_app().map_or(0, |app| app.wins.len());
                if ids.len() >= all {
                    self.close_panel(false);
                }
                ids.into_iter().for_each(windows::close);
            }
            Act::Mute => self.mute(),
            Act::Volume | Act::Brightness => {}
            Act::Tool(tool) => self.tool(tool),
            Act::Power(what) => {
                if what == Power::Lock || self.arm(Act::Power(what)) {
                    self.close_panel(false);
                    self.services.run(move |_| power::run(what));
                }
            }
            Act::Set(key, value) => self.set(key, &value),
            Act::Sync => {
                let own = self.m.synced.then(|| self.m.config.clone());
                let _ = self.store.save_app_appearance(APP_ID, own.as_ref());
                self.reload();
            }
            Act::Preset(i) => {
                let config = self.m.config.clone().with_preset(&THEME_PRESETS[i]);
                self.wear(&config);
            }
            Act::Glass(glass_style) => {
                let config = AppearanceConfig {
                    glass_style,
                    ..self.m.config.clone()
                };
                self.wear(&config);
            }
            Act::Language(language) => {
                let general = GeneralSettings { language };
                if let Err(err) = self.store.save_general(&general) {
                    self.m.notice = Some(err.detail().to_string());
                }
                self.reload();
            }
            Act::Hub => {
                if let Some(hub) = self.m.hub.clone() {
                    self.launch(hub.to_string_lossy().into_owned());
                }
            }
            Act::Month(by) => {
                self.m.month = shift_month(self.m.month.0, self.m.month.1, by);
                self.page_stale = true;
            }
            Act::Note(id) => self.open_note(id),
            Act::ClearNotes => {
                self.m.notes = Some(Vec::new());
                self.fit_panel();
                self.services.run(|_| notes::clear());
            }
            Act::End(exe) => self.end(exe),
            Act::EndOne(pid, started) => self.end_one(pid, started),
            Act::Tab(tab) => {
                self.m.tab = tab;
                self.turn_page();
            }
            Act::Sort(column) => {
                self.m.order = self.m.order.click(column);
                sort(&mut self.m.rows, self.m.order);
                self.turn_page();
            }
            Act::Show(which) => {
                self.m.shown = which;
                self.turn_page();
            }
            Act::Unfold(exe) => {
                toggle(&mut self.m.unfolded, &exe);
                self.page_stale = true;
            }
            Act::Part(key) => {
                self.m.part = key;
                self.page_stale = true;
            }
            Act::WindowsTaskManager => self.launch(r"C:\Windows\System32\Taskmgr.exe".to_string()),
        }
    }

    /// A meter on the bar leads to who causes its value. Nobody can say that of the network
    /// without higher rights, so that one leads to its graph.
    fn show_tasks(&mut self, metric: Metric) {
        let column = match metric {
            Metric::Cpu => Some(Column::Cpu),
            Metric::Ram => Some(Column::Ram),
            Metric::Gpu => Some(Column::Gpu),
            Metric::Disk => Some(Column::Disk),
            Metric::Net => None,
        };
        let same = self.asked == Some(metric);
        if self.open == Some(Panel::Tasks) && same {
            self.close_panel(true);
            return;
        }
        self.asked = Some(metric);
        if let Some(column) = column {
            self.m.tab = TaskTab::Processes;
            self.m.order = Order::new(column);
            sort(&mut self.m.rows, self.m.order);
        } else {
            self.m.tab = TaskTab::Performance;
            self.m.part = part_of(&self.m, metric);
            self.find_part = self.m.sample.details.is_none();
        }
        if self.open == Some(Panel::Tasks) {
            self.turn_page();
        } else {
            self.open_panel(Panel::Tasks);
        }
    }

    pub(super) fn turn_page(&mut self) {
        self.scroll_to = 0.0;
        self.m.scroll = 0.0;
        self.page_stale = true;
    }

    fn end_one(&mut self, pid: u32, started: u64) {
        if self.arm(Act::EndOne(pid, started)) {
            self.files.run(move |_| {
                process::end(pid, started);
            });
        }
        self.page_stale = true;
    }

    fn click_app(&mut self, key: &str) {
        let Some(app) = self.m.apps.iter().find(|app| app.key == key) else {
            return;
        };
        let source = self.m.source(app);
        let ids: Vec<isize> = app.wins.iter().map(|win| win.hwnd).collect();
        // What Windows says now, not what the last message said.
        let wins: Vec<(isize, bool)> = windows::from_front(&ids)
            .into_iter()
            .map(|id| (id, windows::minimized(id)))
            .collect();
        let own = self.overlay.both();
        let front = Some(windows::foreground())
            .filter(|id| !own.contains(id))
            .unwrap_or(self.m.active);
        let together = self.put_away.get(key).cloned().unwrap_or_default();
        let _ = self.scene.hop(key);
        match click(&wins, front, &together) {
            Click::Launch => self.launch(source),
            Click::Minimize(ids) => {
                self.close_panel(false);
                ids.iter().copied().for_each(windows::minimize);
                self.put_away.insert(key.to_string(), ids);
            }
            Click::Show(ids) => {
                self.close_panel(false);
                self.put_away.remove(key);
                ids.into_iter().for_each(windows::activate);
            }
        }
        self.look_again();
    }

    fn show_windows(&mut self, key: String) {
        if self.open == Some(Panel::Window) && self.m.panel_app == key {
            self.close_panel(true);
            return;
        }
        self.m.panel_app = key;
        self.open_panel(Panel::Window);
    }

    fn launch(&mut self, key: String) {
        self.close_panel(false);
        self.files.run(move |_| apps::launch(&key));
    }

    fn mute(&mut self) {
        let Some(audio) = &mut self.m.audio else {
            return;
        };
        audio.muted = !audio.muted;
        let on = audio.muted;
        self.services.run(move |_| {
            if let Ok(speaker) = audio::Speaker::current() {
                let _ = speaker.mute(on);
            }
        });
        self.pills_stale = true;
        self.page_stale = true;
    }

    fn tool(&mut self, tool: Tool) {
        let page = match tool {
            Tool::Screen => "ms-settings:display",
            Tool::Bluetooth => "ms-settings:bluetooth",
            Tool::Network => "ms-settings:network",
            Tool::WindowsSettings => "ms-settings:",
            Tool::NotificationAccess => "ms-settings:privacy-notifications",
            Tool::Clipboard => return self.shortcut(b'V'),
            Tool::Notifications => return self.shortcut(b'N'),
            Tool::Tray => {
                if self.show_tray() {
                    self.close_panel(false);
                } else {
                    self.shortcut(b'B');
                }
                return;
            }
        };
        self.launch(page.to_string());
    }

    /// Windows answers these for the window in front, so that one has to be back first.
    fn shortcut(&mut self, letter: u8) {
        self.close_panel(true);
        self.services.run(move |_| {
            std::thread::sleep(Duration::from_millis(140));
            keys::win_with(letter);
        });
    }

    fn set(&mut self, key: &str, value: &Value) {
        if self.store.save_app_value(manifest(), key, value).is_ok() {
            self.reload();
        }
    }

    pub(super) fn set_layout(&mut self, free: bool) {
        if self.m.bar.free != free {
            self.set("layout", &json!(if free { "free" } else { "row" }));
        }
    }

    /// A look of its own, only for this app.
    fn wear(&mut self, config: &AppearanceConfig) {
        let _ = self.store.save_app_appearance(APP_ID, Some(config));
        self.reload();
    }

    /// Follows Sync Theme: with it on, all apps of WinZ change together.
    fn switch_light(&mut self) {
        let config = if self.m.config.theme == ThemeMode::Dark {
            self.saved.dark = Some(self.m.config.clone());
            self.save_state();
            let Some(light) = theme_preset("mist") else {
                return;
            };
            self.m.config.clone().with_preset(light)
        } else {
            let dark = self.saved.dark.clone();
            let dark = dark.filter(|config| config.theme == ThemeMode::Dark);
            let colors =
                dark.unwrap_or_else(|| AppearanceConfig::default().with_preset(&THEME_PRESETS[0]));
            AppearanceConfig {
                glass_style: self.m.config.glass_style,
                glass_opacity: self.m.config.glass_opacity,
                reduce_motion: self.m.config.reduce_motion,
                ..colors
            }
        };
        if self.m.synced {
            let _ = self.store.save_appearance(&config);
            self.reload();
        } else {
            self.wear(&config);
        }
    }

    fn open_note(&mut self, id: u32) {
        let Some(list) = &mut self.m.notes else {
            return;
        };
        let Some(at) = list.iter().position(|note| note.id == id) else {
            return;
        };
        let note = list.remove(at);
        self.services.run(move |_| notes::remove(id));
        if note.app_id.is_empty() {
            self.fit_panel();
        } else {
            self.launch(note.app_id);
        }
    }

    fn end(&mut self, exe: String) {
        if !self.arm(Act::End(exe.clone())) {
            return;
        }
        let row: Option<ProcRow> = self
            .m
            .rows
            .iter()
            .position(|row| row.exe == exe)
            .map(|at| self.m.rows.remove(at));
        if let Some(row) = row.filter(|row| row.can_end) {
            self.files.run(move |_| {
                for one in row.members {
                    process::end(one.pid, one.started);
                }
            });
        }
        self.page_stale = true;
    }
}
