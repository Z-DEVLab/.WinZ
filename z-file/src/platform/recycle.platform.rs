//! What is in the Recycle Bin.
use super::take;
use crate::core::item::Item;
use std::path::{Path, PathBuf};
use windows::core::{Interface, Result, GUID, PCSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::UI::Shell::PropertiesSystem::PSGetPropertyKeyFromName;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, BHID_SFUIObject, FOLDERID_RecycleBinFolder, IContextMenu, IEnumShellItems,
    IShellItem, IShellItem2, SHEmptyRecycleBinW, SHGetKnownFolderItem, CMF_NORMAL,
    CMINVOKECOMMANDINFO, KF_FLAG_DEFAULT, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
    SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
};
use windows::Win32::UI::WindowsAndMessaging::{CreatePopupMenu, DestroyMenu, SW_HIDE};

const DELETED: GUID = GUID::from_u128(0x9b174b33_40ff_11d2_a27e_00c04fc30871);
const FROM: PROPERTYKEY = PROPERTYKEY {
    fmtid: DELETED,
    pid: 2,
};
const WHEN: PROPERTYKEY = PROPERTYKEY {
    fmtid: DELETED,
    pid: 3,
};

fn each(mut what: impl FnMut(&IShellItem2)) -> Result<()> {
    // SAFETY: COM is ready on the calling thread; all pointers come from the shell.
    unsafe {
        let bin: IShellItem =
            SHGetKnownFolderItem(&FOLDERID_RecycleBinFolder, KF_FLAG_DEFAULT, None)?;
        let list: IEnumShellItems = bin.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut slot = [None];
            let mut got = 0;
            if list.Next(&mut slot, Some(&mut got)).is_err() || got == 0 {
                return Ok(());
            }
            if let [Some(item)] = slot {
                what(&item.cast()?);
            }
        }
    }
}

fn real(item: &IShellItem2) -> Option<PathBuf> {
    // SAFETY: the text is freed by `take`.
    let name = unsafe { item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING) }.ok()?;
    Some(PathBuf::from(take(name)))
}

pub fn list() -> Result<Vec<Item>> {
    let mut size = PROPERTYKEY::default();
    // SAFETY: a constant name and a local structure.
    unsafe { PSGetPropertyKeyFromName(windows::core::w!("System.Size"), &mut size)? };
    let mut out = Vec::new();
    each(|item| {
        let Some(real) = real(item) else { return };
        // SAFETY: the keys are valid and the texts are freed by `take`.
        unsafe {
            let from = item.GetString(&FROM).map(take).unwrap_or_default();
            let shown = item.GetDisplayName(SIGDN_NORMALDISPLAY).map(take);
            let mut name = shown.unwrap_or_default();
            // The shell leaves endings out when Explorer is set to hide them.
            if let Some(end) = real.extension().map(|e| e.to_string_lossy()) {
                let has = Path::new(&name)
                    .extension()
                    .is_some_and(|have| have.to_string_lossy().eq_ignore_ascii_case(&end));
                if !has {
                    name = format!("{name}.{end}");
                }
            }
            let when = item.GetFileTime(&WHEN).unwrap_or_default();
            let is_folder = real.is_dir();
            out.push(Item {
                name,
                folder: Path::new(&from).into(),
                is_folder,
                size: if is_folder {
                    0
                } else {
                    item.GetUInt64(&size).unwrap_or(0)
                },
                modified: u64::from(when.dwHighDateTime) << 32 | u64::from(when.dwLowDateTime),
                hidden: false,
                real: Some(real.into()),
            });
        }
    })?;
    Ok(out)
}

/// Puts things back where they were. `files` are their names inside the bin. Returns how many went back.
pub fn restore(files: &[PathBuf]) -> Result<usize> {
    let mut found = Vec::new();
    each(|item| {
        if real(item).is_some_and(|real| files.contains(&real)) {
            found.push(item.clone());
        }
    })?;
    let mut count = 0;
    for item in found {
        // SAFETY: the menu is destroyed here; the verb is a constant.
        unsafe {
            let menu: IContextMenu = item.BindToHandler(None, &BHID_SFUIObject)?;
            let popup = CreatePopupMenu()?;
            let asked = menu.QueryContextMenu(popup, 0, 1, 0x7fff, CMF_NORMAL).ok();
            let command = CMINVOKECOMMANDINFO {
                cbSize: std::mem::size_of::<CMINVOKECOMMANDINFO>() as u32,
                fMask: 0x400,
                lpVerb: PCSTR(c"undelete".as_ptr().cast()),
                nShow: SW_HIDE.0,
                ..Default::default()
            };
            let done = asked.and_then(|()| menu.InvokeCommand(&command));
            let _ = DestroyMenu(popup);
            done?;
            count += 1;
        }
    }
    Ok(count)
}

pub fn empty() -> Result<()> {
    let quiet = SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND;
    // SAFETY: no pointers are passed.
    unsafe { SHEmptyRecycleBinW(None, None, quiet) }
}
