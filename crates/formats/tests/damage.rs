// SPDX-License-Identifier: Apache-2.0
//! Files with random damage: whatever comes in, there is an answer and no panic.

use paceborne_core::{
    workout::{Length, Part, Step, StepKind, Workout},
    Sport,
};
use paceborne_formats::{
    export, fit, gpx,
    planned::{self, Threshold},
    tcx,
    zip::ZipWriter,
    Course, Cue, Recording, Turn,
};
use std::panic::{catch_unwind, AssertUnwindSafe};

/// SplitMix64, so that a failure can be repeated.
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

fn recording() -> Recording {
    let mut text = String::from("<gpx version=\"1.1\"><trk><name>A &amp; b</name><type>run</type><trkseg>");
    for i in 0..60 {
        if i == 30 {
            text.push_str("</trkseg><trkseg>");
        }
        text.push_str(&format!(
            "<trkpt lat=\"{:.6}\" lon=\"-12.3\"><ele>{}</ele><time>2026-05-01T08:{:02}:{:02}Z</time><extensions><power>200</power><hr>{}</hr><cad>84</cad></extensions></trkpt>",
            -48.9 + f64::from(i) * 0.0003,
            10 + i % 7,
            i / 6,
            i % 6 * 10,
            120 + i
        ));
    }
    text.push_str("</trkseg></trk></gpx>");
    gpx::read(text.as_bytes()).unwrap().recordings.remove(0)
}

fn course(r: &Recording) -> Course {
    let mut c = Course::new("Way", r.activity.sport, r.points.iter().filter_map(|p| Some((p.pos?, p.alt))));
    let pos = c.places[10].pos;
    c.add_cue(Cue { pos, turn: Turn::Left, name: "Left".into(), ..Cue::default() });
    c
}

const STEPS: &[u8] =
    br#"[{"dateTime":"05/01/26 08:00:00","value":"60"},{"dateTime":"05/01/26 08:01:00","value":"40"}]"#;
const SLEEP: &[u8] = br#"[{"logId":1,"startTime":"2026-04-30T23:30:00.000","endTime":"2026-05-01T06:30:00.000","levels":{"data":[{"dateTime":"2026-04-30T23:30:00.000","level":"light","seconds":3600}]}}]"#;
const EXERCISE: &[u8] = br#"[{"logId":77,"activityName":"Run","averageHeartRate":138,"duration":960000,"distance":2.7,"startTime":"05/01/26 08:00:00"}]"#;
const TABLE: &[u8] = b"Date,Steps,Weight (kg)\n2026-05-01,8000,71.5\n2026-05-02,9000,71.4\n";
const ACTIVITIES: &[u8] = b"Activity ID,Activity Date,Activity Name,Activity Type,Elapsed Time,Distance,Filename\n1,\"May 1, 2026, 8:00:00 AM\",Run,Run,960,2700,activities/1.fit\n2,\"May 2, 2026, 8:00:00 AM\",Run,Run,960,2700,\n";
const APPLE: &[u8] = br#"<HealthData><Record type="HKQuantityTypeIdentifierHeartRate" sourceName="W" unit="count/min" startDate="2026-05-01 10:00:05 +0200" endDate="2026-05-01 10:00:05 +0200" value="120"/><Record type="HKCategoryTypeIdentifierSleepAnalysis" sourceName="W" startDate="2026-05-01 01:00:00 +0200" endDate="2026-05-01 02:00:00 +0200" value="HKCategoryValueSleepAnalysisAsleepDeep"/><Workout workoutActivityType="HKWorkoutActivityTypeRunning" duration="15" durationUnit="min" startDate="2026-05-01 10:00:00 +0200" endDate="2026-05-01 10:16:00 +0200"><WorkoutStatistics type="HKQuantityTypeIdentifierDistanceWalkingRunning" sum="2.7" unit="km"/></Workout></HealthData>"#;
const GARMIN: &[u8] = br#"[{"summarizedActivitiesExport":[{"name":"Run","activityType":"running","startTimeGmt":1777622400000.0,"duration":899000.0,"distance":270000.0}]}]"#;
const METRICS: &[u8] =
    b"Start time,End time,Distance (m),Step count\n08:00:00.000+02:00,08:15:00.000+02:00,700.25,900\n";

fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut w = ZipWriter::new();
    files.iter().for_each(|(n, d)| w.add(n, d).unwrap());
    w.finish()
}

fn files() -> Vec<(&'static str, Vec<u8>)> {
    let r = recording();
    let c = course(&r);
    let activity = fit::write(&r);
    let global = "Archive/Wrist/Global Export Data/";
    vec![
        ("a.gpx", gpx::write(&r).unwrap().into_bytes()),
        ("c.gpx", gpx::write_course(&c).into_bytes()),
        ("a.tcx", tcx::write(&r).into_bytes()),
        ("c.tcx", tcx::write_course(&c).into_bytes()),
        ("a.fit", activity.clone()),
        ("c.fit", fit::write_course(&c)),
        ("steps-2026-05-01.json", STEPS.to_vec()),
        ("sleep-2026-05-01.json", SLEEP.to_vec()),
        ("exercise-0.json", EXERCISE.to_vec()),
        ("me_summarizedActivities.json", GARMIN.to_vec()),
        ("2026-05-01.csv", METRICS.to_vec()),
        ("mine.csv", TABLE.to_vec()),
        ("export.xml", APPLE.to_vec()),
        ("activities.zip", zip(&[("activities.csv", ACTIVITIES), ("activities/1.fit", &activity)])),
        (
            "tracker.zip",
            zip(&[(&format!("{global}steps-2026-05-01.json"), STEPS), (&format!("{global}exercise-0.json"), EXERCISE)]),
        ),
        ("apple.zip", zip(&[("apple_health_export/export.xml", APPLE)])),
        ("garmin.zip", zip(&[("DI_CONNECT/x_summarizedActivities.json", GARMIN), ("DI_CONNECT/a.fit", &activity)])),
        ("daily.zip", zip(&[("Archive/Movement/Daily activity metrics/2026-05-01.csv", METRICS)])),
    ]
}

