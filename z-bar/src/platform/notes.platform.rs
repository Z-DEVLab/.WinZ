//! Notifications kept by Windows.
use windows::core::Result;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub id: u32,
    pub app: String,
    pub app_id: String,
    pub title: String,
    pub body: String,
    /// Seconds since 1601, UTC.
    pub at: i64,
}

/// `None` when Windows does not let apps read notifications.
pub fn list(ask: bool) -> Option<Vec<Note>> {
    let read = || -> Result<Option<Vec<Note>>> {
        let listener = UserNotificationListener::Current()?;
        let mut status = listener.GetAccessStatus()?;
        if status == UserNotificationListenerAccessStatus::Unspecified && ask {
            status = listener.RequestAccessAsync()?.join()?;
        }
        if status != UserNotificationListenerAccessStatus::Allowed {
            return Ok(None);
        }
        let all = listener
            .GetNotificationsAsync(NotificationKinds::Toast)?
            .join()?;
        let mut out: Vec<Note> = all.into_iter().filter_map(|n| note(&n).ok()).collect();
        out.sort_by_key(|note| std::cmp::Reverse(note.at));
        Ok(Some(out))
    };
    read().ok().flatten()
}

fn note(n: &UserNotification) -> Result<Note> {
    let info = n.AppInfo();
    let mut lines = Vec::new();
    let binding = n
        .Notification()?
        .Visual()?
        .GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
    for text in binding.GetTextElements()? {
        let line = text.Text()?.to_string();
        if !line.trim().is_empty() {
            lines.push(line.replace(['\r', '\n'], " "));
        }
    }
    let app = info
        .as_ref()
        .ok()
        .and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok())
        .map(|name| name.to_string())
        .unwrap_or_default();
    let app_id = info
        .as_ref()
        .ok()
        .and_then(|i| i.AppUserModelId().ok())
        .map(|id| id.to_string())
        .unwrap_or_default();
    let mut lines = lines.into_iter();
    Ok(Note {
        id: n.Id()?,
        title: lines.next().unwrap_or_else(|| app.clone()),
        body: lines.collect::<Vec<_>>().join(" "),
        app,
        app_id,
        at: n.CreationTime()?.UniversalTime / 10_000_000,
    })
}

pub fn remove(id: u32) {
    if let Ok(listener) = UserNotificationListener::Current() {
        let _ = listener.RemoveNotification(id);
    }
}

pub fn clear() {
    if let Ok(listener) = UserNotificationListener::Current() {
        let _ = listener.ClearNotifications();
    }
}

/// Seconds since 1601, UTC.
pub fn now() -> i64 {
    // SAFETY: no arguments.
    let t = unsafe { windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime() };
    ((i64::from(t.dwHighDateTime) << 32) | i64::from(t.dwLowDateTime)) / 10_000_000
}
