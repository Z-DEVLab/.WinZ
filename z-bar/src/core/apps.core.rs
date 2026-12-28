/// An open window as Windows describes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Win {
    pub hwnd: isize,
    pub title: String,
    pub exe: String,
    /// The name the app goes by in the taskbar, when it has one.
    pub app_id: Option<String>,
}

/// An app of the Start menu.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub name: String,
    pub target: Option<String>,
}

/// One icon on the bar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BarApp {
    /// The id of its Start menu entry, or else the path of its exe.
    pub key: String,
    pub name: String,
    pub wins: Vec<Win>,
    pub pinned: bool,
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

pub fn file_stem(path: &str) -> &str {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

pub fn entry_of<'a>(app_id: Option<&str>, exe: &str, entries: &'a [Entry]) -> Option<&'a Entry> {
    app_id
        .and_then(|id| entries.iter().find(|entry| same(&entry.id, id)))
        .or_else(|| {
            entries
                .iter()
                .find(|entry| entry.target.as_deref().is_some_and(|t| same(t, exe)))
        })
}

/// Pinned apps first, in their order; the others stay where they were and new ones come last.
pub fn group(wins: &[Win], pins: &[String], entries: &[Entry], before: &[BarApp]) -> Vec<BarApp> {
    let mut out: Vec<BarApp> = pins
        .iter()
        .map(|key| BarApp {
            key: key.clone(),
            name: entries
                .iter()
                .find(|entry| same(&entry.id, key))
                .map_or_else(|| file_stem(key).to_string(), |entry| entry.name.clone()),
            wins: Vec::new(),
            pinned: true,
        })
        .collect();
    let mut running: Vec<BarApp> = Vec::new();
    for win in wins {
        let entry = entry_of(win.app_id.as_deref(), &win.exe, entries);
        let key = entry.map_or_else(
            || win.app_id.clone().unwrap_or_else(|| win.exe.clone()),
            |entry| entry.id.clone(),
        );
        let list = if out.iter().any(|app| same(&app.key, &key)) {
            &mut out
        } else {
            &mut running
        };
        match list.iter_mut().find(|app| same(&app.key, &key)) {
            Some(app) => app.wins.push(win.clone()),
            None => list.push(BarApp {
                name: entry.map_or_else(|| file_stem(&win.exe).to_string(), |e| e.name.clone()),
                key,
                wins: vec![win.clone()],
                pinned: false,
            }),
        }
    }
    let place = |app: &BarApp| {
        before
            .iter()
            .position(|old| same(&old.key, &app.key))
            .unwrap_or(usize::MAX)
    };
    running.sort_by_key(place);
    out.extend(running);
    for app in &mut out {
        app.wins.sort_by_key(|win| win.hwnd);
    }
    out
}

/// What a click on the icon of an app does with its windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Click {
    Launch,
    Minimize(Vec<isize>),
    /// The last one ends up in front.
    Show(Vec<isize>),
}

/// `wins` from front to back, each with whether it is minimised right now. `together` are the
/// windows that the last click has put away.
pub fn click(wins: &[(isize, bool)], front: isize, together: &[isize]) -> Click {
    if wins.is_empty() {
        return Click::Launch;
    }
    let open: Vec<isize> = wins.iter().filter(|win| !win.1).map(|win| win.0).collect();
    if open.contains(&front) {
        return Click::Minimize(open);
    }
    let list = if open.is_empty() {
        together
            .iter()
            .copied()
            .filter(|id| wins.iter().any(|win| win.0 == *id))
            .collect()
    } else {
        open
    };
    if list.is_empty() {
        Click::Show(vec![wins[0].0])
    } else {
        Click::Show(list.into_iter().rev().collect())
    }
}

