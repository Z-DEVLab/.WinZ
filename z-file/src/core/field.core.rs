//! A line of text that is being typed.
use winz_shared::t;
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Field {
    text: Vec<char>,
    caret: usize,
    /// The other end of what is marked.
    anchor: usize,
}

impl Field {
    pub fn new(text: &str) -> Self {
        let text: Vec<char> = text.chars().collect();
        let caret = text.len();
        Self {
            text,
            caret,
            anchor: caret,
        }
    }
    /// A file name with everything but its ending marked.
    pub fn for_name(name: &str, is_folder: bool) -> Self {
        let mut out = Self::new(name);
        let end = super::item::extension(name).chars().count();
        out.anchor = 0;
        if !is_folder && end > 0 {
            out.caret = out.text.len() - end - 1;
        }
        out
    }
    pub fn text(&self) -> String {
        self.text.iter().collect()
    }
    pub fn before_caret(&self) -> String {
        self.text[..self.caret].iter().collect()
    }
    fn span(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }
    /// The text before what is marked, and what is marked.
    pub fn marked(&self) -> Option<(String, String)> {
        let (a, b) = self.span();
        (a < b).then(|| {
            (
                self.text[..a].iter().collect(),
                self.text[a..b].iter().collect(),
            )
        })
    }
    fn cut_marked(&mut self) -> bool {
        let (a, b) = self.span();
        self.text.drain(a..b);
        self.caret = a;
        self.anchor = a;
        a < b
    }
    pub fn insert(&mut self, text: &str) {
        self.cut_marked();
        for c in text.chars().filter(|c| !c.is_control()) {
            self.text.insert(self.caret, c);
            self.caret += 1;
        }
        self.anchor = self.caret;
    }
    pub fn backspace(&mut self, word: bool) {
        if !self.cut_marked() {
            self.go(if word { Go::WordLeft } else { Go::Left }, true);
            self.cut_marked();
        }
    }
    pub fn delete(&mut self) {
        if !self.cut_marked() {
            self.go(Go::Right, true);
            self.cut_marked();
        }
    }
    pub fn go(&mut self, to: Go, mark: bool) {
        let (a, b) = self.span();
        let marked = a < b && !mark;
        self.caret = match to {
            Go::Left if marked => a,
            Go::Right if marked => b,
            Go::Left => self.caret.saturating_sub(1),
            Go::Right => (self.caret + 1).min(self.text.len()),
            Go::WordLeft => self.word(false),
            Go::WordRight => self.word(true),
            Go::Start => 0,
            Go::End => self.text.len(),
            Go::To(at) => at.min(self.text.len()),
        };
        if !mark {
            self.anchor = self.caret;
        }
    }
    fn word(&self, right: bool) -> usize {
        let solid = |i: usize| self.text[i].is_alphanumeric();
        let mut at = self.caret;
        if right {
            while at < self.text.len() && solid(at) {
                at += 1;
            }
            while at < self.text.len() && !solid(at) {
                at += 1;
            }
        } else {
            while at > 0 && !solid(at - 1) {
                at -= 1;
            }
            while at > 0 && solid(at - 1) {
                at -= 1;
            }
        }
        at
    }
    pub fn mark_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Go {
    Left,
    Right,
    WordLeft,
    WordRight,
    Start,
    End,
    To(usize),
}

/// Why a name cannot be used; `None` when it can.
pub fn name_trouble(name: &str) -> Option<&'static str> {
    let name = name.trim();
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let numbered = |start: &str| {
        stem.strip_prefix(start)
            .is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit() && n != "0")
    };
    if name.is_empty() {
        Some(t("Tên không được để trống."))
    } else if name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
        Some(t("Tên không được có các ký tự \\ / : * ? \" < > |"))
    } else if name.ends_with('.') {
        Some(t("Tên không được kết thúc bằng dấu chấm."))
    } else if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || numbered("COM")
        || numbered("LPT")
    {
        Some(t("Windows giữ riêng tên này, thử tên khác nhé."))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renaming_marks_the_name_without_its_ending() {
        let mut f = Field::for_name("Báo cáo.docx", false);
        assert_eq!(f.marked(), Some((String::new(), "Báo cáo".into())));
        f.insert("Kế hoạch");
        assert_eq!(f.text(), "Kế hoạch.docx");
        assert_eq!(
            Field::for_name("v1.2", true)
                .marked()
                .map(|m| m.1)
                .as_deref(),
            Some("v1.2")
        );
    }

    #[test]
    fn typing_deleting_and_moving() {
        let mut f = Field::new("một hai");
        f.backspace(true);
        assert_eq!(f.text(), "một ");
        f.insert("ba\n");
        f.go(Go::WordLeft, false);
        f.insert("X");
        assert_eq!(f.text(), "một Xba");
        assert_eq!(f.before_caret(), "một X");
        f.go(Go::Start, false);
        f.delete();
        assert_eq!(f.text(), "ột Xba");
        f.mark_all();
        f.insert("");
        assert_eq!(f.text(), "");
        f.backspace(false);
        assert_eq!(f.text(), "");
    }

    #[test]
    fn an_arrow_leaves_the_marked_text_on_its_side() {
        let mut f = Field::new("abcd");
        f.go(Go::To(1), false);
        f.go(Go::To(3), true);
        f.go(Go::Left, false);
        assert_eq!(f.before_caret(), "a");
    }

    #[test]
    fn names_windows_refuses_are_explained() {
        for bad in ["", "  ", "a/b", "a?", "nul", "com1.txt", "x."] {
            assert!(name_trouble(bad).is_some(), "{bad}");
        }
        for good in ["a", ".git", "com", "com10", "console", "Tệp số 1.txt"] {
            assert!(name_trouble(good).is_none(), "{good}");
        }
    }
}
