// SPDX-License-Identifier: Apache-2.0
//! Repetitions counted from the movement of the phone, while a workout runs.

use crate::{
    model::App,
    screens::daily::{data::Daily, voice},
};
use dioxus::prelude::*;
use paceborne_gym::repeats::{made_up, place, Counter};
use paceborne_words::{rsx, say};
use std::time::Duration;

/// Sends the acceleration with its time every tenth of a second, also when there is none. One
/// system gives all three directions with the other sign.
const FEEL: &str = "const k=/iPhone|iPad|Mac OS/.test(navigator.userAgent)?-1:1;let s=[];window.feelStop?.();\
const f=e=>{const a=e.accelerationIncludingGravity;if(a&&a.x!=null)s.push([e.timeStamp/1000,a.x*k,a.y*k,a.z*k])};\
const go=()=>addEventListener('devicemotion',f);\
const ask=window.DeviceMotionEvent?.requestPermission;\
if(ask)ask.call(DeviceMotionEvent).then(r=>r=='granted'&&go()).catch(()=>{});else go();\
const t=setInterval(()=>{dioxus.send(s);s=[]},100);\
window.feelStop=()=>{removeEventListener('devicemotion',f);clearInterval(t);window.feelStop=null};\
await new Promise(()=>{})";

#[derive(Clone, Copy, PartialEq)]
enum State {
    Waits,
    Counts,
    /// The device tells nothing about its movement.
    Deaf,
}

/// Counts the running set. `onfull` is called when all repetitions are done.
#[component]
pub fn Repeats(name: String, all: u32, counter: CopyValue<Option<Counter>>, onfull: EventHandler<()>) -> Element {
    let app = use_context::<App>();
    let daily = use_context::<Daily>();
    let mut state = use_signal(|| State::Waits);
    let mut count = use_signal(|| 0);
    let key = name.clone();
    let _ = use_future(move || {
        let (mut counter, key) = (counter, key.clone());
        async move {
            counter.set(Counter::new(&key));
            let sample = *app.sample.peek();
            let mut eval = (!sample).then(|| document::eval(FEEL));
            let (mut silent, mut at) = (0, 0.0);
            loop {
                let felt: Vec<[f64; 4]> = match &mut eval {
                    Some(e) => match e.recv().await {
                        Ok(felt) => felt,
                        Err(_) => break state.set(State::Deaf),
                    },
                    None => {
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        (0..5)
                            .map(|_| {
                                at += 0.02;
                                let [x, y, z] = made_up(&key, at);
                                [at, x, y, z]
                            })
                            .collect()
                    }
                };
                silent = if felt.is_empty() { silent + 1 } else { 0 };
                let (ready, n) = {
                    let mut counter = counter.write();
                    let Some(c) = counter.as_mut() else { break };
                    for [t, x, y, z] in felt {
                        c.feel(t, [x, y, z]);
                    }
                    (c.is_ready(), c.count())
                };
                let new = match (silent > 30, ready) {
                    (true, _) => State::Deaf,
                    (_, true) => State::Counts,
                    _ => State::Waits,
                };
                if *state.peek() != new {
                    if new == State::Counts && daily.settings.peek().bells {
                        voice::beep(true);
                    }
                    state.set(new);
                }
                if *count.peek() != n {
                    count.set(n);
                    if daily.settings.peek().voice {
                        voice::hush();
                        voice::say(&n.to_string());
                    }
                    if n >= all {
                        // Long enough to hear the last number.
                        tokio::time::sleep(Duration::from_millis(900)).await;
                        break onfull.call(());
                    }
                }
            }
        }
    });
    use_drop(move || {
        document::eval("window.feelStop?.()");
        let mut counter = counter;
        counter.set(None);
    });
    let n = *count.read();
    let how = place(&name).map_or("", |p| p.text());
    rsx! {
        p { class: "play-count", role: "timer", "{n}" small { " of {all}" } }
        p { class: "fine", "aria-live": "polite",
            match *state.read() {
                State::Waits => say!("{how} Then be still for a second."),
                State::Counts => "Go. Each repetition is counted.".into(),
                State::Deaf => "This device does not tell how it moves, so count yourself.".into(),
            }
        }
    }
}
