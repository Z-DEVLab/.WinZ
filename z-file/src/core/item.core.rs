//! One file or folder of a list, and the order of the list.
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use winz_glass::text::fold;
use winz_shared::{t, tf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Folder,
    Image,
    Video,
    Audio,
    Document,
    Text,
    Code,
    Archive,
    Program,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub name: String,
    /// Where it lies; for something in the Recycle Bin, where it was.
    pub folder: Arc<Path>,
    /// Set when the file is not `folder` + `name`: things in the Recycle Bin.
    pub real: Option<Arc<Path>>,
    pub is_folder: bool,
    pub size: u64,
    /// 100 ns since 1601.
    pub modified: u64,
    pub hidden: bool,
}

impl Item {
    pub fn path(&self) -> PathBuf {
        match &self.real {
            Some(real) => real.to_path_buf(),
            None => self.folder.join(&self.name),
        }
    }
    pub fn extension(&self) -> &str {
        if self.is_folder {
            return "";
        }
        extension(&self.name)
    }
    pub fn kind(&self) -> Kind {
        if self.is_folder {
            Kind::Folder
        } else {
            kind_of(self.extension())
        }
    }
    pub fn shown(&self, with_extension: bool) -> &str {
        let end = self.extension();
        // A shortcut's ending says nothing to a user; Windows never shows it either.
        if end.is_empty() || (with_extension && !end.eq_ignore_ascii_case("lnk")) {
            return &self.name;
        }
        &self.name[..self.name.len() - end.len() - 1]
    }
    pub fn type_name(&self) -> String {
        if self.is_folder {
            return t("Thư mục").into();
        }
        type_name(self.extension())
    }
}

/// Without the dot; a name that only starts with a dot has none.
pub fn extension(name: &str) -> &str {
    match name.rfind('.') {
        Some(at) if at > 0 => &name[at + 1..],
        _ => "",
    }
}

pub fn kind_of(extension: &str) -> Kind {
    let end = extension.to_ascii_lowercase();
    match end.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "tif" | "tiff" | "heic"
        | "avif" | "svg" | "psd" | "raw" | "cr2" | "nef" | "arw" | "dng" | "jxl" => Kind::Image,
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "m4v" | "flv" | "ts" | "mpg" | "mpeg" => {
            Kind::Video
        }
        "mp3" | "flac" | "wav" | "ogg" | "m4a" | "aac" | "opus" | "wma" | "mid" => Kind::Audio,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp"
        | "rtf" | "epub" | "csv" => Kind::Document,
        "txt" | "md" | "log" | "ini" | "cfg" | "conf" | "srt" | "nfo" => Kind::Text,
        "rs" | "js" | "mjs" | "tsx" | "jsx" | "vue" | "py" | "c" | "h" | "cpp" | "hpp" | "cs"
        | "java" | "go" | "rb" | "php" | "lua" | "luau" | "html" | "css" | "scss" | "json"
        | "toml" | "yaml" | "yml" | "xml" | "sql" | "sh" | "ps1" | "bat" | "cmd" => Kind::Code,
        "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" | "zst" | "cab" | "iso" => Kind::Archive,
        "exe" | "msi" | "lnk" | "url" | "appx" | "msix" | "com" | "scr" => Kind::Program,
        _ => Kind::Other,
    }
}

