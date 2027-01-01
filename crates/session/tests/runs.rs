// SPDX-License-Identifier: Apache-2.0
//! Whole runs, second by second, on a made-up route.

use paceborne_core::{filter::Fix, geo::Pos, recorder::Command, workout, Point, Sport};
use paceborne_formats::course::Course;
use paceborne_route::{segment::Effort, Segment};
use paceborne_session::*;

struct Host {
    session: Session,
    ms: i64,
    pos: Pos,
    journal: Option<Journal>,
    effects: Vec<Effect>,
}

impl Host {
    fn new(plan: Plan) -> Host {
        Host {
            session: Session::new(plan),
            ms: 1_750_000_000_000,
            pos: Pos::new(46.0, 7.0),
            journal: None,
            effects: vec![],
        }
    }

    fn give(&mut self, input: SessionInput) {
        if let Some(journal) = &mut self.journal {
            journal.add(self.ms, &input).unwrap();
        }
        let effects = self.session.input(self.ms, &input);
        self.effects.extend(effects);
    }

    fn command(&mut self, command: Command) {
        self.give(SessionInput::Sensor(paceborne_core::Input::Do(command)));
    }

    fn go(&mut self, seconds: u32, speed: f64) {
        for i in 0..seconds {
            self.ms += 1000;
            self.pos = self.pos.moved(200.0, speed);
            let fix = Fix { pos: self.pos, alt: Some(400.0), accuracy: 6.0, speed: Some(speed as f32) };
            self.give(SessionInput::Sensor(paceborne_core::Input::Fix(fix)));
            if speed > 0.5 {
                self.give(SessionInput::Sensor(paceborne_core::Input::Steps(2 + i % 2)));
            }
            self.give(SessionInput::Sensor(paceborne_core::Input::Tick));
        }
    }
}

#[test]
fn a_run_that_was_killed_goes_on() {
    let dir = std::env::temp_dir().join(format!("paceborne-journal-{}", std::process::id()));
    let path = dir.join("run.journal");
    let plan = Plan { goal: Some(Target::Meters(3000.0)), ..Plan::default() };
    let mut host = Host::new(plan.clone());
    host.journal = Some(Journal::create(&path, &plan).unwrap());
    host.command(Command::Start);
    host.go(500, 2.8);
    let before = host.session.state();
    let (ms, pos) = (host.ms, host.pos);
    drop(host);
    // The last line was written only in part.
    {
        use std::io::Write as _;
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"[17500004,{\"s\":{\"fi").unwrap();
    }
    let (session, last, journal) = Journal::restore(&path).unwrap().unwrap();
    assert_eq!(last, ms);
    assert_eq!(session.state(), before);
    let mut host = Host { session, ms, pos, journal: Some(journal), effects: vec![] };
    host.go(800, 2.8);
    host.command(Command::Finish);
    assert!(host.effects.iter().any(|e| matches!(e, Effect::Cue(c) if c.contains(&"goal-reached".to_string()))));
    let r = host.session.recording();
    assert!((r.activity.summary.meters - 1300.0 * 2.8).abs() < 50.0);
    // The journal holds the whole run now.
    let (again, ..) = journal::replay(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(again.recording(), r);
    std::fs::remove_dir_all(dir).unwrap();
}

