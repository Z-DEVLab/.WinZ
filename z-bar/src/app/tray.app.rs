//! The bar's own tray: icons of apps that live next to the clock.
use super::App;
use crate::core::tray::{Clicks, Id, Press};
use crate::platform::overlay::pointer;
use crate::platform::tray::{double_click_ms, owner, Icon, Tray};
use crate::platform::windows::foreground;
use crate::services::worker::Event;
use crate::ui::kit::{Act, Panel};
use crate::ui::model::TrayItem;
use smooth_compose::Bitmap;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;
use winz_shared::tf;

/// An app needs a moment to open its menu.
const MENU_COMES: Duration = Duration::from_secs(1);

pub struct TrayPart {
    tray: Option<Tray>,
    icons: Vec<Icon>,
    clicks: Clicks,
    since: Instant,
    /// The app that was clicked last, whose menu must stay above the pills.
    asked: Option<(u32, Instant)>,
}

impl TrayPart {
    pub fn new() -> Self {
        Self {
            tray: None,
            icons: Vec::new(),
            clicks: Clicks::default(),
            since: Instant::now(),
            asked: None,
        }
    }
}

impl App {
    /// Only once somebody wants it: when the taskbar is hidden or the panel opens.
    pub(super) fn listen_to_tray(&mut self) {
        if self.tray.tray.is_some() {
            return;
        }
        let out = self.out.clone();
        match Tray::start(move |icons| out.send(Event::Tray(icons))) {
            Ok(tray) => self.tray.tray = Some(tray),
            Err(err) => self.m.notice = Some(tf("Chưa đọc được khay hệ thống: {}", &[&err])),
        }
    }

    pub(super) fn take_tray(&mut self, icons: Vec<Icon>) {
        let items = icons
            .iter()
            .map(|icon| {
                let same = self.tray.icons.iter().zip(&self.m.tray);
                let known = same
                    .filter(|(old, _)| old.picture == icon.picture)
                    .find(|(old, _)| old.id.same(&icon.id))
                    .and_then(|(_, item)| item.picture.clone());
                TrayItem {
                    id: icon.id,
                    name: icon.name().to_string(),
                    more: icon.more(),
                    picture: known.or_else(|| {
                        let image = icon.picture.clone()?;
                        Some(Bitmap::new(image.w, image.h, image.bgra))
                    }),
                }
            })
            .collect();
        self.m.tray = items;
        self.tray.icons = icons;
        if self.open == Some(Panel::Tray) {
            self.fit_panel();
        }
    }

    pub(super) fn press_tray(&mut self, id: Id, right: bool) {
        let Some(icon) = self.tray.icons.iter().find(|icon| icon.id == id) else {
            return;
        };
        let press = if right {
            Press::Right
        } else {
            let now = self.tray.since.elapsed().as_millis() as u64;
            self.tray.clicks.left(id, now, double_click_ms())
        };
        let spot = self.spot_of_tray(id);
        let (x, y) = pointer();
        let inside = (spot.left..spot.right).contains(&x) && (spot.top..spot.bottom).contains(&y);
        // From the keyboard the pointer may be anywhere.
        let at = if inside {
            (x, y)
        } else {
            ((spot.left + spot.right) / 2, (spot.top + spot.bottom) / 2)
        };
        self.tray.asked = Some((owner(icon.id.win), Instant::now()));
        if let Some(tray) = &self.tray.tray {
            tray.press(icon, press, at, spot);
        }
    }

    /// Where an icon is on the screen, in physical pixels.
    fn spot_of_tray(&self, id: Id) -> RECT {
        let area = self.area();
        let panel = self.scene.panel_at;
        let hits = self.scene.page.iter().flat_map(|page| &page.hits);
        let hit = hits
            .filter(|hit| hit.act == Act::TrayIcon(id))
            .map(|hit| hit.rect.offset(panel.x, panel.y))
            .next()
            .unwrap_or(panel)
            .scale(self.scene.scale);
        RECT {
            left: area.left + hit.x.round() as i32,
            top: area.top + hit.y.round() as i32,
            right: area.left + hit.right().round() as i32,
            bottom: area.top + hit.bottom().round() as i32,
        }
    }

    /// The caption of the panel names what is under the pointer or has the focus.
    pub(super) fn name_tray(&mut self, hit: Option<usize>) {
        if self.open != Some(Panel::Tray) {
            return;
        }
        let page = self.scene.page.as_ref();
        let over = hit
            .and_then(|i| page?.hits.get(i))
            .and_then(|hit| match hit.act {
                Act::TrayIcon(id) => Some(id),
                _ => None,
            });
        if self.m.tray_over != over {
            self.m.tray_over = over;
            self.page_stale = true;
        }
    }

    /// Menus of tray icons lie next to the pills and must not end up under them.
    pub(super) fn may_rise(&mut self) -> bool {
        let Some((app, at)) = self.tray.asked else {
            return true;
        };
        if at.elapsed() < MENU_COMES || owner(foreground()) == app {
            return false;
        }
        self.tray.asked = None;
        true
    }
}
