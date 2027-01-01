# The coach's voice: sources and licences

The voice is synthetic. No recording of a real person was used to make it, and it is not meant to sound like a real person. The clips are part of Paceborne and are under the Apache License 2.0.

| Model | Used for | Licence | Source and revision |
|---|---|---|---|
| Kokoro-82M, hexgrad | speaks the cues, with the voice `bf_emma` | Apache-2.0 | https://huggingface.co/hexgrad/Kokoro-82M `f3ff3571` |
| Whisper large-v3, OpenAI | only checks: writes down every clip, to compare it with the text | Apache-2.0 | https://huggingface.co/openai/whisper-large-v3 `06f233fe` |

Kokoro-82M was trained on public domain, permissively licensed and synthetic speech. Its authors credit two sets under CC BY: Koniwa `tnc` (CC BY 3.0, https://github.com/koniwa/koniwa) and SIWIS (CC BY 4.0, https://datashare.ed.ac.uk/handle/10283/2353).

## Programs used to make the pack

None of them is part of the app.

| Program | Licence |
|---|---|
| PyTorch | BSD-3-Clause |
| transformers, kokoro | Apache-2.0 |
| misaki, spaCy with en_core_web_sm, pyloudnorm | MIT |
| librosa | ISC |
| NumPy, SciPy, soundfile | BSD-3-Clause |
| opusenc from opus-tools, libopus | BSD-2-Clause, BSD-3-Clause |
