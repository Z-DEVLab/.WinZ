use crate::core::apps::Entry;
use windows::core::{Interface, Result, HSTRING, PWSTR};
use windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2,
    SHGetKnownFolderItem, ShellExecuteW, KF_FLAG_DEFAULT, SIGDN_NORMALDISPLAY,
    SIGDN_PARENTRELATIVEPARSING,
};
use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY, SW_SHOWNORMAL};
use winz_glass::picture::Kind;

pub use winz_glass::picture::Image;

fn take(text: PWSTR) -> String {
    // SAFETY: the shell hands over a zero-terminated string that the caller frees once.
    unsafe {
        let out = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as _));
        out
    }
}

/// All apps of the Start menu, by name.
pub fn entries() -> Vec<Entry> {
    let mut out = read_entries().unwrap_or_default();
    out.sort_by_cached_key(|entry| winz_glass::text::fold(&entry.name));
    out.dedup_by(|a, b| a.id == b.id);
    out
}

fn read_entries() -> Result<Vec<Entry>> {
    let mut out = Vec::new();
    // SAFETY: COM is initialised on the worker thread; all pointers come from the shell itself.
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let list: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut slot = [None];
            let mut got = 0;
            if list.Next(&mut slot, Some(&mut got)).is_err() || got == 0 {
                break;
            }
            let [Some(item)] = slot else { break };
            let (Ok(name), Ok(id)) = (
                item.GetDisplayName(SIGDN_NORMALDISPLAY).map(take),
                item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).map(take),
            ) else {
                continue;
            };
            let target = item
                .cast::<IShellItem2>()
                .and_then(|item| item.GetString(&PKEY_Link_TargetParsingPath))
                .map(take)
                .ok()
                .filter(|path| !path.is_empty());
            if is_app(&name, &id, target.as_deref()) {
                out.push(Entry { id, name, target });
            }
        }
    }
    Ok(out)
}

/// Start menus are full of manuals, web links and uninstallers.
fn is_app(name: &str, id: &str, target: Option<&str>) -> bool {
    let name = name.to_lowercase();
    let file = target.unwrap_or(id).to_lowercase();
    let other = [
        ".url", ".html", ".htm", ".txt", ".chm", ".pdf", ".rtf", ".xml", ".ini",
    ];
    !name.is_empty()
        && !name.contains("uninstall")
        && !name.starts_with("gỡ cài đặt")
        && !file.starts_with("http")
        && !other.iter().any(|end| file.ends_with(end))
}

/// A path is shown as it is, anything else is the id of a Start menu entry.
fn location(key: &str) -> HSTRING {
    if key.contains(":\\") || key.starts_with("\\\\") {
        HSTRING::from(key)
    } else {
        HSTRING::from(format!("shell:AppsFolder\\{key}"))
    }
}

pub fn icon(key: &str, px: i32) -> Option<Image> {
    // Only the ids of store apps have this mark.
    let kind = if key.contains('!') && !key.contains(":\\") {
        Kind::Bare
    } else {
        Kind::Icon
    };
    winz_glass::picture::of(&location(key).to_string(), px, kind)
}

/// Starts an app, a file, or a page of the Windows settings.
pub fn launch(key: &str) {
    let target = if key.starts_with("ms-") {
        HSTRING::from(key)
    } else {
        location(key)
    };
    // SAFETY: only zero-terminated strings that outlive the call are passed.
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        ShellExecuteW(None, None, &target, None, None, SW_SHOWNORMAL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manuals_and_uninstallers_are_not_apps() {
        assert!(is_app("Notepad", "Microsoft.Notepad_x!App", None));
        assert!(is_app("Editor", "Editor", Some(r"C:\Test\editor.exe")));
        assert!(!is_app("Uninstall Editor", "x", Some(r"C:\Test\un.exe")));
        assert!(!is_app("Website", "https://example.com/", None));
        assert!(!is_app("Read me", "x", Some(r"C:\Test\readme.TXT")));
    }

    #[test]
    fn ids_and_paths_are_told_apart() {
        assert_eq!(location(r"C:\Test\a.exe").to_string(), r"C:\Test\a.exe");
        assert_eq!(location("Chrome").to_string(), r"shell:AppsFolder\Chrome");
    }
}
