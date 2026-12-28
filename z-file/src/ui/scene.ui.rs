//! What is in the window: five regions on one piece of glass, and smaller glass that floats over them.
use super::model::{Act, Hit, Model, Ui};
use super::{cards, list, nav, side, start, top};
use crate::core::geometry::{Frame as Places, RADIUS};
use crate::core::place::Place;
use smooth_compose::parts::{Caret, Frame};
use smooth_compose::{Backdrop, Gfx, Glass, GlassStyle, Layer, Painter, Shape};
use smooth_motion::Motion;
use smooth_shapes::color::Color;
use smooth_shapes::{rect, Rect};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::UI::Composition::ContainerVisual;
use windows_numerics::{Vector2, Vector3};
use winz_glass::look::Look;

const HOVER: Duration = Duration::from_millis(90);
const EDGE: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Top,
    Nav,
    Main,
    Side,
    Status,
}

const PARTS: [Part; 5] = [Part::Top, Part::Nav, Part::Main, Part::Side, Part::Status];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Over {
    Dock,
    Jobs,
    Card,
}

const OVERS: [Over; 3] = [Over::Dock, Over::Jobs, Over::Card];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Part(Part),
    Over(Over),
}

/// A painted area with things that can be clicked.
struct Sheet {
    root: ContainerVisual,
    hover: Frame,
    layer: Layer,
    hits: Vec<Hit>,
    caret: Option<Rect>,
    at: Rect,
}

impl Sheet {
    fn new(gfx: &Rc<Gfx>) -> Result<Self> {
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        root.SetClip(&c.CreateInsetClip()?)?;
        let hover = Frame::new(gfx, (8192.0, 8192.0), 0.0, Color::WHITE.alpha(0.1))?;
        let layer = gfx.layer()?;
        root.Children()?.InsertAtTop(&hover.visual)?;
        root.Children()?.InsertAtTop(&layer.visual)?;
        Ok(Self {
            root,
            hover,
            layer,
            hits: Vec::new(),
            caret: None,
            at: Rect::default(),
        })
    }

    fn paint(
        &mut self,
        m: &Model,
        size: (f32, f32),
        scale: f32,
        draw: impl FnOnce(&mut Ui),
    ) -> Result<()> {
        self.hits.clear();
        self.caret = None;
        let (hits, caret) = (&mut self.hits, &mut self.caret);
        self.layer.paint(size.0, size.1, scale, |p| {
            draw(&mut Ui {
                p,
                look: &m.look,
                hits,
                pictures: &mut Vec::new(),
                caret,
            });
        })
    }

    fn hit(&self, x: f32, y: f32) -> Option<usize> {
        let (x, y) = (x - self.at.x, y - self.at.y);
        self.hits.iter().rposition(|hit| hit.rect.contains(x, y))
    }
}

struct Float {
    glass: Glass,
    sheet: Sheet,
    radius: f32,
}

pub struct Scene {
    pub gfx: Rc<Gfx>,
    pub root: ContainerVisual,
    pub scale: f32,
    pub motion: Motion,
    pub size: (f32, f32),
    pub places: Places,
    /// Where Windows shows its layouts when the pointer rests there.
    pub maximize: Rect,
    pub nav_high: f32,
    pub start_high: f32,
    pub card_high: f32,
    glass: Glass,
    parts: Vec<Sheet>,
    floats: Vec<Float>,
    caret: Caret,
}

fn whole(r: Rect, scale: f32) -> Rect {
    let (x, y) = ((r.x * scale).round(), (r.y * scale).round());
    let (right, bottom) = ((r.right() * scale).round(), (r.bottom() * scale).round());
    rect(x, y, right - x, bottom - y)
}

fn v2(size: (f32, f32)) -> Vector2 {
    Vector2 {
        X: size.0,
        Y: size.1,
    }
}

