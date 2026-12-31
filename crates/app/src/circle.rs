// SPDX-License-Identifier: Apache-2.0
//! Friends of the made-up person, on a real server that somebody started for this. They sign up,
//! follow each other and share like anybody else, so every page can be tried with several people.

use crate::{
    model::{midnight, today, week_of},
    net,
    options::Options,
    screens::friends::{net::WeekShown, Friends},
    town,
};
use chrono::{Datelike, Days};
use paceborne_core::Sport;
use paceborne_formats::course::Course;
use paceborne_social::*;
use paceborne_story::library::library;
use paceborne_tracker::link::now_ms;
use std::time::Duration;

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;
const PASSWORD: &str = "made up, like everybody here";

/// The first is the one of the sample mode.
const PEOPLE: [(&str, &str, &str, Sex, u16); 6] = [
    ("robin", "Robin", "Runs along the harbour, mostly before breakfast.", Sex::Other, 1990),
    ("mika", "Mika Sund", "Training for the island round in June.", Sex::Male, 1987),
    ("tove", "Tove Lind", "Hills, please.", Sex::Female, 1983),
    ("jonas", "Jonas Berg", "Walks more than he runs.", Sex::Male, 1958),
    ("ines", "Ines Moreau", "Back after a long break.", Sex::Female, 1996),
    ("pim", "Pim de Wit", "New on Merrow.", Sex::Male, 2001),
];

struct One<'a> {
    address: &'a str,
    token: String,
}

type Res<T> = Result<T, String>;

fn ask<C: Call>(address: &str, token: Option<&str>, call: &C) -> Res<C::Answer> {
    let mut headers = vec![("Content-Type".into(), "application/json".into())];
    headers.extend(token.map(|t| ("Authorization".into(), format!("Bearer {t}"))));
    let body = serde_json::to_string(call).map_err(|e| e.to_string())?;
    let url = format!("{address}/api/{}", C::PATH);
    let (status, text) = net::wait(&net::Ask { url, headers, body: Some(body), ..net::Ask::default() })?;
    match status {
        200 => serde_json::from_str(&text).map_err(|e| e.to_string()),
        _ => Err(format!("{}: {text}", C::PATH)),
    }
}

impl One<'_> {
    fn ask<C: Call>(&self, call: C) -> Res<C::Answer> {
        ask(self.address, Some(&self.token), &call)
    }

    /// Shares a run or walk on one of the loops of the town.
    fn out(&self, name: &str, sport: Sport, start_ms: i64, meters: f64, pace: f64, seed: f64) -> Res<Item> {
        self.out_with(name, sport, start_ms, meters, pace, seed, &[])
    }

    /// The same with missions of the story.
    #[allow(clippy::too_many_arguments)]
    fn out_with(
        &self,
        name: &str,
        sport: Sport,
        start_ms: i64,
        meters: f64,
        pace: f64,
        seed: f64,
        missions: &[&str],
    ) -> Res<Item> {
        let way = town::loop_for(meters, false);
        let points = spots(way, meters, pace, seed);
        let climbed = points.windows(2).filter_map(|p| Some(p[1].alt? - p[0].alt?)).filter(|d| *d > 0.0).sum::<f32>();
        let seconds = (meters / 1000.0 * pace).round();
        let activity = Shared {
            key: format!("{name}-{start_ms}"),
            sport,
            name: name.into(),
            start_ms,
            meters: meters.round(),
            moving_s: seconds,
            elapsed_s: seconds + 40.0,
            ascent: Some(f64::from(climbed).round()),
            effort: Some((seconds / 60.0 * if sport.is_walk() { 0.5 } else { 1.3 }).round()),
            missions: missions.iter().map(|m| (*m).into()).collect(),
            ..Shared::default()
        };
        self.ask(Share { activity, points, seen: Seen::All, club: None, heat: true })
    }
}

/// `pace` is seconds for a kilometre.
fn spots(way: usize, meters: f64, pace: f64, seed: f64) -> Vec<Spot> {
    let step = (3000.0 / pace).max(meters / 4000.0);
    let count = (meters / step) as usize;
    (0..=count)
        .map(|i| {
            let d = i as f64 * step;
            let (pos, alt) = town::walk(d, way, seed);
            // Nobody keeps exactly the same pace.
            let t = d / 1000.0 * pace + 6.0 * (d / 400.0 + seed).sin();
            Spot { t: t.max(0.0) as f32, lat: pos.lat, lon: pos.lon, alt: Some(alt as f32), d: d as f32, heart: None }
        })
        .collect()
}

