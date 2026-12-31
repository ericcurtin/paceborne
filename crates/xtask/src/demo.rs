// SPDX-License-Identifier: Apache-2.0
//! Records the app's own tour (`--sample --tour`) on the platform this runs on.

use crate::{android, dist, make_dir, output, package, write, Result, ID};
use std::{
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread::sleep,
    time::Duration,
};

/// A little longer than the tour, so its end is on the video.
const SECONDS: u64 = 112;
/// The recording is longer still, because the time before the app is drawn is cut off.
const RECORDED: u64 = SECONDS + 40;
const TOUR: [&str; 4] = ["--sample", "--tour", "--theme", "light"];

/// Ends the process when it goes out of scope, also after an error.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Running {
    fn still_there(&mut self) -> Result {
        match self.0.try_wait() {
            Ok(None) => Ok(()),
            Ok(Some(s)) => Err(format!("the app ended during the tour with {s}")),
            Err(e) => Err(e.to_string()),
        }
    }
}

fn start(command: &mut Command) -> Result<Running> {
    eprintln!("+ {command:?} &");
    command.spawn().map(Running).map_err(|e| format!("{:?} did not start: {e}", command.get_program()))
}

fn wait(seconds: u64) {
    sleep(Duration::from_secs(seconds));
}

pub fn run(platform: &str) -> Result {
    make_dir(&dist())?;
    let name = match platform {
        "linux" | "windows" => format!("paceborne-demo-{platform}-{}.mp4", std::env::consts::ARCH),
        "macos" => "paceborne-demo-macos-aarch64.mp4".into(),
        "android" => "paceborne-demo-android.mp4".into(),
        "ios-sim" => "paceborne-demo-iphone.mp4".into(),
        other => return Err(format!("unknown platform {other}")),
    };
    let video = dist().join(name);
    match platform {
        "linux" => linux(&video),
        "windows" => windows(&video),
        "macos" => macos(&video),
        "android" => android(&video),
        _ => iphone(&video),
    }?;
    // Phone recorders stop at the last change of the picture.
    let least = if matches!(platform, "android" | "ios-sim") { 90.0 } else { SECONDS as f64 - 1.0 };
    check(&video, least)?;
    println!("{}", video.display());
    Ok(())
}

/// Refuses a video that is too short, or that hardly changes, as a frozen or blank app would.
fn check(video: &Path, least: f64) -> Result {
    let seconds: f64 = output(
        Command::new("ffprobe").args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]).arg(video),
    )?
    .trim()
    .parse()
    .map_err(|_| "the video has no length".to_string())?;
    if !(least..=120.0).contains(&seconds) {
        return Err(format!("the video lasts {seconds:.0} s, expected {least:.0} to 120 s"));
    }
    let scenes = Command::new("ffmpeg")
        .args(["-hide_banner", "-i"])
        .arg(video)
        .args(["-vf", "fps=2,select='gt(scene,0.02)',metadata=print", "-an", "-f", "null", "-"])
        .output()
        .map_err(|e| e.to_string())?;
    let changes = String::from_utf8_lossy(&scenes.stderr).matches("lavfi.scene_score").count();
    if changes < 10 {
        return Err(format!("the picture changed only {changes} times; the app may not have been on screen"));
    }
    eprintln!("{seconds:.0} s, {changes} scene changes");
    Ok(())
}

/// The second from which the app stays drawn: the middle of the picture is light, with detail in
/// many rows. An empty window, a desktop and a console all fail this, and a splash screen goes away.
fn drawn(raw: &Path, filter: &str) -> Result<f64> {
    const WIDTH: usize = 64;
    const HEIGHT: usize = 48;
    /// Tenths of a second. The tour stays on its first page for longer.
    const STAYS: usize = 30;
    let filter = format!("{filter},fps=10,crop=iw*0.8:ih*0.6,scale={WIDTH}:{HEIGHT}:flags=area,format=gray");
    let out = Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(raw)
        .args(["-vf", &filter, "-f", "rawvideo", "-"])
        .output()
        .map_err(|e| e.to_string())?;
    let shown = |picture: &[u8; WIDTH * HEIGHT]| {
        let light = picture.iter().map(|&p| usize::from(p)).sum::<usize>() > 190 * picture.len();
        let detail = |row: &&[u8; WIDTH]| row.iter().max().unwrap() - row.iter().min().unwrap() > 24;
        light && picture.as_chunks::<WIDTH>().0.iter().filter(detail).count() >= HEIGHT / 4
    };
    let shown: Vec<bool> = out.stdout.as_chunks().0.iter().map(shown).collect();
    let first = shown.windows(STAYS).position(|all| all.iter().all(|s| *s));
    // The page fades in for a moment.
    first.map(|n| n as f64 / 10.0 + 0.8).ok_or_else(|| "the app was never drawn on the recording".into())
}

