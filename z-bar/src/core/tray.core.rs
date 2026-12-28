//! The icons apps put next to the clock: what apps say about them and what a click tells the app.

const SIGNATURE: u32 = 0x3475_3423;
const HAS_MESSAGE: u32 = 0x01;
const HAS_ICON: u32 = 0x02;
const HAS_TIP: u32 = 0x04;
const HAS_STATE: u32 = 0x08;
const HAS_GUID: u32 = 0x20;
const HIDDEN: u32 = 0x01;
const TIP_LETTERS: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Add,
    Modify,
    Delete,
    Focus,
    Version,
}

/// Which icon is meant. Apps name theirs by a window and a number, some by a GUID as well.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Id {
    pub win: isize,
    pub uid: u32,
    pub guid: Option<u128>,
}

impl Id {
    pub fn same(&self, other: &Id) -> bool {
        match (self.guid, other.guid) {
            (Some(a), Some(b)) => a == b,
            _ => self.win == other.win && self.uid == other.uid,
        }
    }
}

/// One call of `Shell_NotifyIcon`. What the app has not set is `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub ask: Ask,
    pub id: Id,
    pub message: Option<u32>,
    pub icon: Option<u32>,
    pub tip: Option<String>,
    pub hidden: Option<bool>,
    pub version: u32,
}

fn number(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at + 4)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

/// Handles travel as 32 bits, also between 64-bit programs.
fn handle(raw: u32) -> isize {
    raw as i32 as isize
}

fn guid(data: &[u8], at: usize) -> Option<u128> {
    let bytes = data.get(at..at + 16)?;
    Some(u128::from_le_bytes(bytes.try_into().ok()?)).filter(|guid| *guid != 0)
}

impl Note {
    /// The layout is the same for 32-bit and 64-bit apps; old ones send a shorter piece.
    pub fn read(data: &[u8]) -> Option<Self> {
        if number(data, 0)? != SIGNATURE {
            return None;
        }
        let ask = match number(data, 4)? {
            0 => Ask::Add,
            1 => Ask::Modify,
            2 => Ask::Delete,
            3 => Ask::Focus,
            4 => Ask::Version,
            _ => return None,
        };
        let flags = number(data, 20)?;
        let has = |flag: u32| flags & flag != 0;
        let tip = || {
            let letters: Vec<u16> = data
                .get(32..)?
                .as_chunks::<2>()
                .0
                .iter()
                .take(TIP_LETTERS)
                .map(|pair| u16::from_le_bytes(*pair))
                .take_while(|&letter| letter != 0)
                .collect();
            Some(String::from_utf16_lossy(&letters).trim().to_string())
        };
        let state = number(data, 288).zip(number(data, 292));
        Some(Self {
            ask,
            id: Id {
                win: handle(number(data, 12)?),
                uid: number(data, 16)?,
                guid: has(HAS_GUID).then(|| guid(data, 944)).flatten(),
            },
            message: has(HAS_MESSAGE).then(|| number(data, 24)).flatten(),
            icon: has(HAS_ICON).then(|| number(data, 28)).flatten(),
            tip: has(HAS_TIP).then(tip).flatten(),
            hidden: state
                .filter(|(_, mask)| has(HAS_STATE) && mask & HIDDEN != 0)
                .map(|(state, _)| state & HIDDEN != 0),
            version: number(data, 808).unwrap_or(0),
        })
    }
}

/// `Shell_NotifyIconGetRect`: an app asks where its icon is, first for the size, then the corner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Whereabouts {
    pub id: Id,
    size: bool,
}

impl Whereabouts {
    pub fn read(data: &[u8]) -> Option<Self> {
        let size = match (number(data, 0)?, number(data, 4)?) {
            (SIGNATURE, 1) => false,
            (SIGNATURE, 2) => true,
            _ => return None,
        };
        let guid = guid(data.get(24..40)?, 0);
        Some(Self {
            id: Id {
                win: handle(number(data, 16)?),
                uid: number(data, 20)?,
                guid,
            },
            size,
        })
    }