/// Signs the made-up person in. On an empty server everybody else is made first.
pub fn enter(address: &str, code: &str) -> Res<(String, Pass)> {
    let title = ask(address, None, &Hello {})?;
    let sign_in = |name: &str| {
        ask(address, None, &SignIn { name: name.into(), password: PASSWORD.into(), device: "Sample".into() })
    };
    if title.fresh {
        settle(address, code)?;
    }
    Ok((title.name, sign_in(PEOPLE[0].0)?))
}

fn settle(address: &str, code: &str) -> Res<()> {
    let mut all: Vec<One> = Vec::new();
    for (name, shown, text, sex, born) in PEOPLE {
        let invite = match all.first() {
            None => code.to_string(),
            Some(first) => first.ask(NewInvite {})?,
        };
        let call = SignUp {
            name: name.into(),
            password: PASSWORD.into(),
            shown: shown.into(),
            invite,
            device: "Sample".into(),
        };
        let one = One { address, token: ask(address, None, &call)?.token };
        let heavy = Some(if sex == Sex::Female { 55 } else { 75 });
        let mine = Mine {
            shown: shown.into(),
            text: text.into(),
            approves: true,
            findable: true,
            sex,
            born: Some(born),
            heavy,
        };
        one.ask(SetMe { mine })?;
        all.push(one);
    }
    let [robin, mika, tove, jonas, ines, pim] = all.as_slice() else { return Err("nobody".into()) };
    let friends = [(robin, "robin"), (mika, "mika"), (tove, "tove"), (jonas, "jonas"), (ines, "ines")];
    for (one, name) in friends {
        for (_, whom) in friends.iter().filter(|(_, whom)| *whom != name) {
            one.ask(SetFollow { name: (*whom).into(), on: true })?;
        }
    }
    for (one, _) in friends {
        for who in one.ask(Asks {})? {
            one.ask(AnswerAsk { name: who.name, yes: true })?;
        }
    }

    let club = robin.ask(SetClub {
        id: None,
        name: "Merrow Harbour Runners".into(),
        text: "Every Saturday at the harbour, at three speeds. Nobody runs alone.".into(),
        open: true,
    })?;
    for one in [mika, tove, jonas, ines] {
        one.ask(JoinClub { id: club.id.clone(), on: true })?;
    }
    let (night, now) = (midnight(today()), now_ms());
    let saturday =
        midnight(week_of(today()) + Days::new(if today().weekday().num_days_from_monday() < 5 { 5 } else { 12 }));
    let at = |days: i64, hour: i64| (night - days * DAY + hour * HOUR).min(now - 2 * HOUR);

    // The segment comes first, so that everything after it is timed there.
    let hill = town::loop_for(5000.0, false);
    let line: Vec<_> = (0..60).map(|i| town::walk(1200.0 + f64::from(i) * 15.0, hill, 0.0).0).collect();
    tove.ask(AddSegment { name: "Up from the harbour".into(), sport: Sport::Run, line, up: None })?;

    mika.out_with("Long one before the rain", Sport::Run, at(4, 7), 11_000.0, 322.0, 0.2, &["s01m01"])?;
    ines.out_with("First five again", Sport::Run, at(3, 18), 5000.0, 402.0, 0.5, &["s01m02"])?;
    jonas.out("To the lighthouse and back", Sport::Walk, at(2, 15), 5000.0, 690.0, 0.7)?;
    // The bus passes the segment too, but nobody runs like that.
    jonas.out("Forgot to stop before the bus", Sport::Run, at(5, 17), 5000.0, 80.0, 0.7)?;
    tove.out_with("Hills", Sport::Run, at(2, 7), 5000.0, 312.0, 0.9, &["s01m03", "s01m04"])?;
    let morning = at(1, 8);
    let ours = robin.out("Harbour lap", Sport::Run, morning, 5000.0, 345.0, 0.1)?;
    mika.out("With Robin and Tove", Sport::Run, morning + 4000, 5000.0, 341.0, 0.3)?;
    tove.out("Chatting all the way", Sport::Run, morning + 9000, 5000.0, 349.0, 0.6)?;
    for one in [mika, tove, jonas, ines] {
        one.ask(Cheer { id: ours.id.clone(), on: true })?;
    }
    mika.ask(Say { id: ours.id.clone(), text: "That last hill! Same time next week?".into() })?;
    jonas.ask(Say { id: ours.id.clone(), text: "I waved from the quay, @robin.".into() })?;
    let text = "The path by the wood is dry again. Bring a light, the lamps there are still out.";
    tove.ask(Post { text: text.into(), seen: Seen::Followers, club: Some(club.id.clone()), picture: None })?;
    ines.ask(Post {
        text: "Four weeks in a row. Slow, but in a row.".into(),
        seen: Seen::All,
        club: None,
        picture: None,
    })?;

    let way: Vec<_> = (0..=250).map(|i| town::walk(f64::from(i) * 20.0, hill, 0.0).0).collect();
    let event = Event {
        title: "Saturday at the harbour".into(),
        text: "We wait at every corner. Coffee after.".into(),
        at_ms: saturday + 9 * HOUR,
        offset_min: crate::system::offset_min(),
        minutes: 60,
        place: "The clock on the quay".into(),
        pos: way.first().copied(),
        way,
        sport: Sport::Run,
        meters: Some(5000.0),
        groups: vec!["Easy, 7:00".into(), "Steady, 6:00".into(), "Quick, 5:00".into()],
        every_days: Some(7),
        seen: Seen::All,
        ..Event::default()
    };
    let event = robin.ask(SetEvent { event, club: Some(club.id.clone()) })?;
    for (one, group) in [(robin, 1), (mika, 2), (tove, 2), (ines, 0)] {
        one.ask(Come { id: event.id.clone(), group: Some(group) })?;
    }
    // Yesterday was the first time, and from now on it is every week.
    let lap = Event {
        title: "Early lap of the harbour".into(),
        at_ms: morning,
        offset_min: crate::system::offset_min(),
        minutes: 45,
        place: "The clock on the quay".into(),
        pos: Some(town::walk(0.0, hill, 0.0).0),
        sport: Sport::Run,
        meters: Some(5000.0),
        seen: Seen::All,
        ..Event::default()
    };
    let lap = mika.ask(SetEvent { event: lap, club: None })?;
    for one in [robin, mika, tove, ines] {
        one.ask(Come { id: lap.id.clone(), group: Some(0) })?;
    }
    mika.ask(SetEvent { event: Event { every_days: Some(7), ..lap }, club: None })?;
    let challenge = |title: &str, aim, goal, sports: &[Sport]| Challenge {
        title: title.into(),
        aim,
        goal,
        sports: sports.to_vec(),
        from_ms: night - 10 * DAY,
        to_ms: night + 18 * DAY,
        seen: Seen::All,
        ..Challenge::default()
    };
    for (one, challenge) in [
        (mika, challenge("100 km together", Aim::Together, Some(100_000.0), &[])),
        (tove, challenge("Most metres up", Aim::MostAscent, None, &[Sport::Run])),
        (
            ines,
            Challenge {
                missions: library().season(1).map(|m| m.id.clone()).collect(),
                ..challenge("The first season together", Aim::Season, None, &[])
            },
        ),
    ] {
        let made = one.ask(SetChallenge { challenge, club: Some(club.id.clone()) })?;
        for (one, _) in friends {
            one.ask(JoinChallenge { id: made.id.clone(), on: true })?;
        }
    }

    let monday = week_of(today()).to_string();
    for (one, steps, meters, effort) in [
        (mika, 52_400, 31_000.0, 214.0),
        (tove, 47_100, 24_500.0, 236.0),
        (jonas, 61_800, 9000.0, 74.0),
        (ines, 38_200, 11_000.0, 97.0),
    ] {
        let week = Week { steps: Some(steps), meters: Some(meters), effort: Some(effort) };
        one.ask(SetWeek { monday: monday.clone(), week })?;
    }
    let thread = mika.ask(NewThread { names: vec!["robin".into()], title: String::new() })?;
    let way = town::loop_for(8000.0, true);
    let ground = (0..400).map(|i| town::walk(f64::from(i) * 20.0, way, 0.0)).map(|(pos, alt)| (pos, Some(alt as f32)));
    let round = Course::new("Round by the wood", Sport::Run, ground);
    for (one, text, route) in [
        (mika, "Are you in for this one on Sunday?", Some(round)),
        (robin, "Yes, if we start after nine.", None),
        (mika, "Nine thirty at the clock then.", None),
    ] {
        one.ask(Write { thread: thread.id.clone(), text: text.into(), item: None, route })?;
    }
    pim.ask(SetFollow { name: "robin".into(), on: true })?;

    // Somebody is out just now, and goes on as long as this program runs.
    let live = mika.ask(StartLive { title: "Easy lap".into(), hours: 2, followers: true })?;
    let mika = (address.to_string(), mika.token.clone());
    std::thread::spawn(move || {
        let way = town::loop_for(7000.0, false);
        let all = spots(way, 14_000.0, 350.0, 0.4);
        let mut sent = 0;
        let begin = std::time::Instant::now();
        loop {
            let t = begin.elapsed().as_secs_f32();
            let next = all.partition_point(|s| s.t <= t);
            let call = SendLive { token: live.token.clone(), spots: all[sent..next].to_vec() };
            if sent == all.len() || (next > sent && ask(&mika.0, Some(&mika.1), &call).is_err()) {
                return;
            }
            sent = next;
            std::thread::sleep(Duration::from_secs(5));
        }
    });
    Ok(())
}

