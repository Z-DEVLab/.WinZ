//! Zip files.
use anyhow::{bail, Context, Result};
use rf_win::fileops::Tracker;
use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

const CHUNK: usize = 256 * 1024;

struct Meter<'a> {
    tracker: &'a Tracker,
    done: u64,
    total: u64,
}

impl Meter<'_> {
    fn name(&self, name: &str) {
        (self.tracker.on_progress)(1000, 0, Some(name.to_string()));
    }
    fn add(&mut self, bytes: u64) -> Result<()> {
        while self.tracker.paused.load(Ordering::Relaxed) && !self.stopped() {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if self.stopped() {
            bail!(Stopped);
        }
        self.done += bytes;
        self.tracker.bytes.set(self.done, self.total.max(self.done));
        Ok(())
    }
    fn stopped(&self) -> bool {
        self.tracker.cancel.load(Ordering::Relaxed)
    }
    fn copy(&mut self, from: &mut impl Read, to: &mut impl Write) -> Result<()> {
        let mut buffer = vec![0; CHUNK];
        loop {
            let got = from.read(&mut buffer)?;
            if got == 0 {
                return Ok(());
            }
            to.write_all(&buffer[..got])?;
            self.add(got as u64)?;
        }
    }
}

/// The user has changed their mind.
#[derive(Debug)]
pub struct Stopped;

impl std::fmt::Display for Stopped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("stopped")
    }
}
impl std::error::Error for Stopped {}

struct Entry {
    path: PathBuf,
    name: String,
    is_folder: bool,
    size: u64,
}

fn collect(path: &Path, name: String, out: &mut Vec<Entry>) -> io::Result<()> {
    if crate::platform::folders::is_link(path) {
        return Ok(());
    }
    let meta = std::fs::metadata(path)?;
    out.push(Entry {
        path: path.into(),
        name: name.clone(),
        is_folder: meta.is_dir(),
        size: if meta.is_dir() { 0 } else { meta.len() },
    });
    if meta.is_dir() {
        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            let below = format!("{name}/{}", entry.file_name().to_string_lossy());
            collect(&entry.path(), below, out)?;
        }
    }
    Ok(())
}

/// `to` appears only when it is complete.
pub fn pack(paths: &[PathBuf], to: &Path, tracker: &Tracker) -> Result<()> {
    let temp = to.with_extension("zip.zfpart");
    let done = write(paths, &temp, tracker)
        .and_then(|()| Ok(rf_win::fileops::rename_no_replace(&temp, to)?));
    if done.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    done
}

fn write(paths: &[PathBuf], temp: &Path, tracker: &Tracker) -> Result<()> {
    let mut entries = Vec::new();
    for path in paths {
        let name = path.file_name().context("no name")?.to_string_lossy();
        collect(path, name.into_owned(), &mut entries)?;
    }
    let mut meter = Meter {
        tracker,
        done: 0,
        total: entries.iter().map(|e| e.size).sum(),
    };
    let mut zip = ZipWriter::new(BufWriter::new(File::create_new(temp)?));
    for entry in &entries {
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .large_file(entry.size >= u64::from(u32::MAX));
        if entry.is_folder {
            zip.add_directory(entry.name.as_str(), options)?;
            continue;
        }
        meter.name(&entry.name);
        zip.start_file(entry.name.as_str(), options)?;
        meter.copy(&mut File::open(&entry.path)?, &mut zip)?;
    }
    zip.finish()?.flush()?;
    Ok(())
}

/// Into the new folder `to`. Names that point outside of it are refused.
pub fn unpack(from: &Path, to: &Path, tracker: &Tracker) -> Result<()> {
    let mut zip = ZipArchive::new(io::BufReader::new(File::open(from)?))?;
    let mut total = 0;
    for i in 0..zip.len() {
        total += zip.by_index_raw(i)?.size();
    }
    let mut meter = Meter {
        tracker,
        done: 0,
        total,
    };
    std::fs::create_dir(to)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let Some(inside) = entry.enclosed_name() else {
            bail!(Unsafe(entry.name().to_string()));
        };
        let path = to.join(inside);
        if entry.is_dir() {
            std::fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        meter.name(entry.name());
        let mut out = File::create_new(&path)?;
        meter.copy(&mut entry, &mut out)?;
    }
    Ok(())
}

/// A name in the zip file leads out of the folder it is unpacked to.
#[derive(Debug)]
pub struct Unsafe(pub String);

impl std::fmt::Display for Unsafe {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "unsafe name: {}", self.0)
    }
}
impl std::error::Error for Unsafe {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;
    use tempfile::TempDir;

    fn tracker(stop: bool) -> Tracker {
        Tracker::new(Box::new(|_, _, _| {}), Arc::new(AtomicBool::new(stop)))
    }

    #[test]
    fn packed_folders_come_out_the_same() {
        let dir = TempDir::new().expect("dir");
        let source = dir.path().join("Dự án");
        std::fs::create_dir_all(source.join("trống")).expect("folders");
        std::fs::write(source.join("ghi chú.txt"), "xin chào".repeat(9000)).expect("file");
        let zip = dir.path().join("a.zip");
        let meter = tracker(false);
        pack(&[source], &zip, &meter).expect("pack");
        let (done, total) = meter.bytes.get();
        assert!(done == total && total > 0);
        let to = dir.path().join("ra");
        unpack(&zip, &to, &tracker(false)).expect("unpack");
        let text = std::fs::read_to_string(to.join("Dự án").join("ghi chú.txt")).expect("text");
        assert_eq!(text, "xin chào".repeat(9000));
        assert!(to.join("Dự án").join("trống").is_dir());
    }

    #[test]
    fn a_stopped_zip_leaves_nothing_behind() {
        let dir = TempDir::new().expect("dir");
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "abc").expect("file");
        let err = pack(&[file], &dir.path().join("a.zip"), &tracker(true)).expect_err("stopped");
        assert!(err.is::<Stopped>());
        assert_eq!(std::fs::read_dir(dir.path()).expect("list").count(), 1);
    }

    #[test]
    fn names_that_lead_outside_are_refused() {
        let dir = TempDir::new().expect("dir");
        let zip = dir.path().join("bad.zip");
        let mut out = ZipWriter::new(File::create(&zip).expect("zip"));
        out.start_file("../outside.txt", SimpleFileOptions::default())
            .expect("entry");
        out.write_all(b"x").expect("write");
        out.finish().expect("finish");
        let err = unpack(&zip, &dir.path().join("in"), &tracker(false)).expect_err("refused");
        assert!(err.is::<Unsafe>());
        assert!(!dir.path().join("outside.txt").exists());
    }
}
