pub use winz_glass::text::rank;
use winz_shared::{decimal, language, t, Language};

const WEEKDAYS: [&str; 7] = ["CN", "T2", "T3", "T4", "T5", "T6", "T7"];
const WEEKDAYS_LONG: [&str; 7] = [
    "Chủ Nhật",
    "Thứ Hai",
    "Thứ Ba",
    "Thứ Tư",
    "Thứ Năm",
    "Thứ Sáu",
    "Thứ Bảy",
];
pub const WEEK: [&str; 7] = ["T2", "T3", "T4", "T5", "T6", "T7", "CN"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// A rate that fits on the bar: "320K", "2,4M".
pub fn short_rate(bytes: f64) -> String {
    let kilo = bytes.max(0.0) / 1024.0;
    if kilo < 999.5 {
        format!("{kilo:.0}K")
    } else if kilo < 9.95 * 1024.0 {
        format!("{}M", decimal(kilo / 1024.0, 1))
    } else {
        format!("{:.0}M", kilo / 1024.0)
    }
}

pub fn rate(bytes: f64) -> String {
    let kilo = bytes.max(0.0) / 1024.0;
    if kilo < 999.5 {
        format!("{kilo:.0} KB/s")
    } else {
        format!("{} MB/s", decimal(kilo / 1024.0, 1))
    }
}

pub fn size(bytes: u64) -> String {
    let mega = bytes as f64 / 1024.0 / 1024.0;
    if mega < 999.5 {
        format!("{mega:.0} MB")
    } else {
        format!("{} GB", decimal(mega / 1024.0, 1))
    }
}

pub fn percent(value: f32) -> String {
    if value < 9.95 {
        format!("{}%", decimal(f64::from(value.max(0.0)), 1))
    } else {
        format!("{value:.0}%")
    }
}

pub fn hertz(value: f64) -> String {
    format!("{} GHz", decimal(value / 1e9, 2))
}

/// The speed of a connection, which is told in bits: "11,6 Mbps". `bytes` per second.
pub fn bits(bytes: f64) -> String {
    let kilo = bytes.max(0.0) * 8.0 / 1000.0;
    if kilo < 999.5 {
        format!("{kilo:.0} Kbps")
    } else if kilo < 999_500.0 {
        format!("{} Mbps", decimal(kilo / 1000.0, 1))
    } else {
        format!("{} Gbps", decimal(kilo / 1e6, 1))
    }
}

/// "5.513.274", or with commas in English.
pub fn count(value: u64) -> String {
    let digits = value.to_string();
    let mark = match language() {
        Language::Vi => '.',
        Language::En => ',',
    };
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(mark);
        }
        out.push(digit);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Moment {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub weekday: usize,
    pub hour: u32,
    pub minute: u32,
}

impl Moment {
    pub fn clock(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }
    pub fn short_date(&self) -> String {
        format!("{} {}", t(WEEKDAYS[self.weekday % 7]), self.date())
    }
    pub fn long_date(&self) -> String {
        format!("{}, {}", t(WEEKDAYS_LONG[self.weekday % 7]), self.date())
    }
    fn date(&self) -> String {
        match language() {
            Language::Vi => format!("{}/{}", self.day, self.month),
            Language::En => format!("{} {}", self.day, MONTHS[(self.month as usize + 11) % 12]),
        }
    }
}

/// The head of the calendar.
pub fn month_title(year: i32, month: u32) -> String {
    match language() {
        Language::Vi => format!("Tháng {month}, {year}"),
        Language::En => format!("{} {year}", MONTHS[(month as usize + 11) % 12]),
    }
}

fn days_in(year: i32, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// 0 is Monday.
fn weekday(year: i32, month: u32, day: u32) -> u32 {
    let shift = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][(month as usize + 11) % 12];
    let y = if month < 3 { year - 1 } else { year };
    let sunday_based = (y + y / 4 - y / 100 + y / 400 + shift + day as i32).rem_euclid(7);
    (sunday_based as u32 + 6) % 7
}

pub fn shift_month(year: i32, month: u32, by: i32) -> (i32, u32) {
    let index = year * 12 + month as i32 - 1 + by;
    (index.div_euclid(12), index.rem_euclid(12) as u32 + 1)
}

/// Whole weeks from Monday; the second value says whether the day belongs to the month.
pub fn month_grid(year: i32, month: u32) -> Vec<(u32, bool)> {
    let lead = weekday(year, month, 1);
    let count = days_in(year, month);
    let (before_year, before_month) = shift_month(year, month, -1);
    let before = days_in(before_year, before_month);
    let cells = (lead + count).div_ceil(7) * 7;
    (0..cells)
        .map(|i| {
            if i < lead {
                (before - lead + i + 1, false)
            } else if i < lead + count {
                (i - lead + 1, true)
            } else {
                (i - lead - count + 1, false)
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_read_like_vietnamese() {
        assert_eq!(short_rate(0.0), "0K");
        assert_eq!(short_rate(320.0 * 1024.0), "320K");
        assert_eq!(short_rate(2.4 * 1024.0 * 1024.0), "2,4M");
        assert_eq!(short_rate(999.9 * 1024.0), "1,0M");
        assert_eq!(short_rate(64.0 * 1024.0 * 1024.0), "64M");
        assert_eq!(rate(2.4 * 1024.0 * 1024.0), "2,4 MB/s");
        assert_eq!(size(286 << 20), "286 MB");
        assert_eq!(size(19_800 << 20), "19,3 GB");
        assert_eq!(percent(1.63), "1,6%");
        assert_eq!(percent(41.2), "41%");
        assert_eq!(hertz(4.137e9), "4,14 GHz");
        assert_eq!(bits(50_000.0), "400 Kbps");
        assert_eq!(bits(1_450_000.0), "11,6 Mbps");
        assert_eq!(bits(125e6), "1,0 Gbps");
        assert_eq!(count(5_513_274), "5.513.274");
        assert_eq!((count(330), count(5903)), ("330".into(), "5.903".into()));
    }

    #[test]
    fn the_calendar_starts_on_monday() {
        let december = month_grid(2026, 12);
        assert_eq!(december.len(), 35);
        assert_eq!(december[0], (30, false));
        assert_eq!(december[1], (1, true));
        assert_eq!(december[31], (31, true));
        assert_eq!(december[34], (3, false));
        let leap = month_grid(2028, 2);
        assert_eq!(leap.iter().filter(|d| d.1).count(), 29);
        assert_eq!(shift_month(2026, 12, 1), (2027, 1));
        assert_eq!(shift_month(2026, 1, -1), (2025, 12));
    }

    #[test]
    fn dates_are_short_on_the_bar() {
        let now = Moment {
            year: 2026,
            month: 12,
            day: 28,
            weekday: 1,
            hour: 20,
            minute: 6,
        };
        assert_eq!(now.short_date(), "T2 28/12");
        assert_eq!(now.long_date(), "Thứ Hai, 28/12");
        assert_eq!(now.clock(), "20:06");
        assert_eq!(month_title(2026, 12), "Tháng 12, 2026");
    }
}
