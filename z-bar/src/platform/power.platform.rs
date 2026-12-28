use std::os::windows::process::CommandExt;
use std::process::Command;
use windows::Win32::System::Power::{GetSystemPowerStatus, SetSuspendState, SYSTEM_POWER_STATUS};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::SystemInformation::GetLocalTime;

const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    Lock,
    Sleep,
    Restart,
    Off,
}

pub fn run(what: Power) {
    let shutdown = |flag: &str| {
        let _ = Command::new("shutdown")
            .args([flag, "/t", "0"])
            .creation_flags(NO_WINDOW)
            .spawn();
    };
    match what {
        // SAFETY: no pointers are passed.
        Power::Lock => unsafe {
            let _ = LockWorkStation();
        },
        // SAFETY: no pointers are passed.
        Power::Sleep => unsafe {
            let _ = SetSuspendState(false, false, false);
        },
        Power::Restart => shutdown("/r"),
        Power::Off => shutdown("/s"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub percent: u8,
    pub charging: bool,
}

/// `None` on a computer without a battery.
pub fn battery() -> Option<Battery> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: a valid pointer to a local structure.
    unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
    let there = status.BatteryFlag & 128 == 0 && status.BatteryFlag != 255;
    (there && status.BatteryLifePercent <= 100).then_some(Battery {
        percent: status.BatteryLifePercent,
        charging: status.ACLineStatus == 1,
    })
}

pub fn now() -> crate::core::text::Moment {
    // SAFETY: no arguments.
    let t = unsafe { GetLocalTime() };
    crate::core::text::Moment {
        year: i32::from(t.wYear),
        month: u32::from(t.wMonth),
        day: u32::from(t.wDay),
        weekday: usize::from(t.wDayOfWeek),
        hour: u32::from(t.wHour),
        minute: u32::from(t.wMinute),
    }
}