fn type_name(end: &str) -> String {
    let upper = end.to_uppercase();
    match end.to_ascii_lowercase().as_str() {
        "" => return "File".into(),
        "doc" | "docx" => return t("Tài liệu Word").into(),
        "xls" | "xlsx" => return t("Bảng tính Excel").into(),
        "ppt" | "pptx" => return t("Trình chiếu").into(),
        "pdf" => return t("Tài liệu PDF").into(),
        "txt" | "md" | "log" => return t("Văn bản").into(),
        "exe" => return t("Ứng dụng").into(),
        "msi" => return t("Bộ cài đặt").into(),
        "lnk" => return t("Lối tắt").into(),
        _ => {}
    }
    match kind_of(end) {
        Kind::Image => tf("Ảnh {}", &[&upper]),
        Kind::Video => format!("Video {upper}"),
        Kind::Audio => tf("Âm thanh {}", &[&upper]),
        Kind::Archive => tf("File nén {}", &[&upper]),
        Kind::Code => tf("Mã nguồn {}", &[&upper]),
        _ => format!("File {upper}"),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SortKey {
    #[default]
    Name,
    Modified,
    Type,
    Size,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Sort {
    pub key: SortKey,
    pub down: bool,
}

impl Sort {
    /// A click on a column: the same one turns around, dates and sizes start with the largest.
    pub fn clicked(self, key: SortKey) -> Self {
        let down = if self.key == key {
            !self.down
        } else {
            matches!(key, SortKey::Modified | SortKey::Size)
        };
        Self { key, down }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    /// By length first, so numbers of any size compare without being read.
    Number(usize, String),
    Letter(char),
}

/// "2" comes before "10", and marks and case only decide between names that are otherwise equal.
fn name_key(name: &str) -> (Vec<Part>, String) {
    let mut parts = Vec::new();
    let mut digits = String::new();
    let flush = |digits: &mut String, parts: &mut Vec<Part>| {
        if !digits.is_empty() {
            let plain = digits.trim_start_matches('0').to_string();
            parts.push(Part::Number(plain.len(), plain));
            digits.clear();
        }
    };
    for c in fold(name).chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else {
            flush(&mut digits, &mut parts);
            parts.push(Part::Letter(c));
        }
    }
    flush(&mut digits, &mut parts);
    (parts, name.to_string())
}

/// Folders always come first.
pub fn arrange(items: &mut Vec<Item>, sort: Sort) {
    let mut keyed: Vec<_> = std::mem::take(items)
        .into_iter()
        .map(|item| (name_key(&item.name), item))
        .collect();
    keyed.sort_by(|(a_name, a), (b_name, b)| {
        let first = match sort.key {
            SortKey::Name => Ordering::Equal,
            SortKey::Modified => a.modified.cmp(&b.modified),
            SortKey::Type => a.type_name().cmp(&b.type_name()),
            SortKey::Size => a.size.cmp(&b.size),
        };
        let own = if sort.key == SortKey::Name {
            a_name.cmp(b_name)
        } else {
            first
        };
        let own = if sort.down { own.reverse() } else { own };
        b.is_folder
            .cmp(&a.is_folder)
            .then(own)
            .then_with(|| a_name.cmp(b_name))
    });
    items.extend(keyed.into_iter().map(|(_, item)| item));
}

/// Every word of the query is somewhere in the name.
pub struct Query(Vec<String>);

impl Query {
    pub fn new(text: &str) -> Self {
        Self(fold(text).split_whitespace().map(String::from).collect())
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn finds(&self, name: &str) -> bool {
        let name = fold(name);
        self.0.iter().all(|word| name.contains(word))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, is_folder: bool, size: u64, modified: u64) -> Item {
        Item {
            name: name.into(),
            folder: Path::new(r"C:\Test").into(),
            real: None,
            is_folder,
            size,
            modified,
            hidden: false,
        }
    }
    fn names(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.name.as_str()).collect()
    }

    #[test]
    fn numbers_in_names_count_like_numbers() {
        let mut list: Vec<_> = [
            "ảnh 10.png",
            "Ảnh 9.png",
            "anh 100.png",
            "ảnh 09b.png",
            "b",
            "Bz",
            "ba",
        ]
        .iter()
        .map(|n| item(n, false, 0, 0))
        .collect();
        list.push(item("zoo", true, 0, 0));
        arrange(&mut list, Sort::default());
        assert_eq!(
            names(&list),
            [
                "zoo",
                "Ảnh 9.png",
                "ảnh 09b.png",
                "ảnh 10.png",
                "anh 100.png",
                "b",
                "ba",
                "Bz"
            ]
        );
    }

    #[test]
    fn folders_stay_first_in_every_order() {
        let mut list = vec![
            item("a.txt", false, 5, 9),
            item("b.txt", false, 50, 3),
            item("dir", true, 0, 1),
        ];
        let by_size = Sort::default().clicked(SortKey::Size);
        assert!(by_size.down, "largest first");
        arrange(&mut list, by_size);
        assert_eq!(names(&list), ["dir", "b.txt", "a.txt"]);
        arrange(&mut list, by_size.clicked(SortKey::Size));
        assert_eq!(names(&list), ["dir", "a.txt", "b.txt"]);
        arrange(&mut list, Sort::default().clicked(SortKey::Name));
        assert_eq!(names(&list), ["dir", "b.txt", "a.txt"]);
    }

    #[test]
    fn endings_can_be_left_out() {
        let file = item("Ghi chú.v2.md", false, 1, 1);
        assert_eq!(file.shown(true), "Ghi chú.v2.md");
        assert_eq!(file.shown(false), "Ghi chú.v2");
        assert_eq!(item(".gitignore", false, 1, 1).shown(false), ".gitignore");
        assert_eq!(item("Game.lnk", false, 1, 1).shown(true), "Game");
        assert_eq!(item("v1.2", true, 0, 0).shown(false), "v1.2");
    }

    #[test]
    fn types_have_plain_names() {
        assert_eq!(item("a.PNG", false, 1, 1).type_name(), "Ảnh PNG");
        assert_eq!(item("a.docx", false, 1, 1).type_name(), "Tài liệu Word");
        assert_eq!(item("a", false, 1, 1).type_name(), "File");
        assert_eq!(item("a.zip", true, 1, 1).kind(), Kind::Folder);
    }

    #[test]
    fn search_takes_words_in_any_order_without_marks() {
        let q = Query::new(" hoach  ke ");
        assert!(q.finds("Kế hoạch WinZ.docx"));
        assert!(!q.finds("Kế toán.docx"));
        assert!(Query::new("  ").is_empty());
    }
}
