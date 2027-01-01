// SPDX-License-Identifier: Apache-2.0
//! A map that can be moved. Fingers only shift the last picture, which costs a slow phone little;
//! a new one is made on another thread when the edge comes near or the hand rests.

use super::icons::{Glyph, Icon};
use crate::{atlas::Atlas, model::App};
use dioxus::{html::input_data::MouseButton, prelude::*};
use paceborne_core::geo::{Bounds, Pos};
use paceborne_map::{
    frame::Frame,
    style::{Kind, Theme},
    view::{Camera, Margin},
    Maps, Missing, Overlay, View,
};
use paceborne_words::{rsx, say};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{task::spawn_blocking, time::timeout};

/// Pixels beyond the edge that are drawn as well.
const AROUND: f64 = 180.0;

/// What lies on a map. Two are the same only when they are one.
#[derive(Clone, Default)]
pub struct Layers(pub Option<Arc<Vec<Overlay>>>);

impl Layers {
    pub fn new(all: Vec<Overlay>) -> Layers {
        Layers((!all.is_empty()).then(|| Arc::new(all)))
    }

    fn list(&self) -> &[Overlay] {
        self.0.as_ref().map_or(&[], |l| l)
    }
}

impl PartialEq for Layers {
    fn eq(&self, other: &Layers) -> bool {
        match (&self.0, &other.0) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
}

#[derive(Clone)]
struct Sheet(Arc<Frame>);

impl PartialEq for Sheet {
    fn eq(&self, other: &Sheet) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Want {
    Nothing,
    Area(Bounds),
    Spot(Pos, f64),
}

/// A press on the map.
#[derive(Clone, Copy, Debug)]
pub struct Tap {
    pub pos: Pos,
    /// Metres that a finger covers.
    pub reach: f64,
}

/// A line that was drawn with a finger.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub line: Vec<Pos>,
    /// Metres of one pixel.
    pub pixel: f64,
}

/// Where a map looks. The screen that shows it keeps this.
#[derive(Clone, Copy, PartialEq)]
pub struct Chart {
    camera: Signal<Option<Camera>>,
    want: Signal<Want>,
    size: Signal<(f64, f64)>,
    /// Width and height of the card over the map.
    panel: Signal<(f64, f64)>,
    /// The hand has moved it.
    pub moved: Signal<bool>,
    glide: Signal<bool>,
}

pub fn use_chart() -> Chart {
    use_hook(|| Chart {
        camera: Signal::new(None),
        want: Signal::new(Want::Nothing),
        size: Signal::new((0.0, 0.0)),
        panel: Signal::new((0.0, 0.0)),
        moved: Signal::new(false),
        glide: Signal::new(false),
    })
}

const NEAR: f64 = 16.6;
/// From here on the card is beside the map. The style sheet has the same number.
const WIDE: f64 = 760.0;

impl Chart {
    /// Shows all of an area.
    pub fn fit(mut self, area: Option<Bounds>) {
        let Some(area) = area else { return };
        self.want.set(Want::Area(area));
        self.moved.set(false);
        self.settle();
    }

    /// Shows an area for a look, and stops to follow.
    pub fn look_at(mut self, area: Option<Bounds>) {
        self.fit(area);
        self.moved.set(area.is_some());
    }

    pub fn go(mut self, pos: Pos, zoom: f64) {
        self.want.set(Want::Spot(pos, zoom));
        self.moved.set(false);
        self.settle();
    }

    /// Keeps a place that moves in the middle, without a new picture for each step.
    pub fn follow(self, pos: Pos) {
        if *self.moved.peek() {
            return;
        }
        let Some(camera) = *self.camera.peek() else { return self.go(pos, 16.0) };
        let (x, y) = camera.screen(pos);
        let m = self.margin();
        let (wide, high) = (camera.width - m.left - m.right, camera.height - m.top - m.bottom);
        let off = ((x - m.left) / wide - 0.5).abs().max(((y - m.top) / high - 0.5).abs());
        if off > 0.22 {
            self.go(pos, camera.zoom);
        }
    }

    pub fn zoom(mut self, by: f64) {
        let Some(camera) = *self.camera.peek() else { return };
        self.glide.set(true);
        self.camera.set(Some(camera.zoom_at(camera.width / 2.0, camera.height / 2.0, by)));
    }

    /// A card with this size lies over the map.
    fn cover(mut self, size: (f64, f64)) {
        if *self.panel.peek() != size {
            self.panel.set(size);
            if !*self.moved.peek() {
                self.settle();
            }
        }
    }

