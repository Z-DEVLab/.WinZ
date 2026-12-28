//! What is on the screen: three pills of glass and one panel that grows out of them.
use super::kit::{Act, Hit, Panel, Ui};
use super::model::Model;
use super::pills::{self, Item};
use super::{
    marks, panel_day, panel_quick, panel_settings, panel_start, panel_tasks, panel_tray,
    panel_window,
};
use crate::core::layout::{PillId, Placed};
use crate::core::look::Look;
use smooth_compose::glass::{fade, scale as grow};
use smooth_compose::parts::{glide, Caret, Frame};
use smooth_compose::{Align, Backdrop, Gfx, Glass, GlassStyle, Layer, Shape, TextStyle, Thumbs};
use smooth_motion::{Motion, Spring};
use smooth_shapes::{rect, Rect};
use std::rc::Rc;
use std::time::{Duration, Instant};
use windows::core::Result;
use windows::UI::Composition::ContainerVisual;
use windows_numerics::{Vector2, Vector3};

const HOVER: Duration = Duration::from_millis(110);
/// Pictures of windows lie above all glass, so they wait until the panel has arrived.
const PICTURES_AFTER: Duration = Duration::from_millis(230);
const GONE_AFTER: Duration = Duration::from_millis(300);

pub struct AppIcon {
    key: String,
    layer: Layer,
    painted: Option<(usize, bool)>,
}

pub struct Pill {
    pub glass: Glass,
    pub placed: Placed,
    pub hits: Vec<Hit>,
    body: ContainerVisual,
    hover: Frame,
    base: Layer,
    icons: Vec<AppIcon>,
    mark: Option<Layer>,
    items: Vec<Item>,
    size: (f32, f32),
}

pub struct Page {
    pub kind: Panel,
    pub hits: Vec<Hit>,
    pub size: (f32, f32),
    pub full: f32,
    root: ContainerVisual,
    hover: Frame,
    base: Layer,
    focus: Frame,
    caret: Caret,
    pictures: Vec<(isize, Rect)>,
}

pub struct Scene {
    pub gfx: Rc<Gfx>,
    pub root: ContainerVisual,
    pub scale: f32,
    pub motion: Motion,
    pub pills: Vec<Pill>,
    pub page: Option<Page>,
    pub panel_at: Rect,
    area: (f32, f32),
    panel: Glass,
    leaving: Vec<(Page, Instant)>,
    panel_gone: Option<Instant>,
    thumbs: Thumbs,
    pictures_at: Option<Instant>,
    lifted: Option<String>,
}

fn whole(r: Rect, scale: f32) -> Rect {
    let r = r.scale(scale);
    rect(r.x.round(), r.y.round(), r.w.round(), r.h.round())
}

fn draw(ui: &mut Ui, m: &Model, kind: Panel, w: f32, h: f32, full: f32) -> f32 {
    match kind {
        Panel::Start => panel_start::paint(ui, m, w, h),
        Panel::Tasks => panel_tasks::paint(ui, m, w, h),
        Panel::Quick => return panel_quick::paint(ui, m, w),
        Panel::Day => return panel_day::paint(ui, m, w),
        Panel::Tray => return panel_tray::paint(ui, m, w),
        Panel::Settings => {
            let shift = m.scroll_by(full - h);
            return panel_settings::paint(ui, m, w, shift);
        }
        Panel::Window => {
            if let Some(app) = m.panel_app() {
                return panel_window::paint(ui, m, app, w);
            }
        }
    }
    h
}

impl Scene {
    /// `area` in physical pixels; `window` is the one that shows all this.
    pub fn new(
        gfx: &Rc<Gfx>,
        window: isize,
        area: (f32, f32),
        scale: f32,
        look: &Look,
    ) -> Result<Self> {
        let c = &gfx.compositor;
        let root = c.CreateContainerVisual()?;
        root.SetSize(Vector2 {
            X: area.0,
            Y: area.1,
        })?;
        let panel = Glass::new(gfx, area)?;
        root.Children()?.InsertAtTop(&panel.root)?;
        let mut pills = Vec::new();
        for _ in PillId::ALL {
            let glass = Glass::new(gfx, area)?;
            let body = c.CreateContainerVisual()?;
            let hover = Frame::new(gfx, (4096.0, 4096.0), 0.0, look.hover)?;
            let base = gfx.layer()?;
            body.Children()?.InsertAtTop(&hover.visual)?;
            body.Children()?.InsertAtTop(&base.visual)?;
            glass.content.Children()?.InsertAtTop(&body)?;
            root.Children()?.InsertAtTop(&glass.root)?;
            pills.push(Pill {
                glass,
                placed: Placed {
                    rect: Rect::default(),
                    edge: crate::core::bar::Edge::Bottom,
                },
                hits: Vec::new(),
                body,
                hover,
                base,
                icons: Vec::new(),
                mark: None,
                items: Vec::new(),
                size: (0.0, 0.0),
            });
        }
        Ok(Self {
            gfx: gfx.clone(),
            root,
            scale,
            motion: Motion::default(),
            pills,
            page: None,
            panel_at: Rect::default(),
            area,
            panel,
            leaving: Vec::new(),
            panel_gone: None,
            thumbs: Thumbs::new(window),
            pictures_at: None,
            lifted: None,
        })
    }

