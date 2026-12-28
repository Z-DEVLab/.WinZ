//! Copying, moving, deleting: one thread per piece of work, with progress that can be read at any time.
use super::archive::{self, Stopped, Unsafe};
use super::events::{Event, Outbox};
use crate::core::undo::Undo;
use crate::platform::recycle;
use anyhow::Result;
use rf_win::fastcopy::{self, Conflict, Resolve};
use rf_win::fileops::{self, ByteProgress, HeldSkipped, InUse, IntoOwnFolder, Tracker, Transfer};
use rf_win::protected::Blocked;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;
use winz_shared::{t, tf};

#[derive(Debug, Clone)]
pub enum Work {
    Copy(Vec<PathBuf>, PathBuf),
    Move(Vec<PathBuf>, PathBuf),
    Recycle(Vec<PathBuf>),
    Destroy(Vec<PathBuf>),
    Pack(Vec<PathBuf>, PathBuf),
    Unpack(PathBuf, PathBuf),
    Restore(Vec<PathBuf>),
    EmptyBin,
    TakeBack(Undo),
}

impl Work {
    fn count(&self) -> usize {
        match self {
            Work::Copy(list, _)
            | Work::Move(list, _)
            | Work::Recycle(list)
            | Work::Destroy(list)
            | Work::Pack(list, _)
            | Work::Restore(list) => list.len(),
            Work::Unpack(..) | Work::EmptyBin => 1,
            Work::TakeBack(undo) => undo.count(),
        }
    }
    pub fn title(&self) -> String {
        let n = self.count();
        match self {
            Work::Copy(..) => tf("Đang chép {} mục", &[&n]),
            Work::Move(..) => tf("Đang chuyển {} mục", &[&n]),
            Work::Recycle(_) => tf("Đang đưa {} mục vào Thùng rác", &[&n]),
            Work::Destroy(_) => tf("Đang xoá hẳn {} mục", &[&n]),
            Work::Pack(..) => tf("Đang nén {} mục", &[&n]),
            Work::Unpack(..) => t("Đang giải nén").into(),
            Work::Restore(_) => tf("Đang khôi phục {} mục", &[&n]),
            Work::EmptyBin => t("Đang dọn Thùng rác").into(),
            Work::TakeBack(_) => t("Đang hoàn tác").into(),
        }
    }
    pub fn done(&self) -> String {
        let n = self.count();
        match self {
            Work::Copy(..) => tf("Đã chép {} mục", &[&n]),
            Work::Move(..) => tf("Đã chuyển {} mục", &[&n]),
            Work::Recycle(_) => tf("Đã đưa {} mục vào Thùng rác", &[&n]),
            Work::Destroy(_) => tf("Đã xoá hẳn {} mục", &[&n]),
            Work::Pack(..) => tf("Đã nén {} mục", &[&n]),
            Work::Unpack(..) => t("Đã giải nén").into(),
            Work::Restore(_) => tf("Đã khôi phục {} mục", &[&n]),
            Work::EmptyBin => t("Thùng rác đã trống").into(),
            Work::TakeBack(_) => t("Đã hoàn tác").into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Replace,
    KeepBoth,
    Skip,
    Stop,
}

/// Some names are taken already. The work waits for the answer.
pub struct Question {
    pub names: Vec<String>,
    pub folder: String,
    pub answer: SyncSender<Answer>,
}

#[derive(Debug, Default)]
pub struct Outcome {
    /// False when the user has stopped it.
    pub complete: bool,
    pub undo: Option<Undo>,
    /// New files, to be selected.
    pub made: Vec<PathBuf>,
}

pub struct Progress {
    pub bytes: Arc<ByteProgress>,
    parts: AtomicU32,
    pub now: Mutex<String>,
    pub cancel: Arc<AtomicBool>,
    pub paused: Arc<AtomicBool>,
    pub since: Instant,
}

impl Progress {
    /// From 0 to 1; `None` while nothing is known.
    pub fn part(&self) -> Option<f32> {
        let (done, total) = self.bytes.get();
        if total > 0 {
            return Some((done as f64 / total as f64) as f32);
        }
        match self.parts.load(Ordering::Relaxed) {
            0 => None,
            parts => Some(parts as f32 / 1000.0),
        }
    }
}

pub fn start(out: &Outbox, id: u64, work: Work) -> Arc<Progress> {
    let cancel = Arc::new(AtomicBool::new(false));
    let paused = Arc::new(AtomicBool::new(false));
    let progress = Arc::new(Progress {
        bytes: Arc::default(),
        parts: AtomicU32::new(0),
        now: Mutex::default(),
        cancel: cancel.clone(),
        paused: paused.clone(),
        since: Instant::now(),
    });
    let seen = progress.clone();
    let mut tracker = Tracker::new(
        Box::new(move |total, done, name| {
            let part = u64::from(done) * 1000 / u64::from(total.max(1));
            seen.parts.store(part as u32, Ordering::Relaxed);
            if let Some(name) = name {
                *seen.now.lock().unwrap_or_else(PoisonError::into_inner) = name;
            }
        }),
        cancel,
    );
    tracker.bytes = progress.bytes.clone();
    tracker.paused = paused;
    let replaced = Arc::new(AtomicBool::new(false));
    let (asking, lost) = (out.clone(), replaced.clone());
    tracker.ask = Some(Box::new(move |list| ask(&asking, id, list, &lost)));
    out.run("work", move |out| {
        let result = run(work, Arc::new(tracker), &replaced).or_else(|err| {
            if err.is::<Stopped>() {
                return Ok(Outcome::default());
            }
            Err(explain(&err))
        });
        out.send(Event::Finished(id, Box::new(result)));
    });
    progress
}

fn ask(out: &Outbox, id: u64, list: &[Conflict], replaced: &AtomicBool) -> Option<Vec<Resolve>> {
    let (answer, inbox) = sync_channel(1);
    let name = |path: &Path| {
        path.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let folder = list.first().and_then(|c| c.dst.parent());
    out.send(Event::Ask(
        id,
        Question {
            names: list.iter().map(|c| name(&c.dst)).collect(),
            folder: folder.map(crate::core::place::name_of).unwrap_or_default(),
            answer,
        },
    ));
    // The window is gone: nothing may be overwritten.
    let answer = inbox.recv().unwrap_or(Answer::Stop);
    if answer == Answer::Replace {
        replaced.store(true, Ordering::Relaxed);
    }
    decide(list, answer)
}

fn decide(list: &[Conflict], answer: Answer) -> Option<Vec<Resolve>> {
    let one = |c: &Conflict| match answer {
        // A folder cannot take the place of a file.
        Answer::Replace if c.mismatched() => Resolve::KeepBoth,
        Answer::Replace => Resolve::Replace,
        Answer::KeepBoth => Resolve::KeepBoth,
        Answer::Skip | Answer::Stop => Resolve::Skip,
    };
    (answer != Answer::Stop).then(|| list.iter().map(one).collect())
}

fn run(work: Work, tracker: Arc<Tracker>, replaced: &AtomicBool) -> Result<Outcome> {
    let done = |tracker: &Tracker| {
        std::mem::take(
            &mut *tracker
                .results
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        )
    };
    // Taking back a copy that replaced something would leave neither the old nor the new file.
    let sure = |undo: Undo| {
        (!replaced.load(Ordering::Relaxed))
            .then_some(undo)
            .and_then(Undo::of)
    };
    Ok(match work {
        Work::Copy(from, to) => {
            let complete = fastcopy::transfer(Transfer::Copy, &from, &to, tracker.clone())?;
            let made: Vec<PathBuf> = done(&tracker).into_iter().map(|(_, new)| new).collect();
            Outcome {
                complete,
                undo: sure(Undo::Made(made.clone())),
                made,
            }
        }
        Work::Move(from, to) => {
            let complete = fastcopy::transfer(Transfer::Move, &from, &to, tracker.clone())?;
            let pairs = done(&tracker);
            Outcome {
                complete,
                made: pairs.iter().map(|(_, new)| new.clone()).collect(),
                undo: sure(Undo::Moved(pairs)),
            }
        }
        Work::Recycle(list) => {
            let complete = fileops::delete_tracked(&list, false, tracker.clone())?;
            let inside = done(&tracker).into_iter().map(|(_, inside)| inside);
            Outcome {
                complete,
                undo: Undo::Deleted(inside.collect()).of(),
                made: Vec::new(),
            }
        }
        Work::Destroy(list) => {
            let threads = rf_win::fastdelete::threads_for(&list);
            Outcome {
                complete: rf_win::fastdelete::delete_permanent(&list, tracker, threads)?,
                ..Outcome::default()
            }
        }
        Work::Pack(list, to) => {
            archive::pack(&list, &to, &tracker)?;
            made(vec![to])
        }
        Work::Unpack(from, to) => {
            if let Err(err) = archive::unpack(&from, &to, &tracker) {
                // Half of an archive is worse than none; the folder is new, so nothing else is in it.
                if to.is_dir() && !err.is::<std::io::Error>() {
                    let _ = std::fs::remove_dir_all(&to);
                }
                return Err(err);
            }
            made(vec![to])
        }
        Work::Restore(list) => {
            recycle::restore(&list)?;
            made(Vec::new())
        }
        Work::EmptyBin => {
            recycle::empty()?;
            made(Vec::new())
        }
        Work::TakeBack(undo) => take_back(undo, tracker)?,
    })
}

fn made(list: Vec<PathBuf>) -> Outcome {
    Outcome {
        complete: true,
        undo: Undo::Made(list.clone()).of(),
        made: list,
    }
}

fn take_back(undo: Undo, tracker: Arc<Tracker>) -> Result<Outcome> {
    let mut back = Vec::new();
    match undo {
        // Into the bin, so even this can be taken back.
        Undo::Made(list) => {
            let there: Vec<PathBuf> = list.into_iter().filter(|p| p.exists()).collect();
            if !there.is_empty() {
                fileops::delete_tracked(&there, false, tracker)?;
            }
        }
        Undo::Deleted(list) => {
            recycle::restore(&list)?;
        }
        Undo::Moved(pairs) => {
            for (old, new) in pairs.into_iter().rev() {
                move_back(&new, &old, &tracker)?;
                back.push(old);
            }
        }
    }
    Ok(Outcome {
        complete: true,
        undo: None,
        made: back,
    })
}

fn move_back(from: &Path, to: &Path, tracker: &Arc<Tracker>) -> Result<()> {
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)?;
    }
    match fileops::rename_no_replace(from, to) {
        // Another drive.
        Err(err) if err.raw_os_error() == Some(17) => {}
        other => return Ok(other?),
    }
    if let (Some(name), Some(folder)) = (to.file_name(), to.parent()) {
        tracker
            .names
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(from.into(), name.into());
        fastcopy::transfer(
            Transfer::Move,
            &[from.to_path_buf()],
            folder,
            tracker.clone(),
        )?;
    }
    Ok(())
}

pub fn rename(path: &Path, name: &str) -> Result<PathBuf, String> {
    let to = path.with_file_name(name);
    let only_case = to.to_string_lossy().to_lowercase() == path.to_string_lossy().to_lowercase();
    if to.exists() && !only_case {
        return Err(tf("Đã có \"{}\" ở đây rồi.", &[&name]));
    }
    match fileops::rename(path, name) {
        Ok(true) => Ok(to),
        Ok(false) => Err(t("Chưa đổi được tên.").into()),
        Err(err) => Err(explain(&err)),
    }
}

/// In words for the user, with what to do about it.
pub fn explain(err: &anyhow::Error) -> String {
    if err.is::<IntoOwnFolder>() {
        return t("Không thể đưa một thư mục vào chính nó.").into();
    }
    if err.is::<Blocked>() {
        return t(
            "Windows Security đang chặn app thay đổi thư mục này (Controlled folder access).",
        )
        .into();
    }
    if let Some(held) = err.downcast_ref::<HeldSkipped>() {
        let n = held.left.len();
        return tf(
            "{} mục đang được app khác mở nên vẫn ở chỗ cũ. Đóng app đó rồi thử lại.",
            &[&n],
        );
    }
    if let Some(bad) = err.downcast_ref::<Unsafe>() {
        return tf(
            "File nén này không an toàn: \"{}\" trỏ ra ngoài thư mục.",
            &[&bad.0],
        );
    }
    if err.is::<zip::result::ZipError>() {
        return t("File nén bị hỏng hoặc có mật khẩu, Z File chưa mở được.").into();
    }
    let code = err
        .downcast_ref::<std::io::Error>()
        .and_then(std::io::Error::raw_os_error)
        .or_else(|| {
            let code = err.downcast_ref::<windows::core::Error>()?.code().0 as u32;
            (code >> 16 == 0x8007).then_some((code & 0xffff) as i32)
        });
    if err.is::<InUse>() || matches!(code, Some(32 | 33)) {
        return t("App khác đang mở file này. Đóng app đó rồi thử lại.").into();
    }
    match code {
        Some(2 | 3) => t("Không còn file hoặc thư mục đó nữa.").into(),
        Some(5 | 19) => t("Windows không cho phép thay đổi ở đây.").into(),
        Some(80 | 183) => t("Ở đó đã có file trùng tên.").into(),
        Some(112 | 39) => t("Ổ đĩa không còn đủ chỗ trống.").into(),
        Some(206) => t("Tên hoặc đường dẫn quá dài.").into(),
        Some(1223) => t("Đã huỷ.").into(),
        _ => tf("Chưa làm được: {}", &[&err]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn tracker() -> Arc<Tracker> {
        Arc::new(Tracker::new(Box::new(|_, _, _| {}), Arc::default()))
    }
    fn conflict(src_dir: bool) -> Conflict {
        Conflict {
            src: "a".into(),
            dst: "b".into(),
            src_dir,
            dst_dir: false,
            src_size: 0,
            dst_size: 0,
            src_time: None,
            dst_time: None,
        }
    }

    #[test]
    fn one_answer_counts_for_all_names() {
        let list = [conflict(false), conflict(true)];
        let both = vec![Resolve::Replace, Resolve::KeepBoth];
        assert_eq!(decide(&list, Answer::Replace), Some(both));
        assert_eq!(decide(&list, Answer::Skip), Some(vec![Resolve::Skip; 2]));
        assert_eq!(decide(&list, Answer::Stop), None);
    }

    #[test]
    fn a_move_can_be_taken_back() {
        let dir = TempDir::new().expect("dir");
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir_all(&a).expect("a");
        std::fs::create_dir_all(&b).expect("b");
        std::fs::write(a.join("x.txt"), "x").expect("x");
        let no = AtomicBool::new(false);
        let work = Work::Move(vec![a.join("x.txt")], b.clone());
        let done = run(work, tracker(), &no).expect("move");
        assert!(done.complete && b.join("x.txt").exists() && !a.join("x.txt").exists());
        let undo = done.undo.expect("undo");
        let back = run(Work::TakeBack(undo), tracker(), &no).expect("back");
        assert_eq!(back.made, [a.join("x.txt")]);
        assert!(a.join("x.txt").exists() && !b.join("x.txt").exists());
    }

    #[test]
    fn what_replaced_something_is_not_taken_back() {
        let dir = TempDir::new().expect("dir");
        let to = dir.path().join("to");
        std::fs::create_dir(&to).expect("to");
        let file = dir.path().join("x.txt");
        std::fs::write(&file, "new").expect("x");
        let work = Work::Copy(vec![file], to);
        let done = run(work, tracker(), &AtomicBool::new(true)).expect("copy");
        assert!(done.complete && done.undo.is_none());
    }

    #[test]
    fn a_taken_name_is_not_overwritten() {
        let dir = TempDir::new().expect("dir");
        for name in ["a.txt", "b.txt"] {
            std::fs::write(dir.path().join(name), name).expect(name);
        }
        assert!(rename(&dir.path().join("a.txt"), "b.txt").is_err());
        let b = std::fs::read_to_string(dir.path().join("b.txt")).expect("b");
        assert_eq!(b, "b.txt");
    }

    #[test]
    fn errors_are_explained() {
        let io = |code| anyhow::Error::from(std::io::Error::from_raw_os_error(code));
        assert!(explain(&io(112)).contains("chỗ trống"));
        assert!(explain(&io(32)).contains("App khác"));
        let denied =
            windows::core::Error::from_hresult(windows::core::HRESULT(0x80070005_u32 as i32));
        assert!(explain(&denied.into()).contains("không cho phép"));
    }
}
