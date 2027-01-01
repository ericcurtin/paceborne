# SPDX-License-Identifier: Apache-2.0
"""Compares what was heard with what was written. Spelling may differ, words may not."""
import difflib
import json
import re

from transformers.models.whisper.english_normalizer import EnglishTextNormalizer

# Different spelling, same sound.
SAME = [
    "ok okay", "aye i eye", "hm hmm hmmm mm mmm", "ha hah", "ah aah ahh", "oh o", "for four fore", "to two too",
    "one won", "there their theyre theyare", "its it is", "your youre", "were we are", "no know", "right write", "here hear", "by buy bye", "road rode rowed",
    "sea see c", "new knew", "whole hole", "way weigh", "wait weight", "past passed", "tide tied", "week weak", "meter metre", "shh sh shhh",
    "er uh", "whos whose", "pier peer", "break brake", "tail tale", "sail sale", "bow bough", "plane plain", "steel steal", "key quay",
    "stile style", "jem gem", "j jay", "pole poll", "owt out", "nought not", "hour our", "on en",
    "clipher clipper", "queueing queuing", "queue cue", "bare bear", "please pleas", "in inn", "tenor tenner", "rotas rotors", "lift lyft", "alphabetised alphabetized", "stair stare", "laid layed", "sum some", "reel real", "fenn fen", "mam maam madam", "jems gems", "would had", "root route", "roots routes", "d do", "through thru", "gray grey", "dr doctor", "mr mister", "mum mom", "goodbye good bye", "someone some one", "cupful cup full",
    "flour flower", "mike mic", "coal cole", "soled sold", "sole soul", "hiya haya", "clarted clarded", "wee wii we", "an and", "wants once", "marr ma mar",
    "teas tease tees", "brae bray", "beech beach", "mussel muscle", "pane pain", "dues dews", "bonny bonnie", "bee b be", "ninth 9th", "fella fellow fellah",
    "youse yous use yousay", "whisht wisht wished", "toerag towrag towarag", "summat summit someit", "wind wined", "posts post", "fine find",
    "caulked corked", "hail hale", "ewe you", "pedlar peddler", "tea t", "fines finds", "winds wines", "worse worst", "them em", "pear pair", "alto auto alter",
    # A child who lisps.
    "ith if is", "thay say",
    # The same in American English, which some of the voices speak.
    "ferry fairy",
]

# Words of the story that no dictionary has. They are compared like names.
RARE = "yan tan tethera methera pimp sethera lethera hovera dovera".split()
TENS = dict(zip("twenty thirty forty fifty sixty seventy eighty ninety".split(), range(2, 10)))
ORDINALS = dict(zip("first second third fourth fifth sixth seventh eighth ninth".split(), "1st 2nd 3rd 4th 5th 6th 7th 8th 9th".split()))

UNITS = {"km": "kilometers", "m": "meters", "mi": "miles", "ft": "feet", "yd": "yards", "kcal": "kilocalories", "bpm": "beats per minute"}