/// What version 0.1.133 wrote during a mission.
fn old_journal(kind: &str, sport: Sport, seconds: i64, speed: f64) -> Vec<u8> {
    let mut plan = serde_json::to_value(Plan { id: "old".into(), ..Plan::default() }).unwrap();
    plan["settings"]["sport"] = serde_json::to_value(sport).unwrap();
    plan["mission"] = serde_json::json!({
        "mission": {"id": "s01m04", "title": "The Long Wall", "kind": kind, "scenes": [{"at": "Start", "beats": []}]},
        "length": {"Seconds": 1800.0}, "chase": {"on": true}, "flags": ["way-a"], "from_scene": 0, "seed": 7,
    });
    plan["then"] = serde_json::json!([plan["mission"]]);
    plan["radio"] = serde_json::json!([plan["mission"]]);
    plan["crossings"] = serde_json::json!([{"lat": 46.0, "lon": 7.0}]);
    plan["cues"]["loud"] = serde_json::json!({"story": 80, "cues": 90, "effects": 70, "music": 60});
    let mut out = format!("{plan}\n");
    let mut pos = Pos::new(46.0, 7.0);
    for s in 0..=seconds {
        let ms = 1_750_000_000_000 + s * 1000;
        let mut line = |input: &SessionInput| {
            out += &serde_json::to_string(&(ms, input)).unwrap();
            out.push('\n');
        };
        if s == 0 {
            line(&SessionInput::Sensor(paceborne_core::Input::Do(Command::Start)));
            continue;
        }
        if speed > 0.0 {
            pos = pos.moved(200.0, speed);
            let fix = Fix { pos, alt: Some(400.0), accuracy: 6.0, speed: Some(speed as f32) };
            line(&SessionInput::Sensor(paceborne_core::Input::Fix(fix)));
            line(&SessionInput::Sensor(paceborne_core::Input::Heart(150)));
        }
        line(&SessionInput::Sensor(paceborne_core::Input::Steps(if speed > 0.0 { 3 } else { 0 })));
        line(&SessionInput::Sensor(paceborne_core::Input::Tick));
        if s % 20 == 0 {
            out += &format!("[{ms},{{\"played\":{}}}]\n[{ms},{{\"choose\":1}}]\n[{ms},\"skip\"]\n", s / 20);
        }
    }
    out.into_bytes()
}

#[test]
fn a_mission_of_an_older_version_goes_on_as_a_run() {
    let bytes = old_journal("story", Sport::Run, 600, 3.0);
    let (session, last, good) = journal::replay(&bytes).unwrap();
    assert_eq!((last, good), (1_750_000_600_000, bytes.len()));
    let r = session.recording();
    assert!((r.activity.summary.meters - 1800.0).abs() < 30.0, "{:?}", r.activity.summary);
    assert_eq!((r.activity.summary.avg_heart, r.activity.id.as_str()), (Some(150.0), "old"));
    assert!(r.activity.summary.moving_s > 590.0 && r.points.len() > 500);
    assert!(r.activity.name.is_empty() && r.activity.extra.is_empty(), "{:?}", r.activity);
    assert_eq!((session.plan().cues.loud.cues, session.plan().cues.loud.music), (90, 60));

    // Nobody moves in a room, and the time counts all the same.
    let (session, ..) = journal::replay(&old_journal("home", Sport::Strength, 600, 0.0)).unwrap();
    assert_eq!(session.recording().activity.summary.moving_s, 600.0);
}

#[test]
fn intervals_are_announced() {
    let workout = workout::Workout::intervals(
        "3 × 1 min",
        120.0,
        3,
        workout::Length::Seconds(60.0),
        workout::Length::Seconds(60.0),
        60.0,
    );
    let mut host = Host::new(Plan { workout: Some(workout), ..Plan::default() });
    host.command(Command::Start);
    host.go(560, 3.0);
    let count = |clip: &str| {
        host.effects.iter().filter(|e| matches!(e, Effect::Cue(c) if c.contains(&clip.to_string()))).count()
    };
    assert_eq!((count("hard-now"), count("easy-now"), count("last-one"), count("cool-down")), (3, 3, 1, 1));
    assert!(host.session.state().workout_done);
    host.command(Command::Finish);
    let laps = host.session.recording().activity.laps;
    let names: Vec<&str> = laps.iter().map(|l| l.label.as_str()).collect();
    assert_eq!(names[..3], ["Warm up", "Work 1 of 3", "Recover 1 of 3"]);
    assert!((58.0..63.0).contains(&laps[1].moving_s), "{:?}", laps[1]);
    // No lap is cut by the kilometre, and what comes after the workout has no name.
    assert_eq!(names.iter().filter(|n| n.is_empty()).count(), 1, "{names:?}");
}

