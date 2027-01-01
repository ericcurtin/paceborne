// SPDX-License-Identifier: Apache-2.0
//! How fast the app is on a connected Android phone or emulator: from the touch on its icon to the
//! first words, how smoothly the first page moves, and how much memory it takes. The app has to be
//! installed. With several devices, `ANDROID_SERIAL` names one.

use crate::{android::sdk, output, Result, ID};
use std::{
    path::PathBuf,
    process::Command,
    thread::sleep,
    time::{Duration, Instant},
};

/// What has to be reached.
const WORDS_MS: f64 = 2500.0;
const JANK: f64 = 0.19;
const FRAME_MS: f64 = 13.0;
const MEMORY_MB: f64 = 231.0;
const PACKAGE_MB: f64 = 45.0;

/// The job that reads the health data in the background.
const JOB: &str = "7";

struct Device(PathBuf);

impl Device {
    fn find() -> Device {
        let adb = sdk().map(|dir| dir.join("platform-tools/adb")).unwrap_or_default();
        Device(if adb.is_file() { adb } else { "adb".into() })
    }

    fn adb(&self, args: &[&str]) -> Result<String> {
        output(Command::new(&self.0).args(args))
    }

    fn sh(&self, line: &str) -> Result<String> {
        self.adb(&["shell", line])
    }

    /// Starts the app and gives back what the log says until the first page is there.
    fn start(&self) -> Result<Start> {
        self.adb(&["logcat", "-c"])?;
        // As the home screen does it: asks which symbol the app shows, then starts that one.
        let launcher = "-a android.intent.action.MAIN -c android.intent.category.LAUNCHER";
        let found = self.sh(&format!("cmd package resolve-activity --brief {launcher} -p {ID}"))?;
        let symbol = found.lines().map(str::trim).rfind(|l| l.starts_with(ID)).ok_or("the app is not installed")?;
        self.sh(&format!("am start {launcher} -n {symbol}"))?;
        let begun = Instant::now();
        loop {
            sleep(Duration::from_millis(500));
            let start = Start::of(&self.adb(&["logcat", "-d", "-v", "epoch"])?);
            if start.words_ms.is_some() {
                return Ok(start);
            }
            if begun.elapsed() > Duration::from_secs(40) {
                return Err("the first page did not come within 40 seconds. Is this version installed?".into());
            }
        }
    }
}

/// Times in milliseconds since the system was asked to start the app.
#[derive(Debug, Default, PartialEq)]
struct Start {
    words_ms: Option<f64>,
    marks: Vec<(f64, String)>,
}

impl Start {
    fn of(log: &str) -> Start {
        let time = |line: &str| line.split_whitespace().next()?.parse::<f64>().ok();
        let asked = |l: &&str| l.contains("START u0") && l.contains(ID);
        let Some(from) = log.lines().find(asked).and_then(time) else { return Start::default() };
        let mut start = Start::default();
        let (mut drawn, mut seen) = (None, None);
        for line in log.lines() {
            let (Some(at), Some((_, name))) = (time(line), line.split_once(": mark: ")) else { continue };
            let ms = ((at - from) * 1000.0).round();
            if name.starts_with("first page drawn") {
                drawn = drawn.or(Some(ms));
            } else if name.starts_with("page on the screen") {
                seen = seen.or(Some(ms));
            }
            start.marks.push((ms, name.trim().into()));
        }
        // A kept page is seen before the real one is drawn, and a start picture can cover a drawn one.
        start.words_ms = drawn.zip(seen).map(|(drawn, seen): (f64, f64)| drawn.max(seen));
        start
    }
}

#[derive(Debug, Default, PartialEq)]
struct Frames {
    all: u32,
    janky: u32,
    p95_ms: f64,
}