    pub fn dress(&mut self, look: &Look, live: bool) -> Result<()> {
        let backdrop = if live {
            Backdrop::Live
        } else {
            Backdrop::Solid
        };
        let style = GlassStyle::new(&self.gfx, backdrop, self.scale, look.shadow)?;
        self.panel.style(&style, &look.panel)?;
        for pill in &mut self.pills {
            pill.glass.style(&style, &look.bar)?;
            pill.hover.color(&self.gfx, look.hover)?;
            pill.items.clear();
            pill.icons.iter_mut().for_each(|icon| icon.painted = None);
        }
        if let Some(page) = &self.page {
            page.hover.color(&self.gfx, look.hover)?;
            page.focus.color(&self.gfx, look.accent)?;
        }
        Ok(())
    }

    /// Bring one pill up to date. Nothing is painted when it looks the same as before.
    pub fn set_pill(
        &mut self,
        i: usize,
        items: Vec<Item>,
        placed: Placed,
        m: &Model,
        on: Option<Spring>,
    ) -> Result<()> {
        let scale = self.scale;
        let motion = self.motion;
        let gfx = self.gfx.clone();
        let pill = &mut self.pills[i];
        let at = whole(placed.rect, scale);
        let size = (placed.rect.w, placed.rect.h);
        let upright = placed.vertical();
        let first = !pill.glass.visible();
        let turned = pill.placed.vertical() != upright;
        if pill.size != size {
            pill.size = size;
            pill.glass.pin(&pill.body, at.w, at.h)?;
        }
        pill.placed = placed;
        let shape = Shape {
            rect: at,
            radius: m.bar.radius() * scale,
        };
        if first {
            pill.glass.move_to(shape, None)?;
            pill.glass
                .pop_in((at.cx(), at.bottom()), motion.popover())?;
        } else {
            pill.glass.move_to(shape, on)?;
        }
        if pill.items == items && !turned && !pill.base.stale() {
            return Ok(());
        }
        let (mut hits, mut pictures, mut caret) = (Vec::new(), Vec::new(), None);
        let mut places = Vec::new();
        pill.base.paint(size.0, size.1, scale, |p| {
            let mut ui = Ui {
                p,
                look: &m.look,
                hits: &mut hits,
                pictures: &mut pictures,
                caret: &mut caret,
            };
            places = pills::paint(&mut ui, m, &items, upright);
        })?;
        pill.hits = hits;
        pill.items = items;
        pill.place_icons(&gfx, m, &places, scale, motion)
    }

    /// An icon has arrived.
    pub fn refresh_icons(&mut self, m: &Model) -> Result<()> {
        for pill in &mut self.pills {
            for icon in &mut pill.icons {
                icon.paint(m, self.scale)?;
            }
        }
        Ok(())
    }

    pub fn paint_mark(&self, m: &Model, t: f32) -> Result<()> {
        for pill in &self.pills {
            if let Some(layer) = &pill.mark {
                layer.paint(40.0, 40.0, self.scale, |p| {
                    marks::draw(p, m.bar.mark, p.area(), 25.0, t, &m.look);
                })?;
            }
        }
        Ok(())
    }

    /// Bring a pill to the front of the others.
    pub fn raise(&self, i: usize) -> Result<()> {
        let kids = self.root.Children()?;
        kids.Remove(&self.pills[i].glass.root)?;
        kids.InsertAtTop(&self.pills[i].glass.root)
    }