#[test]
fn steps_ended_by_hand_are_named_once() {
    let once = |kind, s| workout::Part::Once(workout::Step::new(kind, workout::Length::Seconds(s)));
    let parts = vec![once(workout::StepKind::WarmUp, 600.0), once(workout::StepKind::Work, 600.0)];
    let workout = workout::Workout { name: "Two".into(), parts, ..workout::Workout::default() };
    let mut host = Host::new(Plan { workout: Some(workout), ..Plan::default() });
    host.command(Command::Start);
    host.go(60, 3.0);
    host.command(Command::Lap);
    host.go(60, 3.0);
    host.command(Command::Finish);
    let laps = host.session.recording().activity.laps;
    let of: Vec<(&str, bool)> = laps.iter().map(|l| (l.label.as_str(), l.by_hand)).collect();
    assert_eq!(of, [("Warm up", true), ("Work", false)]);
}

#[test]
fn half_way_is_the_place_to_turn_round() {
    for and_back in [false, true] {
        let mut host = Host::new(Plan { goal: Some(Target::Meters(1000.0)), and_back, ..Plan::default() });
        host.command(Command::Start);
        let mut told = |seconds: u32| {
            host.effects.clear();
            host.go(seconds, 2.5);
            let says =
                |clip: &str| host.effects.iter().any(|e| matches!(e, Effect::Cue(c) if c.contains(&clip.to_string())));
            (says("halfway"), says("turn-around"), says("goal-reached"))
        };
        assert_eq!(told(180), (false, false, false));
        assert_eq!(told(40), (true, and_back, false));
        assert_eq!(told(200), (false, false, true));
    }
}

#[test]
fn energy_and_hard_minutes_are_goals_too() {
    let who = paceborne_train::Athlete { max_heart: Some(180.0), ..Default::default() };
    // At 3 m/s without a heart rate every minute of a run is hard and counts twice.
    for (goal, all) in [(Target::Minutes(10.0, who), 10.0), (Target::Kcal(60.0), 60.0)] {
        let mut host = Host::new(Plan { goal: Some(goal), ..Plan::default() });
        host.command(Command::Start);
        host.go(180, 3.0);
        let (kept, done) = host.session.state().goal.unwrap();
        assert_eq!(kept, goal);
        assert!(done > all * 0.4 && done < all, "{done}");
        host.go(180, 3.0);
        assert!(host.session.state().goal.unwrap().1 >= all);
        assert!(host.effects.iter().any(|e| matches!(e, Effect::Cue(c) if c.contains(&"goal-reached".to_string()))));
    }
    // Journals of older versions named them the same.
    assert_eq!(serde_json::from_str::<Target>("{\"Meters\":5000.0}").unwrap(), Target::Meters(5000.0));
}

#[test]
fn an_indoor_workout_needs_nothing_but_time() {
    let mut plan = Plan::default();
    plan.settings.sport = Sport::Strength;
    let mut session = Session::new(plan);
    session.input(0, &SessionInput::Sensor(paceborne_core::Input::Do(Command::Start)));
    for s in 1..=600 {
        session.input(s * 1000, &SessionInput::Sensor(paceborne_core::Input::Tick));
    }
    let r = session.recording();
    assert_eq!(r.activity.summary.moving_s, 600.0);
    assert!(r.points.iter().all(|p: &Point| p.pos.is_none()));
}