/// Switches the server on for the made-up person.
pub async fn join(friends: Friends, options: Options) {
    let Some(address) = options.server.filter(|_| options.sample) else { return };
    let (send, done) = tokio::sync::oneshot::channel();
    let (to, code) = (address.clone(), options.code.unwrap_or_default());
    std::thread::spawn(move || {
        let _ = send.send(enter(&to, &code));
    });
    match done.await {
        Ok(Ok((title, pass))) => {
            friends.set(|k| {
                k.week = WeekShown { steps: true, meters: true, effort: true };
                k.seen = Seen::Followers;
            });
            friends.came_in(address, title, pass);
        }
        Ok(Err(e)) => friends.app.warn(e),
        Err(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use paceborne_core::geo::Bounds;
    use paceborne_server::{http, Conf, Server};
    use std::sync::Arc;

    /// Six people on a real server, over the network of this machine.
    #[test]
    fn a_circle_of_friends_settles_on_an_empty_server() {
        let conf =
            Conf { name: "Merrow".into(), open: false, address: String::new(), code: "first".into(), room: 1 << 20 };
        let server = Arc::new(Server::open(std::path::Path::new(""), conf).unwrap());
        let (send, address) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            tokio::runtime::Runtime::new().unwrap().block_on(async {
                let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
                send.send(format!("http://{}", socket.local_addr().unwrap())).unwrap();
                axum::serve(socket, http::routes(server)).await.unwrap();
            });
        });
        let address = address.recv().unwrap();
        assert!(enter(&address, "guess").is_err());
        let (title, pass) = enter(&address, "first").unwrap();
        assert_eq!((title.as_str(), pass.me.asks), ("Merrow", 1));
        let robin = One { address: &address, token: pass.token };
        let feed = robin.ask(Feed { before_ms: None, club: None }).unwrap();
        assert!(feed.len() >= 7, "{}", feed.len());
        let ours = feed.iter().find(|i| i.by.me && i.activity.is_some()).unwrap();
        assert_eq!((ours.cheers, ours.comments, ours.with.len()), (4, 2, 2));
        let begin = town::walk(1200.0, town::loop_for(5000.0, false), 0.0).0;
        let within = Bounds::of([begin.moved(225.0, 900.0), begin.moved(45.0, 900.0)]).unwrap();
        let near = robin.ask(Segments { within, sport: None }).unwrap();
        assert_eq!(near.len(), 1);
        assert!(near[0].people >= 3 && near[0].mine_s.is_some(), "{near:?}");
        let segment = GetSegment {
            id: near[0].id.clone(),
            among: Among::ALL[0],
            club: None,
            sex: Some(Sex::Male),
            age: None,
            weight: None,
            since_ms: None,
        };
        let men = robin.ask(segment).unwrap().1;
        assert_eq!(men.len(), 2, "{men:?}");
        // The bus is left out.
        assert!(men.iter().all(|p| p.value > 120.0), "{men:?}");
        let events = robin.ask(Events { near: None }).unwrap();
        // Ines said yes and stayed at home.
        assert_eq!(events.iter().map(|e| e.came.len()).max(), Some(3), "{events:?}");
        // A second start finds everybody there already.
        assert!(enter(&address, "").is_ok());
        assert_eq!(robin.ask(Lives {}).unwrap().len(), 1);
    }
}