    /// Light up what is under the pointer.
    pub fn hover(&mut self, pill: Option<(usize, usize)>, page: Option<usize>) -> Result<()> {
        let on = self.motion.feedback();
        let scale = self.scale;
        let mut lifted = None;
        for (i, p) in self.pills.iter().enumerate() {
            match pill
                .filter(|(which, _)| *which == i)
                .and_then(|(_, hit)| p.hits.get(hit))
            {
                Some(hit) => {
                    p.hover
                        .go(hit.rect.scale(scale), hit.radius * scale, on, HOVER)?;
                    lifted = match &hit.act {
                        Act::App(key) => Some(key.clone()),
                        _ => None,
                    };
                }
                None => p.hover.hide(HOVER)?,
            }
        }
        if let Some(p) = &self.page {
            match page.and_then(|hit| p.hits.get(hit)) {
                Some(hit) if hit.track.is_none() => {
                    p.hover
                        .go(hit.rect.scale(scale), hit.radius * scale, on, HOVER)?;
                }
                _ => p.hover.hide(HOVER)?,
            }
        }
        if self.lifted != lifted {
            for (key, up) in [(self.lifted.take(), false), (lifted.clone(), true)] {
                let Some(key) = key else { continue };
                for icon in self
                    .pills
                    .iter()
                    .flat_map(|p| &p.icons)
                    .filter(|i| i.key == key)
                {
                    let to = if up { 1.15 } else { 1.0 };
                    grow(
                        &icon.layer.visual,
                        None,
                        to,
                        self.motion.follow(),
                        Duration::ZERO,
                    )?;
                }
            }
            self.lifted = lifted;
        }
        Ok(())
    }

    /// A click on an app answers at once, even when the app itself takes its time.
    pub fn hop(&self, key: &str) -> Result<()> {
        for icon in self
            .pills
            .iter()
            .flat_map(|p| &p.icons)
            .filter(|i| i.key == key)
        {
            grow(
                &icon.layer.visual,
                Some(0.82),
                1.0,
                self.motion.bounce(),
                Duration::ZERO,
            )?;
        }
        Ok(())
    }

    pub fn focus(&self, hit: Option<usize>) -> Result<()> {
        let Some(page) = &self.page else {
            return Ok(());
        };
        match hit.and_then(|i| page.hits.get(i)) {
            Some(hit) => {
                let r = hit.rect.inset(-1.0, -1.0).scale(self.scale);
                let radius = (hit.radius + 1.0) * self.scale;
                page.focus.go(r, radius, self.motion.follow(), HOVER)
            }
            None => page.focus.hide(HOVER),
        }
    }

    /// How big a panel wants to be.
    pub fn measure(&self, kind: Panel, m: &Model, most: (f32, f32)) -> Result<(f32, f32, f32)> {
        let w = match kind {
            Panel::Start => panel_start::WIDTH,
            Panel::Quick => panel_quick::WIDTH,
            Panel::Day => panel_day::WIDTH,
            Panel::Tray => panel_tray::WIDTH,
            Panel::Settings => panel_settings::WIDTH,
            Panel::Tasks => panel_tasks::WIDTH,
            Panel::Window => panel_window::width(m.panel_app()),
        }
        .min(most.0);
        let h = match kind {
            Panel::Start => panel_start::HEIGHT,
            Panel::Tasks => panel_tasks::HEIGHT,
            _ => {
                let mut high = 0.0;
                let (mut hits, mut pictures, mut caret) = (Vec::new(), Vec::new(), None);
                self.gfx.offscreen(1, 1, 1.0, |p| {
                    let mut ui = Ui {
                        p,
                        look: &m.look,
                        hits: &mut hits,
                        pictures: &mut pictures,
                        caret: &mut caret,
                    };
                    high = draw(&mut ui, m, kind, w, f32::MAX, 0.0);
                })?;
                high.ceil()
            }
        };
        Ok((w, h.min(most.1), h))
    }

    /// `from` is the pill, `to` the final place, `anchor` the edge the panel grows from.
    pub fn open(
        &mut self,
        kind: Panel,
        from: Rect,
        to: Rect,
        full: f32,
        anchor: (f32, f32),
        m: &Model,
    ) -> Result<()> {
        let radius = m.bar.radius() * self.scale;
        let was_open = self.page.is_some();
        self.drop_page();
        self.panel_gone = None;
        self.panel.set_anchor(anchor.0, anchor.1)?;
        if !was_open {
            let shape = Shape {
                rect: whole(from, self.scale),
                radius,
            };
            self.panel.move_to(shape, None)?;
        }
        self.panel.show()?;

        let c = &self.gfx.compositor;
        let root = c.CreateContainerVisual()?;
        let room = (to.w * self.scale + 8.0, to.h * self.scale + 8.0);
        let hover = Frame::new(&self.gfx, room, 0.0, m.look.hover)?;
        let focus = Frame::new(&self.gfx, room, 2.0, m.look.accent)?;
        let base = self.gfx.layer()?;
        let caret = Caret::new(&self.gfx, m.look.accent)?;
        let kids = root.Children()?;
        kids.InsertAtTop(&hover.visual)?;
        kids.InsertAtTop(&base.visual)?;
        kids.InsertAtTop(&focus.visual)?;
        kids.InsertAtTop(&caret.visual)?;
        self.panel.content.Children()?.InsertAtTop(&root)?;
        self.page = Some(Page {
            kind,
            hits: Vec::new(),
            size: (0.0, 0.0),
            full,
            root,
            hover,
            base,
            focus,
            caret,
            pictures: Vec::new(),
        });
        self.resize(to, full, m)?;
        if let Some(page) = &self.page {
            fade(
                &page.root,
                Some(0.0),
                1.0,
                self.motion.content_in(),
                Duration::ZERO,
            )?;
        }
        Ok(())
    }

