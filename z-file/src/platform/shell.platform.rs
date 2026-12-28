//! Opening things, and the menu Windows has for them.
use super::hwnd;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use windows::core::{Interface, Result, HSTRING, PCSTR, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Com::{CoTaskMemFree, IDataObject};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    BHID_DataObject, BHID_SFUIObject, IContextMenu, IContextMenu2, IShellItemArray,
    SHCreateShellItemArrayFromIDLists, SHParseDisplayName, ShellExecuteExW, CMF_NORMAL,
    CMINVOKECOMMANDINFO, SEE_MASK_INVOKEIDLIST, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
};
use windows::Win32::UI::WindowsAndMessaging::*;

fn execute(
    owner: isize,
    verb: Option<&str>,
    what: &str,
    with: &str,
    folder: Option<&Path>,
) -> Result<()> {
    let verb = verb.map(HSTRING::from);
    let what = HSTRING::from(what);
    let with = HSTRING::from(with);
    let folder = folder.map(|f| HSTRING::from(f.as_os_str()));
    let text = |s: &Option<HSTRING>| s.as_ref().map_or(PCWSTR::null(), |s| PCWSTR(s.as_ptr()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_INVOKEIDLIST,
        hwnd: hwnd(owner),
        lpVerb: text(&verb),
        lpFile: PCWSTR(what.as_ptr()),
        lpParameters: PCWSTR(with.as_ptr()),
        lpDirectory: text(&folder),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: all texts outlive the call.
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        ShellExecuteExW(&mut info)
    }
}

pub fn open(owner: isize, path: &Path) -> Result<()> {
    execute(owner, None, &path.to_string_lossy(), "", path.parent())
}
pub fn open_with(owner: isize, path: &Path) -> Result<()> {
    execute(
        owner,
        Some("openas"),
        &path.to_string_lossy(),
        "",
        path.parent(),
    )
}
pub fn properties(owner: isize, path: &Path) -> Result<()> {
    execute(owner, Some("properties"), &path.to_string_lossy(), "", None)
}
pub fn terminal(folder: &Path) -> Result<()> {
    // Windows says itself when a program is missing, so look first.
    let aliases = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let modern = aliases.is_some_and(|dir| {
        std::fs::symlink_metadata(dir.join(r"Microsoft\WindowsApps\wt.exe")).is_ok()
    });
    if modern {
        execute(0, None, "wt.exe", "-d .", Some(folder))
    } else {
        execute(0, None, "powershell.exe", "-NoLogo", Some(folder))
    }
}
pub fn run(exe: &Path) -> Result<()> {
    execute(0, None, &exe.to_string_lossy(), "", exe.parent())
}

struct Ids(Vec<*mut ITEMIDLIST>);

impl Drop for Ids {
    fn drop(&mut self) {
        for id in &self.0 {
            // SAFETY: allocated by the shell for us.
            unsafe { CoTaskMemFree(Some(*id as _)) };
        }
    }
}

fn array(paths: &[PathBuf]) -> Result<IShellItemArray> {
    let mut ids = Ids(Vec::new());
    for path in paths {
        let mut id = std::ptr::null_mut();
        // SAFETY: the name outlives the call and the id is freed by `Ids`.
        unsafe { SHParseDisplayName(&HSTRING::from(path.as_os_str()), None, &mut id, 0, None)? };
        ids.0.push(id);
    }
    let list: Vec<*const ITEMIDLIST> = ids.0.iter().map(|id| id.cast_const()).collect();
    // SAFETY: the ids are copied during the call.
    unsafe { SHCreateShellItemArrayFromIDLists(&list) }
}

pub fn data(paths: &[PathBuf]) -> Result<IDataObject> {
    // SAFETY: a constant handler id.
    unsafe { array(paths)?.BindToHandler(None, &BHID_DataObject) }
}

thread_local! {
    static MENU: RefCell<Option<IContextMenu2>> = const { RefCell::new(None) };
}

/// Submenus such as "Send to" are filled and drawn by the shell while they open.
pub fn menu_message(message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    if !matches!(message, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM) {
        return None;
    }
    let menu = MENU.with(|slot| slot.borrow().clone())?;
    // SAFETY: the message is passed on unchanged.
    unsafe { menu.HandleMenuMsg(message, w, l) }.ok()?;
    Some(LRESULT(0))
}

/// The menu Explorer would show. Waits until it is closed.
pub fn menu(owner: HWND, paths: &[PathBuf], x: i32, y: i32) -> Result<()> {
    // SAFETY: the menu is destroyed here and the window belongs to this thread.
    unsafe {
        let menu: IContextMenu = array(paths)?.BindToHandler(None, &BHID_SFUIObject)?;
        let popup = CreatePopupMenu()?;
        let ready = menu.QueryContextMenu(popup, 0, 1, 0x7fff, CMF_NORMAL).ok();
        if let Err(err) = ready {
            let _ = DestroyMenu(popup);
            return Err(err);
        }
        MENU.with(|slot| *slot.borrow_mut() = menu.cast().ok());
        let picked = TrackPopupMenuEx(
            popup,
            (TPM_RETURNCMD | TPM_RIGHTBUTTON).0,
            x,
            y,
            owner,
            None,
        );
        MENU.with(|slot| slot.borrow_mut().take());
        let done = if picked.0 > 0 {
            let command = CMINVOKECOMMANDINFO {
                cbSize: std::mem::size_of::<CMINVOKECOMMANDINFO>() as u32,
                hwnd: owner,
                lpVerb: PCSTR((picked.0 - 1) as usize as *const u8),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            menu.InvokeCommand(&command)
        } else {
            Ok(())
        };
        let _ = DestroyMenu(popup);
        done
    }
}
