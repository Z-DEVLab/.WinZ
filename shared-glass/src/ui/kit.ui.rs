//! The controls all native WinZ apps are drawn with.
use crate::look::Look;
use smooth_compose::{Align, Painter, TextStyle};
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};

pub const SEARCH: &str = "M11 4.5a6.5 6.5 0 1 0 0 13a6.5 6.5 0 1 0 0-13M16 16l4.5 4.5";

#[derive(Debug, Clone, PartialEq)]
pub struct Hit<A> {
    pub rect: Rect,
    pub radius: f32,
    pub act: A,
    /// For the right button.
    pub alt: Option<A>,
    /// Pulling along this changes a value.
    pub track: Option<Rect>,
}

pub struct Ui<'a, 'p, A> {
    pub p: &'a mut Painter<'p>,
    pub look: &'a Look,
    pub hits: &'a mut Vec<Hit<A>>,
    /// Live pictures of windows, laid over the panel afterwards.
    pub pictures: &'a mut Vec<(isize, Rect)>,
    /// Where typed text ends.
    pub caret: &'a mut Option<Rect>,
}

impl<A: Clone> Ui<'_, '_, A> {
    fn write(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color, align: Align) {
        let style = TextStyle {
            size,
            weight,
            align,
            color,
            wrap: false,
        };
        self.p.text(s, r, style);
    }
    pub fn text(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.write(s, r, size, weight, color, Align::Left);
    }
    pub fn center(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.write(s, r, size, weight, color, Align::Center);
    }
    pub fn right(&self, s: &str, r: Rect, size: f32, weight: u16, color: Color) {
        self.write(s, r, size, weight, color, Align::Right);
    }
    pub fn width(&self, s: &str, size: f32, weight: u16) -> f32 {
        self.p.measure(s, size, weight).ceil()
    }
    pub fn glyph(&self, path: &'static str, r: Rect, size: f32, color: Color) {
        self.p.glyph(path, r, size, 1.8, color);
    }
    /// Stands out of the panel: lighter at the top, with a fine edge.
    pub fn raised(&self, r: Rect, radius: f32) {
        let fill = self.look.fill;
        let stops = [
            (0.0, fill.alpha((fill.a * 1.5).min(1.0))),
            (1.0, fill.alpha(fill.a * 0.75)),
        ];
        self.p.fill_gradient(r, radius, &stops, false);
        self.p.stroke(r, radius, 1.0, self.look.shine);
    }
    pub fn card(&self, r: Rect) {
        self.raised(r, 12.0);
    }
    /// Let into the panel: fields, lists and tracks.
    pub fn well(&self, r: Rect, radius: f32) {
        self.p.fill(r, radius, self.look.well);
        self.p
            .stroke(r, radius, 1.0, self.look.line.alpha(self.look.line.a * 0.6));
    }
    /// The dark strip at the top of a panel, with a line below it.
    pub fn header(&self, w: f32, h: f32) {
        self.p.fill(rect(0.0, 0.0, w, h), 0.0, self.look.deep);
        self.line(rect(0.0, h - 1.0, w, 1.0));
    }
    pub fn footer(&self, r: Rect) {
        self.p.fill(r, 0.0, self.look.deep);
        self.line(rect(r.x, r.y, r.w, 1.0));
    }
    /// What has scrolled under the header cannot be clicked.
    pub fn cut_hits(&mut self, from: usize, top: f32) {
        for hit in &mut self.hits[from..] {
            let y = hit.rect.y.max(top);
            hit.rect.h = (hit.rect.bottom() - y).max(0.0);
            hit.rect.y = y;
        }
        let mut i = 0;
        self.hits.retain(|hit| {
            i += 1;
            i <= from || hit.rect.h > 8.0
        });
    }
    pub fn line(&self, r: Rect) {
        self.p.fill(r, 0.0, self.look.line);
    }
    pub fn hit(&mut self, rect: Rect, radius: f32, act: A) -> &mut Hit<A> {
        self.hits.push(Hit {
            rect,
            radius,
            act,
            alt: None,
            track: None,
        });
        let last = self.hits.len() - 1;
        &mut self.hits[last]
    }

    pub fn button(&mut self, r: Rect, label: &str, act: A) {
        self.card(r);
        self.center(label, r, 13.0, 400, self.look.text);
        self.hit(r, 12.0, act);
    }

    /// Options side by side; more than one may be on.
    pub fn segments(&mut self, r: Rect, options: &[(&str, bool, A)]) {
        self.well(r, 11.0);
        let cells = r.inset(3.0, 3.0).columns(options.len(), 3.0);
        for (cell, (label, on, act)) in cells.into_iter().zip(options) {
            let color = if *on {
                self.p.fill(cell, 8.0, self.look.accent);
                self.look.on_accent
            } else {
                self.look.text
            };
            self.center(label, cell, 13.0, if *on { 600 } else { 400 }, color);
            self.hit(cell, 8.0, act.clone());
        }
    }

