//! Where a tab can be.
use std::path::{Component, Path, PathBuf};
use winz_shared::t;
use winz_shared::tf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    Home,
    Folder(PathBuf),
    Bin,
}

pub fn home() -> &'static str {
    t("Trang đầu")
}

pub fn bin() -> &'static str {
    t("Thùng rác")
}

impl Place {
    pub fn folder(&self) -> Option<&Path> {
        match self {
            Place::Folder(path) => Some(path),
            _ => None,
        }
    }
    pub fn title(&self) -> String {
        match self {
            Place::Home => home().into(),
            Place::Bin => bin().into(),
            Place::Folder(path) => name_of(path),
        }
    }
    /// How it is written in the settings and in the address bar.
    pub fn text(&self) -> String {
        match self {
            Place::Home => "home:".into(),
            Place::Bin => "bin:".into(),
            Place::Folder(path) => path.to_string_lossy().into_owned(),
        }
    }
    /// What somebody typed or pasted. The folder does not have to exist.
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim().trim_matches('"').trim();
        match text.to_lowercase().as_str() {
            "" => return None,
            "home:" => return Some(Place::Home),
            "bin:" => return Some(Place::Bin),
            _ => {}
        }
        let mut text = text.replace('/', "\\");
        if text.len() == 2 && text.ends_with(':') {
            text.push('\\');
        }
        let path = PathBuf::from(&text);
        if !path.is_absolute() || text.contains(char::is_control) {
            return None;
        }
        let shared = text.starts_with("\\\\");
        let mut clean = PathBuf::new();
        for part in path.components() {
            match part {
                Component::ParentDir => {
                    clean.pop();
                }
                Component::CurDir => {}
                other => clean.push(other),
            }
        }
        // A bare server has no folder to list.
        if shared && clean.components().count() < 1 {
            return None;
        }
        Some(Place::Folder(clean))
    }
    pub fn up(&self) -> Option<Self> {
        match self {
            Place::Home => None,
            Place::Bin => Some(Place::Home),
            Place::Folder(path) => Some(
                path.parent()
                    .map_or(Place::Home, |up| Place::Folder(up.to_path_buf())),
            ),
        }
    }
    /// From the computer down to here.
    pub fn crumbs(&self) -> Vec<(String, Place)> {
        let path = match self {
            Place::Home => return vec![(home().into(), Place::Home)],
            Place::Bin => return vec![(bin().into(), Place::Bin)],
            Place::Folder(path) => path,
        };
        let mut out: Vec<_> = path
            .ancestors()
            .map(|at| (name_of(at), Place::Folder(at.to_path_buf())))
            .collect();
        out.push((t("Máy này").into(), Place::Home));
        out.reverse();
        out
    }
}

pub fn name_of(path: &Path) -> String {
    if let Some(name) = path.file_name() {
        return name.to_string_lossy().into_owned();
    }
    let whole = path.to_string_lossy();
    match whole.as_bytes() {
        [letter, b':', ..] => tf("Ổ {}", &[&((*letter as char).to_ascii_uppercase())]),
        _ => whole.trim_matches('\\').to_string(),
    }
}

pub fn drive_letter(path: &Path) -> Option<char> {
    match path.to_string_lossy().as_bytes() {
        [letter, b':', ..] if letter.is_ascii_alphabetic() => {
            Some((*letter as char).to_ascii_uppercase())
        }
        _ => None,
    }
}

/// Compared the way Windows does it.
pub fn same(a: &Path, b: &Path) -> bool {
    let plain = |p: &Path| p.to_string_lossy().trim_end_matches('\\').to_lowercase();
    plain(a) == plain(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crumbs_lead_from_the_computer_to_the_folder() {
        let here = Place::Folder(r"D:\Dự án\WinZ".into());
        let names: Vec<_> = here.crumbs().into_iter().map(|c| c.0).collect();
        assert_eq!(names, ["Máy này", "Ổ D", "Dự án", "WinZ"]);
        assert_eq!(here.crumbs()[2].1, Place::Folder(r"D:\Dự án".into()));
        assert_eq!(here.up(), Some(Place::Folder(r"D:\Dự án".into())));
        assert_eq!(Place::Folder(r"D:\".into()).up(), Some(Place::Home));
        assert_eq!(Place::Home.up(), None);
    }

    #[test]
    fn typed_addresses_are_cleaned() {
        let folder = |p: &str| Some(Place::Folder(p.into()));
        assert_eq!(Place::read(" \"C:/Test/sub/..\" "), folder(r"C:\Test"));
        assert_eq!(Place::read("d:"), folder(r"d:\"));
        assert_eq!(
            Place::read(r"\\nas\media\film"),
            folder(r"\\nas\media\film")
        );
        assert_eq!(Place::read("notes"), None);
        assert_eq!(Place::read("C:\\Test\nsub"), None);
        assert_eq!(Place::read(""), None);
        for place in [Place::Home, Place::Bin] {
            assert_eq!(Place::read(&place.text()), Some(place));
        }
    }

    #[test]
    fn shares_have_names_too() {
        let share = Place::Folder(r"\\nas\media\film".into());
        let names: Vec<_> = share.crumbs().into_iter().map(|c| c.0).collect();
        assert_eq!(names, ["Máy này", r"nas\media", "film"]);
        assert_eq!(drive_letter(Path::new(r"c:\x")), Some('C'));
        assert_eq!(drive_letter(Path::new(r"\\nas\media")), None);
        assert!(same(Path::new(r"C:\Test\"), Path::new(r"c:\test")));
    }
}