impl Scene {
    pub fn new(gfx: &Rc<Gfx>, scale: f32) -> Result<Self> {
        let root = gfx.compositor.CreateContainerVisual()?;
        let glass = Glass::new(gfx, (1.0, 1.0))?;
        root.Children()?.InsertAtTop(&glass.root)?;
        let mut parts = Vec::new();
        for _ in PARTS {
            let sheet = Sheet::new(gfx)?;
            glass.content.Children()?.InsertAtTop(&sheet.root)?;
            parts.push(sheet);
        }
        let mut floats = Vec::new();
        for over in OVERS {
            let glass = Glass::new(gfx, (1.0, 1.0))?;
            glass.over()?;
            let sheet = Sheet::new(gfx)?;
            glass.content.Children()?.InsertAtTop(&sheet.root)?;
            root.Children()?.InsertAtTop(&glass.root)?;
            let radius = if over == Over::Dock { 17.0 } else { 16.0 };
            floats.push(Float {
                glass,
                sheet,
                radius,
            });
        }
        let caret = Caret::new(gfx, Color::WHITE)?;
        caret.visual.SetIsVisible(false)?;
        root.Children()?.InsertAtTop(&caret.visual)?;
        Ok(Self {
            gfx: gfx.clone(),
            root,
            scale,
            motion: Motion::default(),
            size: (0.0, 0.0),
            places: Places::default(),
            maximize: Rect::default(),
            nav_high: 0.0,
            start_high: 0.0,
            card_high: 0.0,
            glass,
            parts,
            floats,
            caret,
        })
    }

    pub fn dress(&mut self, look: &Look, live: bool) -> Result<()> {
        let backdrop = if live {
            Backdrop::Live
        } else {
            Backdrop::Solid
        };
        let style = GlassStyle::new(&self.gfx, backdrop, self.scale, look.shadow)?;
        self.glass.style(&style, &look.panel)?;
        for float in &self.floats {
            float.glass.style(&style, &look.panel)?;
            float.sheet.hover.color(&self.gfx, look.hover)?;
        }
        for part in &self.parts {
            part.hover.color(&self.gfx, look.hover)?;
        }
        let kids = self.root.Children()?;
        kids.Remove(&self.caret.visual)?;
        self.caret = Caret::new(&self.gfx, look.accent)?;
        self.caret.visual.SetIsVisible(false)?;
        kids.InsertAtTop(&self.caret.visual)
    }

    /// `size` in physical pixels.
    pub fn resize(&mut self, size: (f32, f32), zoomed: bool, preview: bool) -> Result<()> {
        self.size = (size.0 / self.scale, size.1 / self.scale);
        self.places = Places::of(self.size.0, self.size.1, preview);
        self.root.SetSize(v2(size))?;
        self.glass.resize_overlay(size.0, size.1)?;
        let radius = if zoomed { 0.0 } else { RADIUS * self.scale };
        let shape = Shape {
            rect: rect(0.0, 0.0, size.0, size.1),
            radius,
        };
        self.glass.move_to(shape, None)?;
        self.glass.show()?;
        for float in &self.floats {
            float.glass.resize_overlay(size.0, size.1)?;
        }
        for (part, sheet) in PARTS.into_iter().zip(&mut self.parts) {
            let at = match part {
                Part::Top => self.places.top,
                Part::Nav => self.places.nav,
                Part::Main => self.places.main,
                Part::Side => self.places.side,
                Part::Status => self.places.status,
            };
            sheet.at = at;
            let px = whole(at, self.scale);
            sheet.root.SetIsVisible(at.w > 0.0 && at.h > 0.0)?;
            sheet.root.SetSize(v2((px.w, px.h)))?;
            sheet.root.SetOffset(Vector3 {
                X: px.x,
                Y: px.y,
                Z: 0.0,
            })?;
        }
        Ok(())
    }

