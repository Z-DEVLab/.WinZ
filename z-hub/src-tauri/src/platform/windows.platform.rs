use crate::core::module::same_path;
use std::ffi::{c_void, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use windows::core::{w, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW, VS_FIXEDFILEINFO,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GetPropW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW,
    ShowWindowAsync, SW_SHOW, WM_CLOSE,
};
use winz_shared::{tf, WinZError, WinZResult, TRAY_MARK};

struct ProcessHandle(HANDLE);

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        // SAFETY: the handle was returned by OpenProcess and is closed exactly once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn native_taskbars() -> Vec<HWND> {
    let mut found = Vec::new();
    for class in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut previous = None;
        // SAFETY: only static class names and window handles returned by the same call are passed.
        while let Ok(hwnd) = unsafe { FindWindowExW(None, previous, class, PCWSTR::null()) } {
            // SAFETY: the handle was just found and the name is null-terminated.
            if unsafe { GetPropW(hwnd, &HSTRING::from(TRAY_MARK)) }.is_invalid() {
                found.push(hwnd);
            }
            previous = Some(hwnd);
        }
    }
    found
}

pub fn show_native_taskbars() -> usize {
    let bars = native_taskbars();
    for hwnd in &bars {
        // SAFETY: a stale handle makes the call fail without side effects.
        let _ = unsafe { ShowWindowAsync(*hwnd, SW_SHOW) };
    }
    bars.len()
}

pub fn native_taskbar_visible() -> bool {
    native_taskbars()
        .first()
        // SAFETY: a stale handle makes the call return false.
        .is_some_and(|hwnd| unsafe { IsWindowVisible(*hwnd) }.as_bool())
}

pub fn file_version(path: &Path) -> Option<String> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let name = PCWSTR(wide.as_ptr());
    // SAFETY: `name` is null-terminated, `data` has the size Windows asked for, and the
    // returned pointer is checked for null and length before it is read inside `data`.
    unsafe {
        let size = GetFileVersionInfoSizeW(name, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0_u8; size as usize];
        GetFileVersionInfoW(name, None, size, data.as_mut_ptr().cast()).ok()?;
        let mut value: *mut c_void = std::ptr::null_mut();
        let mut length = 0_u32;
        if !VerQueryValueW(data.as_ptr().cast(), w!("\\"), &mut value, &mut length).as_bool()
            || value.is_null()
            || (length as usize) < size_of::<VS_FIXEDFILEINFO>()
        {
            return None;
        }
        let info = value.cast::<VS_FIXEDFILEINFO>().read_unaligned();
        Some(format!(
            "{}.{}.{}.{}",
            info.dwFileVersionMS >> 16,
            info.dwFileVersionMS & 0xFFFF,
            info.dwFileVersionLS >> 16,
            info.dwFileVersionLS & 0xFFFF
        ))
    }
}

pub fn request_close(pids: &[u32]) {
    struct Search<'a> {
        pids: &'a [u32],
        windows: Vec<HWND>,
    }

    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> BOOL {
        let search = &mut *(data.0 as *mut Search<'_>);
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if search.pids.contains(&pid) && IsWindowVisible(hwnd).as_bool() {
            search.windows.push(hwnd);
        }
        BOOL(1)
    }

    let mut search = Search {
        pids,
        windows: Vec::new(),
    };
    // SAFETY: `search` outlives the synchronous enumeration that receives its address.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut search as isize)) };
    for hwnd in search.windows {
        // SAFETY: posting to a stale handle fails without side effects.
        let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
}

pub fn terminate_exact(pid: u32, exe: &Path) -> WinZResult<bool> {
    // SAFETY: the handle is owned by the guard, and the image path is read from that same
    // handle, so a recycled process id can never be terminated by mistake.
    unsafe {
        let Ok(handle) = OpenProcess(
            PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
            false,
            pid,
        ) else {
            return Ok(false);
        };
        let process = ProcessHandle(handle);
        if !image_path(&process).is_some_and(|path| same_path(&path, exe)) {
            return Ok(false);
        }
        TerminateProcess(process.0, 1).map_err(|err| {
            WinZError::Platform(tf("không dừng được tiến trình {}: {}", &[&pid, &err]))
        })?;
    }
    Ok(true)
}

fn image_path(process: &ProcessHandle) -> Option<PathBuf> {
    let mut buffer = vec![0_u16; 32_768];
    let mut length = u32::try_from(buffer.len()).ok()?;
    // SAFETY: `length` holds the capacity of `buffer` and receives the written length.
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    buffer
        .get(..length as usize)
        .map(|path| PathBuf::from(OsString::from_wide(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_version_resource_of_a_system_binary() {
        let windir = std::env::var_os("WINDIR").expect("WINDIR");
        let version = file_version(&PathBuf::from(windir).join("explorer.exe"));
        assert!(version.is_some_and(|v| v.split('.').count() == 4));
        assert_eq!(file_version(Path::new(r"C:\missing\nothing.exe")), None);
    }

    #[test]
    fn never_terminates_a_process_with_another_path() {
        let own_pid = std::process::id();
        let stopped = terminate_exact(own_pid, Path::new(r"C:\missing\z-bar.exe"));
        assert!(!stopped.expect("no error"));
    }
}
