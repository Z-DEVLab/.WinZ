//! Sizes, dates and times the way people here write them.
use winz_shared::{decimal, language, tf, Language};
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Moment {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
}

pub fn size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    for unit in ["KB", "MB", "GB", "TB"] {
        if value < 999.5 || unit == "TB" {
            let digits = usize::from(value < 9.95);
            return format!("{} {unit}", decimal(value, digits));
        }
        value /= 1024.0;
    }
    String::new()
}

/// "1.204"
pub fn count(n: usize) -> String {
    let digits = n.to_string();
    let mark = match language() {
        Language::Vi => '.',
        Language::En => ',',
    };
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(mark);
        }
        out.push(c);
    }
    out
}

pub fn when(at: Moment, today: Moment) -> String {
    let clock = format!("{:02}:{:02}", at.hour, at.minute);
    if (at.year, at.month, at.day) == (today.year, today.month, today.day) {
        tf("Hôm nay {}", &[&clock])
    } else if at.year == today.year {
        format!("{:02}/{:02} {clock}", at.day, at.month)
    } else {
        format!("{:02}/{:02}/{}", at.day, at.month, at.year)
    }
}

pub fn left(seconds: u64) -> String {
    match seconds {
        0..=59 => tf("còn {} giây", &[&seconds.max(1)]),
        60..=3599 => tf("còn {} phút", &[&seconds.div_ceil(60)]),
        _ => tf(
            "còn {} giờ {} phút",
            &[&(seconds / 3600), &(seconds % 3600 / 60)],
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_short() {
        assert_eq!(size(0), "0 B");
        assert_eq!(size(900), "900 B");
        assert_eq!(size(4096), "4,0 KB");
        assert_eq!(size(86 << 10), "86 KB");
        assert_eq!(size(4_900_000), "4,7 MB");
        assert_eq!(size(212 << 20), "212 MB");
        assert_eq!(size(1023 << 20), "1,0 GB");
        assert_eq!(size(412 << 30), "412 GB");
        assert_eq!(size(3 << 50), "3072 TB");
    }

    #[test]
    fn counts_have_dots() {
        assert_eq!(count(0), "0");
        assert_eq!(count(999), "999");
        assert_eq!(count(1204), "1.204");
        assert_eq!(count(1_234_567), "1.234.567");
    }

    #[test]
    fn dates_say_today() {
        let today = Moment {
            year: 2026,
            month: 12,
            day: 28,
            hour: 21,
            minute: 0,
        };
        let at = |year, month, day| Moment {
            year,
            month,
            day,
            hour: 9,
            minute: 5,
        };
        assert_eq!(when(at(2026, 12, 28), today), "Hôm nay 09:05");
        assert_eq!(when(at(2026, 3, 7), today), "07/03 09:05");
        assert_eq!(when(at(2025, 12, 28), today), "28/12/2025");
    }

    #[test]
    fn remaining_time_is_rounded() {
        assert_eq!(left(0), "còn 1 giây");
        assert_eq!(left(61), "còn 2 phút");
        assert_eq!(left(7500), "còn 2 giờ 5 phút");
    }
}
