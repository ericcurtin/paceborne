// SPDX-License-Identifier: Apache-2.0
//! A video with the values of an activity drawn on it, second by second, to send to others.

use super::{
    picture::{frame, pieces, SHAPES},
    private,
};
use crate::{
    model::{local, App},
    system,
    ui::{
        icons::{Glyph, Icon},
        parts::{Empty, Head, Segments, Stepper, Switch},
        pictures,
    },
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use dioxus::prelude::*;
use paceborne_core::{
    geo::Pos,
    sport::{Rate, Sport},
    units::{clock, Units},
    Point,
};
use paceborne_formats::film;
use paceborne_report::card::{Card, Ground, Shape, Value};
use paceborne_route::privacy::cut_live;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
};

/// A value that is older is not shown.
const OLD_MS: i64 = 10_000;
/// The speed is the mean of this time before and after.
const AROUND_MS: i64 = 3_000;

/// Lets a player open the video. Players on Linux fail at it now and then, and open it when asked again.
const OPEN: &str = "
const open = async (v, src) => {
    for (let n = 1; ; n++) {
        const well = await new Promise(ok => {
            v.onloadeddata = () => ok(true);
            v.onerror = () => ok(false);
            setTimeout(() => ok(false), 2000 + 1000 * n);
            v.src = src; v.load();
        });
        // Some players show the first picture only after a move.
        if (well) { v.currentTime = 0.01; return; }
        if (n === 9) throw 0;
    }
};
";

/// Fetches the video piece by piece and gives it to the player of the page.
const LOAD: &str = "
try {
    const v = document.getElementById('film'), parts = [];
    for (let from = 0;;) {
        const r = await fetch('/film/' + from);
        if (!r.ok) return null;
        const b = await r.blob();
        if (!b.size) break;
        parts.push(b); from += b.size;
    }
    if (v.src.startsWith('blob:')) URL.revokeObjectURL(v.src);
    const whole = new Blob(parts, { type: KIND });
    // The player on Linux opens an MP4 from a blob but does not play it.
    const src = IN_URL && whole.size < 2e8 ? await new Promise((ok, no) => {
        const r = new FileReader();
        r.onload = () => ok(r.result); r.onerror = no;
        r.readAsDataURL(whole);
    }) : URL.createObjectURL(whole);
    await open(v, src);
    return [Number.isFinite(v.duration) ? v.duration : 0, v.videoWidth, v.videoHeight];
} catch (_) { return null; }
";

/// Plays the video onto the canvas, lays the drawing of each second over it, records both and
/// hands the pieces over in base64. The app is asked for each drawing when its second comes.
const MAKE: &str = "
const say = (what, more) => dioxus.send([what, more ?? null]);
const c = document.getElementById('film-made'), d = c.getContext('2d');
const v = document.createElement('video');
let sound = null, seen = null;
try {
    c.width = WIDE; c.height = HIGH; delete c.dataset.stop;
    const kinds = ['video/mp4;codecs=avc1.42E028,mp4a.40.2', 'video/mp4', 'video/webm;codecs=vp8,opus', 'video/webm'];
    const kind = window.MediaRecorder && c.captureStream && kinds.find(k => MediaRecorder.isTypeSupported(k));
    if (!kind) { say('cannot'); return; }
    const asked = new Map();
    (async () => { for (;;) { const [n, svg] = await dioxus.recv(); asked.get(n)?.(svg); asked.delete(n); } })().catch(() => {});
    const drawing = async n => {
        const svg = await new Promise(ok => { asked.set(n, ok); say('want', n); });
        const i = new Image(); i.src = svg; await i.decode(); return i;
    };
    let image = await drawing(0), shown = 0, asking = false;
    v.playsInline = true;
    await open(v, document.getElementById('film').src);
    const stream = c.captureStream(30);
    if (SOUND) {
        sound = new AudioContext();
        await Promise.race([sound.resume(), new Promise(ok => setTimeout(ok, 1000))]);
        const to = sound.createMediaStreamDestination();
        sound.createMediaElementSource(v).connect(to);
        to.stream.getAudioTracks().forEach(t => stream.addTrack(t));
    } else v.muted = true;
    const r = new MediaRecorder(stream, { mimeType: kind, videoBitsPerSecond: 8e6 });
    let line = Promise.resolve(), broken = false;
    r.onerror = () => { broken = true; };
    r.ondataavailable = e => { line = line.then(async () => {
        if (!e.data.size) return;
        const b = new Uint8Array(await e.data.arrayBuffer());
        let s = '';
        for (let i = 0; i < b.length; i += 32768) s += String.fromCharCode(...b.subarray(i, i + 32768));
        say('piece', btoa(s));
    }); };
    const by = Math.max(c.width / v.videoWidth, c.height / v.videoHeight), w = v.videoWidth * by, h = v.videoHeight * by;
    const paint = () => {
        d.drawImage(v, (c.width - w) / 2, (c.height - h) / 2, w, h);
        d.drawImage(image, 0, 0, c.width, c.height);
    };
    seen = () => {
        if (document.hidden) { v.pause(); if (r.state === 'recording') r.pause(); }
        else { if (r.state === 'paused') r.resume(); v.play().catch(() => {}); }
    };
    document.addEventListener('visibilitychange', seen);
    paint();
    await v.play();
    r.start(1000);
    while (!v.ended && !broken && !c.dataset.stop && c.isConnected) {
        await new Promise(requestAnimationFrame);
        const n = Math.floor(v.currentTime);
        if (n !== shown && !asking) {
            asking = true;
            drawing(n).then(i => { image = i; shown = n; }).catch(() => { broken = true; }).finally(() => { asking = false; });
        }
        paint();
    }
    if (r.state !== 'inactive') {
        const stopped = new Promise(ok => { r.onstop = ok; });
        r.stop();
        await stopped;
    }
    await line;
    say(broken ? 'broken' : c.dataset.stop === 'drop' ? 'dropped' : 'done', kind);
} catch (_) { say('broken'); }
finally {
    if (seen) document.removeEventListener('visibilitychange', seen);
    v.pause(); v.removeAttribute('src'); v.load();
    if (sound) sound.close();
}
";

