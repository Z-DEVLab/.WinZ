use crate::core::error::{WinZError, WinZResult};
use crate::core::locale::{t, tf};

pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub virtual_key: u32,
}

impl Hotkey {
    pub fn parse(accelerator: &str) -> WinZResult<Self> {
        let mut modifiers = 0;
        let mut virtual_key = None;
        for part in accelerator.split('+').map(str::trim) {
            let modifier = match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => MOD_CONTROL,
                "alt" => MOD_ALT,
                "shift" => MOD_SHIFT,
                "win" => MOD_WIN,
                _ => 0,
            };
            if modifier != 0 {
                modifiers |= modifier;
            } else if virtual_key.is_none() {
                virtual_key = Some(parse_key(part).ok_or_else(|| {
                    WinZError::InvalidArgument(tf(
                        "không dùng được phím \"{}\", hãy chọn A-Z, 0-9 hoặc F1-F11",
                        &[&part],
                    ))
                })?);
            } else {
                return Err(WinZError::InvalidArgument(
                    t("phím tắt chỉ được có một phím ngoài Ctrl, Alt, Shift, Win").to_string(),
                ));
            }
        }
        let virtual_key = virtual_key.ok_or_else(|| {
            WinZError::InvalidArgument(
                t("phím tắt cần thêm một phím ngoài Ctrl, Alt, Shift, Win").to_string(),
            )
        })?;
        if modifiers.count_ones() < 2 {
            return Err(WinZError::InvalidArgument(
                t("phím tắt cần ít nhất hai phím trong Ctrl, Alt, Shift và Win").to_string(),
            ));
        }
        Ok(Self {
            modifiers,
            virtual_key,
        })
    }
}

fn parse_key(part: &str) -> Option<u32> {
    let upper = part.to_ascii_uppercase();
    let bytes = upper.as_bytes();
    if bytes.len() == 1 && bytes[0].is_ascii_alphanumeric() {
        return Some(u32::from(bytes[0]));
    }
    let number: u32 = upper.strip_prefix('F')?.parse().ok()?;
    (1..=11).contains(&number).then_some(0x6F + number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_hotkey() {
        let hotkey = Hotkey::parse("Ctrl+Alt+Shift+R").expect("valid");
        assert_eq!(hotkey.modifiers, MOD_CONTROL | MOD_ALT | MOD_SHIFT);
        assert_eq!(hotkey.virtual_key, u32::from(b'R'));
    }

    #[test]
    fn parses_function_keys_and_ignores_case_and_spaces() {
        let hotkey = Hotkey::parse(" win + SHIFT + f1 ").expect("valid");
        assert_eq!(hotkey.modifiers, MOD_WIN | MOD_SHIFT);
        assert_eq!(hotkey.virtual_key, 0x70);
    }

    #[test]
    fn rejects_unsafe_or_incomplete_hotkeys() {
        for bad in [
            "",
            "R",
            "Ctrl+C",
            "Ctrl+Alt",
            "Ctrl+Alt+R+T",
            "Ctrl+Alt+F12",
            "Ctrl+Alt+é",
        ] {
            assert!(Hotkey::parse(bad).is_err(), "{bad} should be rejected");
        }
    }
}