    pub fn paint(&mut self, part: Part, m: &Model) -> Result<()> {
        let scale = self.scale;
        let sheet = &mut self.parts[part as usize];
        let (w, h) = (sheet.at.w, sheet.at.h);
        if w <= 0.0 || h <= 0.0 {
            sheet.hits.clear();
            return Ok(());
        }
        let mut told = 0.0;
        let mut maximize = self.maximize;
        sheet.paint(m, (w, h), scale, |ui| match part {
            Part::Top => maximize = top::paint(ui, m, w),
            Part::Nav => told = nav::paint(ui, m, w, m.nav_scroll),
            Part::Main if m.here().place == Place::Home => {
                told = start::paint(ui, m, w, m.here().scroll);
            }
            Part::Main => list::paint(ui, m, w, h),
            Part::Side => side::preview(ui, m, w, h),
            Part::Status => side::status(ui, m, w, h),
        })?;
        self.maximize = maximize;
        match part {
            Part::Nav => self.nav_high = told,
            Part::Main => self.start_high = told,
            _ => {}
        }
        Ok(())
    }

    pub fn place_caret(&self, m: &Model) -> Result<()> {
        let at = self
            .parts
            .iter()
            .find_map(|part| Some(part.caret?.offset(part.at.x, part.at.y)))
            .filter(|_| m.typing.is_some());
        match at {
            Some(at) => self.caret.place(at.scale(self.scale)),
            None => self.caret.visual.SetIsVisible(false),
        }
    }

    /// The bar with the actions rises when there is something to do.
    pub fn dock(&mut self, m: &Model) -> Result<()> {
        let shared = self.gfx.shared.clone();
        let measure =
            move |s: &str, size: f32, weight: u16| shared.measure(s, size, weight, None).0;
        let main = self.places.main;
        let busy = m.typing.is_some() && m.here().picks.is_empty();
        let wanted =
            cards::dock_width(&measure, m, main.w - 2.0 * EDGE).filter(|_| !busy && main.h > 160.0);
        let float = &mut self.floats[Over::Dock as usize];
        let Some((w, short)) = wanted else {
            if float.glass.visible() {
                float.sheet.hits.clear();
                float.glass.pop_out(self.motion.content_out())?;
            }
            return Ok(());
        };
        let at = rect(
            main.x + (main.w - w) / 2.0,
            main.bottom() - cards::DOCK_H - 14.0,
            w,
            cards::DOCK_H,
        );
        let from = at.offset(0.0, 26.0);
        self.lift(Over::Dock, at, from, m, |ui| cards::dock(ui, m, short))
    }

    pub fn jobs(&mut self, m: &Model) -> Result<()> {
        if m.jobs.is_empty() {
            return self.lower(Over::Jobs);
        }
        let h = m.jobs.len() as f32 * cards::JOB_H;
        let w = cards::JOBS_W.min(self.size.0 - 2.0 * EDGE);
        let at = rect(
            self.size.0 - w - 16.0,
            self.places.status.y - h - 14.0,
            w,
            h,
        );
        let from = at.offset(0.0, 20.0);
        self.lift(Over::Jobs, at, from, m, |ui| cards::jobs(ui, m, w))
    }

    /// How large the open card is and where it goes. `at` is the point it belongs to.
    pub fn card(&mut self, m: &Model, at: Option<(f32, f32)>) -> Result<()> {
        let Some(card) = &m.card else {
            return self.lower(Over::Card);
        };
        let w = cards::width(card).min(self.size.0 - 2.0 * EDGE);
        let mut high = 0.0;
        let (mut hits, mut caret) = (Vec::new(), None);
        self.gfx.offscreen(1, 1, 1.0, |p: &mut Painter| {
            let mut ui = Ui {
                p,
                look: &m.look,
                hits: &mut hits,
                pictures: &mut Vec::new(),
                caret: &mut caret,
            };
            high = cards::paint(&mut ui, m, w);
        })?;
        self.card_high = high;
        let h = high.min(self.size.1 - 2.0 * EDGE);
        let (x, y) = at.unwrap_or(((self.size.0 - w) / 2.0, (self.size.1 - h) * 0.4));
        let place = rect(
            x.clamp(EDGE, self.size.0 - w - EDGE),
            y.clamp(EDGE, self.size.1 - h - EDGE),
            w,
            h,
        );
        self.lift(Over::Card, place, place, m, |ui| {
            cards::paint(ui, m, w);
        })
    }