/// The page engine on Linux leaves out the pictures as soon as a sound is recorded with them.
const WITH_SOUND: bool = cfg!(not(target_os = "linux"));

/// What of an activity can be drawn at any time of it.
#[derive(Clone, PartialEq)]
struct Ride {
    points: Vec<Point>,
    sport: Sport,
    units: Units,
    way: Vec<Vec<Pos>>,
}

impl Ride {
    fn at(&self, t: i64) -> Option<&Point> {
        let i = self.points.partition_point(|p| i64::from(p.t) <= t);
        self.points[..i].last().filter(|p| t - i64::from(p.t) <= OLD_MS)
    }

    fn speed(&self, t: i64) -> Option<f64> {
        let from = self.points.partition_point(|p| i64::from(p.t) < t - AROUND_MS);
        let to = self.points.partition_point(|p| i64::from(p.t) <= t + AROUND_MS);
        let near = self.points.get(from..to)?;
        let speeds: Vec<f64> = near.iter().filter_map(|p| p.speed).map(f64::from).collect();
        if !speeds.is_empty() {
            return Some(speeds.iter().sum::<f64>() / speeds.len() as f64);
        }
        let (a, b) = (near.first()?, near.last()?);
        (b.t > a.t).then(|| (b.dist - a.dist) * 1000.0 / f64::from(b.t - a.t))
    }

    /// Everything that was measured, as it was `t` milliseconds after the start.
    fn values(&self, t: i64) -> Vec<Value> {
        let has = |f: fn(&Point) -> bool| self.points.iter().any(f);
        let now = self.at(t);
        let mut out = Vec::new();
        let mut add = |name: &str, text: Option<String>, unit: &str| {
            out.push(Value { name: name.into(), text: text.unwrap_or_else(|| "\u{2013}".into()), unit: unit.into() });
        };
        let units = self.units;
        if has(|p| p.dist > 10.0) {
            add("Distance", now.map(|p| units.distance(p.dist)), units.long_name());
        }
        let first = self.points.first().map_or(0, |p| p.t);
        add("Time", now.map(|_| clock(((t - i64::from(first)) / 1000) as f64)), "");
        if self.sport.rate() != Rate::None && has(|p| p.dist > 10.0) {
            let name = if self.sport.rate() == Rate::Speed { "Speed" } else { "Pace" };
            add(name, now.map(|_| units.rate(self.sport, self.speed(t))), units.rate_name(self.sport));
        }
        if has(|p| p.power.is_some()) {
            add("Power", now.and_then(|p| p.power).map(|v| v.to_string()), "W");
        }
        if has(|p| p.heart.is_some()) {
            add("Heart rate", now.and_then(|p| p.heart).map(|v| v.to_string()), "bpm");
        }
        if has(|p| p.cadence.is_some()) {
            add("Cadence", now.and_then(|p| p.cadence).map(|v| v.to_string()), "/min");
        }
        if has(|p| p.alt.is_some()) {
            let text = now.and_then(|p| p.alt).map(|v| units.height(f64::from(v)));
            let unit = if units == Units::Metric { "m" } else { "ft" };
            add("Height", text.map(|t| t.rsplit_once(' ').map_or(t.clone(), |(n, _)| n.into())), unit);
        }
        out
    }
}