/// What Start shows as pinned until the user chooses.
pub fn first_pins(entries: &[Entry]) -> Vec<String> {
    const LIKED: [&str; 12] = [
        "microsoft.windows.explorer",
        "chrome",
        "msedge",
        "firefox",
        "windowsterminal",
        "visualstudiocode",
        "notepad",
        "calculator",
        "immersivecontrolpanel",
        "photos",
        "paint",
        "store",
    ];
    let mut out: Vec<String> = Vec::new();
    for liked in LIKED {
        let found = entries.iter().find(|entry| {
            entry.id.to_ascii_lowercase().contains(liked) && !out.contains(&entry.id)
        });
        out.extend(found.map(|entry| entry.id.clone()));
    }
    out.truncate(8);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(hwnd: isize, exe: &str, app_id: Option<&str>) -> Win {
        Win {
            hwnd,
            title: format!("window {hwnd}"),
            exe: exe.to_string(),
            app_id: app_id.map(str::to_string),
        }
    }

    fn entries() -> Vec<Entry> {
        vec![
            Entry {
                id: "Chrome".into(),
                name: "Google Chrome".into(),
                target: Some(r"C:\Apps\chrome.exe".into()),
            },
            Entry {
                id: "Microsoft.WindowsCalculator_x!App".into(),
                name: "Máy tính".into(),
                target: None,
            },
        ]
    }

    #[test]
    fn windows_of_one_app_share_an_icon() {
        let wins = [
            win(9, r"c:\apps\CHROME.exe", None),
            win(
                2,
                r"C:\Windows\frame.exe",
                Some("microsoft.windowscalculator_x!app"),
            ),
            win(4, r"C:\Apps\chrome.exe", Some("Chrome")),
            win(5, r"C:\Test\tool.exe", None),
        ];
        let apps = group(&wins, &[], &entries(), &[]);
        let names: Vec<_> = apps
            .iter()
            .map(|a| (a.name.as_str(), a.wins.len()))
            .collect();
        assert_eq!(names, [("Google Chrome", 2), ("Máy tính", 1), ("tool", 1)]);
        assert_eq!(apps[0].wins[0].hwnd, 4, "in a steady order");
    }

    #[test]
    fn icons_do_not_jump_when_another_window_comes_forward() {
        let (a, b) = (
            win(1, r"C:\Test\a.exe", None),
            win(2, r"C:\Test\b.exe", None),
        );
        let first = group(&[a.clone(), b.clone()], &[], &[], &[]);
        let c = win(3, r"C:\Test\c.exe", None);
        let next = group(&[c, b, a], &[], &[], &first);
        let names: Vec<_> = next.iter().map(|app| app.name.as_str()).collect();
        assert_eq!(names, ["a", "b", "c"]);
    }

    #[test]
    fn a_pinned_app_stays_without_windows() {
        let pins = ["Chrome".to_string()];
        let closed = group(&[], &pins, &entries(), &[]);
        assert_eq!((closed.len(), closed[0].wins.len()), (1, 0));
        assert!(closed[0].pinned && closed[0].name == "Google Chrome");
        let open = group(
            &[win(1, r"C:\Apps\chrome.exe", None)],
            &pins,
            &entries(),
            &closed,
        );
        assert_eq!((open.len(), open[0].wins.len()), (1, 1));
    }

    #[test]
    fn a_click_puts_an_app_away_and_the_next_one_brings_it_back() {
        assert_eq!(click(&[], 7, &[]), Click::Launch);
        assert_eq!(click(&[(1, false)], 1, &[]), Click::Minimize(vec![1]));
        assert_eq!(
            click(&[(1, true)], 1, &[1]),
            Click::Show(vec![1]),
            "a minimised window can still count as the one in front"
        );
        assert_eq!(click(&[(1, false)], 9, &[]), Click::Show(vec![1]));
    }

    #[test]
    fn all_windows_of_an_app_go_and_come_together() {
        let open = [(1, false), (2, false), (3, true)];
        assert_eq!(click(&open, 2, &[]), Click::Minimize(vec![1, 2]));
        assert_eq!(click(&open, 9, &[]), Click::Show(vec![2, 1]), "front last");
        let away = [(3, true), (2, true), (1, true)];
        assert_eq!(click(&away, 9, &[1, 2, 8]), Click::Show(vec![2, 1]));
        assert_eq!(click(&away, 9, &[]), Click::Show(vec![3]));
    }

    #[test]
    fn first_pins_are_apps_that_exist() {
        assert_eq!(
            first_pins(&entries()),
            ["Chrome", "Microsoft.WindowsCalculator_x!App"]
        );
        assert!(first_pins(&[]).is_empty());
    }
}
