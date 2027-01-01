# SPDX-License-Identifier: Apache-2.0
"""Speaks the coach's clips and checks them alone and joined. A bad one is spoken in another way at another pace.

cues.py --models DIR --work DIR

Clips that something follows (`level`) are spoken with an open end, those that close a sentence (`end`) with a falling
one. So joined clips sound like one sentence and not like a list.
"""
import argparse
import pathlib
import pickle
import random
import tomllib

import numpy as np
import soundfile

import sound
from models import Kokoro, Whisper, limit
from words import Judge, cues

GAP = 0.06
# The mark after a clip that something follows, and after one that closes a sentence. A comma keeps the end open.
OPEN = ",;:!."
CLOSED = ".!;?,"
SPEEDS = (1.0, 0.95, 1.05, 0.9, 1.1)


def sentences(ids, texts):
    """Joined clips as the app says them. Every number is used at least once."""
    r = random.Random(5)
    n = lambda low, high: f"n-{r.randint(low, high)}"
    for i in range(100):
        yield ["distance", f"n-{i}", "point", n(1, 9), "kilometres"]
        yield ["average-pace", n(3, 9), f"n-{i}" if i > 9 else "oh", *([] if i > 9 else [f"n-{max(i, 1)}"]), "per-kilometre"]
    for i in range(60):
        yield ["time", f"n-{i + 1}" if i else n(2, 59), "minutes-mid", f"n-{r.randint(2, 59)}", "seconds"]
        yield ["heart-rate", "n-1", f"n-{i + 10}", "beats-per-minute"]
    yield from (["lap", n(1, 20), "time", n(2, 9), "minutes-mid", n(10, 59), "seconds"] for _ in range(10))
    yield from (["in", n(20, 90), "metres-mid", turn] for turn in ("turn-left", "turn-right", "keep-left", "straight-on"))
    yield from (["distance", n(2, 40), "and", "half", unit] for unit in ("kilometres", "miles", "hours"))
    first = [i for i, style in ids.items() if style == "level" and not i.startswith("n-") and i not in ("and", "half")]
    last = [i for i, style in ids.items() if style == "end"]
    alone = ("mile-number", "kilometre-number")
    yield from ([i, n(2, 40), *([] if i in alone else [r.choice(["minutes", "seconds", "kilometres"])])] for i in first for _ in range(2))
    for i in last:
        # What is written with a capital is a sentence of its own.
        for _ in range(0 if texts[i][0].isupper() else 2):
            if i in ("hour", "minute", "second", "kilometre", "mile", "metre", "foot"):
                yield ["distance", "n-1", i]
            elif i in ("watts", "beats", "percent"):
                yield ["power", n(20, 90), i]
            elif i in ("hours", "miles", "feet", "yards", "metres", "kilocalories", "per-mile", "per-hour"):
                yield ["distance", n(20, 90), i]
            else:
                yield ["distance", n(20, 90), "kilometres", i]


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--models", required=True)
    p.add_argument("--work", required=True)
    p.add_argument("--rounds", type=int, default=10)
    a = p.parse_args()
    limit()
    voice = tomllib.loads((pathlib.Path(__file__).parent / "coach.toml").read_text())
    clips = pathlib.Path(a.work) / "clips"
    clips.mkdir(parents=True, exist_ok=True)
    speaker, listener, judge = Kokoro(f"{a.models}/kokoro"), Whisper(f"{a.models}/whisper"), Judge(f"{a.models}/whisper")
    texts, styles = cues()
    joined = list(map(tuple, sentences(styles, texts)))
    gap = np.zeros(int(GAP * sound.RATE))
    made, tries, alone, heard, bad = {}, dict.fromkeys(texts, 0), {}, {}, list(texts)
    # Everything known so far is kept after each step, so that a run that was stopped goes on.
    state = pathlib.Path(a.work) / "cues.state"
    if state.exists():
        made, tries, alone, heard, bad = pickle.loads(state.read_bytes())
    for _ in range(a.rounds):
        # First alone, which is quick: another sentence and pace until the clip is understood, or all were tried.
        again = bad
        for _ in OPEN:
            for i in again:
                marks = OPEN if styles[i] == "level" else CLOSED
                way = {"text": texts[i] + marks[tries[i] % len(marks)], "speed": SPEEDS[(tries[i] // len(marks) + tries[i]) % len(SPEEDS)]}
                way |= voice["say"].get(i, {})
                x = speaker.word(**way | {"voice": voice["kokoro"], "speed": voice["speed"] * way["speed"]})
                made[i] = sound.finish(x)
                if len(made[i]) < sound.RATE // 8:
                    # Nothing was said. Silence is not understood, so the clip is made again.
                    made[i] = np.zeros(sound.RATE // 4)
                tries[i] += 1
            alone |= dict(zip(again, listener.hear([made[i] for i in again])))
            state.write_bytes(pickle.dumps((made, tries, alone, heard, bad)))
            again = [i for i in again if judge.differences(texts[i], alone[i])]
            print(f"  {len(again)} not understood alone:", *(f"{i}={alone[i]!r}" for i in again[:40]), flush=True)
            if not again:
                break
        changed = [s for s in joined if set(s) & set(bad) or s not in heard]
        text = listener.hear([np.concatenate([part for i in s for part in (made[i], gap)]) for s in changed])
        heard |= dict(zip(changed, text))
        right, wrong = {}, {}
        for s in joined:
            h = heard[s]
            good = not judge.differences(" ".join(texts[i] for i in s), h)
            for i in set(s):
                (right if good else wrong).setdefault(i, []).append(h)
        bad = []
        with open(pathlib.Path(a.work) / "cues.tsv", "w") as f:
            f.write("clip\ttext\tgood\ttries\tseconds\tloudness\tpitch\theard alone\tright joined\twrong joined\texample\n")
            for i, x in made.items():
                r, w = len(right.get(i, [])), len(wrong.get(i, []))
                good = (not judge.differences(texts[i], alone[i]) and w <= r) or (r >= 2 and r >= 3 * w)
                if good:
                    soundfile.write(clips / f"cue-{i}.wav", x, sound.RATE, subtype="PCM_16")
                else:
                    bad.append(i)
                row = [i, texts[i], good, tries[i], round(len(x) / sound.RATE, 2), round(sound.loudness(x), 1), round(sound.pitch(x)[0]), alone[i], r, w]
                f.write("\t".join(map(str, [*row, (wrong.get(i) or [""])[0]])) + "\n")
        state.write_bytes(pickle.dumps((made, tries, alone, heard, bad)))
        print(f"{len(made)} cues, {len(joined)} joined sentences, {sum(map(len, right.values()))} right; not good:", *bad, flush=True)
        if not bad:
            break


if __name__ == "__main__":
    main()
