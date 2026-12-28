//! The shared settings page, with the start marks drawn by hand.
use super::kit::Ui;
use super::marks;
use super::model::Model;
use crate::core::bar::{manifest, StartMark};
use smooth_shapes::Rect;
use winz_glass::settings::{self, Page};

pub use winz_glass::settings::{toggled, WIDTH};

/// Paints from `scroll` on and returns how high all of it is.
pub fn paint(ui: &mut Ui, m: &Model, w: f32, scroll: f32) -> f32 {
    let page = Page {
        manifest: manifest(),
        values: &m.values,
        config: &m.config,
        synced: m.synced,
        hub: m.hub.is_some(),
    };
    settings::paint(ui, &page, w, scroll, Some(("startMark", &mark)))
}

fn mark(ui: &mut Ui, r: Rect, _setting: &str, key: &str, on: bool) -> bool {
    ui.card(r);
    if on {
        ui.p.stroke(r, 12.0, 2.0, ui.look.accent);
    }
    marks::draw(ui.p, StartMark::from_key(key), r, 28.0, 0.0, ui.look);
    true
}
