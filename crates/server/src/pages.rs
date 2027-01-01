// SPDX-License-Identifier: Apache-2.0
//! Pages for people without the app: what somebody shared with everybody, and a live position for
//! those who have its link. Plain HTML that loads nothing from anywhere.

use crate::*;
use paceborne_core::{geo::Pos, sport::Rate, units::Units};
use paceborne_social::*;

const STYLE: &str = "
:root{color-scheme:light dark;--back:#f6f4ef;--card:#fff;--ink:#1c1a17;--soft:#625d55;--line:#c2410c}
@media(prefers-color-scheme:dark){:root{--back:#141210;--card:#1f1c19;--ink:#f3efe8;--soft:#aaa297;--line:#fb923c}}
body{margin:0;background:var(--back);color:var(--ink);font:17px/1.5 system-ui,sans-serif}
main{max-width:640px;margin:0 auto;padding:24px 16px 48px}
h1{font-size:28px;line-height:1.2;margin:4px 0 12px}p{margin:8px 0}.soft{color:var(--soft)}
.card{background:var(--card);border-radius:16px;padding:16px;margin:16px 0}
svg{display:block;width:100%;height:auto;max-height:60vh}path{fill:none;stroke:var(--line);stroke-width:4;stroke-linejoin:round;stroke-linecap:round}
circle{fill:var(--line)}dl{display:grid;grid-template-columns:repeat(auto-fit,minmax(120px,1fr));gap:16px;margin:0}
dt{color:var(--soft);font-size:14px}dd{margin:0;font-size:24px;font-weight:650;font-variant-numeric:tabular-nums}
a{color:inherit}";

/// Less space around it, and a drawing that leaves room for the values.
const FRAMED: &str =
    "<style>body main{padding:12px}h1{font-size:22px}.card{margin:12px 0}svg{max-height:220px}</style>";

pub fn safe(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// `head` is HTML already.
pub fn page(title: &str, head: &str, body: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <meta name=\"robots\" content=\"noindex\">{head}<title>{}</title><style>{STYLE}</style></head><body><main>{body}</main></body></html>",
        safe(title)
    )
}

fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

fn when(ms: i64, offset_min: i32, shape: &str) -> String {
    chrono::DateTime::from_timestamp_millis(ms + i64::from(offset_min) * 60_000)
        .map(|d| d.format(shape).to_string())
        .unwrap_or_default()
}

/// The way as a small drawing, and a dot at its end while somebody is on it.
fn drawing(line: &[Pos], dot: bool) -> String {
    let Some(first) = line.first() else { return String::new() };
    let flat: Vec<(f64, f64)> = line.iter().map(|p| p.flat(*first)).collect();
    let (mut w, mut s, mut e, mut n) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for (x, y) in &flat {
        (w, s, e, n) = (w.min(*x), s.min(*y), e.max(*x), n.max(*y));
    }
    let scale = (560.0 / (e - w).max(1.0)).min(400.0 / (n - s).max(1.0));
    let (width, height) = ((e - w) * scale + 40.0, (n - s) * scale + 40.0);
    let at = |(x, y): &(f64, f64)| (20.0 + (x - w) * scale, 20.0 + (n - y) * scale);
    let d: Vec<String> = flat.iter().map(at).map(|(x, y)| format!("{x:.1} {y:.1}")).collect();
    let end = flat
        .last()
        .map(at)
        .filter(|_| dot)
        .map(|(x, y)| format!("<circle cx=\"{x:.1}\" cy=\"{y:.1}\" r=\"9\"/>"))
        .unwrap_or_default();
    format!(
        "<svg viewBox=\"0 0 {width:.0} {height:.0}\" role=\"img\" aria-label=\"The way\"><path d=\"M{}\"/>{end}</svg>",
        d.join("L")
    )
}

fn facts(rows: &[(&str, String)]) -> String {
    let rows: String = rows.iter().map(|(k, v)| format!("<div><dt>{k}</dt><dd>{}</dd></div>", safe(v))).collect();
    format!("<dl class=\"card\">{rows}</dl>")
}

fn rate(sport: paceborne_core::Sport, meters: f64, seconds: f64) -> Option<(&'static str, String)> {
    if meters < 1.0 || seconds < 1.0 {
        return None;
    }
    match sport.rate() {
        Rate::Pace => Some(("Pace", format!("{} /km", clock(seconds / meters * 1000.0)))),
        Rate::Speed => Some(("Speed", format!("{:.1} km/h", meters / seconds * 3.6))),
        Rate::SwimPace => Some(("Pace", format!("{} /100 m", clock(seconds / meters * 100.0)))),
        Rate::None => None,
    }
}

impl Server {
    pub fn home(&self) -> Res<String> {
        let about = self.call(None, Hello {})?;
        let how = match (about.fresh, about.open) {
            (true, _) => "Nobody has an account yet. The first one needs the code from the log of the server.",
            (_, true) => "Everybody may make an account.",
            _ => "A new account needs an invitation from somebody who is here already.",
        };
        let name = safe(&about.name);
        Ok(page(
            &about.name,
            "",
            &format!(
                "<h1>{name}</h1><p>This is a Paceborne server for a circle of friends or a club.</p>\
                 <p>In the app, open Friends and enter the address of this page. {how}</p>"
            ),
        ))
    }

    /// Only what is shown to everybody: a stranger asks without a pass.
    pub fn activity_page(&self, id: &str) -> Res<String> {
        self.activity_body(id).map(|(title, body)| page(&title, "", &body))
    }

    /// The same for a frame in another web page, where a click opens the whole page beside it.
    pub fn embed_page(&self, id: &str) -> Res<String> {
        let (title, body) = self.activity_body(id)?;
        let link = format!(
            "<p class=\"soft\"><a href=\"/a/{}\" target=\"_blank\" rel=\"noreferrer\">Open on {}</a></p>",
            safe(id),
            safe(&self.conf.name)
        );
        Ok(page(&title, FRAMED, &(body + &link)))
    }

    fn activity_body(&self, id: &str) -> Res<(String, String)> {
        let item = self.with_ask(None, |ask| ask.item(id))?;
        let by = safe(&item.by.shown);
        let Some(a) = item.activity else {
            let title = format!("{} on {}", item.by.shown, self.conf.name);
            let words = safe(&item.text).replace('\n', "<br>");
            return Ok((title, format!("<p class=\"soft\">{by}</p><div class=\"card\">{words}</div>")));
        };
        let name = if a.name.is_empty() { a.sport.name() } else { &a.name };
        let day = when(a.start_ms, a.offset_min, if a.hour_hidden { "%-d %B %Y" } else { "%-d %B %Y, %H:%M" });
        let mut rows = Vec::new();
        if a.meters > 0.0 {
            rows.push(("Distance", Units::Metric.distance_named(a.meters)));
        }
        rows.push(("Moving time", clock(a.moving_s)));
        rows.extend(rate(a.sport, a.meters, a.moving_s));
        rows.extend(a.ascent.map(|m| ("Climbed", Units::Metric.height(m))));
        rows.extend(a.avg_heart.map(|h| ("Heart rate", format!("{h:.0} bpm"))));
        let way = if item.line.len() > 1 {
            format!("<div class=\"card\">{}</div>", drawing(&item.line, false))
        } else {
            String::new()
        };
        let note =
            if a.note.is_empty() { String::new() } else { format!("<p>{}</p>", safe(&a.note).replace('\n', "<br>")) };
        let body = format!(
            "<p class=\"soft\">{by}, {}, {day}</p><h1>{}</h1>{note}{way}{}",
            safe(a.sport.name()),
            safe(name),
            facts(&rows)
        );
        Ok((name.into(), body))
    }

    /// For those who have the link. It asks again by itself while somebody is out.
    pub fn live_page(&self, token: &str) -> Res<String> {
        let (live, now) = self.with_ask(None, |ask| Ok((ask.live(token)?, ask.now)))?;
        let by = safe(&live.person.shown);
        let title = if live.title.is_empty() { format!("{} is out", live.person.shown) } else { live.title.clone() };
        if live.ended {
            let body = format!("<p class=\"soft\">{by}</p><h1>{}</h1><div class=\"card\">This live position has ended. The way is no longer here.</div>", safe(&title));
            return Ok(page(&title, "", &body));
        }
        let line: Vec<Pos> = live.spots.iter().map(|s| Pos { lat: s.lat, lon: s.lon }).collect();
        let ago = |ms: i64| match (now - ms) / 1000 {
            s if s < 60 => format!("{} s ago", s.max(0)),
            s if s < 3600 => format!("{} min ago", s / 60),
            s => format!("{} h {} min ago", s / 3600, s / 60 % 60),
        };
        let mut rows =
            vec![("Out for", clock((now - live.started_ms) as f64 / 1000.0)), ("Last sign", ago(live.heard_ms))];
        let mut place = "<p>No position has come in yet.</p>".to_string();
        if let Some(last) = live.spots.last() {
            rows.push(("Distance", Units::Metric.distance_named(f64::from(last.d))));
            rows.push(("Last position", ago(live.started_ms + (f64::from(last.t) * 1000.0) as i64)));
            rows.extend(last.heart.map(|h| ("Heart rate", format!("{h} bpm"))));
            place = format!(
                "<p><a href=\"geo:{0:.5},{1:.5}\">{0:.5}, {1:.5}</a> (<a rel=\"noreferrer\" href=\"https://www.openstreetmap.org/?mlat={0:.5}&amp;mlon={1:.5}#map=16/{0:.5}/{1:.5}\">on OpenStreetMap</a>)</p>",
                last.lat, last.lon
            );
        }
        let late = if now - live.heard_ms > 5 * 60_000 {
            "<p class=\"card\">Nothing has come in for some minutes. The phone may have no network there.</p>"
        } else {
            ""
        };
        let way =
            if line.is_empty() { String::new() } else { format!("<div class=\"card\">{}</div>", drawing(&line, true)) };
        let body = format!(
            "<p class=\"soft\">{by}</p><h1>{}</h1>{late}{way}{}{place}<p class=\"soft\">This page loads again every 20 seconds.</p>",
            safe(&title),
            facts(&rows)
        );
        Ok(page(&title, "<meta http-equiv=\"refresh\" content=\"20\">", &body))
    }

    /// An event for a calendar.
    pub fn event_file(&self, id: &str) -> Res<String> {
        let e = self.with_ask(None, |ask| ask.event(id))?;
        let esc = |t: &str| {
            t.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n").replace('\r', "")
        };
        let stamp = |ms: i64| when(ms, 0, "%Y%m%dT%H%M%SZ");
        let mut lines = vec![
            "BEGIN:VCALENDAR".into(),
            "VERSION:2.0".into(),
            "PRODID:-//Paceborne//Server//EN".into(),
            "BEGIN:VEVENT".into(),
            format!("UID:{id}@paceborne"),
            format!("DTSTAMP:{}", stamp(e.at_ms)),
            format!("DTSTART:{}", stamp(e.at_ms)),
            format!("DTEND:{}", stamp(e.at_ms + i64::from(e.minutes) * 60_000)),
            format!("SUMMARY:{}", esc(&e.title)),
        ];
        if let Some(days) = e.every_days {
            lines.push(format!("RRULE:FREQ=DAILY;INTERVAL={days}"));
        }
        if !e.text.is_empty() {
            lines.push(format!("DESCRIPTION:{}", esc(&e.text)));
        }
        if !e.place.is_empty() {
            lines.push(format!("LOCATION:{}", esc(&e.place)));
        }
        if let Some(p) = e.pos {
            lines.push(format!("GEO:{:.6};{:.6}", p.lat, p.lon));
        }
        lines.extend(["END:VEVENT".into(), "END:VCALENDAR".into()]);
        Ok(lines.iter().map(|l| folded(l) + "\r\n").collect())
    }
}

/// Lines of a calendar have at most 75 bytes; longer ones go on after a space.
fn folded(line: &str) -> String {
    let mut out = String::new();
    let mut size = 0;
    for c in line.chars() {
        if size + c.len_utf8() > 73 {
            out.push_str("\r\n ");
            size = 1;
        }
        out.push(c);
        size += c.len_utf8();
    }
    out
}