    /// Same page, other size or place.
    pub fn resize(&mut self, to: Rect, full: f32, m: &Model) -> Result<()> {
        self.panel_at = to;
        let at = whole(to, self.scale);
        let Some(page) = &mut self.page else {
            return Ok(());
        };
        page.full = full;
        if page.size != (to.w, to.h) {
            page.size = (to.w, to.h);
            self.panel.pin(&page.root, at.w, at.h)?;
            let room = Vector2 {
                X: at.w + 8.0,
                Y: at.h + 8.0,
            };
            page.hover.visual.SetSize(room)?;
            page.focus.visual.SetSize(room)?;
        }
        let shape = Shape {
            rect: at,
            radius: m.bar.radius() * self.scale,
        };
        self.panel.move_to(shape, self.motion.panel())?;
        self.paint_page(m)
    }

    pub fn paint_page(&mut self, m: &Model) -> Result<()> {
        let scale = self.scale;
        let Some(page) = &mut self.page else {
            return Ok(());
        };
        let (w, h) = page.size;
        let (mut hits, mut pictures, mut caret) = (Vec::new(), Vec::new(), None);
        let (kind, full) = (page.kind, page.full);
        page.base.paint(w, h, scale, |p| {
            let mut ui = Ui {
                p,
                look: &m.look,
                hits: &mut hits,
                pictures: &mut pictures,
                caret: &mut caret,
            };
            draw(&mut ui, m, kind, w, h, full);
        })?;
        page.hits = hits;
        match caret {
            Some(at) => page.caret.place(at.scale(scale))?,
            None => page.caret.visual.SetIsVisible(false)?,
        }
        if page.pictures != pictures {
            page.pictures = pictures;
            self.pictures_at = Some(Instant::now() + PICTURES_AFTER);
            if page.pictures.is_empty() {
                self.thumbs.clear();
            }
        }
        Ok(())
    }

    fn drop_page(&mut self) {
        self.thumbs.clear();
        self.pictures_at = None;
        if let Some(page) = self.page.take() {
            let time = self.motion.content_out();
            let _ = fade(&page.root, None, 0.0, time, Duration::ZERO);
            self.leaving.push((page, Instant::now() + time));
        }
    }

    /// Back into the pill it came from.
    pub fn close(&mut self, into: Rect, anchor: (f32, f32), radius: f32) -> Result<()> {
        if self.page.is_none() {
            return Ok(());
        }
        self.drop_page();
        self.panel.set_anchor(anchor.0, anchor.1)?;
        let shape = Shape {
            rect: whole(into, self.scale),
            radius: radius * self.scale,
        };
        self.panel.move_to(shape, self.motion.retreat())?;
        if self.motion.reduced {
            return self.panel.hide();
        }
        let part = GONE_AFTER / 2;
        fade(&self.panel.root, None, 0.0, part, part)?;
        self.panel_gone = Some(Instant::now() + GONE_AFTER);
        Ok(())
    }

    /// When something is due next.
    pub fn next(&self) -> Option<Instant> {
        let leaving = self.leaving.iter().map(|(_, at)| *at);
        leaving.chain(self.panel_gone).chain(self.pictures_at).min()
    }