fn hurt(data: &[u8], c: &mut Chance) -> Vec<u8> {
    let mut out = data.to_vec();
    for _ in 0..1 + c.below(6) {
        if out.is_empty() {
            break;
        }
        let (at, long) = (c.below(out.len()), c.below(40));
        let end = (at + long).min(out.len());
        match c.below(7) {
            0 => out[at] ^= 1 << c.below(8),
            1 => out[at] = [0, 0xff, 0x7f, 0x80, b'9', b'-', b'"', b'<'][c.below(8)],
            2 => out.truncate(at),
            3 => drop(out.drain(at..end)),
            4 => {
                let part = out[at..end].to_vec();
                out.splice(at..at, part);
            }
            5 => out[at..end].fill(c.next() as u8),
            _ => {
                // Digits are where lengths, times and places stand.
                let digits: Vec<usize> = (at..end).filter(|i| out[*i].is_ascii_digit()).collect();
                digits.into_iter().for_each(|i| out[i] = b'0' + c.below(10) as u8);
            }
        }
    }
    out
}

/// What comes out has to be sound, because others count on it.
fn check(found: &paceborne_formats::Found) {
    for r in &found.recordings {
        let s = &r.activity.summary;
        assert!(s.meters.is_finite() && s.moving_s.is_finite() && s.elapsed_s.is_finite());
        assert!(s.meters >= 0.0 && s.moving_s >= 0.0 && s.elapsed_s >= 0.0);
        assert!(r.points.windows(2).all(|w| w[0].t <= w[1].t && w[0].dist <= w[1].dist));
        assert!(r.points.iter().filter_map(|p| p.pos).all(|p| p.is_valid()));
        assert!(r.activity.laps.iter().all(|l| l.from < l.to));
        // And it can be written again.
        let _ = (gpx::write(r).is_ok(), tcx::write(r).len(), fit::write(r).len());
    }
    assert!(found.readings.iter().all(|r| r.value.is_finite() && r.start_ms <= r.end_ms));
    assert!(found.sleeps.iter().all(|s| s.start_ms < s.end_ms && s.asleep_min() >= 0.0));
}

#[test]
fn whole_files_are_read() {
    for (name, data) in files() {
        let found = export::read_all(name, &data, &|_| 60).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(found.problems.is_empty() && !found.is_empty(), "{name}: {:?}", found.problems);
        check(&found);
    }
}

#[test]
fn damaged_files_never_panic() {
    let mut c = Chance(20_260_501);
    for (name, data) in files() {
        let (mut good, mut bad) = (0, 0);
        for round in 0..400 {
            let hurt = hurt(&data, &mut c);
            let result = catch_unwind(AssertUnwindSafe(|| match export::read_all(name, &hurt, &|_| 60) {
                Ok(found) => {
                    check(&found);
                    true
                }
                Err(e) => {
                    assert!(!e.to_string().is_empty());
                    false
                }
            }));
            match result {
                Ok(true) => good += 1,
                Ok(false) => bad += 1,
                Err(_) => panic!("{name} panicked in round {round}"),
            }
        }
        assert!(good + bad == 400);
    }
}

#[test]
fn damaged_workouts_never_panic() {
    let step = Step::new(StepKind::Work, Length::Seconds(60.0));
    let parts = vec![Part::Repeat { times: 5, steps: vec![step.clone(), step] }];
    let workout = Workout { name: "Five".into(), about: String::new(), parts };
    let xml = b"<workout_file><name>A</name><workout><Warmup Duration=\"600\" PowerLow=\"0.4\" PowerHigh=\"0.7\"/><IntervalsT Repeat=\"5\" OnDuration=\"60\" OffDuration=\"30\" OnPower=\"1.2\" OffPower=\"0.5\"/></workout></workout_file>";
    let text = b"[COURSE HEADER]\nMINUTES PERCENT\n[END COURSE HEADER]\n[COURSE DATA]\n0 50\n5 50\n5 90\n9 90\n[END COURSE DATA]\n";
    let own = Threshold { watts: Some(220.0), speed: Some(3.8) };
    let mut c = Chance(20_260_502);
    for data in [fit::write_workout(&workout, Sport::Run, 1_777_622_400_000), xml.to_vec(), text.to_vec()] {
        assert!(planned::read(&data, own).unwrap().is_ok());
        for _ in 0..600 {
            if let Some(Ok(found)) = planned::read(&hurt(&data, &mut c), own) {
                let steps = found.workout.steps();
                assert!(steps.iter().all(|p| match p.step.length {
                    Length::Seconds(v) | Length::Meters(v) => v.is_finite() && v > 0.0,
                    Length::Open => true,
                }));
                let _ = fit::write_workout(&found.workout, found.sport, 1_777_622_400_000).len();
            }
        }
    }
}
