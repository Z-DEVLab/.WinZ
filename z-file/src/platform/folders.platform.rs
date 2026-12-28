//! Reading folders, and the folders every user has.
use super::take;
use crate::core::item::Item;
use crate::core::words::Moment;
use std::io;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use windows::core::GUID;
use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Videos, SHGetKnownFolderPath, KF_FLAG_DEFAULT,
};
use winz_shared::{t, tf};

const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
/// The content is in the cloud; reading it would download it.
const AWAY: u32 = 0x1000 | 0x4_0000 | 0x40_0000;

fn item(folder: &Arc<Path>, entry: &std::fs::DirEntry, hidden: bool) -> Option<Item> {
    // Windows hands these over together with the names, so nothing more is read from the disk.
    let meta = entry.metadata().ok()?;
    let flags = meta.file_attributes();
    let is_hidden = flags & HIDDEN != 0;
    if is_hidden && (!hidden || flags & SYSTEM != 0) {
        return None;
    }
    let is_folder = meta.is_dir() || (meta.is_symlink() && entry.path().is_dir());
    Some(Item {
        name: entry.file_name().to_string_lossy().into_owned(),
        folder: folder.clone(),
        real: None,
        is_folder,
        size: if is_folder { 0 } else { meta.file_size() },
        modified: meta.last_write_time(),
        hidden: is_hidden,
    })
}

pub fn read(folder: &Path, hidden: bool) -> io::Result<Vec<Item>> {
    let place: Arc<Path> = folder.into();
    Ok(std::fs::read_dir(folder)?
        .flatten()
        .filter_map(|entry| item(&place, &entry, hidden))
        .collect())
}

/// Links are not followed: they may lead back up.
pub fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_attributes() & 0x400 != 0)
}

pub fn is_away(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_attributes() & AWAY != 0)
}

pub fn trouble(err: &io::Error) -> String {
    match err.raw_os_error() {
        Some(2 | 3) => t("Thư mục này không còn nữa.").into(),
        Some(5) => t("Windows không cho mở thư mục này.").into(),
        Some(21) => t("Ổ đĩa chưa sẵn sàng.").into(),
        Some(53 | 64 | 67 | 1231) => t("Không kết nối được tới máy chứa thư mục này.").into(),
        Some(267) => t("Đây không phải là thư mục.").into(),
        Some(code) => tf("Không đọc được thư mục này (mã {}).", &[&code]),
        None => t("Không đọc được thư mục này.").into(),
    }
}

#[derive(Debug, Clone, Default)]
pub struct Known {
    pub desktop: Option<PathBuf>,
    pub downloads: Option<PathBuf>,
    pub documents: Option<PathBuf>,
    pub pictures: Option<PathBuf>,
    pub music: Option<PathBuf>,
    pub videos: Option<PathBuf>,
}

impl Known {
    pub fn read() -> Self {
        let one = |id: &GUID| {
            // SAFETY: the id is a constant and the text is freed by `take`.
            unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }
                .ok()
                .map(|path| PathBuf::from(take(path)))
        };
        Self {
            desktop: one(&FOLDERID_Desktop),
            downloads: one(&FOLDERID_Downloads),
            documents: one(&FOLDERID_Documents),
            pictures: one(&FOLDERID_Pictures),
            music: one(&FOLDERID_Music),
            videos: one(&FOLDERID_Videos),
        }
    }
}

fn moment(t: &SYSTEMTIME) -> Moment {
    Moment {
        year: t.wYear,
        month: t.wMonth,
        day: t.wDay,
        hour: t.wHour,
        minute: t.wMinute,
    }
}

pub fn now() -> Moment {
    // SAFETY: no arguments.
    moment(&unsafe { GetLocalTime() })
}

/// `None` for files without a date.
pub fn local(filetime: u64) -> Option<Moment> {
    if filetime == 0 {
        return None;
    }
    let file = FILETIME {
        dwLowDateTime: filetime as u32,
        dwHighDateTime: (filetime >> 32) as u32,
    };
    let (mut utc, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: all pointers are to local structures.
    unsafe {
        FileTimeToSystemTime(&file, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut here).ok()?;
    }
    Some(moment(&here))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use tempfile::TempDir;

    #[test]
    fn hidden_files_only_show_when_asked_for() {
        let dir = TempDir::new().expect("dir");
        std::fs::create_dir(dir.path().join("sub")).expect("sub");
        std::fs::write(dir.path().join("a.txt"), "abc").expect("a");
        for (name, flags) in [("h.txt", HIDDEN), ("s.ini", HIDDEN | SYSTEM)] {
            std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .attributes(flags)
                .open(dir.path().join(name))
                .expect(name);
        }
        let names = |hidden| {
            let mut all: Vec<_> = read(dir.path(), hidden)
                .expect("read")
                .into_iter()
                .map(|i| (i.name, i.is_folder, i.size))
                .collect();
            all.sort();
            all
        };
        let plain = vec![
            ("a.txt".to_string(), false, 3),
            ("sub".to_string(), true, 0),
        ];
        assert_eq!(names(false), plain);
        assert_eq!(names(true).len(), 3);
        assert!(names(true).contains(&("h.txt".to_string(), false, 0)));
    }

    #[test]
    fn a_missing_folder_is_explained() {
        let dir = TempDir::new().expect("dir");
        let err = read(&dir.path().join("gone"), false).expect_err("missing");
        assert_eq!(trouble(&err), "Thư mục này không còn nữa.");
    }

    #[test]
    fn file_times_become_local_ones() {
        assert_eq!(local(0), None);
        // 2026-12-28 12:00 UTC is the 28th nearly everywhere.
        let noon = 116_444_736_000_000_000 + 1_798_459_200u64 * 10_000_000;
        let here = local(noon).expect("time");
        assert_eq!((here.year, here.month), (2026, 12));
        assert!(now().year >= 2026);
    }
}
