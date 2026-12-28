use crate::core::module::ModuleLocation;
use crate::services::update::{sha256_of, StagedUpdate};
use std::fs;
use std::path::{Path, PathBuf};
use winz_shared::{tf, WinZError, WinZResult};

pub struct CopiedFile {
    relative: PathBuf,
    sha256: String,
}

pub struct CopiedModule {
    pub staged: StagedUpdate,
    pub files: Vec<CopiedFile>,
    source: PathBuf,
}

pub fn copy(old: &ModuleLocation, new: &ModuleLocation) -> WinZResult<CopiedModule> {
    let files = inventory(&old.dir)?;
    let staged = StagedUpdate::create(new, "")?;
    for file in &files {
        let target = staged.package_root.join(&file.relative);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(old.dir.join(&file.relative), target)?;
    }
    Ok(CopiedModule {
        staged,
        files,
        source: old.dir.clone(),
    })
}

pub fn verify(copied: &CopiedModule) -> WinZResult<()> {
    for file in &copied.files {
        for dir in [&copied.staged.package_root, &copied.source] {
            if sha256_of(&dir.join(&file.relative))? != file.sha256 {
                return Err(WinZError::Integrity(tf(
                    "{} chép chưa đúng, bản cũ vẫn còn nguyên",
                    &[&file.relative.display()],
                )));
            }
        }
    }
    Ok(())
}

pub fn inventory(dir: &Path) -> WinZResult<Vec<CopiedFile>> {
    let mut files = Vec::new();
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(dir.join(&folder))? {
            let entry = entry?;
            let relative = folder.join(entry.file_name());
            let kind = entry.file_type()?;
            if kind.is_symlink() {
                return Err(WinZError::InvalidArgument(tf(
                    "{} là liên kết sang nơi khác nên Hub không tự chuyển",
                    &[&entry.path().display()],
                )));
            }
            if kind.is_dir() {
                folders.push(relative);
            } else {
                files.push(CopiedFile {
                    sha256: sha256_of(&entry.path())?,
                    relative,
                });
            }
        }
    }
    Ok(files)
}

pub fn remove(dir: &Path, files: &[CopiedFile]) -> WinZResult<()> {
    for file in files {
        fs::remove_file(dir.join(&file.relative))?;
    }
    remove_empty_folders(dir)?;
    if let Some(parent) = dir.parent() {
        let _ = fs::remove_dir(parent);
    }
    Ok(())
}

fn remove_empty_folders(dir: &Path) -> WinZResult<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            remove_empty_folders(&entry.path())?;
        }
    }
    fs::remove_dir(dir)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::module::ModuleId;
    use crate::services::update::{activate, previous_version};
    use tempfile::TempDir;

    fn old_copy(root: &TempDir) -> ModuleLocation {
        let old = ModuleLocation::in_old_place(ModuleId::ZFile, &root.path().join("modules"));
        fs::create_dir_all(old.dir.join("data").join("empty")).expect("dirs");
        fs::write(&old.exe, "old exe").expect("exe");
        fs::write(old.dir.join("data").join("a.txt"), "a").expect("data");
        old
    }

    fn new_place(root: &TempDir) -> ModuleLocation {
        ModuleLocation::resolve(ModuleId::ZFile, &root.path().join("Hub").join(".app"))
    }

    #[test]
    fn moves_every_file_and_then_removes_the_old_copy() {
        let root = TempDir::new().expect("root");
        let (old, new) = (old_copy(&root), new_place(&root));
        let copied = copy(&old, &new).expect("copy");
        assert!(!new.dir.exists(), "nothing is in place before the check");
        verify(&copied).expect("verify");
        activate(&copied.staged, &new).expect("place");
        remove(&old.dir, &copied.files).expect("remove");

        assert_eq!(fs::read_to_string(&new.exe).expect("exe"), "old exe");
        assert!(new.dir.join("data").join("a.txt").is_file());
        assert!(!old.dir.exists());
    }

    #[test]
    fn a_damaged_copy_is_noticed_before_anything_is_removed() {
        let root = TempDir::new().expect("root");
        let (old, new) = (old_copy(&root), new_place(&root));
        let copied = copy(&old, &new).expect("copy");
        fs::write(copied.staged.package_root.join("data").join("a.txt"), "b").expect("damage");
        assert!(matches!(verify(&copied), Err(WinZError::Integrity(_))));
        drop(copied);
        assert!(old.is_installed());
        assert!(!new.dir.exists());
    }

    #[test]
    fn files_that_were_not_copied_are_left_alone() {
        let root = TempDir::new().expect("root");
        let (old, new) = (old_copy(&root), new_place(&root));
        let copied = copy(&old, &new).expect("copy");
        fs::write(old.dir.join("late.txt"), "late").expect("late file");
        assert!(remove(&old.dir, &copied.files).is_err());
        assert!(old.dir.join("late.txt").is_file());
        assert!(!old.is_installed());
    }

    #[test]
    fn the_copy_it_replaces_can_be_brought_back() {
        let root = TempDir::new().expect("root");
        let (old, new) = (old_copy(&root), new_place(&root));
        fs::create_dir_all(&new.dir).expect("dir");
        fs::write(&new.exe, "newer exe").expect("exe");
        let copied = copy(&old, &new).expect("copy");
        activate(&copied.staged, &new).expect("place");
        assert_eq!(fs::read_to_string(&new.exe).expect("exe"), "old exe");
        assert!(previous_version(ModuleId::ZFile, &new, |_| None).is_some());
    }
}
