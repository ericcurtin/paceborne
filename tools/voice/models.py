# SPDX-License-Identifier: Apache-2.0
"""The models: one speaks, one listens. Both openly licensed, see NOTICE-voices.md."""
import gc
import re

import numpy as np
import torch

from sound import RATE, spoken, to16

GIGABYTES = 12


def limit():
    whole = torch.cuda.get_device_properties(0).total_memory
    torch.cuda.set_per_process_memory_fraction(GIGABYTES * 2**30 / whole)


class Whisper:
    """Writes down what it hears."""

    def __init__(self, folder):
        from transformers import WhisperForConditionalGeneration, WhisperProcessor

        self.processor = WhisperProcessor.from_pretrained(folder)
        self.model = WhisperForConditionalGeneration.from_pretrained(folder, dtype=torch.float16).cuda().eval()

    def hear(self, clips):
        """Texts of sounds at 24 kHz. Those over 28 seconds are cut in a pause."""
        parts = []
        for i, x in enumerate(clips):
            for n, part in enumerate(split(x)):
                parts.append((i, n, to16(np.concatenate([np.zeros(RATE // 5), part, np.zeros(RATE // 3)]))))
        out = [{} for _ in clips]
        parts.sort(key=lambda p: len(p[2]))
        at, most = 0, 8
        while at < len(parts):
            some = parts[at : at + most]
            inputs = self.processor([x for _, _, x in some], sampling_rate=16000, return_tensors="pt", return_attention_mask=True)
            try:
                with torch.inference_mode():
                    ids = self.model.generate(
                        inputs.input_features.cuda().half(), attention_mask=inputs.attention_mask.cuda(), language="en", task="transcribe",
                        max_new_tokens=300, num_beams=1, do_sample=False)
            except torch.OutOfMemoryError:
                if most == 1:
                    raise
                most //= 2
                gc.collect()
                torch.cuda.empty_cache()
                continue
            for (i, n, _), text in zip(some, self.processor.batch_decode(ids, skip_special_tokens=True)):
                out[i][n] = text.strip()
            at += len(some)
        torch.cuda.empty_cache()
        return [" ".join(t[n] for n in sorted(t)) for t in out]


def split(x, most=28.0):
    if len(x) <= most * RATE:
        return [x]
    quiet = ~spoken(x)
    middle = len(quiet) / 2
    best, at = (-1e9, len(quiet) // 2), 0
    while at < len(quiet):
        end = at
        while end < len(quiet) and quiet[end]:
            end += 1
        if end > at:
            best = max(best, (min(end - at, 60) - abs((at + end) / 2 - middle) / 10, (at + end) // 2))
        at = max(end, at) + 1
    cut = best[1] * RATE // 100
    return split(x[:cut], most) + split(x[cut:], most)


class Kokoro:
    """Kokoro-82M. It tells when each word begins and ends."""

    def __init__(self, folder):
        import sys
        import types

        # Only its word list is used. The eSpeak fallback for unknown words is not needed and not installed.
        sys.modules.setdefault("misaki.espeak", types.ModuleType("misaki.espeak"))
        from kokoro import KModel, KPipeline

        name = "hexgrad/Kokoro-82M"
        model = KModel(repo_id=name, config=f"{folder}/config.json", model=f"{folder}/kokoro-v1_0.pth").cuda().eval()
        self.folder, self.pipeline = folder, KPipeline(lang_code="b", repo_id=name, model=model)

    def word(self, text, voice, speed, start=-0.03, like=None):
        """Speaks a text, cut close to the first and the last word. Kokoro breathes out loud after many a short text.

        The clip begins `start` seconds from the first word. The voice has a manner for each length of text; `like`
        takes the one for a text of so many sounds."""
        pack = torch.load(f"{self.folder}/voices/{voice}.pt", weights_only=True)
        if like:
            pack = pack[like : like + 1].expand(len(pack), -1, -1)
        said = next(self.pipeline(text, voice=pack, speed=speed))
        words = [t for t in said.tokens if re.search(r"\w", t.text)]
        x = said.audio.cpu().numpy().astype(np.float64)
        x = x[max(0, int((words[0].start_ts + start) * RATE)) : int((words[-1].end_ts + 0.04) * RATE)].copy()
        x[: RATE // 100] *= np.linspace(0, 1, RATE // 100)
        x[-RATE // 50 :] *= np.linspace(1, 0, RATE // 50)
        return x