    pub fn switch(&self, right: f32, y: f32, on: bool) {
        let r = rect(right - 42.0, y - 12.0, 42.0, 24.0);
        let back = if on { self.look.accent } else { self.look.line };
        self.p.fill(r, 8.0, back);
        let x = if on { r.right() - 21.0 } else { r.x + 3.0 };
        let knob = if on {
            self.look.on_accent
        } else {
            self.look.dim
        };
        self.p.fill(rect(x, r.y + 3.0, 18.0, 18.0), 6.0, knob);
    }

    /// A row with a name, an explanation and a switch.
    pub fn switch_row(&mut self, r: Rect, name: &str, hint: &str, on: bool, act: A) {
        self.card(r);
        let words = rect(r.x + 12.0, r.y + 8.0, r.w - 80.0, 18.0);
        self.text(name, words, 13.0, 600, self.look.text);
        self.text(hint, words.offset(0.0, 18.0), 12.0, 400, self.look.dim);
        self.switch(r.right() - 12.0, r.cy(), on);
        self.hit(r, 12.0, act);
    }

    pub fn slider(&mut self, r: Rect, icon: &'static str, on_icon: Option<A>, value: f32, act: A) {
        self.card(r);
        let spot = rect(r.x + 4.0, r.y + 4.0, 36.0, r.h - 8.0);
        self.glyph(icon, spot, 19.0, self.look.text);
        if let Some(act) = on_icon {
            self.hit(spot, 9.0, act);
        }
        let track = rect(r.x + 46.0, r.cy() - 3.0, r.w - 46.0 - 64.0, 6.0);
        self.p.fill(track, 3.0, self.look.line);
        let x = track.x + track.w * value.clamp(0.0, 1.0);
        self.p.fill(
            rect(track.x, track.y, x - track.x, 6.0),
            3.0,
            self.look.accent,
        );
        self.p.circle(x, r.cy(), 8.0, self.look.accent);
        self.p.circle(x, r.cy(), 3.0, self.look.on_accent);
        let label = format!("{:.0}%", value * 100.0);
        let place = rect(r.right() - 52.0, r.y, 40.0, r.h);
        self.right(&label, place, 13.0, 400, self.look.text);
        let grab = rect(track.x - 8.0, r.y + 4.0, track.w + 16.0, r.h - 8.0);
        self.hit(grab, 9.0, act).track = Some(track);
    }

    /// A box for a few words. The one with the keyboard has a frame and shows where they end.
    pub fn entry(&mut self, r: Rect, value: &str, hint: &str, on: bool) {
        self.well(r, 10.0);
        if on {
            self.p.stroke(r, 10.0, 1.5, self.look.accent.alpha(0.7));
        }
        let words = r.inset(12.0, 0.0);
        if value.is_empty() {
            self.text(hint, words, 14.0, 400, self.look.faint);
        } else {
            self.text(value, words, 14.0, 400, self.look.text);
        }
        if on {
            let end = self.p.measure(value, 14.0, 400).min(words.w - 2.0);
            *self.caret = Some(rect(words.x + end + 1.0, r.cy() - 9.0, 1.5, 18.0));
        }
    }

    pub fn field(&mut self, r: Rect, value: &str, hint: &str, strong: bool) {
        self.well(r, if strong { 12.0 } else { 10.0 });
        if strong {
            let edge = self.look.accent.alpha(0.6);
            self.p.stroke(r, 12.0, 1.0, edge);
        }
        let size = if strong { 15.0 } else { 13.0 };
        let icon = rect(r.x + 10.0, r.y, 20.0, r.h);
        let color = if strong {
            self.look.accent
        } else {
            self.look.dim
        };
        self.p.glyph(SEARCH, icon, size + 3.0, 2.2, color);
        let words = rect(
            icon.right() + 10.0,
            r.y,
            r.right() - icon.right() - 22.0,
            r.h,
        );
        if value.is_empty() {
            self.text(hint, words, size, 400, self.look.faint);
        } else {
            self.p.clip(words);
            let over = (self.width(value, size, 400) - words.w + 4.0).max(0.0);
            let shifted = rect(words.x - over, words.y, words.w + over + 200.0, words.h);
            self.text(value, shifted, size, 400, self.look.text);
            self.p.unclip();
        }
        let end = self.p.measure(value, size, 400).min(words.w - 4.0);
        *self.caret = Some(rect(words.x + end + 1.0, r.cy() - 9.0, 1.5, 18.0));
    }
}
