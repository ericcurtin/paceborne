# SPDX-License-Identifier: Apache-2.0
"""Trims, levels and measures speech. Sounds are mono float arrays at 24 kHz."""
import librosa
import numpy as np
import pyloudnorm
from scipy.signal import butter, resample_poly, sosfiltfilt

RATE = 24000
LOUDNESS = -18.0
PEAK = 10 ** (-1.5 / 20)
_meter = pyloudnorm.Meter(RATE)


def frames(x, step=240):
    """Level of each 10 ms in dB."""
    n = len(x) // step
    return 10 * np.log10(np.mean(x[: n * step].reshape(n, step) ** 2, axis=1) + 1e-12)


def spoken(x):
    """Which frames of 10 ms hold speech, against the level of the loud parts."""
    db = frames(x)
    return db > max(np.percentile(db, 95) - 38, -62)


def trim(x, before=0.01, after=0.03, longest=0.8):
    """Cuts the silence at both ends and shortens long pauses inside."""
    on = np.flatnonzero(spoken(x))
    if len(on) < 5:
        return x[:0]
    x = x[max(0, int((on[0] * 0.01 - before) * RATE)) : int(((on[-1] + 1) * 0.01 + after) * RATE)].copy()
    on = spoken(x)
    keep, at, limit = np.ones(len(x), bool), 0, int(longest * 100)
    while at < len(on):
        end = at
        while end < len(on) and not on[end]:
            end += 1
        if end - at > limit:
            middle, extra = (at + end) // 2, (end - at - limit) // 2
            keep[(middle - extra) * 240 : (middle + extra) * 240] = False
        at = max(end, at) + 1
    x = x[keep]
    fade = np.hanning(2 * 120)[:120]
    x[:120] *= fade
    x[-480:] *= np.hanning(2 * 480)[480:]
    return x


def loudness(x):
    """LUFS by BS.1770. Clips shorter than the measuring window are repeated."""
    while len(x) < RATE:
        x = np.concatenate([x, x])
    return _meter.integrated_loudness(x)


def level(x, goal):
    """Brings speech to the goal and keeps the peaks below -1.5 dBFS."""
    for _ in range(4):
        x = x * 10 ** ((goal - loudness(x)) / 20)
        if np.abs(x).max() <= PEAK:
            break
        hull = np.maximum(np.abs(x), PEAK)
        gain = PEAK / hull
        gain = np.minimum.reduceat(gain, np.arange(0, len(gain), 24))
        gain = np.minimum.reduce([np.roll(gain, k) for k in range(-5, 6)])
        gain = np.convolve(np.pad(gain, 5, mode="edge"), np.ones(11) / 11, "valid")
        x = np.clip(x * np.interp(np.arange(len(x)), np.arange(len(gain)) * 24, gain), -PEAK, PEAK)
    return x


def finish(x):
    if len(x) < RATE // 20:
        return x
    x = x - np.mean(x)
    x = sosfiltfilt(butter(2, 60, "highpass", fs=RATE, output="sos"), x)
    x = trim(x)
    if len(x) < RATE // 20:
        return x
    return level(x, LOUDNESS)


def to16(x):
    return resample_poly(x, 2, 3).astype(np.float32)


def pitch(x):
    """Median pitch in Hz, spread in semitones, share of voiced frames among the spoken ones."""
    f, voiced, _ = librosa.pyin(to16(x), fmin=60, fmax=500, sr=16000, frame_length=1024, hop_length=160)
    f = f[voiced & np.isfinite(f)]
    on = max(1, int(spoken(x).sum()))
    if len(f) < 5:
        return 0.0, 0.0, len(f) / on
    middle = float(np.median(f))
    return middle, float(np.std(12 * np.log2(f / middle))), min(1.0, len(f) / on)