/// Seconds from the start of the activity to that of the video. A phone with Android writes down
/// when the video ended, others when it began.
fn begins(film: Option<film::Film>, start_ms: i64, long_s: i64) -> Option<i64> {
    let film = film?;
    let length = if system::IS_ANDROID { (film.seconds * 1000.0) as i64 } else { 0 };
    let begin = (film.at_ms? - length - start_ms).div_euclid(1000);
    (-(film.seconds as i64)..long_s).contains(&begin).then_some(begin)
}

/// The heart is a matter for each to decide.
fn is_on(name: &str, flipped: &[String]) -> bool {
    let at_first = matches!(name, "Distance" | "Time" | "Pace" | "Speed" | "Power");
    at_first != flipped.iter().any(|f| f == name)
}

fn stop(how: &str) {
    document::eval(&format!("document.getElementById('film-made').dataset.stop = '{how}'"));
}

#[component]
pub fn Film(id: String) -> Element {
    let app = use_context::<App>();
    let key = id.clone();
    let found = use_hook(|| {
        let activity = app.activity(&key)?;
        let points = app.store().borrow().points(&key).ok()?;
        let points = cut_live(&points, &private::zones(app)?);
        let ride = Ride { way: pieces(&points), sport: activity.sport, units: app.profile.peek().units, points };
        (!ride.points.is_empty()).then_some((activity, ride))
    });
    let mut chosen = use_signal(|| false);
    let mut loaded = use_signal(|| None::<f64>);
    let mut begin = use_signal(|| 0i64);
    let mut hint = use_signal(|| "");
    let mut shape = use_signal(Shape::default);
    let mut way = use_signal(|| true);
    let mut sound = use_signal(|| WITH_SOUND);
    let mut flipped = use_signal(Vec::<String>::new);
    let mut at = use_signal(|| 0.0f64);
    let mut plays = use_signal(|| false);
    let mut busy = use_signal(|| None::<f64>);
    use_drop(|| {
        pictures::drop_film();
        system::awake(false);
    });
    let Some((a, ride)) = found else {
        return rsx! {
            Head { title: "Values on a video" }
            Empty { icon: Icon::Info, title: "Nothing to show", text: "This activity has no recording, or all of it lies in your private places." }
        };
    };
    let last_s = ride.points.last().map_or(0, |p| i64::from(p.t) / 1000);
    let start_ms = a.start_ms;
    let choose = move |_| {
        spawn(async move {
            let Some(path) = pictures::choose_film().await else { return };
            chosen.set(true);
            loaded.set(None);
            plays.set(false);
            at.set(0.0);
            let about = File::open(&path).ok().and_then(|mut f| film::read(&mut f));
            let webm = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("webm"));
            let kind = if webm { "'video/webm'" } else { "'video/mp4'" };
            let in_url = if cfg!(target_os = "linux") { "true" } else { "false" };
            let got = document::eval(&(OPEN.to_owned() + &LOAD.replace("KIND", kind).replace("IN_URL", in_url)))
                .join::<Option<(f64, f64, f64)>>()
                .await;
            let Some((seconds, wide, high)) = got.ok().flatten().filter(|(_, w, h)| *w > 0.0 && *h > 0.0) else {
                chosen.set(false);
                return app.warn("This video could not be read.");
            };
            let seconds = if seconds > 0.0 { seconds } else { about.map_or(0.0, |f| f.seconds) };
            let when = begins(about, start_ms, last_s);
            hint.set(match (when, about.and_then(|f| f.at_ms)) {
                (Some(_), _) => "As the camera wrote it down. Move it when the values come too early or too late.",
                (None, Some(_)) => {
                    "By the clock of the camera this was filmed at another time. Move it until the values fit."
                }
                (None, None) => "The video does not say when it was filmed. Move it until the values fit.",
            });
            begin.set(when.unwrap_or(0));
            shape.set(match wide / high {
                r if r > 1.2 => Shape::Wide,
                r if r < 0.7 => Shape::Tall,
                _ => Shape::Post,
            });
            loaded.set(Some(seconds));
        });
    };
    let title = a.title();
    let sub = local(a.start_ms, a.offset_min).format("%-d %B %Y").to_string();
    let has_way = ride.points.iter().filter(|p| p.pos.is_some()).nth(1).is_some();
    let names: Vec<String> = ride.values(0).into_iter().map(|v| v.name).collect();
    let draw = {
        let ride = ride.clone();
        move |second: i64| {
            let t = (*begin.peek() + second) * 1000;
            let on = |v: &Value| is_on(&v.name, &flipped.peek());
            let lines = way.peek().then(|| ride.way.clone()).unwrap_or_default();
            let card = Card {
                title: title.clone(),
                sub: sub.clone(),
                values: ride.values(t).into_iter().filter(on).collect(),
                at: ride.at(t).and_then(|p| p.pos).filter(|_| *way.peek()),
                way: lines,
                small: true,
                ground: Ground::Photo,
                shape: *shape.peek(),
                ..Card::default()
            };
            format!("data:image/svg+xml;base64,{}", STANDARD.encode(card.svg()))
        }
    };
    let make = {
        let (draw, id) = (draw.clone(), a.id.clone());
        move |_| {
            let (wide, high) = shape.peek().size();
            let script = (OPEN.to_owned() + MAKE)
                .replace("WIDE", &wide.to_string())
                .replace("HIGH", &high.to_string())
                .replace("SOUND", if *sound.peek() { "true" } else { "false" });
            let (draw, id) = (draw.clone(), id.clone());
            document::eval("document.getElementById('film').pause()");
            busy.set(Some(0.0));
            system::awake(true);
            spawn(async move {
                let made = record(&script, &id, draw, move |s| busy.set(Some(s))).await;
                busy.set(None);
                system::awake(false);
                match made {
                    Ok(Some((name, media))) => {
                        let what = if system::IS_PHONE { "share" } else { "save" };
                        system::ask(serde_json::json!({ "do": what, "name": name, "type": media }));
                    }
                    Ok(None) => {}
                    Err(why) => app.warn(why),
                }
            });
        }
    };
    // Read here, so that the preview follows every choice.
    let (_, _, _, _) = (begin(), way(), shape(), flipped.read().len());
    let film = loaded();
    let now = if let Some(second) = busy() { second } else { at() };
    let drawing = film.map(|_| draw(at() as i64));
    let when = |s: i64| local(start_ms + s * 1000, a.offset_min).format("%H:%M:%S").to_string();
    rsx! {
        Head { title: "Values on a video", sub: "To send to others or to keep" }
        if !chosen() {
            Empty { icon: Icon::Go, title: "Choose a video of this activity", text: "Your pace, distance and place at each moment are drawn on it. The video stays on this device." }
        }
        div { class: "columns", hidden: !chosen(),
            div {
                div { class: "{frame(shape())}",
                    video { id: "film", playsinline: true, preload: "auto",
                        ontimeupdate: move |_| async move {
                            let place = document::eval("return document.getElementById('film').currentTime").join::<f64>().await;
                            if let Ok(place) = place {
                                at.set(place);
                            }
                        },
                        onplay: move |_| plays.set(true),
                        onpause: move |_| plays.set(false),
                    }
                    if let Some(drawing) = drawing.filter(|_| busy().is_none()) { img { src: "{drawing}", alt: "The values at this moment" } }
                    canvas { id: "film-made", hidden: busy().is_none() }
                }
                if let Some(film) = film {
                    div { class: "film-place",
                        button { class: "round-button", disabled: busy().is_some(), "aria-label": if plays() { "Pause" } else { "Play" },
                            onclick: move |_| { document::eval("const v = document.getElementById('film'); v.paused ? v.play() : v.pause()"); },
                            Glyph { icon: if plays() { Icon::Pause } else { Icon::Go }, size: 22 }
                        }
                        input { r#type: "range", min: "0", max: "{film}", step: "0.1", value: "{now}", disabled: busy().is_some(),
                            "aria-label": "Place in the video", "aria-valuetext": "{clock(now)}",
                            oninput: move |e| if let Ok(v) = e.value().parse::<f64>() {
                                at.set(v);
                                document::eval(&format!("document.getElementById('film').currentTime = {v}"));
                            }
                        }
                        span { "{clock(now)} / {clock(film)}" }
                    }
                } else {
                    p { class: "fine", "Opening the video\u{2026}" }
                }
            }
            if film.is_some() && busy().is_none() {
                div {
                    section { class: "card form",
                        label { class: "field",
                            span { "The video begins at " b { "{when(begin())}" } }
                            input { r#type: "range", min: "0", max: "{last_s}", step: "1", value: "{begin()}", "aria-valuetext": "{when(begin())}",
                                oninput: move |e| if let Ok(v) = e.value().parse() { begin.set(v) } }
                        }
                        Stepper { label: "Second by second", text: if begin() == 0 { "At the start".into() } else if begin() < 0 { format!("{} before the start", clock(-begin() as f64)) } else { format!("{} after the start", clock(begin() as f64)) },
                            onstep: move |by: i32| { let next = (begin() + i64::from(by)).clamp(-86_400, last_s); begin.set(next) } }
                        p { class: "fine", "{hint}" }
                        div { class: "field", span { "Size" }
                            Segments { label: "Size", options: SHAPES.map(|s| s.1.into()).to_vec(), chosen: SHAPES.iter().position(|s| s.0 == shape()).unwrap_or(0), onchange: move |i: usize| shape.set(SHAPES[i].0) }
                        }
                    }
                    div { class: "rows",
                        if WITH_SOUND { Switch { title: "Sound of the video", on: sound(), onchange: move |on| sound.set(on) } }
                        if has_way { Switch { title: "Shape of the way", text: "Without a map, and without your private places", on: way(), onchange: move |on| way.set(on) } }
                        for name in names {
                            Switch { key: "{name}", title: name.clone(), on: is_on(&name, &flipped.read()), onchange: {
                                let name = name.clone();
                                move |_| flipped.with_mut(|f| if f.contains(&name) { f.retain(|n| *n != name) } else { f.push(name.clone()) })
                            } }
                        }
                        button { class: "text-button", onclick: choose, "Choose another video" }
                    }
                }
            }
        }
        div { class: "dock",
            if !chosen() {
                button { class: "button full", onclick: choose, "Choose a video" }
            } else if busy().is_some() {
                p { class: "fine", role: "status", "The video is played once to make the new one. Leave this page open." }
                div { class: "own-add",
                    button { class: "button second", onclick: move |_| stop("drop"), "Cancel" }
                    button { class: "button", onclick: move |_| stop("end"), "End it here" }
                }
            } else {
                button { class: "button full", disabled: film.is_none(), onclick: make, "Make the video" }
            }
        }
    }
}

