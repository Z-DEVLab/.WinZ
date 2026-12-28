use crate::core::app::is_app_id;
use crate::core::error::WinZResult;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigChangeScope {
    Appearance,
    General,
    App(String),
    Other,
}

pub struct ConfigWatcher {
    _watcher: RecommendedWatcher,
}

impl ConfigWatcher {
    pub fn start<F>(root_dir: &Path, mut on_change: F) -> WinZResult<Self>
    where
        F: FnMut(ConfigChangeScope) + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<notify::Result<Event>>();
        let mut watcher = notify::recommended_watcher(move |res| {
            let _ = tx.send(res);
        })?;
        watcher.watch(root_dir, RecursiveMode::Recursive)?;

        std::thread::Builder::new()
            .name("winz-config-watcher".to_string())
            .spawn(move || {
                let mut pending: Vec<ConfigChangeScope> = Vec::new();
                while let Ok(event_res) = rx.recv() {
                    collect_scopes(event_res, &mut pending);
                    while let Ok(next) = rx.recv_timeout(DEBOUNCE_WINDOW) {
                        collect_scopes(next, &mut pending);
                    }
                    for scope in pending.drain(..) {
                        on_change(scope);
                    }
                }
            })?;

        Ok(Self { _watcher: watcher })
    }
}

const DEBOUNCE_WINDOW: Duration = Duration::from_millis(150);

fn collect_scopes(event_res: notify::Result<Event>, pending: &mut Vec<ConfigChangeScope>) {
    let Ok(event) = event_res else {
        return;
    };
    if !matches!(
        event.kind,
        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
    ) {
        return;
    }
    for path in event.paths {
        let scope = classify_path(&path);
        if scope != ConfigChangeScope::Other && !pending.contains(&scope) {
            pending.push(scope);
        }
    }
}

fn classify_path(path: &Path) -> ConfigChangeScope {
    let normalized = path.to_string_lossy().replace('\\', "/").to_lowercase();
    if normalized.ends_with("/shared/appearance.json") {
        return ConfigChangeScope::Appearance;
    }
    if normalized.ends_with("/shared/general.json") {
        return ConfigChangeScope::General;
    }
    normalized
        .strip_suffix("/settings.json")
        .and_then(|dir| dir.rsplit('/').next())
        .filter(|id| is_app_id(id))
        .map_or(ConfigChangeScope::Other, |id| {
            ConfigChangeScope::App(id.to_string())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_config_paths_correctly() {
        assert_eq!(
            classify_path(Path::new(
                r"C:\Users\Test\AppData\Roaming\WinZ\shared\appearance.json"
            )),
            ConfigChangeScope::Appearance
        );
        assert_eq!(
            classify_path(Path::new(
                r"C:\Users\Test\AppData\Roaming\WinZ\z-bar\settings.json"
            )),
            ConfigChangeScope::App("z-bar".to_string())
        );
        assert_eq!(
            classify_path(Path::new(
                r"C:\Users\Test\AppData\Roaming\WinZ\shared\general.json"
            )),
            ConfigChangeScope::General
        );
        assert_eq!(
            classify_path(Path::new(
                r"C:\Users\Test\AppData\Roaming\WinZ\z-bar\settings.json.tmp"
            )),
            ConfigChangeScope::Other
        );
    }

    #[test]
    fn collapses_burst_of_events_into_single_scope() {
        let mut pending = Vec::new();
        for name in ["settings.json.tmp", "settings.json", "settings.json"] {
            let event = Event::new(EventKind::Modify(notify::event::ModifyKind::Any))
                .add_path(Path::new(r"C:\Users\Test\AppData\Roaming\WinZ\z-bar").join(name));
            collect_scopes(Ok(event), &mut pending);
        }
        assert_eq!(pending, vec![ConfigChangeScope::App("z-bar".to_string())]);
    }
}
