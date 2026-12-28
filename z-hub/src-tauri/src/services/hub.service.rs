use crate::core::hotkey::{Hotkey, HotkeyStatus};
use crate::core::log::{HubLogEntry, HubLogLevel, LogBuffer};
use crate::core::module::{
    ensure_shell_mode_allowed, installed_version, is_helper_process, launch_command, quit_command,
    restore_command, runtime_mode, HubModuleInfo, HubModuleStatus, ModuleId, ModuleLocation,
    OldCopy, RelocateChoice, RelocateProgress, RelocateStep, RuntimeMode,
};
use crate::core::release::{RepoRef, UpdateInfo, UpdateProgress};
use crate::platform::windows_api;
use crate::services::process::{self, ModuleProcess};
use crate::services::relocate;
use crate::services::update::{activate, previous_version, roll_back, HttpClient, UpdateService};
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use winz_shared::{
    set_language, t, tf, AppManifest, AppearanceConfig, ConfigStore, GeneralSettings, HubSettings,
    SettingValues, WinZError, WinZResult, APP_MANIFEST_FILE,
};

const START_GRACE: Duration = Duration::from_millis(800);
const QUIT_TIMEOUT: Duration = Duration::from_secs(6);
const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
const RESTORE_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;
const TASKBAR_SETTLE: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubInfo {
    pub version: String,
    pub config_dir: String,
    pub hub_dir: String,
    pub hotkey: HotkeyStatus,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppPage {
    pub id: ModuleId,
    pub manifest: AppManifest,
    pub values: SettingValues,
    pub own_appearance: Option<AppearanceConfig>,
    pub reads_settings: bool,
}

pub struct HubPlaces {
    pub hub_dir: PathBuf,
    pub old_modules_dir: PathBuf,
}

impl HubPlaces {
    pub fn apps_dir(&self) -> PathBuf {
        self.hub_dir.join(".data").join(".app")
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreReport {
    pub stopped_processes: u32,
    pub module_restore_ran: bool,
    pub module_restore_error: Option<String>,
    pub taskbars_shown: usize,
    pub taskbar_visible: bool,
}

pub trait HubEvents: Send + Sync {
    fn log(&self, entry: &HubLogEntry);
    fn update_progress(&self, progress: &UpdateProgress);
    fn relocate_progress(&self, progress: &RelocateProgress);
    fn restored(&self, report: &RestoreReport);
}

pub trait HotkeyRegistrar: Send + Sync {
    fn register(&self, hotkey: Hotkey) -> WinZResult<()>;
    fn release(&self) -> WinZResult<()>;
}

pub struct HubService<C> {
    store: ConfigStore,
    places: HubPlaces,
    updates: UpdateService<C>,
    events: Box<dyn HubEvents>,
    log: Mutex<LogBuffer>,
    config: Mutex<()>,
    operation: Mutex<()>,
    update: Mutex<()>,
    hotkey: Mutex<HotkeyState>,
}

#[derive(Default)]
struct HotkeyState {
    registrar: Option<Box<dyn HotkeyRegistrar>>,
    status: HotkeyStatus,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<C: HttpClient> HubService<C> {
    pub fn new(store: ConfigStore, places: HubPlaces, http: C, events: Box<dyn HubEvents>) -> Self {
        Self {
            store,
            places,
            updates: UpdateService::new(http),
            events,
            log: Mutex::default(),
            config: Mutex::default(),
            operation: Mutex::default(),
            update: Mutex::default(),
            hotkey: Mutex::default(),
        }
    }

    pub fn info(&self) -> HubInfo {
        HubInfo {
            version: env!("CARGO_PKG_VERSION").to_string(),
            config_dir: self.store.root_dir().display().to_string(),
            hub_dir: self.places.hub_dir.display().to_string(),
            hotkey: lock(&self.hotkey).status.clone(),
        }
    }

    pub fn log_entries(&self) -> Vec<HubLogEntry> {
        lock(&self.log).snapshot()
    }

    pub fn log(&self, level: HubLogLevel, message: impl Into<String>) {
        let entry = lock(&self.log).push(level, message.into());
        self.events.log(&entry);
    }

    fn logged<T>(&self, what: &str, result: WinZResult<T>) -> WinZResult<T> {
        if let Err(err) = &result {
            self.log(HubLogLevel::Error, format!("{what}: {}", err.detail()));
        }
        result
    }

    pub fn settings(&self) -> HubSettings {
        let _guard = lock(&self.config);
        self.store.load_hub()
    }

    pub fn save_settings(&self, wanted: &HubSettings) -> WinZResult<HubSettings> {
        self.logged(t("Không lưu được cài đặt"), self.try_save_settings(wanted))
    }

    fn try_save_settings(&self, wanted: &HubSettings) -> WinZResult<HubSettings> {
        let current = self.settings();
        let next = wanted.clone().sanitized();
        if !next.releases_repo.is_empty() {
            RepoRef::parse(&next.releases_repo)?;
        }
        Hotkey::parse(&next.emergency_hotkey)?;
        let status = self.register_hotkey(&next.emergency_hotkey);
        let saved =
            ensure_shell_mode_allowed(next.shell_mode_enabled, status.protects()).and_then(|()| {
                let _guard = lock(&self.config);
                self.store.save_hub(&next)
            });
        if saved.is_err() {
            self.register_hotkey(&current.emergency_hotkey);
            return saved;
        }
        self.log(HubLogLevel::Info, t("Đã lưu cài đặt Hub"));
        saved
    }

    pub fn attach_hotkey(&self, registrar: WinZResult<Box<dyn HotkeyRegistrar>>) {
        match registrar {
            Ok(registrar) => lock(&self.hotkey).registrar = Some(registrar),
            Err(err) => self.log(
                HubLogLevel::Error,
                tf("Phím khẩn cấp: {}", &[&err.detail()]),
            ),
        }
        let settings = self.settings();
        let location = self.locate(ModuleId::ZBar);
        if in_shell_mode(&process::find_one(&location.exe)) {
            self.hand_hotkey_over(&settings.emergency_hotkey);
        } else {
            self.register_hotkey(&settings.emergency_hotkey);
        }
    }

    // Z Bar only hides the taskbar while it owns the emergency keys itself, so both programs cannot hold them.
    fn hand_hotkey_over(&self, accelerator: &str) {
        let mut state = lock(&self.hotkey);
        if state.status.held_by_z_bar {
            return;
        }
        let released = match &state.registrar {
            Some(registrar) => registrar.release(),
            None => Ok(()),
        };
        state.status = HotkeyStatus {
            accelerator: accelerator.to_string(),
            registered: false,
            held_by_z_bar: true,
            error: None,
        };
        drop(state);
        match released {
            Ok(()) => self.log(HubLogLevel::Info, t("Z Bar đang giữ phím khẩn cấp")),
            Err(err) => self.log(
                HubLogLevel::Error,
                tf("Phím khẩn cấp: {}", &[&err.detail()]),
            ),
        }
    }

    fn take_hotkey_back(&self, accelerator: &str) {
        let held = std::mem::take(&mut lock(&self.hotkey).status.held_by_z_bar);
        if held {
            self.register_hotkey(accelerator);
        }
    }

    fn sync_hotkey(&self, z_bar_in_shell_mode: bool, accelerator: &str) {
        if z_bar_in_shell_mode {
            self.hand_hotkey_over(accelerator);
        } else {
            self.take_hotkey_back(accelerator);
        }
    }

    fn register_hotkey(&self, accelerator: &str) -> HotkeyStatus {
        let mut state = lock(&self.hotkey);
        if state.status.held_by_z_bar {
            state.status.accelerator = accelerator.to_string();
            return state.status.clone();
        }
        let unchanged = state.status.registered && state.status.accelerator == accelerator;
        if unchanged {
            return state.status.clone();
        }
        let result = Hotkey::parse(accelerator).and_then(|hotkey| match &state.registrar {
            Some(registrar) => registrar.register(hotkey),
            None => Err(WinZError::Platform(
                t("bộ nghe phím khẩn cấp không chạy").to_string(),
            )),
        });
        state.status = HotkeyStatus {
            accelerator: accelerator.to_string(),
            registered: result.is_ok(),
            held_by_z_bar: false,
            error: result.err().map(|err| err.detail()),
        };
        let status = state.status.clone();
        drop(state);
        match &status.error {
            None => self.log(
                HubLogLevel::Info,
                tf("Phím khẩn cấp {} đang hoạt động", &[&accelerator]),
            ),
            Some(error) => self.log(
                HubLogLevel::Error,
                tf(
                    "Phím khẩn cấp {} chưa hoạt động: {}",
                    &[&accelerator, &error],
                ),
            ),
        }
        status
    }

    pub fn appearance(&self) -> AppearanceConfig {
        let _guard = lock(&self.config);
        self.store.load_appearance()
    }

    pub fn save_appearance(&self, wanted: &AppearanceConfig) -> WinZResult<AppearanceConfig> {
        let saved = {
            let _guard = lock(&self.config);
            self.store.save_appearance(wanted)
        };
        self.logged(t("Không lưu được giao diện"), saved)
    }

    /// Also makes what the Hub itself says follow the language.
    pub fn general(&self) -> GeneralSettings {
        let general = self.store.load_general();
        set_language(general.language);
        general
    }

    pub fn save_general(&self, wanted: &GeneralSettings) -> WinZResult<GeneralSettings> {
        self.logged(t("Không lưu được cài đặt"), self.store.save_general(wanted))?;
        Ok(self.general())
    }

    pub fn app_pages(&self) -> Vec<AppPage> {
        ModuleId::ALL
            .into_iter()
            .filter_map(|id| self.app_page(id).ok())
            .collect()
    }

    pub fn app_page(&self, id: ModuleId) -> WinZResult<AppPage> {
        let (manifest, reads_settings) = self.manifest(id)?;
        let _guard = lock(&self.config);
        let settings = self.store.load_app(id.slug());
        Ok(AppPage {
            id,
            values: manifest.resolve(&settings.values),
            own_appearance: settings.own_appearance,
            manifest,
            reads_settings,
        })
    }

    // Only an app that ships its own manifest reads the settings file; older builds do not know it.
    fn manifest(&self, id: ModuleId) -> WinZResult<(AppManifest, bool)> {
        let file = self.locate(id).dir.join(APP_MANIFEST_FILE);
        let installed = fs::metadata(&file)
            .ok()
            .filter(|meta| meta.len() <= MAX_MANIFEST_BYTES)
            .and_then(|_| fs::read_to_string(&file).ok())
            .and_then(|raw| AppManifest::parse(&raw).ok())
            .filter(|manifest| manifest.id == id.slug());
        match installed {
            Some(manifest) => Ok((manifest, true)),
            None => Ok((AppManifest::parse(id.built_in_manifest())?, false)),
        }
    }

    pub fn save_app_value(&self, id: ModuleId, key: &str, value: &Value) -> WinZResult<AppPage> {
        let saved = self.manifest(id).and_then(|(manifest, _)| {
            let _guard = lock(&self.config);
            self.store.save_app_value(&manifest, key, value)
        });
        self.logged(&tf("Không lưu được cài đặt {}", &[&id.label()]), saved)?;
        self.app_page(id)
    }

    pub fn save_app_appearance(
        &self,
        id: ModuleId,
        own: Option<&AppearanceConfig>,
    ) -> WinZResult<AppPage> {
        let saved = {
            let _guard = lock(&self.config);
            self.store.save_app_appearance(id.slug(), own)
        };
        self.logged(&tf("Không lưu được theme {}", &[&id.label()]), saved)?;
        self.app_page(id)
    }

    pub fn modules(&self) -> Vec<HubModuleInfo> {
        // Skipped while a module starts or stops: the hotkey is changing hands right then.
        let idle = self.operation.try_lock();
        let settings = self.settings();
        let locations = ModuleId::ALL.map(|id| self.locate(id));
        let exes = [locations[0].exe.as_path(), locations[1].exe.as_path()];
        let running = process::find_by_exe(&exes);
        if let (Ok(_), Some(z_bar)) = (&idle, running.first()) {
            self.sync_hotkey(in_shell_mode(z_bar), &settings.emergency_hotkey);
        }
        ModuleId::ALL
            .iter()
            .zip(&locations)
            .zip(running)
            .map(|((id, location), processes)| {
                let mut info = describe(*id, location, &processes);
                info.old_copy = self.old_copy(*id);
                info
            })
            .collect()
    }

    fn home(&self, id: ModuleId) -> ModuleLocation {
        ModuleLocation::resolve(id, &self.places.apps_dir())
    }

    fn old_place(&self, id: ModuleId) -> ModuleLocation {
        ModuleLocation::in_old_place(id, &self.places.old_modules_dir)
    }

    // An app that was not moved yet keeps working from its old folder.
    fn locate(&self, id: ModuleId) -> ModuleLocation {
        let (home, old) = (self.home(id), self.old_place(id));
        if !home.is_installed() && old.is_installed() {
            old
        } else {
            home
        }
    }

    fn old_copy(&self, id: ModuleId) -> Option<OldCopy> {
        let old = self.old_place(id);
        old.is_installed().then(|| OldCopy {
            dir: old.dir.display().to_string(),
            version: installed_version(&old.dir, id, windows_api::file_version),
            conflict: self.home(id).is_installed(),
        })
    }

    pub fn prepare_apps_dir(&self) {
        if let Err(err) = fs::create_dir_all(self.places.apps_dir()) {
            self.log(
                HubLogLevel::Error,
                tf("Không tạo được thư mục .data\\.app cạnh Z Hub: {}", &[&err]),
            );
        }
    }

    pub fn relocate(&self, id: ModuleId, choice: RelocateChoice) -> WinZResult<()> {
        let result = self.try_relocate(id, choice);
        self.logged(&tf("Chưa chuyển được {}", &[&id.label()]), result)
    }

    fn try_relocate(&self, id: ModuleId, choice: RelocateChoice) -> WinZResult<()> {
        let _update = self.update.try_lock().map_err(|_| {
            WinZError::InvalidArgument(t("đang cài một bản cập nhật, anh đợi xong nhé").to_string())
        })?;
        let _operation = lock(&self.operation);
        let (old, home) = (self.old_place(id), self.home(id));
        if !old.is_installed() {
            return Err(WinZError::InvalidArgument(tf(
                "không còn {} ở chỗ cũ",
                &[&id.label()],
            )));
        }
        if home.is_installed() == (choice == RelocateChoice::Move) {
            return Err(WinZError::InvalidArgument(
                t("thư mục đã thay đổi, hãy xem lại rồi chọn lần nữa").to_string(),
            ));
        }
        let step = |step| {
            self.events
                .relocate_progress(&RelocateProgress { id, step })
        };
        step(RelocateStep::Stop);
        for location in [&old, &home] {
            self.stop_at(id, location, false)?;
            let helpers = process::running_inside(&location.dir);
            if !helpers.is_empty() {
                return Err(WinZError::Platform(tf(
                    "{} vẫn đang chạy trong thư mục đó, hãy đóng rồi thử lại",
                    &[&helpers.join(", ")],
                )));
            }
        }
        let files = if choice == RelocateChoice::UseNew {
            relocate::inventory(&old.dir)?
        } else {
            step(RelocateStep::Copy);
            let copied = relocate::copy(&old, &home)?;
            step(RelocateStep::Verify);
            relocate::verify(&copied)?;
            activate(&copied.staged, &home)?;
            copied.files
        };
        step(RelocateStep::Remove);
        relocate::remove(&old.dir, &files).map_err(|err| {
            WinZError::Platform(tf(
                "{} đã ở chỗ mới nhưng chưa xoá hết được bản cũ tại {} ({})",
                &[&id.label(), &old.dir.display(), &err.detail()],
            ))
        })?;
        self.log(
            HubLogLevel::Info,
            tf("{} đã nằm trong {}", &[&id.label(), &home.dir.display()]),
        );
        Ok(())
    }

    pub fn start(&self, id: ModuleId) -> WinZResult<()> {
        let _guard = lock(&self.operation);
        self.logged(&tf("Không mở được {}", &[&id.label()]), self.try_start(id))
    }

    pub fn stop(&self, id: ModuleId, force: bool) -> WinZResult<()> {
        let _guard = lock(&self.operation);
        self.logged(
            &tf("Không dừng được {}", &[&id.label()]),
            self.try_stop(id, force),
        )
    }

    pub fn restart(&self, id: ModuleId) -> WinZResult<()> {
        let _guard = lock(&self.operation);
        let result = self.try_stop(id, false).and_then(|()| self.try_start(id));
        self.logged(&tf("Không mở lại được {}", &[&id.label()]), result)
    }

    fn try_start(&self, id: ModuleId) -> WinZResult<()> {
        let settings = self.settings();
        let location = self.locate(id);
        if !location.is_installed() {
            return Err(WinZError::InvalidArgument(tf(
                "không tìm thấy {}",
                &[&location.exe.display()],
            )));
        }
        if !primary(id, &process::find_one(&location.exe)).is_empty() {
            return Err(WinZError::InvalidArgument(tf(
                "{} đang chạy rồi",
                &[&id.label()],
            )));
        }
        let shell_mode = id == ModuleId::ZBar && settings.shell_mode_enabled;
        if shell_mode {
            let status = self.register_hotkey(&settings.emergency_hotkey);
            ensure_shell_mode_allowed(true, status.protects())?;
            self.hand_hotkey_over(&settings.emergency_hotkey);
        }
        let started = self.launch(id, &location, shell_mode);
        if shell_mode && started.is_err() {
            self.take_hotkey_back(&settings.emergency_hotkey);
        }
        started
    }

    fn launch(&self, id: ModuleId, location: &ModuleLocation, shell_mode: bool) -> WinZResult<()> {
        let command = launch_command(id, &location.exe, shell_mode);
        let mut child = process::spawn(&command)?;
        if let Some(code) = process::exited_within(&mut child, START_GRACE)? {
            let hint = if code == 0 {
                t("có thể một bản khác đang chạy từ thư mục khác").to_string()
            } else {
                tf("mã thoát {}", &[&code])
            };
            return Err(WinZError::Platform(tf(
                "{} vừa mở đã đóng, {}",
                &[&id.label(), &hint],
            )));
        }
        let mode = match (id, shell_mode) {
            (ModuleId::ZBar, true) => t(", đang thay Taskbar"),
            (ModuleId::ZBar, false) => t(" ở chế độ thử, Taskbar Windows giữ nguyên"),
            _ => "",
        };
        self.log(
            HubLogLevel::Info,
            tf("Đã mở {}{} (pid {})", &[&id.label(), &mode, &child.id()]),
        );
        Ok(())
    }

    fn try_stop(&self, id: ModuleId, force: bool) -> WinZResult<()> {
        self.stop_at(id, &self.locate(id), force)
    }

    fn stop_at(&self, id: ModuleId, location: &ModuleLocation, force: bool) -> WinZResult<()> {
        let processes = process::find_one(&location.exe);
        if processes.is_empty() {
            return Ok(());
        }
        match id {
            ModuleId::ZBar => self.stop_z_bar(location, &processes)?,
            ModuleId::ZFile => {
                if !force {
                    let pids: Vec<u32> = processes.iter().map(|process| process.pid).collect();
                    windows_api::request_close(&pids);
                    if !process::wait_until_gone(&location.exe, CLOSE_TIMEOUT) {
                        return Err(WinZError::Platform(
                            t("app vẫn đang chạy, có thể còn đang chép file. Buộc dừng sẽ đóng ngay và làm dở việc đó")
                                .to_string(),
                        ));
                    }
                } else {
                    process::terminate_all(&location.exe)?;
                }
            }
        }
        if !process::wait_until_gone(&location.exe, CLOSE_TIMEOUT) {
            return Err(WinZError::Platform(t("app chưa chịu đóng").to_string()));
        }
        if id == ModuleId::ZBar {
            self.take_hotkey_back(&self.settings().emergency_hotkey);
        }
        self.log(HubLogLevel::Info, tf("Đã dừng {}", &[&id.label()]));
        Ok(())
    }

    fn stop_z_bar(&self, location: &ModuleLocation, processes: &[ModuleProcess]) -> WinZResult<()> {
        let mode = runtime_mode(ModuleId::ZBar, &command_lines(ModuleId::ZBar, processes));
        if location.is_installed() {
            if let Err(err) = process::run_to_end(&quit_command(&location.exe), QUIT_TIMEOUT) {
                self.log(
                    HubLogLevel::Warn,
                    tf(
                        "Z Bar không tự thoát nên Hub đóng hẳn: {}",
                        &[&err.detail()],
                    ),
                );
            }
        }
        process::terminate_all(&location.exe)?;
        if mode != Some(RuntimeMode::Try) {
            self.give_taskbar_back(location, 0);
        }
        Ok(())
    }

    pub fn emergency_restore(&self, source: &str) -> RestoreReport {
        self.log(
            HubLogLevel::Warn,
            tf("Khôi phục khẩn cấp từ {}", &[&source]),
        );
        let settings = self.settings();
        let location = self.locate(ModuleId::ZBar);
        let stopped = [self.home(ModuleId::ZBar), self.old_place(ModuleId::ZBar)]
            .iter()
            .map(|place| {
                process::terminate_all(&place.exe).unwrap_or_else(|err| {
                    self.log(
                        HubLogLevel::Error,
                        tf("Khôi phục khẩn cấp: {}", &[&err.detail()]),
                    );
                    0
                })
            })
            .sum();
        let report = self.give_taskbar_back(&location, stopped);
        self.take_hotkey_back(&settings.emergency_hotkey);
        self.events.restored(&report);
        report
    }

    fn give_taskbar_back(
        &self,
        location: &ModuleLocation,
        stopped_processes: u32,
    ) -> RestoreReport {
        let installed = location.is_installed();
        let error = installed
            .then(|| process::run_to_end(&restore_command(&location.exe), RESTORE_TIMEOUT).err())
            .flatten()
            .map(|err| err.detail());
        let taskbars_shown = windows_api::show_native_taskbars();
        std::thread::sleep(TASKBAR_SETTLE);
        let report = RestoreReport {
            stopped_processes,
            module_restore_ran: installed && error.is_none(),
            module_restore_error: error,
            taskbars_shown,
            taskbar_visible: windows_api::native_taskbar_visible(),
        };
        if let Some(error) = &report.module_restore_error {
            self.log(
                HubLogLevel::Warn,
                tf("z-bar --restore không chạy được: {}", &[&error]),
            );
        }
        if report.taskbar_visible {
            self.log(HubLogLevel::Info, t("Taskbar Windows đang hiện"));
        } else {
            self.log(
                HubLogLevel::Error,
                t("Taskbar Windows vẫn bị ẩn, hãy khởi động lại Windows Explorer trong Task Manager"),
            );
        }
        report
    }

    pub fn check_update(&self, id: ModuleId) -> WinZResult<UpdateInfo> {
        let settings = self.settings();
        let location = self.locate(id);
        let current = installed_version(&location.dir, id, windows_api::file_version);
        let result = self.updates.check(&settings, id, current);
        self.logged(
            &tf("Không kiểm tra được bản mới của {}", &[&id.label()]),
            result,
        )
    }

    pub fn install_update(&self, id: ModuleId, version: &str) -> WinZResult<()> {
        self.logged(
            &tf("Không cài được {}", &[&id.label()]),
            self.try_install_update(id, version),
        )
    }

    fn try_install_update(&self, id: ModuleId, version: &str) -> WinZResult<()> {
        let _update = self.update.try_lock().map_err(|_| {
            WinZError::InvalidArgument(t("đang cài một bản cập nhật khác").to_string())
        })?;
        let settings = self.settings();
        let location = self.home(id);
        ensure_stopped(id, &location)?;
        let mut reported = 0;
        let staged = self.updates.stage(
            &settings,
            id,
            &location,
            version,
            &mut |received_bytes, total_bytes| {
                if received_bytes - reported >= 512 * 1024 || received_bytes == total_bytes {
                    reported = received_bytes;
                    self.events.update_progress(&UpdateProgress {
                        id,
                        received_bytes,
                        total_bytes,
                    });
                }
            },
        )?;
        let _operation = lock(&self.operation);
        ensure_stopped(id, &location)?;
        activate(&staged, &location)?;
        self.log(
            HubLogLevel::Info,
            tf("Đã cài {} {}", &[&id.label(), &staged.version]),
        );
        Ok(())
    }

    pub fn roll_back(&self, id: ModuleId) -> WinZResult<()> {
        let _operation = lock(&self.operation);
        let location = self.home(id);
        let result = ensure_stopped(id, &location).and_then(|()| roll_back(id, &location));
        self.logged(
            &tf("Không quay lại bản trước của {} được", &[&id.label()]),
            result,
        )?;
        self.log(
            HubLogLevel::Info,
            tf("{} đã quay lại bản trước", &[&id.label()]),
        );
        Ok(())
    }
}

fn ensure_stopped(id: ModuleId, location: &ModuleLocation) -> WinZResult<()> {
    if process::find_one(&location.exe).is_empty() {
        Ok(())
    } else {
        Err(WinZError::InvalidArgument(tf(
            "hãy dừng {} trước",
            &[&id.label()],
        )))
    }
}

fn primary(id: ModuleId, processes: &[ModuleProcess]) -> Vec<&ModuleProcess> {
    processes
        .iter()
        .filter(|process| !is_helper_process(id, &process.args))
        .collect()
}

fn in_shell_mode(processes: &[ModuleProcess]) -> bool {
    runtime_mode(ModuleId::ZBar, &command_lines(ModuleId::ZBar, processes))
        == Some(RuntimeMode::Shell)
}

fn command_lines(id: ModuleId, processes: &[ModuleProcess]) -> Vec<Vec<std::ffi::OsString>> {
    primary(id, processes)
        .into_iter()
        .map(|process| process.args.clone())
        .collect()
}

fn describe(id: ModuleId, location: &ModuleLocation, processes: &[ModuleProcess]) -> HubModuleInfo {
    let main = primary(id, processes);
    let status = if !main.is_empty() {
        HubModuleStatus::Running
    } else if location.is_installed() {
        HubModuleStatus::Stopped
    } else {
        HubModuleStatus::NotInstalled
    };
    let previous = previous_version(id, location, windows_api::file_version);
    HubModuleInfo {
        id,
        name: id.label().to_string(),
        install_dir: location.dir.display().to_string(),
        status,
        version: installed_version(&location.dir, id, windows_api::file_version),
        runtime_mode: runtime_mode(id, &command_lines(id, processes)),
        pids: main.iter().map(|process| process.pid).collect(),
        rollback_available: previous.is_some(),
        rollback_version: previous.flatten(),
        old_copy: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tempfile::TempDir;

    struct NoNetwork;

    impl HttpClient for NoNetwork {
        fn get_text(&self, url: &str) -> WinZResult<String> {
            Err(WinZError::Network(format!("unexpected request to {url}")))
        }

        fn download(&self, url: &str, _: &mut dyn Write, _: &mut dyn FnMut(u64)) -> WinZResult<()> {
            Err(WinZError::Network(format!("unexpected request to {url}")))
        }
    }

    struct Silent;

    impl HubEvents for Silent {
        fn log(&self, _: &HubLogEntry) {}
        fn update_progress(&self, _: &UpdateProgress) {}
        fn relocate_progress(&self, _: &RelocateProgress) {}
        fn restored(&self, _: &RestoreReport) {}
    }

    struct FakeRegistrar {
        refused: Option<Hotkey>,
        calls: Arc<Mutex<Vec<Hotkey>>>,
        released: AtomicUsize,
    }

    impl HotkeyRegistrar for FakeRegistrar {
        fn register(&self, hotkey: Hotkey) -> WinZResult<()> {
            lock(&self.calls).push(hotkey);
            if self.refused == Some(hotkey) {
                Err(WinZError::Platform("taken".to_string()))
            } else {
                Ok(())
            }
        }

        fn release(&self) -> WinZResult<()> {
            self.released.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    fn service(root: &TempDir) -> HubService<NoNetwork> {
        HubService::new(
            ConfigStore::with_root(root.path().join("config")),
            HubPlaces {
                hub_dir: root.path().join("Z Hub"),
                old_modules_dir: root.path().join("modules"),
            },
            NoNetwork,
            Box::new(Silent),
        )
    }

    fn install(place: &ModuleLocation, content: &str) {
        fs::create_dir_all(&place.dir).expect("dir");
        fs::write(&place.exe, content).expect("exe");
    }

    fn exe_of(place: &ModuleLocation) -> String {
        fs::read_to_string(&place.exe).unwrap_or_default()
    }

    fn with_registrar(
        hub: &HubService<NoNetwork>,
        refused: Option<&str>,
    ) -> Arc<Mutex<Vec<Hotkey>>> {
        let calls = Arc::new(Mutex::new(Vec::new()));
        hub.attach_hotkey(Ok(Box::new(FakeRegistrar {
            refused: refused.map(|raw| Hotkey::parse(raw).expect("valid hotkey")),
            calls: Arc::clone(&calls),
            released: AtomicUsize::new(0),
        })));
        calls
    }

    #[test]
    fn shell_mode_is_refused_until_the_hotkey_is_registered() {
        let root = TempDir::new().expect("root");
        let hub = service(&root);
        with_registrar(&hub, Some("Ctrl+Alt+Shift+R"));
        assert!(!hub.info().hotkey.registered);
        let off = HubSettings {
            shell_mode_enabled: false,
            ..HubSettings::default()
        };
        hub.save_settings(&off).expect("off needs no key");

        let wanted = HubSettings {
            shell_mode_enabled: true,
            ..HubSettings::default()
        };
        assert!(hub.save_settings(&wanted).is_err());
        assert!(!hub.settings().shell_mode_enabled);

        let free = HubSettings {
            emergency_hotkey: "Ctrl+Alt+Shift+F9".to_string(),
            ..wanted
        };
        assert!(hub.save_settings(&free).expect("saved").shell_mode_enabled);
        assert!(hub.info().hotkey.registered);
    }

    #[test]
    fn failed_save_brings_the_working_hotkey_back() {
        let root = TempDir::new().expect("root");
        let hub = service(&root);
        let calls = with_registrar(&hub, Some("Ctrl+Alt+T"));
        let wanted = HubSettings {
            shell_mode_enabled: true,
            emergency_hotkey: "Ctrl+Alt+T".to_string(),
            ..HubSettings::default()
        };
        assert!(hub.save_settings(&wanted).is_err());
        let status = hub.info().hotkey;
        assert!(status.registered);
        assert_eq!(status.accelerator, "Ctrl+Alt+Shift+R");
        assert_eq!(
            lock(&calls).last().copied(),
            Hotkey::parse("Ctrl+Alt+Shift+R").ok()
        );
    }

    #[test]
    fn z_bar_owns_the_hotkey_while_it_runs_in_shell_mode() {
        let root = TempDir::new().expect("root");
        let hub = service(&root);
        let calls = with_registrar(&hub, None);
        let keys = "Ctrl+Alt+Shift+R";
        hub.sync_hotkey(true, keys);
        let status = hub.info().hotkey;
        assert!(!status.registered && status.held_by_z_bar && status.protects());

        let shell = HubSettings {
            shell_mode_enabled: true,
            ..HubSettings::default()
        };
        assert!(hub.save_settings(&shell).is_ok());
        assert_eq!(lock(&calls).len(), 1, "never taken from a running Z Bar");

        hub.sync_hotkey(false, keys);
        assert!(hub.info().hotkey.registered);
        assert_eq!(lock(&calls).len(), 2);
        hub.sync_hotkey(false, keys);
        assert_eq!(lock(&calls).len(), 2, "taken back once");
    }

    #[test]
    fn failed_shell_start_takes_the_hotkey_back() {
        let root = TempDir::new().expect("root");
        let hub = service(&root);
        with_registrar(&hub, None);
        let shell = HubSettings {
            shell_mode_enabled: true,
            ..HubSettings::default()
        };
        hub.save_settings(&shell).expect("saved");
        install(&hub.home(ModuleId::ZBar), "not a program");
        assert!(hub.start(ModuleId::ZBar).is_err());
        let status = hub.info().hotkey;
        assert!(status.registered && !status.held_by_z_bar);
    }

    #[test]
    fn rejects_settings_it_would_otherwise_drop_silently() {
        let root = TempDir::new().expect("root");
        let hub = service(&root);
        with_registrar(&hub, None);
        let wanted = HubSettings {
            releases_repo: "https://example.com/owner/repo".to_string(),
            ..HubSettings::default()
        };
        assert!(hub.save_settings(&wanted).is_err());
        assert_eq!(hub.settings(), HubSettings::default());
    }

    #[test]
    fn lists_missing_and_installed_modules() {
        let root = TempDir::new().expect("root");
        let hub = service(&root);
        install(&hub.home(ModuleId::ZBar), "exe");

        let modules = hub.modules();
        assert_eq!(modules.len(), 2);
        assert_eq!(modules[0].status, HubModuleStatus::Stopped);
        assert_eq!(modules[1].status, HubModuleStatus::NotInstalled);
        assert!(hub.start(ModuleId::ZFile).is_err());
        assert!(hub.stop(ModuleId::ZFile, false).is_ok());
    }

    #[test]
    fn appearance_is_sanitized_before_it_is_shared() {
        let root = TempDir::new().expect("root");
        let hub = service(&root);
        let saved = hub
            .save_appearance(&AppearanceConfig {
                accent_color: "red".to_string(),
                glass_opacity: 9.0,
                blur_radius: 900,
                ..AppearanceConfig::default()
            })
            .expect("saved");
        assert_eq!(saved.accent_color, AppearanceConfig::default().accent_color);
        assert!((saved.glass_opacity - 0.72).abs() < f32::EPSILON);
        assert_eq!(saved.blur_radius, 40);
        assert_eq!(hub.appearance(), saved);
    }

    #[test]
    fn update_check_stays_offline_by_default() {
        let root = TempDir::new().expect("root");
        let error = service(&root)
            .check_update(ModuleId::ZBar)
            .expect_err("updates are off");
        assert!(matches!(error, WinZError::InvalidArgument(_)));
    }

    #[test]
    fn an_app_in_the_old_folder_works_there_until_it_is_moved() {
        let root = TempDir::new().expect("root");
        let hub = service(&root);
        let (old, home) = (hub.old_place(ModuleId::ZFile), hub.home(ModuleId::ZFile));
        install(&old, "old");

        let before = &hub.modules()[1];
        assert_eq!(before.status, HubModuleStatus::Stopped);
        assert!(before.old_copy.as_ref().is_some_and(|copy| !copy.conflict));

        hub.relocate(ModuleId::ZFile, RelocateChoice::Move)
            .expect("moved");
        assert_eq!(exe_of(&home), "old");
        assert!(!old.dir.exists());
        assert_eq!(hub.modules()[1].old_copy, None);
        assert!(hub.relocate(ModuleId::ZFile, RelocateChoice::Move).is_err());
    }

    #[test]
    fn two_copies_are_never_merged_without_a_choice() {
        let root = TempDir::new().expect("root");
        let hub = service(&root);
        let (old, home) = (hub.old_place(ModuleId::ZBar), hub.home(ModuleId::ZBar));
        install(&old, "old");
        install(&home, "new");
        assert!(hub.modules()[0]
            .old_copy
            .as_ref()
            .is_some_and(|copy| copy.conflict));

        assert!(hub.relocate(ModuleId::ZBar, RelocateChoice::Move).is_err());
        assert_eq!((exe_of(&old), exe_of(&home)), ("old".into(), "new".into()));

        hub.relocate(ModuleId::ZBar, RelocateChoice::UseNew)
            .expect("keep the new one");
        assert_eq!(exe_of(&home), "new");
        assert!(!old.dir.exists());
    }

    #[test]
    fn choosing_the_old_copy_keeps_the_other_one_for_a_rollback() {
        let root = TempDir::new().expect("root");
        let hub = service(&root);
        let (old, home) = (hub.old_place(ModuleId::ZBar), hub.home(ModuleId::ZBar));
        install(&old, "old");
        install(&home, "new");
        hub.relocate(ModuleId::ZBar, RelocateChoice::UseOld)
            .expect("keep the old one");
        assert_eq!(exe_of(&home), "old");
        hub.roll_back(ModuleId::ZBar).expect("back");
        assert_eq!(exe_of(&home), "new");
    }

    #[test]
    fn app_settings_come_from_the_manifest_the_app_ships() {
        let root = TempDir::new().expect("root");
        let hub = service(&root);
        assert!(!hub.app_page(ModuleId::ZBar).expect("page").reads_settings);

        let home = hub.home(ModuleId::ZBar);
        install(&home, "exe");
        let manifest = home.dir.join(APP_MANIFEST_FILE);
        fs::write(
            &manifest,
            r#"{"id":"z-bar","name":"Z Bar","settings":
                [{"key":"glow","label":"Glow","type":"switch","default":true}]}"#,
        )
        .expect("manifest");
        let page = hub
            .save_app_value(ModuleId::ZBar, "glow", &Value::from(false))
            .expect("saved");
        assert!(page.reads_settings);
        assert_eq!(page.values["glow"], Value::from(false));
        assert!(hub
            .save_app_value(ModuleId::ZBar, "edge", &Value::from("left"))
            .is_err());

        fs::write(&manifest, r#"{"id":"z-file","name":"Other","settings":[]}"#).expect("foreign");
        assert!(!hub.app_page(ModuleId::ZBar).expect("page").reads_settings);
    }

    #[test]
    fn an_own_look_lasts_until_the_app_syncs_again() {
        let root = TempDir::new().expect("root");
        let hub = service(&root);
        let own = hub.appearance();
        let page = hub
            .save_app_appearance(ModuleId::ZFile, Some(&own))
            .expect("own");
        assert_eq!(page.own_appearance, Some(own));
        let page = hub
            .save_app_appearance(ModuleId::ZFile, None)
            .expect("sync");
        assert_eq!(page.own_appearance, None);
    }
}