    /// The part of the map that nothing covers: left, top, width and height.
    pub fn open(self) -> (f64, f64, f64, f64) {
        let ((w, h), panel) = (*self.size.read(), *self.panel.read());
        let m = Self::clear(w, h, panel);
        let side = if w >= WIDE { 40.0 } else { 20.0 };
        let left = m.left.max(side).min(if panel.0 < w { m.left } else { side });
        // The scale lies below the frame and the buttons beside it.
        let right = if w >= WIDE { 92.0 } else { 76.0 };
        let below = if w >= WIDE { 40.0 } else { 6.0 };
        (left, m.top, (w - left - right).max(1.0), (h - m.top - m.bottom - below).max(1.0))
    }

    /// The land in that part.
    pub fn open_area(self) -> Option<Bounds> {
        let camera = (*self.camera.read())?;
        let (x, y, w, h) = self.open();
        let (a, b) = (camera.pos_at(x, y + h), camera.pos_at(x + w, y));
        Some(Bounds { south: a.lat, west: a.lon, north: b.lat, east: b.lon })
    }

    fn margin(self) -> Margin {
        let ((w, h), panel) = (*self.size.peek(), *self.panel.peek());
        Self::clear(w, h, panel)
    }

    fn clear(w: f64, h: f64, panel: (f64, f64)) -> Margin {
        let edge = if h < 320.0 { 26.0 } else { 40.0 };
        let mut m = Margin::all(edge);
        // The names of the makers lie along the lower edge, in two lines on a phone.
        if h >= 200.0 {
            m.bottom = 56.0;
        }
        if panel.1 > 0.0 {
            // A phone has its clock above the heading.
            m.top = if w >= WIDE { 84.0 } else { 108.0 };
            // A tall map has more room above the card than beside it.
            if w >= WIDE && w > h {
                m.left = panel.0 + 56.0;
            } else {
                m.bottom = (panel.1 + 60.0).min(h * 0.7);
            }
        }
        m
    }

    fn by_hand(mut self, camera: Camera, glide: bool) {
        if *self.glide.peek() != glide {
            self.glide.set(glide);
        }
        if !*self.moved.peek() {
            self.moved.set(true);
        }
        self.camera.set(Some(camera));
    }

    fn settle(mut self) {
        let (w, h) = *self.size.peek();
        if w < 2.0 || h < 2.0 {
            return;
        }
        let m = self.margin();
        let next = match *self.want.peek() {
            Want::Nothing => return,
            Want::Area(area) => Camera::fit(area, w, h, m, NEAR),
            Want::Spot(pos, zoom) => {
                let c = Camera::new(pos, zoom, w, h);
                c.pan((m.left - m.right) / 2.0, (m.top - m.bottom) / 2.0)
            }
        };
        self.glide.set(self.camera.peek().is_some_and(|c| (c.zoom - next.zoom).abs() < 2.5));
        self.camera.set(Some(next));
    }