#[test]
fn a_segment_is_raced_against_the_best_time() {
    let start = Pos::new(46.0, 7.0);
    let points: Vec<Point> = (0..400u32)
        .map(|i| {
            let dist = f64::from(i) * 3.0;
            Point { t: i * 1000, dist, pos: Some(start.moved(200.0, dist)), moving: true, ..Point::default() }
        })
        .collect();
    let segment = Segment::cut("a", "Long lane", Sport::Run, &points, 300.0, 900.0).unwrap();
    let best = segment.efforts(&points).pop();
    let race = |best, rival| {
        let races = vec![Race { segment: segment.clone(), best, rival, who: None }];
        let mut host = Host::new(Plan { races, ..Plan::default() });
        host.command(Command::Start);
        host.go(60, 3.3);
        assert_eq!(host.session.state().race, None, "not there yet");
        host.go(100, 3.3);
        let on = host.session.state().race.unwrap();
        assert!(!on.finished && (150.0..320.0).contains(&on.done), "{on:?}");
        host.go(120, 3.3);
        (host.session.state().race.unwrap(), on, host)
    };
    let (end, on, mut host) = race(best.clone(), None);
    assert!((3.0..12.0).contains(&on.ahead.unwrap()), "{on:?}");
    assert!(end.finished && (end.seconds - 181.8).abs() < 4.0 && (end.ahead.unwrap() - 18.2).abs() < 4.0, "{end:?}");
    let said: Vec<String> =
        host.effects.iter().filter_map(|e| if let Effect::Cue(c) = e { Some(c.join(" ")) } else { None }).collect();
    assert!(said.iter().any(|c| c.contains("personal-best time n-3 minutes") && c.contains("ahead-by")), "{said:?}");
    assert!(said.iter().any(|c| c == "go") && said.iter().any(|c| c.starts_with("halfway ahead-by")), "{said:?}");
    host.go(60, 3.3);
    assert_eq!(host.session.state().race, None, "the result goes away");
    // The first time there is nothing to compare with.
    let (end, ..) = race(None, None);
    assert!(end.finished && end.ahead.is_none());
    // The last time was slower than the best. It is raced, but only the best makes a record.
    let slower =
        best.clone().map(|b| Effort { seconds: b.seconds * 1.5, at: b.at.iter().map(|s| s * 1.5).collect(), ..b });
    let (end, against_last, _) = race(best, slower);
    assert!(against_last.other && against_last.ahead.unwrap() > on.ahead.unwrap() + 20.0, "{against_last:?}");
    assert!(!end.other && (end.ahead.unwrap() - 18.2).abs() < 4.0, "{end:?}");
}

#[test]
fn a_route_is_run_by_the_plan() {
    let start = Pos::new(46.0, 7.0);
    let course = Course::new("Lane", Sport::Run, [(start, None), (start.moved(200.0, 2000.0), None)]);
    let mut host = Host::new(Plan { course: Some(course.clone()), course_s: Some(700.0), ..Plan::default() });
    host.command(Command::Start);
    // Waiting at the start costs nothing.
    host.go(60, 0.0);
    host.go(300, 3.3);
    let on = host.session.state().way.unwrap().plan.unwrap();
    assert!((on.ahead - 46.0).abs() < 10.0 && (on.likely.unwrap() - 606.0).abs() < 20.0, "{on:?}");
    assert!((on.speed.unwrap() - 2000.0 / 700.0).abs() < 0.05, "{on:?}");
    host.go(330, 3.3);
    let way = host.session.state().way.unwrap();
    assert!(way.finished && (way.plan.unwrap().ahead - 94.0).abs() < 15.0, "{way:?}");
    let said = |host: &Host| -> Vec<String> {
        let clips = |e: &Effect| if let Effect::Cue(c) | Effect::Turn(c) = e { Some(c.join(" ")) } else { None };
        host.effects.iter().filter_map(clips).collect()
    };
    let heard = said(&host);
    assert!(heard.iter().any(|c| c.contains("distance") && c.contains("ahead-by")), "{heard:?}");
    assert!(heard.iter().any(|c| c.starts_with("arrived ahead-by")), "{heard:?}");
    // Without a time there is nothing to compare with.
    let mut host = Host::new(Plan { course: Some(course), ..Plan::default() });
    host.command(Command::Start);
    host.go(330, 3.3);
    assert_eq!(host.session.state().way.unwrap().plan, None);
    assert!(said(&host).iter().all(|c| !c.contains("ahead-by")));
}

#[test]
fn reminds_to_drink() {
    let cues = CueSettings { drink: Some(15), every: Every::Never, ..CueSettings::default() };
    let mut host = Host::new(Plan { cues, ..Plan::default() });
    host.command(Command::Start);
    let drinks = |host: &Host| {
        host.effects.iter().filter(|e| matches!(e, Effect::Cue(c) if c.contains(&"drink".to_string()))).count()
    };
    host.go(890, 3.0);
    assert_eq!(drinks(&host), 0);
    host.go(20, 3.0);
    assert_eq!(drinks(&host), 1);
    assert!(host.session.state().notices.iter().any(|(_, n)| *n == Notice::Drink));
    host.go(900, 3.0);
    assert_eq!(drinks(&host), 2);
}

