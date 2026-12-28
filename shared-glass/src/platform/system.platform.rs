//! What the user has chosen for all of Windows.
use windows::core::{w, BOOL};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION};

/// "Transparency effects" in the settings of Windows.
pub fn transparency() -> bool {
    let mut value = 1u32;
    let mut size = 4;
    // SAFETY: the call writes at most four bytes into a number of four.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut value).cast()),
            Some(&mut size),
        )
    };
    status.is_err() || value != 0
}

/// "Animation effects" in the settings of Windows.
pub fn animations() -> bool {
    let mut on = BOOL(1);
    // SAFETY: the call writes one BOOL.
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            Default::default(),
        );
    }
    on.as_bool()
}