    pub fn answer(&self, corner: (i32, i32), end: (i32, i32)) -> isize {
        let (x, y) = if self.size {
            (end.0 - corner.0, end.1 - corner.1)
        } else {
            corner
        };
        pair(x as u32, y as u32) as i32 as isize
    }
}

/// Where a message about bars at the edge of the screen keeps its rectangle. Only questions that
/// get one back have such memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SharedBar {
    pub memory: u64,
}

impl SharedBar {
    pub const SIZE: u32 = 40;
    const MEMORY: usize = 48;
    const PROCESS: usize = 56;

    pub fn read(data: &[u8]) -> Option<Self> {
        let whole = number(data, 0)? == Self::SIZE && data.len() >= Self::PROCESS + 4;
        let bytes = data.get(Self::MEMORY..Self::PROCESS)?.try_into().ok()?;
        let memory = u64::from_le_bytes(bytes);
        (whole && memory != 0).then_some(Self { memory })
    }

    /// The same message with other memory, for another process.
    pub fn with(&self, data: &[u8], memory: u64, process: u32) -> Vec<u8> {
        let mut out = data.to_vec();
        if data.len() >= Self::PROCESS + 4 {
            out[Self::MEMORY..Self::PROCESS].copy_from_slice(&memory.to_le_bytes());
            out[Self::PROCESS..Self::PROCESS + 4].copy_from_slice(&process.to_le_bytes());
        }
        out
    }
}

fn pair(low: u32, high: u32) -> u32 {
    (high & 0xffff) << 16 | (low & 0xffff)
}

/// The same call, but as a change of an icon that is already there.
pub fn as_modify(data: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    if let Some(ask) = out.get_mut(4..8) {
        ask.copy_from_slice(&1u32.to_le_bytes());
    }
    out
}

/// An icon Windows has shown before, from a program that has a number or a GUID for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Known {
    pub exe: String,
    pub uid: Option<u32>,
    pub guid: Option<u128>,
}

impl Known {
    /// Its folder does not count: Windows writes some as a GUID, and updates move others.
    pub fn belongs_to(&self, exe: &str) -> bool {
        let file = |path: &str| {
            let name = path.rsplit('\\').next().unwrap_or_default();
            name.to_lowercase()
        };
        let name = file(exe);
        !name.is_empty() && name != "explorer.exe" && name == file(&self.exe)
    }
}

