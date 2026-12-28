//! What a click does.
use super::{win, App};
use crate::core::field::Field;
use crate::core::place::{name_of, Place};
use crate::core::settings::{manifest, APP_ID};
use crate::platform::shell;
use crate::services::jobs::{Answer, Work};
use crate::ui::cards::is_zip;
use crate::ui::icons;
use crate::ui::model::{Act, Card, Deed, JobState, MenuItem, Typing, What};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use windows::Win32::UI::WindowsAndMessaging::{SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE};
use winz_shared::{t, tf, AppearanceConfig, GeneralSettings, THEME_PRESETS};

fn item(icon: &'static str, label: &str, keys: &'static str, act: Act) -> Option<MenuItem> {
    Some(MenuItem {
        icon,
        label: label.into(),
        keys,
        act,
    })
}

impl App {
    pub(super) fn act(&mut self, act: Act) {
        if matches!(self.m.card, Some(Card::Menu(_))) {
            self.close_card();
        }
        match act {
            Act::Tab(i) => self.switch(i),
            Act::CloseTab(i) => self.close_tab(i),
            Act::NewTab => self.open_tab(Place::Home),
            Act::Settings => {
                if matches!(self.m.card, Some(Card::Settings)) {
                    self.close_card();
                } else {
                    self.open_card(Card::Settings, Some((f32::MAX, 52.0)));
                }
            }
            Act::Minimize => win::command(self.win, SC_MINIMIZE),
            Act::Maximize => {
                let what = if self.m.zoomed {
                    SC_RESTORE
                } else {
                    SC_MAXIMIZE
                };
                win::command(self.win, what);
            }
            Act::Close => win::command(self.win, SC_CLOSE),
            Act::Back => self.go_back(),
            Act::Ahead => self.go_ahead(),
            Act::Up => self.go_up(),
            Act::Go(place) => self.go(place),
            Act::GoInTab(place) => self.open_tab(place),
            Act::Address => self.type_address(),
            Act::Search => self.type_search(),
            Act::ClearSearch => {
                self.end_search();
                self.type_search();
            }
            Act::View(view) => self.view(view),
            Act::Preview => self.set("previewPane", &json!(!self.m.settings.preview)),
            Act::Sort(key) => self.sort(key),
            Act::Do(deed) => self.deed(deed),
            Act::Pin(path) => self.pin(&path),
            Act::PlaceMenu(place) => self.place_menu(&place),
            Act::Answer(answer) => self.answered(answer),
            Act::Sure(paths, forever) => {
                self.close_card();
                self.start(if forever {
                    Work::Destroy(paths)
                } else {
                    Work::Recycle(paths)
                });
            }
            Act::SureEmpty => {
                self.close_card();
                self.start(Work::EmptyBin);
            }
            Act::Dismiss => self.dismiss(),
            Act::JobPause(id) => self.with_job(id, |progress| {
                progress.paused.fetch_xor(true, Ordering::Relaxed);
            }),
            Act::JobStop(id) => self.with_job(id, |progress| {
                progress.paused.store(false, Ordering::Relaxed);
                progress.cancel.store(true, Ordering::Relaxed);
            }),
            Act::JobUndo(id) => {
                self.drop_job(id);
                if let Some(undo) = self.changes.take(id) {
                    self.start(Work::TakeBack(undo));
                }
            }
            Act::JobClose(id) => self.drop_job(id),
            Act::Set(key, value) => self.set(key, &value),
            Act::Sync => {
                let own = self.m.synced.then(|| self.m.config.clone());
                self.stored(|app| {
                    app.store
                        .save_app_appearance(APP_ID, own.as_ref())
                        .map(|_| ())
                });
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
                    self.complain(tf("Chưa lưu được cài đặt: {}", &[&err.detail()]));
                }
                self.reload_settings();
            }
            Act::Hub => {
                if let Some(hub) = self.m.hub.clone() {
                    self.close_card();
                    self.shell_out(move || shell::run(&hub));
                }
            }
            Act::Item(_) => {}
        }
    }

    fn with_job(&mut self, id: u64, what: impl FnOnce(&crate::services::jobs::Progress)) {
        let job = self.m.jobs.iter().find(|job| job.id == id);
        if let Some(JobState::Running(progress)) = job.map(|job| &job.state) {
            what(progress);
        }
        self.jobs_changed();
    }

    fn stored(&mut self, save: impl FnOnce(&Self) -> winz_shared::WinZResult<()>) {
        if let Err(err) = save(self) {
            self.complain(tf("Chưa lưu được cài đặt: {}", &[&err.detail()]));
        }
        self.reload_settings();
    }

    pub(super) fn set(&mut self, key: &str, value: &Value) {
        self.stored(|app| app.store.save_app_value(manifest(), key, value).map(|_| ()));
    }

    /// Only this app, or all apps of WinZ while Sync Theme is on.
    fn wear(&mut self, config: &AppearanceConfig) {
        let synced = self.m.synced;
        self.stored(|app| {
            if synced {
                app.store.save_appearance(config).map(|_| ())
            } else {
                app.store
                    .save_app_appearance(APP_ID, Some(config))
                    .map(|_| ())
            }
        });
    }

    pub(super) fn type_address(&mut self) {
        let text = match self.m.here().place.folder() {
            Some(folder) => folder.to_string_lossy().into_owned(),
            None => String::new(),
        };
        let mut field = Field::new(&text);
        field.mark_all();
        self.m.typing = Some(Typing {
            what: What::Address,
            field,
            trouble: None,
        });
        self.stale.top = true;
        self.stale.status = true;
    }

    pub(super) fn type_search(&mut self) {
        if self.m.here().place.folder().is_none() {
            return;
        }
        self.m.typing = Some(Typing {
            what: What::Search,
            field: self.m.here().query.clone(),
            trouble: None,
        });
        self.stale.top = true;
    }

    /// Esc, or a click beside the card.
    pub(super) fn dismiss(&mut self) {
        if self.asking.is_some() {
            self.answered(Answer::Stop);
        } else {
            self.close_card();
        }
    }

    fn place_menu(&mut self, place: &Place) {
        let mut list = vec![
            item(icons::FOLDER, t("Mở"), "", Act::Go(place.clone())),
            item(
                icons::PLUS,
                t("Mở trong thẻ mới"),
                "",
                Act::GoInTab(place.clone()),
            ),
        ];
        if let Some(path) = place.folder() {
            let label = if self.m.saved.pinned(path) {
                t("Bỏ ghim")
            } else {
                t("Ghim")
            };
            list.push(item(icons::PIN, label, "", Act::Pin(path.into())));
        }
        if *place == Place::Bin {
            list.push(None);
            let empty = Act::Do(Deed::EmptyBin);
            list.push(item(icons::TRASH, t("Dọn sạch Thùng rác"), "", empty));
        }
        self.open_card(Card::Menu(list), Some(self.menu_at));
    }

    /// For the selection, or for the folder when nothing is selected.
    pub(super) fn list_menu(&mut self) {
        let tab = self.m.here();
        let one = tab.main().filter(|_| tab.picks.len() == 1).cloned();
        let deed = |icon, label: &str, keys, deed| item(icon, label, keys, Act::Do(deed));
        let mut list = Vec::new();
        if tab.place == Place::Home {
            return;
        }
        if tab.place == Place::Bin {
            if !tab.picks.is_empty() {
                list.push(deed(icons::REFRESH, t("Khôi phục"), "", Deed::Restore));
                list.push(deed(icons::TRASH, t("Xoá hẳn"), "Del", Deed::Destroy));
                list.push(None);
            }
            list.push(deed(
                icons::TRASH,
                t("Dọn sạch Thùng rác"),
                "",
                Deed::EmptyBin,
            ));
        } else if tab.picks.is_empty() {
            let here = tab
                .place
                .folder()
                .is_some_and(|path| self.m.saved.pinned(path));
            let pin = if here {
                t("Bỏ ghim")
            } else {
                t("Ghim thư mục này")
            };
            list.push(deed(
                icons::FOLDER,
                t("Thư mục mới"),
                "Ctrl+Shift+N",
                Deed::NewFolder,
            ));
            list.push(deed(icons::TEXT, t("File văn bản mới"), "", Deed::NewFile));
            list.push(None);
            if let Some((files, _)) = &self.m.clip {
                let label = tf("Dán {} mục", &[&files.len()]);
                list.push(deed(icons::PASTE, &label, "Ctrl+V", Deed::Paste));
            }
            if !self.changes.is_empty() {
                list.push(deed(icons::UNDO, t("Hoàn tác"), "Ctrl+Z", Deed::Undo));
            }
            list.push(deed(
                icons::CHECK,
                t("Chọn tất cả"),
                "Ctrl+A",
                Deed::SelectAll,
            ));
            list.push(deed(icons::REFRESH, t("Đọc lại"), "F5", Deed::Refresh));
            list.push(None);
            list.push(deed(icons::PIN, pin, "", Deed::Pin));
            list.push(deed(icons::COPY, t("Chép đường dẫn"), "", Deed::CopyPath));
            list.push(deed(
                icons::TERMINAL,
                t("Mở Terminal ở đây"),
                "",
                Deed::Terminal,
            ));
            list.push(deed(icons::DOC, t("Thuộc tính"), "", Deed::Properties));
            list.push(deed(
                icons::MORE,
                t("Menu của Windows"),
                "",
                Deed::WindowsMenu,
            ));
        } else {
            list.push(deed(icons::OUT, t("Mở"), "Enter", Deed::Open));
            match &one {
                Some(item) if item.is_folder => {
                    let pinned = self.m.saved.pinned(&item.path());
                    let pin = if pinned { t("Bỏ ghim") } else { "Ghim" };
                    list.push(deed(icons::PLUS, t("Mở trong thẻ mới"), "", Deed::OpenTab));
                    list.push(deed(icons::PIN, pin, "", Deed::Pin));
                }
                Some(_) => list.push(deed(icons::APPS, t("Mở bằng…"), "", Deed::OpenWith)),
                None => {}
            }
            list.push(None);
            list.push(deed(icons::COPY, t("Sao chép"), "Ctrl+C", Deed::Copy));
            list.push(deed(icons::MOVE, t("Di chuyển"), "Ctrl+X", Deed::Cut));
            if one.is_some() {
                list.push(deed(icons::RENAME, t("Đổi tên"), "F2", Deed::Rename));
            }
            if one.as_ref().is_some_and(is_zip) {
                list.push(deed(icons::ZIP, t("Giải nén"), "", Deed::Unpack));
            } else {
                list.push(deed(icons::ZIP, t("Nén thành zip"), "", Deed::Pack));
            }
            list.push(deed(icons::LINK, t("Chép đường dẫn"), "", Deed::CopyPath));
            list.push(None);
            list.push(deed(icons::TRASH, t("Xoá"), "Del", Deed::Delete));
            list.push(None);
            if one.is_some() {
                list.push(deed(
                    icons::DOC,
                    t("Thuộc tính"),
                    "Alt+Enter",
                    Deed::Properties,
                ));
            }
            list.push(deed(
                icons::MORE,
                t("Menu của Windows"),
                "",
                Deed::WindowsMenu,
            ));
        }
        self.open_card(Card::Menu(list), Some(self.menu_at));
    }

    /// Goes to a typed address. A file is shown in its folder.
    pub(super) fn try_address(&mut self, text: &str) -> bool {
        let Some(place) = Place::read(text) else {
            return self.wrong_address(t("Hãy nhập đường dẫn đầy đủ"));
        };
        if let Place::Folder(path) = &place {
            if path.is_file() {
                let name = name_of(path);
                if let Some(up) = path.parent() {
                    self.go(Place::Folder(up.into()));
                    self.m.here_mut().expect(vec![name]);
                    return true;
                }
            }
            if !rf_win::drives::is_network_path(path) && !path.is_dir() {
                return self.wrong_address(t("Không có thư mục này"));
            }
        }
        self.m.typing = None;
        self.go(place);
        true
    }

    fn wrong_address(&mut self, why: &str) -> bool {
        if let Some(typing) = &mut self.m.typing {
            typing.trouble = Some(why.into());
        }
        self.stale.top = true;
        false
    }
}
