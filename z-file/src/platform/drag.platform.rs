//! Files pulled into the window and out of it.
use super::{clipboard, shell};
use std::cell::Cell;
use std::path::PathBuf;
use windows::core::{implement, Ref, Result};
use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop, CF_HDROP,
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_SHIFT, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{SHDoDragDrop, HDROP};

/// What the keys ask for; without one it depends on the drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wish {
    Copy,
    Move,
    Usual,
}

pub enum Pull {
    /// Where the pointer is on the screen. The answer: what would happen, `None` for nothing.
    Over(i32, i32, Wish, Vec<PathBuf>),
    Dropped(i32, i32, Wish, Vec<PathBuf>),
    Left,
}

type Answer = fn(Pull) -> Option<bool>;

#[implement(IDropTarget)]
struct Target {
    answer: Answer,
    files: std::cell::RefCell<Vec<PathBuf>>,
    allowed: Cell<DROPEFFECT>,
}

fn files_of(data: Ref<IDataObject>) -> Vec<PathBuf> {
    let Some(data) = data.as_ref() else {
        return Vec::new();
    };
    let format = FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    // SAFETY: the medium is released after it was read.
    unsafe {
        let Ok(mut medium) = data.GetData(&format) else {
            return Vec::new();
        };
        let names = clipboard::names(HDROP(medium.u.hGlobal.0));
        ReleaseStgMedium(&mut medium);
        names
    }
}

fn wish(keys: MODIFIERKEYS_FLAGS) -> Wish {
    if keys.contains(MK_CONTROL) {
        Wish::Copy
    } else if keys.contains(MK_SHIFT) {
        Wish::Move
    } else {
        Wish::Usual
    }
}

impl Target {
    fn effect(&self, answer: Option<bool>) -> DROPEFFECT {
        let Some(moving) = answer else {
            return DROPEFFECT_NONE;
        };
        let want = if moving {
            DROPEFFECT_MOVE
        } else {
            DROPEFFECT_COPY
        };
        let allowed = self.allowed.get();
        if allowed & want != DROPEFFECT_NONE {
            want
        } else {
            allowed & DROPEFFECT_COPY
        }
    }
}

#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        self.files.replace(files_of(data));
        // SAFETY: OLE passes a valid pointer.
        self.allowed.set(unsafe { *effect });
        self.DragOver(keys, at, effect)
    }
    fn DragOver(
        &self,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let files = self.files.borrow().clone();
        let answer = (self.answer)(Pull::Over(at.x, at.y, wish(keys), files));
        // SAFETY: OLE passes a valid pointer.
        unsafe { *effect = self.effect(answer) };
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.files.take();
        (self.answer)(Pull::Left);
        Ok(())
    }
    fn Drop(
        &self,
        _data: Ref<IDataObject>,
        keys: MODIFIERKEYS_FLAGS,
        at: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let files = self.files.take();
        let answer = (self.answer)(Pull::Dropped(at.x, at.y, wish(keys), files));
        // We move files ourselves, so the other side must not delete them after us.
        // SAFETY: OLE passes a valid pointer.
        unsafe {
            *effect = match self.effect(answer) {
                DROPEFFECT_MOVE => DROPEFFECT_NONE,
                other => other,
            }
        };
        Ok(())
    }
}

pub fn accept(win: HWND, answer: Answer) -> Result<()> {
    let target: IDropTarget = Target {
        answer,
        files: Default::default(),
        allowed: Cell::new(DROPEFFECT_NONE),
    }
    .into();
    // SAFETY: the window belongs to this thread, where OLE is ready.
    unsafe { RegisterDragDrop(win, &target) }
}

pub fn stop(win: HWND) {
    // SAFETY: as above.
    unsafe {
        let _ = RevokeDragDrop(win);
    }
}

/// Waits until the files are dropped somewhere.
pub fn out(win: HWND, paths: &[PathBuf]) -> Result<()> {
    let data = shell::data(paths)?;
    // SAFETY: called on the thread that owns the window.
    unsafe {
        SHDoDragDrop(
            Some(win),
            &data,
            None,
            DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK,
        )?;
    }
    Ok(())
}
