//! How large an item is, read by a few threads.

use std::path::{Path, PathBuf};

/// Whether the attributes say the content lives only in the cloud (OneDrive and the like). Moving such an item out of
/// its sync folder makes Windows fetch the whole content first (issue 2833).
fn online_only(attrs: u32) -> bool {
    // FILE_ATTRIBUTE_OFFLINE and FILE_ATTRIBUTE_RECALL_ON_OPEN and FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
    attrs & (0x1000 | 0x40000 | 0x400000) != 0
}

fn attrs_of(m: &std::fs::Metadata) -> u32 {
    use std::os::windows::fs::MetadataExt;
    m.file_attributes()
}

/// Bytes in a file or a folder and everything under it (links and junctions are not followed: their targets are not moved).
/// The second answer says whether the item or anything under it lives only in the cloud. Such a folder is not entered.
fn size_of(p: &Path) -> (u64, bool) {
    let Ok(m) = std::fs::symlink_metadata(p) else { return (0, false) };
    let cloud = online_only(attrs_of(&m));
    if !m.is_dir() || cloud {
        return (m.len(), cloud);
    }
    let mut total = 0;
    let mut cloud = false;
    let mut stack = vec![p.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            // (on Windows the entry's metadata comes from the directory listing itself: no extra call per file)
            let Ok(m) = e.metadata() else { continue };
            let entry_cloud = online_only(attrs_of(&m));
            cloud |= entry_cloud;
            if m.is_dir() && !m.file_type().is_symlink() && !entry_cloud {
                stack.push(e.path());
            } else {
                total += m.len();
            }
        }
    }
    (total, cloud)
}

/// [`size_of`] with a folder's subfolders shared among a few threads (20 subfolders of 1,000 files: 4.5 ms on one thread, 2.1 ms
/// on eight).
pub fn size_of_parallel(p: &Path) -> (u64, bool) {
    let Ok(m) = std::fs::symlink_metadata(p) else { return (0, false) };
    let cloud = online_only(attrs_of(&m));
    if !m.is_dir() || cloud {
        return (m.len(), cloud);
    }
    let Ok(rd) = std::fs::read_dir(p) else { return (0, false) };
    let mut total = 0;
    let mut cloud = false;
    let mut dirs = Vec::new();
    for e in rd.flatten() {
        let Ok(m) = e.metadata() else { continue };
        let entry_cloud = online_only(attrs_of(&m));
        cloud |= entry_cloud;
        if m.is_dir() && !m.file_type().is_symlink() && !entry_cloud {
            dirs.push(e.path());
        } else {
            total += m.len();
        }
    }
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8).min(dirs.len());
    if threads <= 1 {
        let (bytes, inner_cloud) = dirs.iter().map(|d| size_of(d)).fold((0, false), |(b, c), (db, dc)| (b + db, c || dc));
        return (total + bytes, cloud || inner_cloud);
    }
    let groups: Vec<&[PathBuf]> = dirs.chunks(dirs.len().div_ceil(threads)).collect();
    let (bytes, inner_cloud) = std::thread::scope(|s| {
        let handles: Vec<_> = groups
            .into_iter()
            .map(|g| s.spawn(move || g.iter().map(|d| size_of(d)).fold((0, false), |(b, c), (db, dc)| (b + db, c || dc))))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap_or((0, false))).fold((0, false), |(b, c), (db, dc)| (b + db, c || dc))
    });
    (total + bytes, cloud || inner_cloud)
}