    fn resize(mut self, w: f64, h: f64) {
        if (w, h) == *self.size.peek() {
            return;
        }
        self.size.set((w, h));
        let camera = *self.camera.peek();
        match camera {
            Some(c) if *self.moved.peek() => self.camera.set(Some(Camera::new(c.center, c.zoom, w, h))),
            _ => self.settle(),
        }
    }
}

/// The fingers on the map.
struct Hand {
    fingers: Vec<(i32, (f64, f64))>,
    from: (f64, f64),
    down: Instant,
    moved: bool,
    several: bool,
    last_tap: Option<(Instant, (f64, f64))>,
    /// Pixels in a second.
    speed: (f64, f64),
    last: Instant,
}

impl Hand {
    fn new() -> Hand {
        Hand {
            fingers: Vec::new(),
            from: (0.0, 0.0),
            down: Instant::now(),
            moved: false,
            several: false,
            last_tap: None,
            speed: (0.0, 0.0),
            last: Instant::now(),
        }
    }
}

#[derive(Default)]
struct Job {
    next: Option<View>,
    busy: bool,
    count: u64,
}

/// Makes pictures one after the other. A wish that comes while one is made replaces older wishes.
fn draw(maps: Arc<Maps>, view: View, mut job: CopyValue<Job>, mut frames: Signal<Vec<Sheet>>) {
    job.write().next = Some(view);
    if job.peek().busy {
        return;
    }
    job.write().busy = true;
    let mut show = move |frame: Frame| {
        let level = frame.camera.level();
        let mut all = frames.write();
        // The picture of another zoom stays below until the new tiles are there.
        all.retain(|f| f.0.camera.level() != level);
        if all.len() > 1 {
            all.remove(0);
        }
        let old = !all.is_empty();
        all.push(Sheet(Arc::new(frame)));
        drop(all);
        if old {
            spawn(async move {
                tokio::time::sleep(Duration::from_millis(800)).await;
                if frames.peek().len() > 1 && frames.peek().last().is_some_and(|f| f.0.camera.level() == level) {
                    frames.write().remove(0);
                }
            });
        }
    };
    spawn(async move {
        loop {
            let Some(view) = job.write().next.take() else { break };
            let (m, quick) = (maps.clone(), View { names: false, ..view.clone() });
            let mut work = spawn_blocking(move || m.frame(&view));
            if let Ok(done) = timeout(Duration::from_millis(220), &mut work).await {
                if let Ok(frame) = done {
                    show(frame);
                }
                continue;
            }
            // The names are not here yet. What is known comes first.
            let m = maps.clone();
            if let Ok(frame) = spawn_blocking(move || m.frame(&quick)).await {
                show(frame);
            }
            while job.peek().next.is_none() {
                if let Ok(done) = timeout(Duration::from_millis(80), &mut work).await {
                    if let Ok(frame) = done {
                        show(frame);
                    }
                    break;
                }
            }
        }
        job.write().busy = false;
    });
}

#[component]
pub fn MapView(
    chart: Chart,
    /// For those who cannot see it.
    label: String,
    #[props(default)] layers: Layers,
    /// Things that change often. They are drawn without a new picture of the map.
    #[props(default)]
    over: Layers,
    /// A picture in a page, which does not catch the finger.
    #[props(default)]
    still: bool,
    #[props(default)] class: String,
    /// Round buttons over those for the zoom.
    #[props(default = VNode::empty())]
    tools: Element,
    /// A card below the map, or beside it on a wide screen.
    panel: Option<Element>,
    #[props(default)] contours: bool,
    /// Shows which part of the land is meant.
    #[props(default)]
    frame: bool,
    ontap: Option<EventHandler<Tap>>,
    /// One finger draws a line then, and two move the map.
    ondraw: Option<EventHandler<Drawn>>,
    children: Element,
) -> Element {
    let app = use_context::<App>();
    let atlas = use_context::<Atlas>();
    let frames = use_signal(Vec::<Sheet>::new);
    let mut job = use_hook(|| CopyValue::new(Job::default()));
    let mut hand = use_hook(|| CopyValue::new(Hand::new()));
    let mut stroke = use_signal(Vec::<(f64, f64)>::new);
    let units = app.profile.read().units;
    let mut look = atlas.look();
    look.contours = (contours || look.kind != Kind::Street).then_some(units);

    let view = move |camera: Camera, layers: &Layers| View {
        units,
        around: AROUND,
        credits: false,
        overlays: layers.list().to_vec(),
        retry: *atlas.turn.peek(),
        ..View::new(camera, look)
    };
    // Something other than the place has changed.
    let turn = *atlas.turn.read();
    use_effect(use_reactive((&layers, &look, &units, &turn), move |(layers, ..)| {
        let camera = *chart.camera.peek();
        if let Some(camera) = camera {
            draw(atlas.shelf().maps(), view(camera, &layers), job, frames);
        }
    }));
    let below = use_signal(|| layers.clone());
    use_effect(use_reactive(&layers, move |layers| {
        let mut below = below;
        below.set(layers);
    }));
    use_effect(move || {
        let Some(camera) = *chart.camera.read() else { return };
        let last = frames.peek().last().map(|f| (f.0.covers(&camera), f.0.camera == camera));
        let count = job.peek().count + 1;
        job.write().count = count;
        match last {
            Some((_, true)) => {}
            Some((true, _)) => {
                spawn(async move {
                    tokio::time::sleep(Duration::from_millis(170)).await;
                    if job.peek().count == count {
                        draw(atlas.shelf().maps(), view(camera, &below.peek()), job, frames);
                    }
                });
            }
            _ => draw(atlas.shelf().maps(), view(camera, &below.peek()), job, frames),
        }
    });

    let camera = *chart.camera.read();
    let shown = frames.read();
    let missing = shown.last().and_then(|f| f.0.missing.clone());
    let credits = shown.last().map(|f| f.0.credits.clone()).unwrap_or_default();
    let class = format!(
        "map {class}{}{}{}",
        if still { " still" } else { "" },
        if look.theme == Theme::Dark || look.kind == Kind::Photo { " dark" } else { "" },
        if *chart.glide.read() { " glide" } else { "" }
    );
    let spot = |p: dioxus::html::geometry::ElementPoint| (p.x, p.y);
    let is_tap = ontap.is_some();
    let has_panel = panel.is_some();
    let panel = panel.unwrap_or_else(VNode::empty);
    rsx! {
        div { class,
            onresize: move |e| {
                if let Ok(size) = e.data().get_content_box_size() { chart.resize(size.width, size.height); }
            },
            if let Some(now) = camera {
                div { class: "map-stack", "aria-hidden": "true",
                    for (i, f) in shown.iter().enumerate() {
                        div { key: "{f.0.camera.level()}", class: "map-sheet", style: "transform:{f.0.transform(&now)}",
                            Tiles { frame: f.clone() }
                            if i + 1 == shown.len() {
                                Names { frame: f.clone() }
                                if over.0.is_some() { Over { frame: f.clone(), over: over.clone() } }
                            }
                        }
                    }
                }
            }
            if !still {
                div { class: "map-touch", role: "application", "aria-label": "{label}. Arrow keys move the map, plus and minus zoom.", tabindex: "0",
                    onpointerdown: move |e| {
                        if e.trigger_button().is_some_and(|b| b != MouseButton::Primary) { return; }
                        let at = spot(e.element_coordinates());
                        let mut h = hand.write();
                        h.fingers.retain(|f| f.0 != e.pointer_id());
                        if h.fingers.is_empty() {
                            h.moved = false;
                            h.several = false;
                            h.from = at;
                            h.down = Instant::now();
                            h.speed = (0.0, 0.0);
                        } else {
                            h.several = true;
                            if !stroke.peek().is_empty() { stroke.write().clear(); }
                        }
                        h.last = Instant::now();
                        h.fingers.push((e.pointer_id(), at));
                    },
                    onpointermove: move |e| {
                        let at = spot(e.element_coordinates());
                        let mut h = hand.write();
                        let Some(i) = h.fingers.iter().position(|f| f.0 == e.pointer_id()) else { return };
                        // The button was let go outside of the window.
                        if e.pointer_type() == "mouse" && e.held_buttons().is_empty() {
                            h.fingers.clear();
                            if !stroke.peek().is_empty() { stroke.write().clear(); }
                            return;
                        }
                        let camera = *chart.camera.peek();
                        let Some(camera) = camera else { return };
                        let old = h.fingers[i].1;
                        if !h.moved && !h.several && (at.0 - h.from.0).hypot(at.1 - h.from.1) < 7.0 { return; }
                        if ondraw.is_some() && !h.several {
                            h.moved = true;
                            h.fingers[i].1 = at;
                            let mut s = stroke.write();
                            if s.is_empty() { s.push(h.from); }
                            // A point for every few pixels is enough.
                            if s.last().is_none_or(|l| (l.0 - at.0).hypot(l.1 - at.1) >= 3.0) { s.push(at); }
                            return;
                        }
                        let next = if h.fingers.len() >= 2 {
                            let from = [h.fingers[0].1, h.fingers[1].1];
                            h.fingers[i].1 = at;
                            camera.pinch(from, [h.fingers[0].1, h.fingers[1].1])
                        } else {
                            let past = h.last.elapsed().as_secs_f64().max(0.004);
                            let now = ((at.0 - old.0) / past, (at.1 - old.1) / past);
                            h.speed = (h.speed.0 * 0.6 + now.0 * 0.4, h.speed.1 * 0.6 + now.1 * 0.4);
                            h.last = Instant::now();
                            h.fingers[i].1 = at;
                            camera.pan(at.0 - old.0, at.1 - old.1)
                        };
                        h.moved = true;
                        drop(h);
                        chart.by_hand(next, false);
                    },
                    onpointerup: move |e| {
                        let at = spot(e.element_coordinates());
                        let mut h = hand.write();
                        let known = h.fingers.len();
                        h.fingers.retain(|f| f.0 != e.pointer_id());
                        if known == h.fingers.len() || !h.fingers.is_empty() { return; }
                        let camera = *chart.camera.peek();
                        let Some(camera) = camera else { return };
                        if !stroke.peek().is_empty() {
                            drop(h);
                            let line = std::mem::take(&mut *stroke.write());
                            if let Some(ondraw) = ondraw {
                                ondraw.call(Drawn { line: line.iter().map(|p| camera.pos_at(p.0, p.1)).collect(), pixel: camera.meters_per_px() });
                            }
                            return;
                        }
                        if h.moved {
                            let quick = h.speed.0.hypot(h.speed.1);
                            if quick > 260.0 && !h.several && h.last.elapsed() < Duration::from_millis(60) {
                                // It rolls out for a moment.
                                let part = 0.16 * (2200.0 / quick).min(1.0);
                                let next = camera.pan(h.speed.0 * part, h.speed.1 * part);
                                drop(h);
                                chart.by_hand(next, true);
                            }
                            return;
                        }
                        if h.several || h.down.elapsed() > Duration::from_millis(700) { return; }
                        let twice = h.last_tap.is_some_and(|(t, p)| t.elapsed() < Duration::from_millis(320) && (p.0 - at.0).hypot(p.1 - at.1) < 28.0);
                        h.last_tap = (!twice).then(|| (Instant::now(), at));
                        drop(h);
                        if let Some(ontap) = ontap {
                            ontap.call(Tap { pos: camera.pos_at(at.0, at.1), reach: camera.meters_per_px() * 22.0 });
                        } else if twice {
                            chart.by_hand(camera.zoom_at(at.0, at.1, 1.0), true);
                        }
                    },
                    onpointercancel: move |_| {
                        hand.write().fingers.clear();
                        if !stroke.peek().is_empty() { stroke.write().clear(); }
                    },
                    onpointerleave: move |e| if e.pointer_type() == "mouse" {
                        hand.write().fingers.clear();
                        if !stroke.peek().is_empty() { stroke.write().clear(); }
                    },
                    onwheel: move |e| {
                        let at = spot(e.element_coordinates());
                        let delta = match e.delta() {
                            dioxus::html::geometry::WheelDelta::Pixels(p) => p.y,
                            dioxus::html::geometry::WheelDelta::Lines(p) => p.y * 40.0,
                            dioxus::html::geometry::WheelDelta::Pages(p) => p.y * 240.0,
                        };
                        let camera = *chart.camera.peek();
                        if let Some(camera) = camera { chart.by_hand(camera.wheel(at.0, at.1, delta), delta.abs() > 60.0); }
                    },
                    onkeydown: move |e| {
                        let camera = *chart.camera.peek();
                        let Some(camera) = camera else { return };
                        let (w, h) = (camera.width / 2.0, camera.height / 2.0);
                        let next = match e.key() {
                            Key::ArrowLeft => camera.pan(90.0, 0.0),
                            Key::ArrowRight => camera.pan(-90.0, 0.0),
                            Key::ArrowUp => camera.pan(0.0, 90.0),
                            Key::ArrowDown => camera.pan(0.0, -90.0),
                            Key::Character(c) if c == "+" || c == "=" => camera.zoom_at(w, h, 0.5),
                            Key::Character(c) if c == "-" => camera.zoom_at(w, h, -0.5),
                            Key::Enter if is_tap => {
                                if let Some(ontap) = ontap { ontap.call(Tap { pos: camera.center, reach: camera.meters_per_px() * 22.0 }); }
                                return;
                            }
                            _ => return,
                        };
                        e.prevent_default();
                        e.stop_propagation();
                        chart.by_hand(next, true);
                    },
                }
            }
            if !stroke.read().is_empty() {
                svg { class: "map-stroke", "aria-hidden": "true",
                    polyline { points: stroke.read().iter().map(|p| format!("{:.0},{:.0}", p.0, p.1)).collect::<Vec<_>>().join(" ") }
                }
            }
            if frame {
                {
                    let (x, y, w, h) = chart.open();
                    rsx! { div { class: "map-frame", "aria-hidden": "true", style: "left:{x}px;top:{y}px;width:{w}px;height:{h}px" } }
                }
            }
            div { class: "map-low",
                div { class: "map-tools",
                    div { class: "map-foot",
                        if let Some(now) = camera.filter(|_| !still) {
                            Scale { camera: now }
                        }
                        p { class: "map-credits",
                            for (i, c) in credits.iter().enumerate() {
                                if i > 0 { ", " }
                                if c.link.is_empty() || still { span { key: "{i}", "{c.text}" } }
                                else { a { key: "{i}", href: "{c.link}", "{c.text}" } }
                            }
                        }
                    }
                    if !still {
                        div { class: "map-buttons",
                            {tools}
                            div { class: "map-zoom",
                                button { "aria-label": "Zoom in", onclick: move |_| chart.zoom(1.0), Glyph { icon: Icon::Plus, size: 22 } }
                                button { "aria-label": "Zoom out", onclick: move |_| chart.zoom(-1.0), Glyph { icon: Icon::Minus, size: 22 } }
                            }
                        }
                    }
                }
                if has_panel {
                    div { class: "map-panel",
                        onresize: move |e| {
                            // The map around it has a size of its own.
                            e.stop_propagation();
                            if let Ok(size) = e.data().get_border_box_size() { chart.cover((size.width, size.height)); }
                        },
                        {panel}
                    }
                }
            }
            if !atlas.online() || missing.is_some() { Notice { why: missing, still } }
            {children}
        }
    }
}

#[component]
fn Tiles(frame: Sheet) -> Element {
    let f = &frame.0;
    let tiles: Vec<_> = f.ground.iter().chain(&f.tiles).chain(&f.heat).collect();
    rsx! {
        for (i, t) in tiles.iter().enumerate() {
            {
                let [left, top, wide, high] = t.place();
                // On a wide screen that shows the whole world, a tile can be there twice.
                let before = tiles[..i].iter().filter(|o| o.path == t.path).count();
                rsx! {
                    img { key: "{t.path} {before}", src: "/{t.path}", alt: "", draggable: "false", decoding: "async",
                        style: "left:{left}px;top:{top}px;width:{wide}px;height:{high}px" }
                }
            }
        }
    }
}

#[component]
fn Names(frame: Sheet) -> Element {
    rsx! { div { dangerous_inner_html: frame.0.names() } }
}

#[component]
fn Over(frame: Sheet, over: Layers) -> Element {
    rsx! { div { dangerous_inner_html: frame.0.over(over.list()) } }
}

#[component]
fn Scale(camera: Camera) -> Element {
    let app = use_context::<App>();
    let (text, wide) = camera.scale_bar(96.0, app.profile.read().units);
    rsx! { span { class: "map-scale", style: "width:{wide:.0}px", "{text}" } }
}

/// Why the map is empty, and what helps.
#[component]
fn Notice(why: Option<Missing>, still: bool) -> Element {
    let atlas = use_context::<Atlas>();
    let mut asks = use_signal(|| false);
    // Comes back by itself with the connection.
    let app = use_context::<App>();
    use_future(move || async move {
        loop {
            tokio::time::sleep(Duration::from_secs(15)).await;
            if atlas.settings.peek().online && *app.awake.peek() {
                atlas.again();
            }
        }
    });
    if !atlas.online() {
        return rsx! {
            div { class: "map-notice",
                p { "The map is switched off." }
                button { class: "button small", onclick: move |e| { e.stop_propagation(); asks.set(true); }, "Show the map" }
            }
            if *asks.read() { Agree { onclose: move |()| asks.set(false) } }
        };
    }
    let text = match why {
        Some(Missing::NoNetwork) => "No connection to the map server.".to_string(),
        Some(Missing::Waiting(_)) => "The map server is busy.".into(),
        Some(Missing::Refused(n)) => say!("The map server refused with status {n}."),
        Some(Missing::Damaged | Missing::File(_)) => "This map data cannot be read.".into(),
        _ => return rsx! {},
    };
    rsx! {
        div { class: "map-notice",
            p { "{text}" }
            button { class: "button small second", onclick: move |e| { e.stop_propagation(); atlas.again(); }, "Try again" }
        }
    }
}

/// Asked once, before the first map comes from the network.
#[component]
pub fn Agree(onclose: EventHandler<()>) -> Element {
    let atlas = use_context::<Atlas>();
    let s = atlas.settings.read();
    let map = s.map.host().unwrap_or("a file on this device").to_string();
    let heights = s.heights.as_ref().and_then(|h| h.host()).map(str::to_string);
    drop(s);
    rsx! {
        super::parts::Sheet { title: "Load maps from the network?", onclose,
            div { class: "prose",
                p { "Paceborne then asks {map} for the parts of the map that you look at"
                    if let Some(heights) = heights { ", and {heights} for the heights of the land" }
                    "."
                }
                p { "These servers see your internet address and which part of the world is on your screen. They get no name, no route and no recording." }
                p { "Parts that you have seen stay on this device, and whole areas can be saved for when there is no connection. You can switch this off again in the map settings." }
            }
            div { class: "actions",
                button { class: "button second", onclick: move |_| onclose.call(()), "Not now" }
                button { class: "button", onclick: move |_| { onclose.call(()); atlas.set(|s| s.online = true); }, "Load maps" }
            }
        }
    }
}
