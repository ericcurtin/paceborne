// SPDX-License-Identifier: Apache-2.0
//! Spoken words, a bell and short tones for exercises on this device.

use crate::system::{self, IS_ANDROID};
use dioxus::prelude::*;
use serde_json::json;

const AUDIO: &str = "const K=window.AudioContext||window.webkitAudioContext;if(!K)return;const c=window.toneContext||=new K();c.resume();\
const tone=(f,g,d,t=0)=>{const o=c.createOscillator(),v=c.createGain(),s=c.currentTime+t;o.frequency.value=f;\
v.gain.setValueAtTime(0,s);v.gain.linearRampToValueAtTime(g,s+.01);v.gain.exponentialRampToValueAtTime(.0001,s+d);\
o.connect(v).connect(c.destination);o.start(s);o.stop(s+d)};";

/// Says a sentence with the voice of the system, where it has one.
pub fn say(text: &str) {
    if IS_ANDROID {
        system::ask(json!({ "do": "say", "text": text }));
    } else {
        let text = json!(text);
        document::eval(&format!(
            "const s=window.speechSynthesis;if(s){{const u=new SpeechSynthesisUtterance({text});u.lang='en-GB';u.rate=.95;s.speak(u)}}"
        ));
    }
}

/// Stops in the middle of a sentence.
pub fn hush() {
    if IS_ANDROID {
        system::ask(json!({ "do": "say", "text": "" }));
    } else {
        document::eval("window.speechSynthesis?.cancel()");
    }
}

/// A small bell: a few partials that fade at their own speed.
pub fn bell() {
    document::eval(&format!("{AUDIO}tone(528,.2,4);tone(1057,.09,2.6);tone(1580,.05,1.6);tone(2430,.02,.8)"));
}

/// A short tone, higher for the start of something.
pub fn beep(high: bool) {
    let f = if high { 988 } else { 659 };
    document::eval(&format!("{AUDIO}tone({f},.16,{})", if high { ".5" } else { ".16" }));
}

/// Two soft tones, for something that went well.
pub fn cheer() {
    document::eval(&format!("{AUDIO}tone(659,.09,.7);tone(988,.08,1.1,.16)"));
}

/// A long or a short vibration, where the device can.
pub fn buzz(long: bool) {
    document::eval(&format!("navigator.vibrate?.({})", if long { 220 } else { 70 }));
}

pub use crate::system::awake;

/// Plays one of the even sounds in place of the one before. Two seconds of noise beyond the end of
/// the loop are mixed into its beginning, so that the seam is not heard.
pub fn noise(s: &super::sounds::Sound, seconds: u32, fade: u32) {
    let super::sounds::Sound { deep, from, to, wave, depth, .. } = s;
    document::eval(&format!(
        "{AUDIO}window.nightSound?.();const r=c.sampleRate,n=r*12,m=r*2,b=c.createBuffer(2,n,r);\
for(let h=0;h<2;h++){{const d=b.getChannelData(h),x=new Float32Array(n+m);let l=0;\
for(let i=0;i<n+m;i++){{const w=Math.random()*2-1;l=(l+.02*w)/1.02;x[i]={deep}?l*3:w*.35}}\
for(let i=0;i<n;i++)d[i]=i<m?x[i]*Math.sqrt(i/m)+x[n+i]*Math.sqrt(1-i/m):x[i]}}\
const s=c.createBufferSource(),p=c.createBiquadFilter(),q=c.createBiquadFilter(),g=c.createGain(),v=c.createGain(),t=c.currentTime;\
s.buffer=b;s.loop=true;p.type='highpass';p.frequency.value={from};q.type='lowpass';q.frequency.value={to};\
s.connect(p).connect(q).connect(g).connect(v).connect(c.destination);\
if({wave}>0){{const o=c.createOscillator(),k=c.createGain();o.frequency.value=1/{wave};k.gain.value={depth}/2;g.gain.value=1-{depth}/2;o.connect(k).connect(g.gain);o.start();o.stop(t+{seconds})}}\
v.gain.setValueAtTime(0,t);v.gain.linearRampToValueAtTime(.5,t+2);v.gain.setValueAtTime(.5,t+{seconds}-{fade});v.gain.linearRampToValueAtTime(0,t+{seconds});\
s.start();s.stop(t+{seconds});\
window.nightSound=()=>{{const e=c.currentTime;v.gain.cancelScheduledValues(e);v.gain.setTargetAtTime(0,e,.2);try{{s.stop(e+1)}}catch{{}}window.nightSound=null}}"
    ));
}

pub fn quiet() {
    document::eval("window.nightSound?.()");
}