/// `{E5768D8B-6936-4F45-B1AD-4C5FB414CB35}`
pub fn guid_of(words: &str) -> Option<u128> {
    let inside = words.trim().strip_prefix('{')?.strip_suffix('}')?;
    let digits = inside.replace('-', "");
    if digits.len() != 32 {
        return None;
    }
    u128::from_str_radix(&digits, 16).ok()
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrayIcon<P> {
    pub id: Id,
    /// What the app wants to hear about clicks; 0 while nobody knows.
    pub message: u32,
    pub version: u32,
    pub tip: String,
    /// Which program it belongs to.
    pub app: String,
    pub hidden: bool,
    pub picture: Option<P>,
}

impl<P> TrayIcon<P> {
    /// The first line is what the caption shows in bold.
    pub fn name(&self) -> &str {
        let mut lines = self.tip.lines().map(str::trim);
        let first = lines.find(|line| !line.is_empty()).unwrap_or_default();
        if first.is_empty() {
            &self.app
        } else {
            first
        }
    }

    pub fn more(&self) -> String {
        let lines = self.tip.lines().map(str::trim);
        let named = lines.skip_while(|line| line.is_empty()).skip(1);
        let rest: Vec<&str> = named.filter(|line| !line.is_empty()).collect();
        rest.join(" · ")
    }
}

/// Volume, network, battery and the notification bell: Z Bar shows these itself.
fn own_part_of_windows(guid: u128) -> bool {
    const FAMILY: u128 = 0x9c5b_7db6_1ce4_c182_4229_23e3_0000_0000;
    let first = guid as u32;
    guid >> 32 << 32 == FAMILY && (0x7820_ae73..=0x7820_ae76).contains(&first)
}

#[derive(Debug, Clone)]
pub struct Book<P> {
    icons: Vec<TrayIcon<P>>,
}

impl<P> Default for Book<P> {
    fn default() -> Self {
        Self { icons: Vec::new() }
    }
}

impl<P: Clone + PartialEq> Book<P> {
    /// Returns true when something to be seen has changed.
    pub fn take(&mut self, note: Note, app: impl FnOnce() -> String, picture: Option<P>) -> bool {
        let at = self.icons.iter().position(|icon| icon.id.same(&note.id));
        match (note.ask, at) {
            (Ask::Delete, Some(at)) => {
                self.icons.remove(at);
                return true;
            }
            (Ask::Version, Some(at)) => {
                let before = std::mem::replace(&mut self.icons[at].version, note.version);
                return before != note.version;
            }
            (Ask::Add | Ask::Modify, _) => {}
            _ => return false,
        }
        let at = at.unwrap_or_else(|| {
            self.icons.push(TrayIcon {
                id: note.id,
                message: 0,
                version: 0,
                tip: String::new(),
                app: app(),
                hidden: false,
                picture: None,
            });
            self.icons.len() - 1
        });
        let icon = &mut self.icons[at];
        let before = icon.clone();
        icon.id.win = note.id.win;
        icon.id.uid = note.id.uid;
        icon.id.guid = note.id.guid.or(icon.id.guid);
        icon.message = note.message.unwrap_or(icon.message);
        icon.hidden = note.hidden.unwrap_or(icon.hidden);
        if let Some(tip) = note.tip {
            icon.tip = tip;
        }
        if note.icon.is_some() {
            icon.picture = picture;
        }
        *icon != before
    }

    /// Apps that crash never take their icon away.
    pub fn sweep(&mut self, alive: impl Fn(isize) -> bool) -> bool {
        let before = self.icons.len();
        self.icons.retain(|icon| alive(icon.id.win));
        self.icons.len() != before
    }

    pub fn clear(&mut self) {
        self.icons.clear();
    }

    /// An icon that cannot answer a click would only be in the way.
    pub fn shown(&self) -> Vec<TrayIcon<P>> {
        self.icons
            .iter()
            .filter(|icon| !icon.hidden && icon.message != 0)
            .filter(|icon| !icon.id.guid.is_some_and(own_part_of_windows))
            .cloned()
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    Left,
    Double,
    Right,
}

const LEFT_DOWN: u32 = 0x201;
const LEFT_UP: u32 = 0x202;
const LEFT_DOUBLE: u32 = 0x203;
const RIGHT_DOWN: u32 = 0x204;
const RIGHT_UP: u32 = 0x205;
const MENU: u32 = 0x7b;
const SELECT: u32 = 0x400;

/// What Windows tells an app about a click, in this order. Newer apps hear one thing more.
pub fn heard(press: Press, version: u32) -> Vec<u32> {
    let (plain, more): ([u32; 2], u32) = match press {
        Press::Left => ([LEFT_DOWN, LEFT_UP], SELECT),
        Press::Double => ([LEFT_DOUBLE, LEFT_UP], SELECT),
        Press::Right => ([RIGHT_DOWN, RIGHT_UP], MENU),
    };
    let mut out = plain.to_vec();
    if version >= 3 {
        out.push(more);
    }
    out
}

/// The two numbers that go with it. From version 4 on they also say where.
pub fn packed(version: u32, uid: u32, event: u32, at: (i32, i32)) -> (usize, isize) {
    if version >= 4 {
        let place = pair(at.0 as u32, at.1 as u32);
        (place as usize, pair(event, uid) as i32 as isize)
    } else {
        (uid as usize, event as isize)
    }
}

/// Tells the second click of a pair from a new one.
#[derive(Debug, Default)]
pub struct Clicks {
    last: Option<(Id, u64)>,
}

impl Clicks {
    pub fn left(&mut self, id: Id, now: u64, within: u64) -> Press {
        let again = self
            .last
            .take()
            .is_some_and(|(last, at)| last.same(&id) && now.saturating_sub(at) <= within);
        if again {
            return Press::Double;
        }
        self.last = Some((id, now));
        Press::Left
    }
}

/// An icon drawn on black and on white, as BGRA, gives its colours and how solid it is,
/// whether it carries that itself or only a mask.
pub fn solid(on_black: &[u8], on_white: &[u8]) -> Vec<u8> {
    let pairs = on_black
        .as_chunks::<4>()
        .0
        .iter()
        .zip(on_white.as_chunks::<4>().0);
    pairs
        .flat_map(|(black, white)| {
            let through = (0..3)
                .map(|i| white[i].saturating_sub(black[i]))
                .max()
                .unwrap_or(0);
            let alpha = 255 - through;
            [
                black[0].min(alpha),
                black[1].min(alpha),
                black[2].min(alpha),
                alpha,
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(ask: u32, win: u32, uid: u32, flags: u32) -> Vec<u8> {
        let mut data = vec![0u8; 964];
        put(&mut data, 0, SIGNATURE);
        put(&mut data, 4, ask);
        put(&mut data, 8, 956);
        put(&mut data, 12, win);
        put(&mut data, 16, uid);
        put(&mut data, 20, flags);
        put(&mut data, 24, 0x8001);
        put(&mut data, 28, 77);
        for (i, letter) in "Chat\nTwo new".encode_utf16().enumerate() {
            data[32 + 2 * i..34 + 2 * i].copy_from_slice(&letter.to_le_bytes());
        }
        data
    }

    fn put(data: &mut [u8], at: usize, value: u32) {
        data[at..at + 4].copy_from_slice(&value.to_le_bytes());
    }

    fn note(data: &[u8]) -> Note {
        Note::read(data).expect("a call")
    }

    const ALL: u32 = HAS_MESSAGE | HAS_ICON | HAS_TIP;

    fn add(book: &mut Book<u8>, data: &[u8]) -> bool {
        book.take(note(data), || "chat".to_string(), Some(1))
    }

    #[test]
    fn reads_what_an_app_sends() {
        let one = note(&call(0, 0xffff_fff0, 5, ALL));
        assert_eq!(one.ask, Ask::Add);
        assert_eq!((one.id.win, one.id.uid, one.id.guid), (-16, 5, None));
        assert_eq!((one.message, one.icon), (Some(0x8001), Some(77)));
        assert_eq!(one.tip.as_deref(), Some("Chat\nTwo new"));
        assert_eq!(one.hidden, None);
    }

    #[test]
    fn only_what_is_flagged_counts() {
        let one = note(&call(1, 1, 5, HAS_TIP));
        assert!(one.message.is_none() && one.icon.is_none() && one.tip.is_some());
    }

    #[test]
    fn short_and_strange_pieces_do_no_harm() {
        let whole = call(0, 1, 5, ALL | HAS_STATE | HAS_GUID);
        assert!(Note::read(&whole[..20]).is_none());
        let old = note(&whole[..96]);
        assert!(old.tip.is_some() && old.hidden.is_none() && old.id.guid.is_none());
        for n in 0..whole.len() {
            let _ = Note::read(&whole[..n]);
        }
        let mut other = whole.clone();
        put(&mut other, 0, 1);
        assert!(Note::read(&other).is_none());
        put(&mut other, 0, SIGNATURE);
        put(&mut other, 4, 9);
        assert!(Note::read(&other).is_none());
    }

    #[test]
    fn icons_come_change_and_go() {
        let mut book = Book::default();
        assert!(add(&mut book, &call(0, 1, 5, ALL)));
        assert!(!add(&mut book, &call(0, 1, 5, ALL)), "the same once more");
        assert_eq!(book.shown().len(), 1);
        assert_eq!(book.shown()[0].name(), "Chat");
        assert_eq!(book.shown()[0].more(), "Two new");
        assert!(add(&mut book, &call(0, 1, 6, ALL)));
        let gone = note(&call(2, 1, 5, 0));
        assert!(book.take(gone.clone(), String::new, None));
        assert!(!book.take(gone, String::new, None));
        assert_eq!(book.shown()[0].id.uid, 6);
    }

    #[test]
    fn a_change_keeps_what_it_does_not_name() {
        let mut book = Book::default();
        add(&mut book, &call(0, 1, 5, ALL));
        let mut data = call(1, 1, 5, HAS_TIP);
        data[32..36].copy_from_slice(&[b'H', 0, 0, 0]);
        assert!(book.take(note(&data), String::new, None));
        let icon = &book.shown()[0];
        assert_eq!(
            (icon.tip.as_str(), icon.picture, icon.message),
            ("H", Some(1), 0x8001)
        );
    }

    #[test]
    fn an_icon_without_words_is_named_after_its_app() {
        let mut book = Book::default();
        add(&mut book, &call(0, 1, 5, HAS_MESSAGE));
        let mut icon = book.shown().remove(0);
        assert_eq!((icon.name(), icon.more().as_str()), ("chat", ""));
        icon.tip = "\r\n Server \r\n\r\nC:\\Test\r\nReady".to_string();
        assert_eq!(icon.name(), "Server");
        assert_eq!(icon.more(), "C:\\Test · Ready");
    }

    #[test]
    fn a_new_version_is_told_because_clicks_depend_on_it() {
        let mut book = Book::default();
        add(&mut book, &call(0, 1, 5, ALL));
        let mut data = call(4, 1, 5, 0);
        put(&mut data, 808, 4);
        assert!(book.take(note(&data), String::new, None));
        assert!(!book.take(note(&data), String::new, None));
        assert_eq!(book.shown()[0].version, 4);
    }

    #[test]
    fn a_guid_stays_the_same_icon_in_another_window() {
        let mut book = Book::default();
        let mut data = call(0, 1, 5, ALL | HAS_GUID);
        put(&mut data, 944, 42);
        add(&mut book, &data);
        put(&mut data, 12, 2);
        add(&mut book, &data);
        assert_eq!(book.shown().len(), 1);
        assert_eq!(book.shown()[0].id.win, 2);
        let by_window = note(&call(2, 2, 5, 0));
        assert!(book.take(by_window, String::new, None), "found without it");
    }

    #[test]
    fn hidden_unreachable_and_system_icons_are_not_shown() {
        let mut book = Book::default();
        let mut hidden = call(0, 1, 1, ALL | HAS_STATE);
        put(&mut hidden, 288, HIDDEN);
        put(&mut hidden, 292, HIDDEN);
        add(&mut book, &hidden);
        add(&mut book, &call(1, 1, 2, HAS_TIP));
        // {7820AE73-23E3-4229-82C1-E41CB67D5B9C}
        let mut volume = call(0, 1, 3, ALL | HAS_GUID);
        put(&mut volume, 944, 0x7820_ae73);
        volume[948..960].copy_from_slice(&[
            0xe3, 0x23, 0x29, 0x42, 0x82, 0xc1, 0xe4, 0x1c, 0xb6, 0x7d, 0x5b, 0x9c,
        ]);
        add(&mut book, &volume);
        assert!(book.shown().is_empty());
        put(&mut hidden, 4, 1);
        put(&mut hidden, 288, 0);
        assert!(add(&mut book, &hidden));
        assert_eq!(book.shown().len(), 1);
    }

    #[test]
    fn icons_of_dead_windows_are_swept_away() {
        let mut book = Book::default();
        add(&mut book, &call(0, 1, 5, ALL));
        add(&mut book, &call(0, 2, 5, ALL));
        assert!(book.sweep(|win| win == 2));
        assert!(!book.sweep(|win| win == 2));
        assert_eq!(book.shown()[0].id.win, 2);
    }

    #[test]
    fn newer_apps_hear_more_and_learn_where() {
        assert_eq!(heard(Press::Left, 0), [0x201, 0x202]);
        assert_eq!(heard(Press::Left, 4), [0x201, 0x202, 0x400]);
        assert_eq!(heard(Press::Double, 0), [0x203, 0x202]);
        assert_eq!(heard(Press::Right, 3), [0x204, 0x205, 0x7b]);
        assert_eq!(packed(0, 9, 0x202, (3, 4)), (9, 0x202));
        assert_eq!(packed(4, 9, 0x7b, (3, -4)), (0xfffc_0003, 0x0009_007b));
    }

    #[test]
    fn an_app_learns_where_its_icon_is() {
        let mut data = vec![0u8; 40];
        put(&mut data, 0, SIGNATURE);
        put(&mut data, 4, 2);
        put(&mut data, 16, 7);
        put(&mut data, 20, 9);
        let ask = Whereabouts::read(&data).expect("a question");
        assert_eq!((ask.id.win, ask.id.uid, ask.id.guid), (7, 9, None));
        assert_eq!(ask.answer((17, 1551), (57, 1591)), 0x0028_0028);
        put(&mut data, 4, 1);
        let ask = Whereabouts::read(&data).expect("a question");
        assert_eq!(ask.answer((17, 1551), (57, 1591)), 0x060f_0011);
        assert!(Whereabouts::read(&data[..30]).is_none());
    }

    #[test]
    fn a_remembered_icon_is_matched_by_the_file_of_its_program() {
        let known = |exe: &str| Known {
            exe: exe.to_string(),
            uid: Some(7),
            guid: None,
        };
        let chat = known(r"{6D809377-6AF0-444B-8957-A3773F02200E}\Chat\1.0\Chat.exe");
        assert!(chat.belongs_to(r"C:\Test\Chat\2.0\chat.exe"));
        assert!(!chat.belongs_to(r"C:\Test\other.exe") && !chat.belongs_to(""));
        let shell = r"C:\Windows\explorer.exe";
        assert!(!known(shell).belongs_to(shell), "never the taskbar itself");
    }

    #[test]
    fn reads_a_written_guid() {
        let words = "{E5768D8B-6936-4F45-B1AD-4C5FB414CB35}";
        assert_eq!(guid_of(words), Some(0xe5768d8b_6936_4f45_b1ad_4c5fb414cb35));
        assert!(guid_of("E5768D8B").is_none() && guid_of("{+1}").is_none());
    }

    #[test]
    fn a_question_about_bars_gets_other_memory_and_nothing_else_changes() {
        let mut data = vec![7u8; 64];
        put(&mut data, 0, 40);
        let bar = SharedBar::read(&data).expect("memory");
        assert_eq!(bar.memory, 0x0707_0707_0707_0707);
        let other = bar.with(&data, 9, 5);
        assert_eq!(other[48..60], [9, 0, 0, 0, 0, 0, 0, 0, 5, 0, 0, 0]);
        assert!(other[..48] == data[..48] && other[60..] == data[60..]);
        assert!(SharedBar::read(&data[..50]).is_none());
        data[48..56].fill(0);
        assert!(SharedBar::read(&data).is_none(), "nothing to hand over");
    }

    #[test]
    fn two_quick_clicks_are_a_double_click() {
        let id = |uid| Id {
            win: 1,
            uid,
            guid: None,
        };
        let mut clicks = Clicks::default();
        assert_eq!(clicks.left(id(1), 0, 500), Press::Left);
        assert_eq!(clicks.left(id(1), 400, 500), Press::Double);
        assert_eq!(clicks.left(id(1), 600, 500), Press::Left, "a new pair");
        assert_eq!(clicks.left(id(2), 700, 500), Press::Left, "another icon");
        assert_eq!(clicks.left(id(2), 1300, 500), Press::Left, "too late");
    }

    #[test]
    fn an_add_becomes_a_change() {
        let changed = as_modify(&call(0, 1, 5, ALL));
        assert_eq!(note(&changed).ask, Ask::Modify);
        assert!(as_modify(&[1, 2]).len() == 2);
    }

    #[test]
    fn solid_parts_of_an_icon_are_found_from_two_backgrounds() {
        let black = [0, 0, 0, 0, 10, 20, 30, 0, 50, 0, 0, 0];
        let white = [255, 255, 255, 0, 10, 20, 30, 0, 177, 127, 127, 0];
        assert_eq!(
            solid(&black, &white),
            [0, 0, 0, 0, 10, 20, 30, 255, 50, 0, 0, 128]
        );
    }
}