fn encode(from: &Path, to: &Path, filter: &str) -> Result {
    let start = drawn(from, filter)?.to_string();
    let length = SECONDS.to_string();
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args(["-y", "-v", "error", "-ss", &start, "-i"]).arg(from);
    ffmpeg.args(["-t", &length, "-vf", filter, "-c:v", "libx264", "-crf", "21", "-preset", "medium"]);
    ffmpeg.args(["-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart"]);
    crate::run(ffmpeg.arg(to))
}

/// Records the inputs into a file until the time is over.
fn grab(inputs: &[&str], raw: &Path) -> Result<Child> {
    let mut ffmpeg = Command::new("ffmpeg");
    ffmpeg.args(["-y", "-v", "error"]).args(inputs).args(["-t", &RECORDED.to_string()]);
    ffmpeg.args(["-c:v", "libx264", "-preset", "ultrafast", "-crf", "12", "-pix_fmt", "yuv420p", "-c:a", "flac"]);
    ffmpeg.arg(raw).stdin(Stdio::null());
    eprintln!("+ {ffmpeg:?} &");
    ffmpeg.spawn().map_err(|e| format!("ffmpeg did not start: {e}"))
}

fn finish(mut recorder: Child) -> Result {
    match recorder.wait() {
        Ok(s) if s.success() => Ok(()),
        other => Err(format!("recording ended with {other:?}")),
    }
}

/// What the default sound output plays, when there is a sound server.
fn sound() -> Option<String> {
    let sink = output(Command::new("pactl").arg("get-default-sink")).ok()?;
    let sink = sink.trim();
    (!sink.is_empty()).then(|| format!("{sink}.monitor"))
}

fn linux(video: &Path) -> Result {
    let program = package::build(None)?;
    let display = ":97";
    let _screen = start(Command::new("Xvfb").args([display, "-screen", "0", "1440x900x24", "-nolisten", "tcp"]))?;
    wait(2);
    let _manager = start(Command::new("openbox").env("DISPLAY", display));
    let mut app = start(
        Command::new(program)
            .args(TOUR)
            .args(["--size", "1440x860"])
            .env("DISPLAY", display)
            .env("GDK_BACKEND", "x11")
            .env("LIBGL_ALWAYS_SOFTWARE", "1"),
    )?;
    wait(2);
    let raw = dist().join("demo-raw.mkv");
    let screen = ["-f", "x11grab", "-framerate", "30", "-draw_mouse", "0", "-video_size", "1440x900", "-i", display];
    let monitor = sound();
    let mut inputs = screen.to_vec();
    match &monitor {
        Some(m) => inputs.extend(["-f", "pulse", "-i", m]),
        None => eprintln!("warning: no sound server, so the video is silent"),
    }
    finish(grab(&inputs, &raw)?)?;
    app.still_there()?;
    encode(&raw, video, "format=yuv420p")
}

/// The screen without the taskbar, as a crop filter.
fn work_area() -> Result<String> {
    let script = "Add-Type -AssemblyName System.Windows.Forms; \
        $a = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea; \
        '{0}:{1}:{2}:{3}' -f $a.Width, $a.Height, $a.X, $a.Y";
    let area = output(Command::new("powershell").args(["-NoProfile", "-Command", script]))?;
    Ok(format!("crop={}", area.trim()))
}

/// Puts away what covers the app. Fails if something still covers it after so many seconds.
fn on_top(app: &Running, seconds: u64) -> Result {
    let script = crate::root().join("crates/xtask/src/on-top.ps1");
    crate::run(
        Command::new("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(script).args([
            "-Id",
            &app.0.id().to_string(),
            "-Seconds",
            &seconds.to_string(),
        ]),
    )
}

fn windows(video: &Path) -> Result {
    let program = package::build(None)?;
    let area = work_area()?;
    let mut app = start(Command::new(program).args(TOUR).args(["--size", "full"]))?;
    let raw = dist().join("demo-raw.mkv");
    let recorded = grab(&["-f", "gdigrab", "-framerate", "30", "-draw_mouse", "0", "-i", "desktop"], &raw)?;
    let covered = on_top(&app, RECORDED - 5);
    let recorded = finish(recorded);
    // Shows what covered the app, should the recording be refused.
    write(&dist().join("demo-processes.txt"), output(Command::new("tasklist").arg("/v"))?.as_bytes())?;
    recorded?;
    app.still_there()?;
    covered?;
    on_top(&app, 0)?;
    encode(&raw, video, &format!("{area},scale=trunc(iw/2)*2:trunc(ih/2)*2"))
}

fn macos(video: &Path) -> Result {
    let app = package::mac_app()?;
    let raw = dist().join("demo-raw.mov");
    let limit = RECORDED.to_string();
    // The system recorder comes first; ffmpeg covers machines where it may not record video.
    let mut last = Ok(());
    for own in [true, false] {
        let _ = std::fs::remove_file(&raw);
        let program = app.join("Contents/MacOS/paceborne");
        let mut running = start(Command::new(program).args(TOUR).args(["--size", "1280x860"]))?;
        wait(3);
        last = if own {
            crate::run(Command::new("screencapture").args(["-v", "-x", "-V", &limit]).arg(&raw).stdin(Stdio::null()))
        } else {
            let screen =
                ["-f", "avfoundation", "-framerate", "30", "-pixel_format", "nv12", "-i", "Capture screen 0:none"];
            grab(&screen, &raw).and_then(finish)
        };
        running.still_there()?;
        drop(running);
        if last.is_ok() && raw.is_file() {
            return encode(&raw, video, "fps=30,scale=1440:-2");
        }
    }
    last.and(Err("nothing could record the screen".into()))
}

