//! What a drive's Recycle Bin takes.

use std::path::Path;

use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetVolumeNameForVolumeMountPointW};
use windows::core::PCWSTR;

use crate::wide::wide;

pub fn on_fixed_drive(path: &Path) -> bool {
    let s = path.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    let b = s.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'\\' {
        return false;
    }
    let root = wide(format!("{}:\\", b[0] as char));
    // DRIVE_FIXED
    unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == 3 }
}

/// What a drive's Recycle Bin is set to take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BinSettings {
    /// "Don't move files to the Recycle Bin. Remove files immediately when deleted."
    pub disabled: bool,
    /// The bin's maximum size in bytes, when the drive has a custom one.
    pub max_bytes: Option<u64>,
    /// The size of the drive (0 = unknown).
    pub drive_bytes: u64,
}

/// Would the bin take a file of this size? When the drive has no custom maximum the shell's
/// default is about a tenth of the drive; a bigger file is not recycled either, to be safe.
pub fn bin_accepts(s: BinSettings, size: u64) -> bool {
    if s.disabled {
        return false;
    }
    match (s.max_bytes, s.drive_bytes) {
        (Some(max), _) => size <= max,
        (None, 0) => true,
        (None, drive) => size <= drive / 10,
    }
}

/// Reads the Recycle Bin settings of the drive `path` is on (read only: nothing is written).
pub fn bin_settings(path: &Path) -> BinSettings {
    use windows_registry::{CURRENT_USER, LOCAL_MACHINE};
    let mut out = BinSettings::default();
    let s = path.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s);
    let b = s.as_bytes();
    if b.len() < 3 || !b[0].is_ascii_alphabetic() {
        return out;
    }
    let root = wide(format!("{}:\\", b[0] as char));
    let (mut free, mut total) = (0u64, 0u64);
    unsafe {
        let _ = GetDiskFreeSpaceExW(PCWSTR(root.as_ptr()), Some(&mut free), Some(&mut total), None);
    }
    out.drive_bytes = total;
    // the group policy "Do not move deleted files to the Recycle Bin"
    const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
    let policy_on = |k: windows_registry::Key| k.get_u32("NoRecycleFiles").is_ok_and(|v| v != 0);
    if CURRENT_USER.open(POLICY).is_ok_and(policy_on) || LOCAL_MACHINE.open(POLICY).is_ok_and(policy_on) {
        out.disabled = true;
        return out;
    }
    // the per-drive settings live under the volume's GUID
    let mut name = [0u16; 64];
    if unsafe { GetVolumeNameForVolumeMountPointW(PCWSTR(root.as_ptr()), &mut name) }.is_ok() {
        let n = String::from_utf16_lossy(&name[..name.iter().position(|&c| c == 0).unwrap_or(name.len())]);
        if let Some(guid) = n.split_once('{').and_then(|(_, r)| r.split_once('}')).map(|(g, _)| g) {
            let key = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{{{guid}}}");
            if let Ok(k) = CURRENT_USER.open(&key) {
                out.disabled = k.get_u32("NukeOnDelete").is_ok_and(|v| v != 0);
                out.max_bytes = k.get_u32("MaxCapacity").ok().map(|mb| mb as u64 * 1024 * 1024);
            }
        }
    }
    out
}