impl Frames {
    fn of(info: &str) -> Option<Frames> {
        let after = |name: &str| info.lines().find_map(|l| l.trim().strip_prefix(name)).map(str::trim);
        let first = |text: &str| text.split_whitespace().next()?.trim_end_matches("ms").parse::<f64>().ok();
        Some(Frames {
            all: first(after("Total frames rendered:")?)? as u32,
            janky: first(after("Janky frames:")?)? as u32,
            p95_ms: first(after("95th percentile:")?)?,
        })
    }

    fn janky_part(&self) -> f64 {
        100.0 * f64::from(self.janky) / f64::from(self.all.max(1))
    }
}

/// The memory of a process in MB, shared parts counted by their share.
fn memory(info: &str) -> Option<f64> {
    let total = info.lines().find_map(|l| l.trim().strip_prefix("TOTAL PSS:"))?;
    Some(total.split_whitespace().next()?.parse::<f64>().ok()? / 1024.0)
}

/// The processes in which the system draws the pages of this app.
fn page_processes(services: &str) -> Vec<u32> {
    let mine = |block: &&str| block.contains(&format!(":{ID}/"));
    let pid =
        |block: &str| block.split_once("app=ProcessRecord{")?.1.split_once(' ')?.1.split(':').next()?.parse().ok();
    services.split("* ServiceRecord{").skip(1).filter(mine).filter_map(pid).collect()
}

fn middle(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    all.get(all.len() / 2).copied().unwrap_or_default()
}

fn line(name: &str, value: String, good: bool, goal: String) {
    println!("{:4}  {name:<44} {value:>10}   goal {goal}", if good { "ok" } else { "MISS" });
}

fn words(name: &str, ms: f64) {
    line(name, format!("{ms:.0} ms"), ms < WORDS_MS, format!("under {WORDS_MS:.0} ms"));
}

