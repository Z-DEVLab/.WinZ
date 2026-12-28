use crate::core::bar::Metric;
use crate::core::layout::PillId;
use crate::core::tray::Id as TrayId;
use crate::core::usage::Column;
use crate::platform::power::Power;
use crate::ui::model::{Shown, TaskTab, Typing};
use serde_json::Value;
use winz_glass::settings::Choice;
use winz_shared::GlassStyle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Start,
    Quick,
    Day,
    Settings,
    Window,
    Tasks,
    Tray,
}

impl Panel {
    /// The pill it grows out of.
    pub fn owner(self) -> PillId {
        match self {
            Panel::Start | Panel::Window => PillId::Main,
            Panel::Quick | Panel::Day | Panel::Settings | Panel::Tray => PillId::Controls,
            Panel::Tasks => PillId::Usage,
        }
    }
    pub fn has_field(self) -> bool {
        matches!(self, Panel::Start | Panel::Tasks)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Screen,
    Bluetooth,
    Network,
    WindowsSettings,
    Clipboard,
    /// The one of Windows, for icons that never told us about themselves.
    Tray,
    Notifications,
    NotificationAccess,
}

/// What a click means.
#[derive(Debug, Clone, PartialEq)]
pub enum Act {
    Open(Panel),
    Tasks(Metric),
    Close,
    Light,
    MoreApps,
    App(String),
    AppPanel(String),
    ActiveApp,
    TrayIcon(TrayId),
    TrayMenu(TrayId),
    Launch(String),
    PinStart(String),
    /// Everything that can be done with an app or a folder of Start.
    Edit(String),
    OpenFolder(u32),
    /// The list of apps to fill a folder from.
    Fill(u32),
    /// Goes back one page in Start.
    Back,
    AllApps,
    NewFolder(Option<String>),
    PutIn(String, u32),
    TakeOut(String),
    RemoveFolder(u32),
    Shift(String, isize),
    Type(Typing),
    TagColor(String, usize),
    FolderIcon(u32, &'static str),
    FolderColor(u32, usize),
    PinBar(String),
    Activate(isize),
    Minimize(isize),
    CloseWindows(Vec<isize>),
    Volume,
    Mute,
    Brightness,
    Tool(Tool),
    Power(Power),
    Set(&'static str, Value),
    Sync,
    Preset(usize),
    Glass(GlassStyle),
    Language(winz_shared::Language),
    Hub,
    Month(i32),
    Note(u32),
    ClearNotes,
    End(String),
    EndOne(u32, u64),
    Tab(TaskTab),
    Sort(Column),
    Show(Shown),
    Unfold(String),
    Part(String),
    WindowsTaskManager,
}

impl From<Choice> for Act {
    fn from(choice: Choice) -> Self {
        match choice {
            Choice::Set(key, value) => Act::Set(key, value),
            Choice::Sync => Act::Sync,
            Choice::Preset(i) => Act::Preset(i),
            Choice::Glass(style) => Act::Glass(style),
            Choice::Language(one) => Act::Language(one),
            Choice::Hub => Act::Hub,
        }
    }
}

pub type Hit = winz_glass::kit::Hit<Act>;
pub type Ui<'a, 'p> = winz_glass::kit::Ui<'a, 'p, Act>;