#[test]
fn a_segment_is_raced_against_another_person() {
    let start = Pos::new(46.0, 7.0);
    let line = [start, start.moved(200.0, 600.0)];
    let segment = Segment::from_line("a", "Long lane", Sport::Run, &line).unwrap();
    let rival = Some(segment.steady(170.0));
    let races = vec![Race { segment, best: None, rival, who: Some("Mira".into()) }];
    let mut host = Host::new(Plan { races, ..Plan::default() });
    host.command(Command::Start);
    host.go(100, 3.0);
    let on = host.session.state().race.unwrap();
    assert!(on.other && on.who.as_deref() == Some("Mira") && on.ahead.unwrap() < -5.0, "{on:?}");
    host.go(110, 3.0);
    let end = host.session.state().race.unwrap();
    assert!(end.finished && end.ahead.is_none() && (end.beat.unwrap() + 30.0).abs() < 4.0, "{end:?}");
}

#[test]
fn a_forgotten_recording_says_so() {
    let mut session = Session::new(Plan::default());
    let tick = |session: &mut Session, from: i64, to: i64| {
        let mut buzzes = 0;
        for s in from..to {
            let out = session.input(s * 1000, &SessionInput::Sensor(paceborne_core::Input::Tick));
            buzzes += out.iter().filter(|e| matches!(e, Effect::Buzz(Buzz::Long))).count();
        }
        buzzes
    };
    let tell = |session: &mut Session, s: i64, c| {
        drop(session.input(s * 1000, &SessionInput::Sensor(paceborne_core::Input::Do(c))))
    };
    tell(&mut session, 0, Command::Start);
    assert_eq!(tick(&mut session, 1, 60), 0);
    tell(&mut session, 60, Command::Pause);
    assert_eq!((tick(&mut session, 61, 600), session.stopped_min()), (0, Some(8)));
    assert_eq!((tick(&mut session, 600, 1800), session.stopped_min()), (1, Some(28)));
    assert_eq!(tick(&mut session, 1800, 9000), 2, "then it gives up");
    tell(&mut session, 9000, Command::Resume);
    assert_eq!((tick(&mut session, 9001, 9100), session.stopped_min()), (0, None));
}

#[test]
fn a_run_that_ended_indoors_asks_too() {
    let mut host = Host::new(Plan::default());
    host.command(Command::Start);
    host.go(120, 3.0);
    assert_eq!(host.session.stopped_min(), None);
    // No place arrives any more, so nothing says that it stands still.
    for _ in 0..660 {
        host.ms += 1000;
        host.give(SessionInput::Sensor(paceborne_core::Input::Tick));
    }
    assert_eq!(host.session.stopped_min(), Some(10));
    assert_eq!(host.effects.iter().filter(|e| matches!(e, Effect::Buzz(Buzz::Long))).count(), 1);
    host.go(20, 3.0);
    assert_eq!(host.session.stopped_min(), None);
}

#[test]
fn a_treadmill_goes_at_the_speed_set_by_hand() {
    let mut plan = Plan { goal: Some(Target::Meters(1000.0)), ..Plan::default() };
    plan.settings.sport = Sport::Treadmill;
    plan.settings.pace = Some(2.5);
    let mut session = Session::new(plan);
    session.input(0, &SessionInput::Sensor(paceborne_core::Input::Do(Command::Start)));
    for s in 1..=400 {
        session.input(s * 1000, &SessionInput::Sensor(paceborne_core::Input::Tick));
    }
    let state = session.state();
    assert!((state.goal.unwrap().1 - 1000.0).abs() < 1.0 && state.live.speed.is_some_and(|v| (v - 2.5).abs() < 0.01));
    assert_eq!(session.recording().activity.extra["pace_by_hand"], true);
}