/// With a package, its first start after the update is measured too.
pub fn run(package: Option<&str>) -> Result {
    let device = Device::find();
    if let Some(package) = package {
        device.adb(&["install", "-r", package])?;
        sleep(Duration::from_secs(3));
        words("first start after the update", device.start()?.words_ms.unwrap_or_default());
        sleep(Duration::from_secs(5));
    }

    let mut starts = Vec::new();
    for _ in 0..5 {
        device.sh(&format!("am force-stop {ID}"))?;
        sleep(Duration::from_secs(3));
        starts.push(device.start()?);
        sleep(Duration::from_secs(5));
    }
    for (i, start) in starts.iter().enumerate() {
        println!("start {}", i + 1);
        for (ms, name) in &start.marks {
            println!("  {ms:>6.0} ms  {name}");
        }
    }
    words("cold start to the first words, middle of 5", middle(starts.iter().filter_map(|s| s.words_ms).collect()));

    // A forced stop would also forget the job, so the system ends the app in the background here.
    device.sh(&format!("input keyevent HOME; sleep 2; am kill {ID}; sleep 1"))?;
    let job = device.sh(&format!("cmd jobscheduler run -f {ID} {JOB}"));
    let during = device.start()?.words_ms.unwrap_or_default();
    match job {
        Ok(_) => words("start during the background read", during),
        Err(_) => println!("      the background read is switched off, so a start during it was not measured"),
    }

    sleep(Duration::from_secs(10));
    let size = device.sh("wm size")?;
    let size = size.rsplit(' ').next().and_then(|s| s.trim().split_once('x'));
    let (w, h) = size.and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))).unwrap_or((1080, 2400));
    let (x, low, high) = (w / 2, h * 3 / 4, h / 4);
    let mut swipes = format!("dumpsys gfxinfo {ID} reset > /dev/null; ");
    for i in 0..8 {
        let (from, to) = if i < 4 { (low, high) } else { (high, low) };
        swipes += &format!("input swipe {x} {from} {x} {to} 300; sleep 0.7; ");
    }
    let info = device.sh(&format!("{swipes} dumpsys gfxinfo {ID}"))?;
    let frames = Frames::of(&info).ok_or("the system gave no figures about frames")?;
    let part = frames.janky_part();
    println!("      {} frames in 8 swipes on the first page, {} of them late", frames.all, frames.janky);
    line("late frames", format!("{part:.2} %"), part < JANK, format!("under {JANK} %"));
    line(
        "95 of 100 frames are ready in",
        format!("{} ms", frames.p95_ms),
        frames.p95_ms < FRAME_MS,
        format!("under {FRAME_MS} ms"),
    );

    let main =
        memory(&device.sh(&format!("dumpsys meminfo {ID}"))?).ok_or("the system gave no figures about memory")?;
    line("memory of the app", format!("{main:.0} MB"), main < MEMORY_MB, format!("under {MEMORY_MB} MB"));
    let services = device.sh("dumpsys activity services org.chromium.content.app.SandboxedProcessService")?;
    for pid in page_processes(&services) {
        if let Some(mb) = memory(&device.sh(&format!("dumpsys meminfo {pid}"))?) {
            println!("      {:<44} {:>7.0} MB", "memory of the page engine of the system", mb);
        }
    }
    let bytes = device.sh(&format!("stat -c %s $(pm path {ID} | cut -d: -f2)"))?;
    let mb = bytes.lines().filter_map(|l| l.trim().parse::<f64>().ok()).sum::<f64>() / 1e6;
    line("package", format!("{mb:.1} MB"), mb < PACKAGE_MB, format!("under {PACKAGE_MB} MB"));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_count_from_the_touch() {
        let log = "\
1767210000.100  1500  1600 I ActivityTaskManager: START u0 {cmp=io.github.ericcurtin.paceborne/.MainActivity} from uid 2000
1767210000.900  4000  4010 I Paceborne: mark: data read
1767210001.350  4000  4010 I Paceborne: mark: first page drawn, 220 ms after the page began
";
        assert_eq!(Start::of(log).words_ms, None);
        let start = Start::of(&format!("{log}1767210001.500  4000  4000 I Paceborne: mark: page on the screen\n"));
        assert_eq!(start.words_ms, Some(1400.0));
        assert_eq!(start.marks[0], (800.0, "data read".into()));
        assert_eq!(Start::of("nothing"), Start::default());
    }

    #[test]
    fn frames_and_memory_are_read() {
        let info = "Total frames rendered: 1000\nJanky frames: 2 (0.20%)\nJanky frames (legacy): 9 (0.90%)\n\
                    90th percentile: 9ms\n95th percentile: 12ms\n";
        let frames = Frames::of(info).unwrap();
        assert_eq!(frames, Frames { all: 1000, janky: 2, p95_ms: 12.0 });
        assert!((frames.janky_part() - 0.2).abs() < 1e-9);
        assert_eq!(Frames::of("No process found"), None);
        assert_eq!(memory("  TOTAL PSS:   204800   TOTAL RSS: 300000"), Some(200.0));
        assert_eq!(memory("No process found"), None);
    }

    #[test]
    fn only_the_page_process_of_this_app_counts() {
        let services = "ACTIVITY MANAGER SERVICES\n\
            * ServiceRecord{1 u0 web/org.chromium.content.app.SandboxedProcessService0:0}\n\
              app=ProcessRecord{a1 4711:web:sandboxed_process0:0/u0a1i1}\n\
              Client AppBindRecord{x ProcessRecord{b 4000:io.github.ericcurtin.paceborne/u0a200}}\n\
            * ServiceRecord{2 u0 web/org.chromium.content.app.SandboxedProcessService0:1}\n\
              app=ProcessRecord{a2 4712:web:sandboxed_process0:1/u0a1i2}\n\
              Client AppBindRecord{x ProcessRecord{b 5000:org.other/u0a201}}\n";
        assert_eq!(page_processes(services), [4711]);
    }

    #[test]
    fn the_middle_is_not_moved_by_one_slow_start() {
        assert_eq!(middle(vec![900.0, 9000.0, 1000.0]), 1000.0);
        assert_eq!(middle(Vec::new()), 0.0);
    }
}
