//! Standing in for the taskbar of Windows. Every step needs a way back before it is taken.
use super::App;
use crate::core::safety::{may_hide, Keeper};
use crate::platform::keys::{emergency, WinKey};
use crate::platform::taskbar::WindowsTaskbar;
use crate::services::guard::{self, Guard};
use crate::services::worker::Event;
use std::time::{Duration, Instant};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
use winz_shared::{t, tf, Hotkey};

const TRAY_FOR: Duration = Duration::from_secs(12);

pub struct Shell {
    keeper: Keeper<WindowsTaskbar>,
    guard: Guard,
    /// While this is set the taskbar is shown on purpose, to reach its tray.
    tray_until: Option<Instant>,
    _win_key: Option<WinKey>,
}

impl App {
    pub(super) fn take_over(&mut self) {
        let hub = self.store.load_hub();
        let input = self.overlay.input.0 as isize;
        let registered = Hotkey::parse(&hub.emergency_hotkey).is_ok_and(|key| {
            emergency(key, move || {
                guard::restore();
                // SAFETY: only numbers are passed.
                unsafe {
                    let to = crate::platform::hwnd(input);
                    let _ =
                        PostMessageW(Some(to), WM_CLOSE, Default::default(), Default::default());
                }
                std::thread::sleep(Duration::from_secs(2));
                // Still here: the bar hangs, and the taskbar is back already.
                std::process::exit(1);
            })
        });
        let guard = registered
            .then(|| {
                let out = self.out.clone();
                Guard::start(move || out.send(Event::GuardGone))
            })
            .flatten();
        let alive = guard.as_ref().is_some_and(Guard::alive);
        if !may_hide(self.m.try_mode, registered, alive) {
            self.m.notice = Some(if registered {
                t("Taskbar vẫn hiện: không mở được tiến trình bảo vệ").to_string()
            } else {
                tf(
                    "Taskbar vẫn hiện: phím {} đang bị giữ",
                    &[&hub.emergency_hotkey],
                )
            });
            return;
        }
        let (Some(guard), Some(keeper)) = (guard, guard::keeper()) else {
            return;
        };
        if let Err(err) = keeper.hide() {
            self.m.notice = Some(tf("Taskbar vẫn hiện: {}", &[&err]));
            return;
        }
        self.shell = Some(Shell {
            keeper,
            guard,
            tray_until: None,
            _win_key: WinKey::listen(self.overlay.input),
        });
        self.listen_to_tray();
    }

    pub(super) fn keep_shell(&mut self) {
        let Some(shell) = &mut self.shell else { return };
        if !shell.guard.alive() {
            self.give_back(t("Taskbar đã hiện lại: tiến trình bảo vệ đã dừng"));
            return;
        }
        if shell.tray_until.is_some_and(|until| until > Instant::now()) {
            return;
        }
        shell.tray_until = None;
        shell.keeper.keep_hidden();
    }

    /// Explorer has started anew and made a new taskbar.
    pub(super) fn taskbar_is_new(&mut self) {
        if let Some(shell) = &mut self.shell {
            if shell.guard.alive() {
                let _ = shell.keeper.hide();
            }
        }
    }

    pub(super) fn guard_gone(&mut self) {
        if self.shell.is_some() {
            self.give_back(t("Taskbar đã hiện lại: tiến trình bảo vệ đã dừng"));
        }
    }

    pub(super) fn give_back(&mut self, why: &str) {
        if let Some(shell) = self.shell.take() {
            shell.keeper.restore();
        }
        self.m.notice = (!why.is_empty()).then(|| why.to_string());
    }

    /// Returns false when the taskbar was never hidden.
    pub(super) fn show_tray(&mut self) -> bool {
        use crate::core::safety::Taskbar;
        let Some(shell) = &mut self.shell else {
            return false;
        };
        shell.tray_until = Some(Instant::now() + TRAY_FOR);
        shell.keeper.taskbar.show(true);
        true
    }
}