/// Runs the script and writes what comes into a file to share. Its name and its kind come back,
/// or nothing when it was cancelled.
async fn record(
    script: &str,
    id: &str,
    draw: impl Fn(i64) -> String,
    mut on_second: impl FnMut(f64),
) -> Result<Option<(String, String)>, &'static str> {
    const FAILED: &str = "The video could not be made.";
    let id: String = id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(40).collect();
    let part = system::share_dir().join(format!("paceborne-{id}.part"));
    let mut file =
        File::options().read(true).write(true).create(true).truncate(true).open(&part).map_err(|_| FAILED)?;
    let mut size = 0;
    let mut eval = document::eval(script);
    let end = loop {
        let Ok((what, more)) = eval.recv::<(String, serde_json::Value)>().await else { break Err(FAILED) };
        match what.as_str() {
            "want" => {
                let second = more.as_i64().unwrap_or(0);
                on_second(second as f64);
                if eval.send((second, draw(second))).is_err() {
                    break Err(FAILED);
                }
            }
            "piece" => {
                let Some(data) = more.as_str().and_then(|m| STANDARD.decode(m).ok()) else { break Err(FAILED) };
                size += data.len();
                if file.write_all(&data).is_err() {
                    break Err("There is not enough room for the video.");
                }
            }
            "done" if size > 0 => {
                if mend(&mut file).is_err() {
                    break Err(FAILED);
                }
                let media = more.as_str().and_then(|m| m.split(';').next()).unwrap_or("video/mp4").to_string();
                let name = format!("paceborne-{id}.{}", if media == "video/webm" { "webm" } else { "mp4" });
                let moved = std::fs::rename(&part, system::share_dir().join(&name));
                break moved.map(|()| Some((name, media))).map_err(|_| FAILED);
            }
            "dropped" => break Ok(None),
            "cannot" => break Err("This device cannot make videos."),
            _ => break Err(FAILED),
        }
    };
    if !matches!(end, Ok(Some(_))) {
        let _ = std::fs::remove_file(&part);
    }
    end
}