    fn lower(&mut self, over: Over) -> Result<()> {
        let float = &mut self.floats[over as usize];
        if float.glass.visible() {
            float.sheet.hits.clear();
            float.glass.pop_out(self.motion.content_out())?;
        }
        Ok(())
    }

    fn lift(
        &mut self,
        over: Over,
        at: Rect,
        from: Rect,
        m: &Model,
        draw: impl FnOnce(&mut Ui),
    ) -> Result<()> {
        let (scale, motion) = (self.scale, self.motion);
        let float = &mut self.floats[over as usize];
        let px = whole(at, scale);
        let radius = float.radius * scale;
        let shape = |rect| Shape { rect, radius };
        if float.glass.visible() {
            float.glass.move_to(shape(px), motion.follow())?;
        } else {
            float.sheet.hover.hide(Duration::ZERO)?;
            float.glass.move_to(shape(whole(from, scale)), None)?;
            float.glass.pop_in((px.cx(), px.cy()), motion.popover())?;
            float.glass.move_to(shape(px), motion.follow())?;
        }
        float.glass.pin(&float.sheet.root, px.w, px.h)?;
        float.sheet.at = at;
        float.sheet.paint(m, (at.w, at.h), scale, draw)
    }

    fn sheet(&self, spot: Spot) -> &Sheet {
        match spot {
            Spot::Part(part) => &self.parts[part as usize],
            Spot::Over(over) => &self.floats[over as usize].sheet,
        }
    }

    /// What is on top at this point.
    pub fn spot(&self, x: f32, y: f32) -> Option<Spot> {
        for over in OVERS.into_iter().rev() {
            let float = &self.floats[over as usize];
            if float.glass.visible() && float.sheet.at.contains(x, y) {
                return Some(Spot::Over(over));
            }
        }
        PARTS
            .into_iter()
            .find(|part| self.parts[*part as usize].at.contains(x, y))
            .map(Spot::Part)
    }

    pub fn find(&self, x: f32, y: f32) -> Option<(Spot, usize)> {
        let spot = self.spot(x, y)?;
        Some((spot, self.sheet(spot).hit(x, y)?))
    }
    pub fn act(&self, at: (Spot, usize)) -> Option<&Hit> {
        self.sheet(at.0).hits.get(at.1)
    }
    /// The same point, seen from the region.
    pub fn local(&self, part: Part, x: f32, y: f32) -> (f32, f32) {
        let at = self.parts[part as usize].at;
        (x - at.x, y - at.y)
    }
    /// Where something that can be clicked is in the window.
    pub fn where_is(&self, act: &Act) -> Option<Rect> {
        self.parts.iter().find_map(|part| {
            let hit = part.hits.iter().find(|hit| hit.act == *act)?;
            Some(hit.rect.offset(part.at.x, part.at.y))
        })
    }

    /// Light up what is under the pointer.
    pub fn hover(&self, at: Option<(Spot, usize)>) -> Result<()> {
        let on = self.motion.feedback();
        let sheets = PARTS
            .into_iter()
            .map(Spot::Part)
            .chain(OVERS.into_iter().map(Spot::Over));
        for spot in sheets {
            let sheet = self.sheet(spot);
            let hit = at
                .filter(|(which, _)| *which == spot)
                .and_then(|(_, i)| sheet.hits.get(i));
            match hit {
                Some(hit) => {
                    let r = hit.rect.scale(self.scale);
                    // While scrolling the light stays with the pointer instead of gliding after it.
                    sheet.hover.go(r, hit.radius * self.scale, on, HOVER)?;
                }
                None => sheet.hover.hide(HOVER)?,
            }
        }
        Ok(())
    }

    /// Finishes what is on its way out. Returns when to come back.
    pub fn tick(&self, now: Instant) -> Option<Instant> {
        self.floats
            .iter()
            .filter_map(|float| float.glass.tick(now).ok().flatten())
            .min()
    }
}