class Judge:
    def __init__(self, whisper, names=()):
        self.normal = EnglishTextNormalizer(json.load(open(f"{whisper}/normalizer.json")))
        self.same = {}
        for group in SAME:
            words = group.split()
            if group in ("its it is", "were we are", "goodbye good bye", "someone some one", "cupful cup full"):
                self.same[words[1] + words[2]] = words[0]
            else:
                self.same.update({w: words[0] for w in words})
        self.names = {re.sub(r"[^a-z]", "", n.lower().removesuffix("'s")) for n in [*names, *RARE]}

    def words(self, text):
        text = text.replace("’", "'").replace("—", ", ").replace("–", ", ").replace("…", " ")
        text = re.sub(rf"\b({'|'.join(TENS)})[- ]({'|'.join(ORDINALS)})\b", lambda m: f"{TENS[m[1].lower()]}{ORDINALS[m[2].lower()]}", text, flags=re.I)
        text = re.sub(r"\ball right\b", "alright", text.replace("-", " "), flags=re.I)
        text = re.sub(r"\bnought point\b", "zero point", re.sub(r"hundredweight", "hundred weight", text, flags=re.I), flags=re.I)
        text = re.sub(r"\b(alto|auto|alter|all too) ?cumulus\b", "alto cumulus", text, flags=re.I)
        # The normalizer takes the end of "Stokes's" for "is".
        text = re.sub(r"s's\b", "s'", text)
        # Letters: two "L"s, and the date as the listener writes it.
        text = re.sub(r"""["“]?\b([A-Z])["”]?'?s\b(?! \w)""", r"\1s", text)
        text = re.sub(r"\bon (?:the )?(\d+)(?:th)? (?:of )?(December)\b", r"on the \1th of \2", re.sub(r"\bninth\b", "9th", text, flags=re.I), flags=re.I)
        # "Dear Bee, comma": the listener writes the comma.
        text = re.sub(r"\bcomma\b", ",", text)
        # One word at a time: "It's. Got."
        text = re.sub(r"\bit's\. got\b", "it's got", text, flags=re.I)
        # "That's four hundred. And one of them" is not 401.
        text = re.sub(r"(hundred|00)[.,] and\b", r"\1 zzz and", text, flags=re.I)
        text = re.sub(r"(\d):(\d\d)", r"\1\2", text)
        text = re.sub(r"(\d) ?(km|mi|m|ft|yd|kcal|bpm)\b", lambda m: f"{m[1]} {UNITS[m[2]]}", text)
        # The listener takes the street for the fourth one, and drops the word before a hundred.
        text = re.sub(r"\b(4th|fourth|four|for) street\b", "fore street", text, flags=re.I)
        text = re.sub(r"\ba (hundred|thousand|million)\b", r"one \1", text, flags=re.I)
        # A point stays only inside a number.
        return [w for w in (re.sub(r"[^a-z0-9%.]|(?<!\d)\.|\.(?!\d)", "", w) for w in self.normal(text).split()) if w and w != "zzz"]

    def differences(self, wanted, heard):
        """Pairs of (written, heard) that do not sound the same."""
        a, b = self.words(wanted), self.words(heard)
        out = []
        for kind, i, j, k, l in difflib.SequenceMatcher(None, a, b, autojunk=False).get_opcodes():
            if kind == "delete" and b[k:k + 1] and (a[i:j], b[k][0]) in [(["is"], "s"), (["would"], "d"), (["would"], "t")]:
                # "She's stopped" sounds like "she stopped", and "you'd dropped" like "you dropped".
                continue
            if (a[i:j], b[k:l]) == (["is"], ["has"]):
                # "Kit's had" was written out as "Kit is had".
                continue
            if kind != "equal" and not self.alike(a[i:j], b[k:l]):
                out.append((" ".join(a[i:j]), " ".join(b[k:l])))
        return out

    def alike(self, a, b):
        one, two = "".join(a), "".join(b)
        if one == "2" and self.same.get(two) == "to":
            return True
        if re.search(r"\d", one + two):
            # "Five oh seven" may be heard as 5.07, but "five point seven" not as 57.
            digit = {"one": "1", "for": "4", "to": "2"}
            return "".join(digit.get(w, w) for w in a) == "".join(digit.get(w, w if "." in one else w.replace(".", "")) for w in b)
        stem = "".join(a[:-1])
        if len(a) > 1 and a[-1] in ("is", "has") and self.same.get(two, two) in {self.same.get(stem + end, stem + end) for end in ("s", "es")}:
            # "Sleeve is" stands for "sleeve's" here, which sounds like "sleeves".
            return True
        if len(b) == 2 and b[1] == "is" and one == b[0] + "s":
            # And so does "patients'", which is heard as "patient's".
            return True
        if one == two or self.same.get(one, one) == self.same.get(two, two):
            return True
        if len(a) == len(b) and len(a) > 1:
            return all(self.alike([x], [y]) for x, y in zip(a, b))
        # A name has no fixed spelling: the consonants must agree.
        if one and two and any(w in self.names or w.removesuffix("s") in self.names for w in a):
            return difflib.SequenceMatcher(None, sound(one), sound(two)).ratio() >= 0.7
        return False


def sound(word):
    """The consonants of a word, roughly as they are spoken."""
    for old, new in [("ph", "f"), ("gh", ""), ("ck", "k"), ("sch", "sh"), ("tch", "ch"), ("wh", "w"), ("wr", "r"), ("kn", "n"),
                     ("x", "ks"), ("q", "k"), ("z", "s"), ("dge", "j")]:
        word = word.replace(old, new)
    word = re.sub(r"c(?=[eiy])", "s", word).replace("c", "k")
    word = word[:1] + re.sub(r"[aeiouyhw]", "", word[1:])
    word = re.sub(r"^[aeiouy]", "a", word)
    return re.sub(r"(.)\1+", r"\1", word)


def names_in(texts):
    """Words that are written with a capital inside sentences."""
    out = set()
    for text in texts:
        for m in re.finditer(r"(?<=[a-z,;] )([A-Z][a-z']+)", text):
            if m[1] not in ("I'm", "I'll", "I've", "I'd"):
                out.add(m[1])
    return out