/// Some engines write a head of an MP4 file twice, and players then show a second of noise. The
/// first of two equal heads becomes free space.
fn mend(file: &mut (impl Read + Write + Seek)) -> std::io::Result<()> {
    let end = file.seek(SeekFrom::End(0))?;
    let (mut at, mut last) = (0, None);
    while at + 8 <= end {
        let mut head = [0; 8];
        file.seek(SeekFrom::Start(at))?;
        file.read_exact(&mut head)?;
        let size = u64::from(u32::from_be_bytes([head[0], head[1], head[2], head[3]]));
        if let Some(before) =
            last.replace((at, head)).filter(|b| b.1 == head && matches!(&head[4..], b"moof" | b"ftyp"))
        {
            file.seek(SeekFrom::Start(before.0 + 4))?;
            file.write_all(b"free")?;
        }
        if size < 8 {
            break;
        }
        at += size;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ride() -> Ride {
        let at = |i: u32| Pos::new(48.0, 11.0).moved(90.0, f64::from(i) * 3.0);
        let points: Vec<Point> = (0..=100)
            .filter(|i| !(40..70).contains(i))
            .map(|i| Point {
                t: i * 1000,
                pos: Some(at(i)),
                dist: f64::from(i) * 3.0,
                heart: Some(100 + i as u8),
                moving: true,
                ..Point::default()
            })
            .collect();
        Ride { way: pieces(&points), points, sport: Sport::Run, units: Units::Metric }
    }

    #[test]
    fn a_head_written_twice_is_kept_once() {
        let boxes = |names: &[&str]| -> Vec<u8> {
            names.iter().flat_map(|n| [&[0, 0, 0, 10][..], n.as_bytes(), &[7, 7]].concat()).collect()
        };
        let mut file = std::io::Cursor::new(boxes(&["ftyp", "ftyp", "moov", "moof", "mdat", "moof", "moof", "mdat"]));
        mend(&mut file).unwrap();
        assert_eq!(file.into_inner(), boxes(&["free", "ftyp", "moov", "moof", "mdat", "free", "moof", "mdat"]));
        let mut other = std::io::Cursor::new(vec![0x1a, 0x45, 0xdf, 0xa3, 1, 2, 3, 4, 5]);
        mend(&mut other).unwrap();
        assert_eq!(other.into_inner().len(), 9);
    }

    #[test]
    fn values_belong_to_their_second() {
        let ride = ride();
        let text = |t: i64| ride.values(t).into_iter().map(|v| format!("{} {}", v.name, v.text)).collect::<Vec<_>>();
        assert_eq!(text(20_500), ["Distance 0.06", "Time 0:20", "Pace 5:33", "Heart rate 120"]);
        // Nothing before the start, after the end and where the recording has a gap.
        for t in [-1, 60_000, 111_001] {
            assert!(text(t).iter().all(|v| v.ends_with('\u{2013}')), "{t}");
        }
    }

    #[test]
    fn the_video_finds_its_place() {
        let film = |at_ms| Some(film::Film { at_ms, seconds: 12.0 });
        assert_eq!(begins(film(Some(1_060_500)), 1_000_000, 100), Some(60));
        assert_eq!(begins(film(Some(995_000)), 1_000_000, 100), Some(-5));
        assert_eq!(begins(film(Some(2_000_000)), 1_000_000, 100), None);
        assert_eq!(begins(film(None), 1_000_000, 100), None);
        assert_eq!(begins(None, 1_000_000, 100), None);
    }

    #[test]
    fn the_heart_is_off_at_first() {
        assert!(is_on("Pace", &[]) && !is_on("Heart rate", &[]));
        assert!(is_on("Heart rate", &["Heart rate".into()]) && !is_on("Pace", &["Pace".into()]));
    }
}
