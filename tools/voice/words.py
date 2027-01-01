# SPDX-License-Identifier: Apache-2.0
"""The cues, and how what was heard is compared with what was written. Spelling may differ, words may not."""
import difflib
import json
import pathlib
import re

# Different spelling, same sound.
SAME = [
    "oh o", "for four fore", "to two too", "one won", "your youre", "right write", "week weak", "meter metre", "root route", "roots routes",
    "break brake", "hour our", "through thru", "whole hole", "way weigh", "wait weight",
]
TENS = dict(zip("twenty thirty forty fifty sixty seventy eighty ninety".split(), range(2, 10)))
ORDINALS = dict(zip("first second third fourth fifth sixth seventh eighth ninth".split(), "1st 2nd 3rd 4th 5th 6th 7th 8th 9th".split()))

UNITS = {"km": "kilometers", "m": "meters", "mi": "miles", "ft": "feet", "yd": "yards", "kcal": "kilocalories", "bpm": "beats per minute"}


def cues():
    """The text of each cue, and whether its end is open (`level`) or closed (`end`)."""
    texts, styles, style = {}, {}, ""
    for line in (pathlib.Path(__file__).parents[2] / "crates/session/cues.txt").read_text().splitlines():
        if line in ("# level", "# end"):
            style = line[2:]
        elif line and not line.startswith("#"):
            name, text = line.split(": ", 1)
            texts[name], styles[name] = text, style
    return texts, styles


class Judge:
    def __init__(self, whisper):
        from transformers.models.whisper.english_normalizer import EnglishTextNormalizer

        self.normal = EnglishTextNormalizer(json.load(open(f"{whisper}/normalizer.json")))
        self.same = {w: group.split()[0] for group in SAME for w in group.split()}

    def words(self, text):
        text = text.replace("’", "'").replace("—", ", ").replace("–", ", ").replace("…", " ")
        text = re.sub(rf"\b({'|'.join(TENS)})[- ]({'|'.join(ORDINALS)})\b", lambda m: f"{TENS[m[1].lower()]}{ORDINALS[m[2].lower()]}", text, flags=re.I)
        text = text.replace("-", " ")
        text = re.sub(r"(\d):(\d\d)", r"\1\2", text)
        text = re.sub(r"(\d) ?(km|mi|m|ft|yd|kcal|bpm)\b", lambda m: f"{m[1]} {UNITS[m[2]]}", text)
        text = re.sub(r"\ba (hundred|thousand|million)\b", r"one \1", text, flags=re.I)
        # A point stays only inside a number.
        return [w for w in (re.sub(r"[^a-z0-9%.]|(?<!\d)\.|\.(?!\d)", "", w) for w in self.normal(text).split()) if w]

    def differences(self, wanted, heard):
        """Pairs of (written, heard) that do not sound the same."""
        a, b = self.words(wanted), self.words(heard)
        changes = difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes()
        return [(" ".join(a[i:j]), " ".join(b[k:l])) for kind, i, j, k, l in changes if kind != "equal" and not self.alike(a[i:j], b[k:l])]

    def alike(self, a, b):
        one, two = "".join(a), "".join(b)
        if one == "2" and self.same.get(two) == "to":
            return True
        if re.search(r"\d", one + two):
            # "Five oh seven" may be heard as 5.07, but "five point seven" not as 57.
            digit = {"one": "1", "for": "4", "to": "2"}
            return "".join(digit.get(w, w) for w in a) == "".join(digit.get(w, w if "." in one else w.replace(".", "")) for w in b)
        if one == two or self.same.get(one, one) == self.same.get(two, two):
            return True
        return len(a) == len(b) and len(a) > 1 and all(self.alike([x], [y]) for x, y in zip(a, b))