fn adb(args: &[&str]) -> Result<String> {
    eprintln!("+ adb {}", args.join(" "));
    output(Command::new(android::sdk()?.join("platform-tools").join("adb")).args(args))
}

/// The package that was built before, which saves building with the emulator running.
fn apk() -> Result<PathBuf> {
    let built = std::fs::read_dir(dist()).ok().and_then(|all| {
        all.flatten().map(|e| e.path()).find(|p| p.to_string_lossy().ends_with("-android-aarch64.apk"))
    });
    built.map_or_else(|| android::package(false), Ok)
}

/// Needs a running emulator or a connected device.
fn android(video: &Path) -> Result {
    let apk = apk()?;
    // A slow emulator reports its own launcher as stuck, which would cover the app. Stopping the
    // launcher also closes a report that is already there.
    adb(&["shell", "settings", "put", "global", "hide_error_dialogs", "1"])?;
    adb(&["shell", "am", "force-stop", "com.google.android.apps.nexuslauncher"])?;
    adb(&["install", "-r", &apk.to_string_lossy()])?;
    let launch = format!("{ID}/.MainActivity");
    let local = dist().join("demo-raw.mp4");
    // The first start on a fresh emulator is slow, so it happens before the recording.
    adb(&["shell", "am", "start", "-W", "-n", &launch])?;
    wait(20);
    // The services of a fresh emulator update themselves, and Android stops every app that uses them.
    for left in (0..3).rev() {
        if android_tour(&launch, &local)? {
            break;
        }
        if left == 0 {
            return Err("the app left the screen during the tour".into());
        }
    }
    encode(&local, video, "fps=30,scale=720:-2")
}

/// Records the tour. False when the app was not on the screen at the end.
fn android_tour(launch: &str, to: &Path) -> Result<bool> {
    adb(&["shell", "am", "force-stop", ID])?;
    adb(&["shell", "setprop", "debug.paceborne.args", &format!("'{}'", TOUR.join(" "))])?;
    let raw = "/sdcard/paceborne-demo.mp4";
    adb(&["shell", "am", "start", "-W", "-n", launch])?;
    let app = adb(&["shell", "pidof", ID]);
    let limit = RECORDED.to_string();
    let recorded = adb(&["shell", "screenrecord", "--bit-rate", "12000000", "--time-limit", &limit, raw]);
    adb(&["shell", "setprop", "debug.paceborne.args", "''"])?;
    recorded?;
    write(&dist().join("demo-logcat.txt"), adb(&["logcat", "-d"])?.as_bytes())?;
    let screens = adb(&["shell", "dumpsys", "activity", "activities"])?;
    let in_front = screens.lines().any(|l| l.contains("ResumedActivity") && l.contains(ID));
    adb(&["pull", raw, &to.to_string_lossy()])?;
    adb(&["shell", "rm", raw])?;
    // Another process means that it was started again on the way.
    Ok(in_front && app.ok() == adb(&["shell", "pidof", ID]).ok())
}

/// Needs a booted simulator.
fn iphone(video: &Path) -> Result {
    let app = package::ios_app(true)?;
    let simctl = |args: &[&str]| crate::run(Command::new("xcrun").arg("simctl").args(args));
    simctl(&["install", "booted", &app.to_string_lossy()])?;
    let bar = ["--time", "9:41", "--batteryState", "charged", "--batteryLevel", "100"];
    simctl(&[&["status_bar", "booted", "override"], &bar[..]].concat())?;
    // The first start on a fresh simulator is slow, so it happens before the recording.
    simctl(&["launch", "booted", ID])?;
    wait(20);
    simctl(&["terminate", "booted", ID])?;
    let raw = dist().join("demo-raw.mp4");
    let mut recorder = Command::new("xcrun")
        .args(["simctl", "io", "booted", "recordVideo", "--codec=h264", "--force"])
        .arg(&raw)
        .spawn()
        .map_err(|e| format!("simctl did not start: {e}"))?;
    // Both the recorder and the launch can take many seconds; the tour must not begin first.
    wait(10);
    simctl(&[&["launch", "booted", ID], &TOUR[..]].concat())?;
    wait(RECORDED);
    // The recorder only writes a complete file when it is interrupted.
    crate::run(Command::new("kill").args(["-INT", &recorder.id().to_string()]))?;
    recorder.wait().map_err(|e| e.to_string())?;
    encode(&raw, video, "fps=30,scale=720:-2")
}
