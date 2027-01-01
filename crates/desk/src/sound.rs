// SPDX-License-Identifier: Apache-2.0
//! Plays what the mixer makes: 48 kHz, two channels, 16 bits. The sound device is open only while
//! there is something to hear.

#[cfg(not(target_os = "android"))]
use std::sync::{Mutex, PoisonError};
use std::{
    collections::VecDeque,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

pub const RATE: u32 = 48_000;
/// A tenth of a second.
const BLOCK: usize = RATE as usize / 10 * 2;

const TRIES: usize = 3;
/// A device that played this long counts as a good one.
const GOOD: Duration = Duration::from_secs(2);
/// Blocks without sound before the device is tried again: five seconds.
const REST: usize = 50;

/// Fills a block and says whether more is to come.
pub type Fill = Arc<dyn Fn(&mut [i16]) -> bool + Send + Sync>;

/// Sound on its way to the device, brought to the rate and the channels of the device.
#[cfg_attr(target_os = "android", allow(dead_code))]
struct Queue {
    samples: VecDeque<i16>,
    step: f64,
    at: f64,
}

#[cfg_attr(target_os = "android", allow(dead_code))]
impl Queue {
    fn new(rate: u32) -> Queue {
        Queue { samples: VecDeque::new(), step: f64::from(RATE) / f64::from(rate), at: 0.0 }
    }

    /// The next moment, left and right from -1 to 1. Silence when there is nothing.
    fn next(&mut self) -> [f32; 2] {
        while self.at >= 1.0 && self.samples.len() >= 2 {
            self.samples.drain(..2);
            self.at -= 1.0;
        }
        if self.samples.len() < 4 {
            return [0.0; 2];
        }
        let t = self.at as f32;
        let s = |i: usize| f32::from(self.samples[i]) / 32768.0;
        let out = [s(0) + (s(2) - s(0)) * t, s(1) + (s(3) - s(1)) * t];
        self.at += self.step;
        out
    }

    fn write(&mut self, out: &mut [f32], channels: usize) {
        for frame in out.chunks_mut(channels.max(1)) {
            let [left, right] = self.next();
            match frame {
                [one] => *one = (left + right) / 2.0,
                [l, r, rest @ ..] => {
                    (*l, *r) = (left, right);
                    rest.fill(0.0);
                }
                [] => {}
            }
        }
    }
}

/// The sound of one recording.
pub struct Sound {
    fill: Fill,
    busy: Arc<AtomicBool>,
    closed: Arc<AtomicBool>,
}

impl Sound {
    pub fn new(fill: Fill) -> Sound {
        Sound { fill, busy: Arc::default(), closed: Arc::default() }
    }

    /// Called about once a second with the wish of the mixer.
    pub fn want(&self, sound: bool) {
        if !sound || self.busy.swap(true, Ordering::AcqRel) {
            return;
        }
        let (fill, busy, closed) = (self.fill.clone(), self.busy.clone(), self.closed.clone());
        let started = thread::Builder::new().name("sound".into()).spawn(move || {
            let mut waiting = VecDeque::new();
            let mut block = vec![0; BLOCK];
            until_told(
                || {
                    let start = Instant::now();
                    (!play(&fill, &closed, &mut waiting)).then(|| start.elapsed())
                },
                || {
                    (0..REST).all(|_| {
                        let more = !closed.load(Ordering::Acquire) && fill(&mut block);
                        if more {
                            thread::sleep(Duration::from_millis(100));
                        }
                        more
                    })
                },
            );
            busy.store(false, Ordering::Release);
        });
        if started.is_err() {
            self.busy.store(false, Ordering::Release);
        }
    }
}

/// Opens the device until all is told. `play` gives how long a device lasted that was lost, and
/// nothing at the end. Without a loudspeaker the story keeps its pace unheard: `rest` lets a while
/// go by and says whether more is to come.
fn until_told(mut play: impl FnMut() -> Option<Duration>, mut rest: impl FnMut() -> bool) {
    let mut failed = 0;
    while let Some(lasted) = play() {
        failed = if lasted >= GOOD { 1 } else { failed + 1 };
        if failed >= TRIES && !rest() {
            return;
        }
    }
}

impl Drop for Sound {
    fn drop(&mut self) {
        self.closed.store(true, Ordering::Release);
    }
}

#[cfg(target_os = "android")]
fn play(_: &Fill, _: &AtomicBool, _: &mut VecDeque<i16>) -> bool {
    false
}

/// Plays until nothing more comes. False when there is no device, or when it was taken away: then
/// `waiting` holds what was not played yet.
#[cfg(not(target_os = "android"))]
fn play(fill: &Fill, closed: &AtomicBool, waiting: &mut VecDeque<i16>) -> bool {
    use cpal::{
        traits::{DeviceTrait, HostTrait, StreamTrait},
        ErrorKind, SampleFormat,
    };
    let Some(device) = cpal::default_host().default_output_device() else { return false };
    let Ok(config) = device.default_output_config() else { return false };
    let format = config.sample_format();
    let config = config.config();
    let channels = usize::from(config.channels);
    let queue = Arc::new(Mutex::new(Queue::new(config.sample_rate)));
    let lost = Arc::new(AtomicBool::new(false));
    let (from, gone) = (queue.clone(), lost.clone());
    // A busy machine can come too late with a piece. The device goes on by itself after that.
    let failed = move |e: cpal::Error| {
        if !matches!(e.kind(), ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied) {
            gone.store(true, Ordering::Release);
        }
    };
    let take = move |out: &mut [f32]| from.lock().unwrap_or_else(PoisonError::into_inner).write(out, channels);
    macro_rules! stream {
        ($kind:ty, $to:expr) => {{
            let mut buffer = Vec::new();
            device.build_output_stream(
                config,
                move |out: &mut [$kind], _: &_| {
                    buffer.resize(out.len(), 0.0);
                    take(&mut buffer);
                    out.iter_mut().zip(&buffer).for_each(|(o, v)| *o = $to(*v));
                },
                failed,
                None,
            )
        }};
    }
    let stream = match format {
        SampleFormat::F32 => stream!(f32, |v: f32| v),
        SampleFormat::I16 => stream!(i16, |v: f32| (v * 32767.0) as i16),
        SampleFormat::I32 => stream!(i32, |v: f32| (f64::from(v) * 2_147_483_647.0) as i32),
        SampleFormat::U8 => stream!(u8, |v: f32| (v * 127.0 + 128.0) as u8),
        _ => return false,
    };
    let Ok(stream) = stream else { return false };
    if stream.play().is_err() {
        return false;
    }
    queue.lock().unwrap_or_else(PoisonError::into_inner).samples.append(waiting);
    let mut block = vec![0i16; BLOCK];
    let mut quiet = 0;
    // Half a second of silence at the end lets the last words out.
    while !closed.load(Ordering::Acquire) && quiet < 6 {
        if lost.load(Ordering::Acquire) {
            waiting.append(&mut queue.lock().unwrap_or_else(PoisonError::into_inner).samples);
            return false;
        }
        let ahead = queue.lock().unwrap_or_else(PoisonError::into_inner).samples.len();
        if ahead > BLOCK * 3 {
            thread::sleep(Duration::from_millis(40));
            continue;
        }
        quiet = if fill(&mut block) { 0 } else { quiet + 1 };
        queue.lock().unwrap_or_else(PoisonError::into_inner).samples.extend(&block);
    }
    thread::sleep(Duration::from_millis(300));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_with_another_rate_plays_at_the_same_speed() {
        let mut queue = Queue::new(44_100);
        // A slope from 0 to 30000 in a tenth of a second.
        queue.samples.extend((0..4800).flat_map(|i| [(i * 6) as i16, 0]));
        let mut out = vec![0.0; 2205 * 2];
        queue.write(&mut out, 2);
        let end = out[2204 * 2] * 32768.0;
        assert!((end - 2204.0 * 48.0 / 44.1 * 6.0).abs() < 8.0, "{end}");
    }

    #[test]
    fn channels_are_mixed_or_left_silent() {
        let mut queue = Queue::new(RATE);
        queue.samples.extend([16384, 0, 16384, 0, 16384, 0]);
        let mut one = [0.0; 1];
        queue.write(&mut one, 1);
        assert_eq!(one, [0.25]);
        let mut six = [9.0; 6];
        queue.write(&mut six, 6);
        assert_eq!(six, [0.5, 0.0, 0.0, 0.0, 0.0, 0.0]);
        let mut late = [9.0; 4];
        queue.write(&mut late, 2);
        assert_eq!(late, [0.0; 4]);
    }

    #[test]
    fn a_device_that_is_lost_now_and_then_plays_to_the_end() {
        let mut left = 10;
        until_told(
            || {
                left -= 1;
                (left > 0).then_some(GOOD)
            },
            || panic!("went silent"),
        );
        assert_eq!(left, 0);
    }

    #[test]
    fn tries_the_device_again_after_a_silence() {
        let (mut tries, mut rests) = (0, 0);
        until_told(
            || {
                tries += 1;
                (tries < 5).then_some(Duration::ZERO)
            },
            || {
                rests += 1;
                true
            },
        );
        assert_eq!((tries, rests), (5, 2));
        let mut tries = 0;
        until_told(
            || {
                tries += 1;
                Some(Duration::ZERO)
            },
            || false,
        );
        assert_eq!(tries, TRIES);
    }

    #[test]
    fn asks_the_mixer_until_it_has_nothing_more() {
        let left = Arc::new(Mutex::new(5));
        let counter = left.clone();
        let sound = Sound::new(Arc::new(move |_| {
            let mut left = counter.lock().unwrap();
            *left -= i32::from(*left > 0);
            *left > 0
        }));
        sound.want(false);
        assert_eq!(*left.lock().unwrap(), 5);
        sound.want(true);
        for _ in 0..100 {
            if !sound.busy.load(Ordering::Acquire) {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(*left.lock().unwrap(), 0);
    }
}