    /// Returns true when everything has come to rest and memory can be given back.
    pub fn tick(&mut self, now: Instant) -> Result<bool> {
        let mut rested = false;
        let kids = self.panel.content.Children()?;
        self.leaving.retain(|(page, at)| {
            let stay = *at > now;
            if !stay {
                let _ = kids.Remove(&page.root);
            }
            stay
        });
        if self.panel_gone.is_some_and(|at| at <= now) {
            self.panel_gone = None;
            self.panel.hide()?;
            rested = true;
        }
        if self.pictures_at.is_some_and(|at| at <= now) {
            self.pictures_at = None;
            if let Some(page) = &self.page {
                let origin = whole(self.panel_at, self.scale);
                let list: Vec<(isize, Rect)> = page
                    .pictures
                    .iter()
                    .map(|(id, r)| (*id, r.scale(self.scale).offset(origin.x, origin.y)))
                    .collect();
                self.thumbs.show(&list, 8.0 * self.scale);
            }
        }
        Ok(rested)
    }

    pub fn area(&self) -> (f32, f32) {
        (self.area.0 / self.scale, self.area.1 / self.scale)
    }
}

impl Pill {
    fn place_icons(
        &mut self,
        gfx: &Rc<Gfx>,
        m: &Model,
        places: &[Rect],
        scale: f32,
        motion: Motion,
    ) -> Result<()> {
        let kids = self.body.Children()?;
        let mut old = std::mem::take(&mut self.icons);
        let had_some = !old.is_empty();
        let mut places = places.iter();
        for item in &self.items {
            let key = match item {
                Item::Mark => {
                    let Some(at) = places.next() else { break };
                    let at = at.scale(scale);
                    if self.mark.is_none() {
                        let layer = gfx.layer()?;
                        kids.InsertAtTop(&layer.visual)?;
                        self.mark = Some(layer);
                    }
                    if let Some(layer) = &self.mark {
                        layer.paint(40.0, 40.0, scale, |p| {
                            marks::draw(p, m.bar.mark, p.area(), 25.0, 0.0, &m.look);
                        })?;
                        glide(&layer.visual, at.x.round(), at.y.round(), None)?;
                    }
                    continue;
                }
                Item::App { key, .. } => key,
                _ => continue,
            };
            let Some(at) = places.next() else { break };
            let at = at.scale(scale);
            let (x, y) = (at.x.round(), at.y.round());
            let icon = match old.iter().position(|icon| icon.key == *key) {
                Some(i) => {
                    let mut icon = old.remove(i);
                    icon.paint(m, scale)?;
                    glide(&icon.layer.visual, x, y, motion.follow())?;
                    icon
                }
                None => {
                    let mut icon = AppIcon {
                        key: key.clone(),
                        layer: gfx.layer()?,
                        painted: None,
                    };
                    icon.paint(m, scale)?;
                    let half = 20.0 * scale;
                    let middle = Vector3 {
                        X: half,
                        Y: half,
                        Z: 0.0,
                    };
                    icon.layer.visual.SetCenterPoint(middle)?;
                    glide(&icon.layer.visual, x, y, None)?;
                    kids.InsertAtTop(&icon.layer.visual)?;
                    if had_some {
                        grow(
                            &icon.layer.visual,
                            Some(0.5),
                            1.0,
                            motion.bounce(),
                            Duration::ZERO,
                        )?;
                    }
                    icon
                }
            };
            self.icons.push(icon);
        }
        for icon in old {
            kids.Remove(&icon.layer.visual)?;
        }
        Ok(())
    }
}

impl AppIcon {
    fn paint(&mut self, m: &Model, scale: f32) -> Result<()> {
        let Some(app) = m.apps.iter().find(|app| app.key == self.key) else {
            return Ok(());
        };
        let source = m.source(app);
        let image = m.icons.get(&source);
        let missing = m.icons.missing(&source);
        let state = (app.wins.len(), image.is_some() || missing);
        if self.painted == Some(state) && !self.layer.stale() {
            return Ok(());
        }
        self.painted = Some(state);
        let look = &m.look;
        self.layer.paint(40.0, 40.0, scale, |p| {
            let spot = p.area().center(27.0, 27.0);
            let style = |size, color| TextStyle {
                size,
                weight: 600,
                align: Align::Center,
                color,
                wrap: false,
            };
            if let Some(image) = &image {
                p.image_fit(image, spot, 1.0);
            } else if missing {
                p.fill(spot, 8.0, look.accent.alpha(0.3));
                let letter: String = app.name.chars().take(1).collect();
                p.text(&letter.to_uppercase(), spot, style(14.0, look.text));
            }
            if app.wins.len() > 1 {
                let badge = rect(24.0, 1.0, 15.0, 15.0);
                p.fill(badge, 5.0, look.tint);
                p.stroke(badge, 5.0, 1.0, look.line);
                let count = app.wins.len().min(9).to_string();
                p.text(&count, badge, style(11.0, look.text));
            }
        })
    }
}
