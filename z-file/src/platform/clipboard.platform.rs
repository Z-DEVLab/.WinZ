//! Files and text on the clipboard, the way Explorer writes them.
use super::hwnd;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT, DROPEFFECT_COPY, DROPEFFECT_MOVE};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};

const EFFECT: PCWSTR = w!("Preferred DropEffect");

const TRIES: u32 = 20;

struct Open;

impl Open {
    fn new(owner: isize) -> Result<Self> {
        // The clipboard history and others look into it right after each change, for a few milliseconds.
        let mut tries = 0;
        loop {
            // SAFETY: the window belongs to this thread; closed again when dropped.
            match unsafe { OpenClipboard(Some(hwnd(owner))) } {
                Ok(()) => return Ok(Open),
                Err(err) if tries == TRIES => return Err(err),
                Err(_) => tries += 1,
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: opened by `new`.
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

fn put(format: u32, bytes: &[u8]) -> Result<()> {
    // SAFETY: the block is as long as what is copied into it; Windows owns it once it is on the clipboard.
    unsafe {
        let block = GlobalAlloc(GMEM_MOVEABLE, bytes.len())?;
        let to = GlobalLock(block);
        if to.is_null() {
            let _ = GlobalFree(Some(block));
            return Err(windows::core::Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), to.cast(), bytes.len());
        let _ = GlobalUnlock(block);
        if let Err(err) = SetClipboardData(format, Some(HANDLE(block.0))) {
            let _ = GlobalFree(Some(block));
            return Err(err);
        }
    }
    Ok(())
}

/// The header of a list of files and the names behind it.
fn drop_files(paths: &[PathBuf]) -> Vec<u8> {
    let mut out = Vec::new();
    for number in [20u32, 0, 0, 0, 1] {
        out.extend(number.to_le_bytes());
    }
    for path in paths {
        for unit in path.as_os_str().encode_wide().chain([0]) {
            out.extend(unit.to_le_bytes());
        }
    }
    out.extend([0, 0]);
    out
}

pub fn put_files(owner: isize, paths: &[PathBuf], moving: bool) -> Result<()> {
    let effect = if moving {
        DROPEFFECT_MOVE
    } else {
        DROPEFFECT_COPY
    };
    let _open = Open::new(owner)?;
    // SAFETY: the clipboard is open.
    unsafe {
        EmptyClipboard()?;
        put(u32::from(CF_HDROP.0), &drop_files(paths))?;
        put(RegisterClipboardFormatW(EFFECT), &effect.0.to_le_bytes())
    }
}

pub fn put_text(owner: isize, text: &str) -> Result<()> {
    let bytes: Vec<u8> = text
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    let _open = Open::new(owner)?;
    // SAFETY: the clipboard is open.
    unsafe { EmptyClipboard()? };
    put(u32::from(CF_UNICODETEXT.0), &bytes)
}

pub fn clear(owner: isize) {
    if let Ok(_open) = Open::new(owner) {
        // SAFETY: the clipboard is open.
        unsafe {
            let _ = EmptyClipboard();
        }
    }
}

pub fn text(owner: isize) -> Option<String> {
    let _open = Open::new(owner).ok()?;
    // SAFETY: the block stays valid while the clipboard is open and is read within its size.
    unsafe {
        let block = HGLOBAL(GetClipboardData(u32::from(CF_UNICODETEXT.0)).ok()?.0);
        let from = GlobalLock(block).cast::<u16>();
        if from.is_null() {
            return None;
        }
        let all = std::slice::from_raw_parts(from, GlobalSize(block) / 2);
        let end = all.iter().position(|c| *c == 0).unwrap_or(all.len());
        let out = String::from_utf16_lossy(&all[..end]);
        let _ = GlobalUnlock(block);
        Some(out)
    }
}

pub fn has_files() -> bool {
    // SAFETY: only a number is passed.
    unsafe { IsClipboardFormatAvailable(u32::from(CF_HDROP.0)) }.is_ok()
}

pub fn names(drop: HDROP) -> Vec<PathBuf> {
    // SAFETY: the buffer is one longer than the name, as the call asks for.
    unsafe {
        let count = DragQueryFileW(drop, u32::MAX, None);
        (0..count)
            .map(|i| {
                let mut name = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                let len = DragQueryFileW(drop, i, Some(&mut name)) as usize;
                PathBuf::from(String::from_utf16_lossy(&name[..len]))
            })
            .collect()
    }
}

/// The files, and whether they are to be moved.
pub fn files(owner: isize) -> Option<(Vec<PathBuf>, bool)> {
    let _open = Open::new(owner).ok()?;
    // SAFETY: the clipboard is open while its blocks are read.
    unsafe {
        let list = names(HDROP(GetClipboardData(u32::from(CF_HDROP.0)).ok()?.0));
        let moving = GetClipboardData(RegisterClipboardFormatW(EFFECT))
            .ok()
            .is_some_and(|handle| {
                let block = HGLOBAL(handle.0);
                let from = GlobalLock(block).cast::<u32>();
                let moving = !from.is_null()
                    && GlobalSize(block) >= 4
                    && from.read_unaligned() & DROPEFFECT_MOVE.0 != 0;
                let _ = GlobalUnlock(block);
                moving
            });
        (!list.is_empty()).then_some((list, moving))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_of_files_reads_back() {
        let paths = [
            PathBuf::from(r"C:\Test\Ảnh.png"),
            PathBuf::from(r"C:\Test\b c.txt"),
        ];
        let bytes = drop_files(&paths);
        assert_eq!(bytes[..4], [20, 0, 0, 0]);
        assert_eq!(bytes[16], 1, "wide letters");
        assert_eq!(bytes[bytes.len() - 4..], [0; 4], "two zeros at the end");
        // SAFETY: the block holds a complete list and is freed here.
        unsafe {
            let block = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).expect("block");
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(block).cast(), bytes.len());
            let _ = GlobalUnlock(block);
            assert_eq!(names(HDROP(block.0)), paths);
            let _ = GlobalFree(Some(block));
        }
    }
}
