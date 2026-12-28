/// Lower case and without marks, so "cai dat" finds "Cài đặt".
pub fn fold(text: &str) -> String {
    const GROUPS: [(&str, char); 7] = [
        ("àáảãạăằắẳẵặâầấẩẫậ", 'a'),
        ("èéẻẽẹêềếểễệ", 'e'),
        ("ìíỉĩị", 'i'),
        ("òóỏõọôồốổỗộơờớởỡợ", 'o'),
        ("ùúủũụưừứửữự", 'u'),
        ("ỳýỷỹỵ", 'y'),
        ("đ", 'd'),
    ];
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| {
            GROUPS
                .iter()
                .find(|(marked, _)| marked.contains(c))
                .map_or(c, |&(_, plain)| plain)
        })
        .collect()
}

/// How well a name answers a query; lower is better, `None` is not at all.
pub fn rank(name: &str, query: &str) -> Option<u8> {
    let (name, query) = (fold(name), fold(query.trim()));
    if query.is_empty() || name.starts_with(&query) {
        return Some(0);
    }
    if name
        .split([' ', '-', '.', '_'])
        .any(|word| word.starts_with(&query))
    {
        return Some(1);
    }
    name.contains(&query).then_some(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_ignores_vietnamese_marks() {
        assert_eq!(fold("Cài ĐẶT Ứng dụng"), "cai dat ung dung");
        assert_eq!(fold("Ca\u{300}i"), "cai", "marks typed on their own");
        assert_eq!(rank("Cài đặt", "cai"), Some(0));
        assert_eq!(rank("Visual Studio Code", "code"), Some(1));
        assert_eq!(rank("Notepad", "pad"), Some(2));
        assert_eq!(rank("Notepad", "xyz"), None);
        assert_eq!(rank("Notepad", " "), Some(0));
    }
}
