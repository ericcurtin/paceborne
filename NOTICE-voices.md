# Voices: sources and licences

All voices in the packs are synthetic. No recording of a real person was used to make them, and none of them is meant to sound like a real person. The clips are part of Paceborne and are under the Apache License 2.0.

## Models whose output is in the packs

| Model | Used for | Licence | Source and revision |
|---|---|---|---|
| Qwen3-TTS-12Hz-1.7B-VoiceDesign, Alibaba Qwen team | the reference recordings of the story characters, made from the descriptions in `tools/voice/voices.toml` | Apache-2.0 | https://huggingface.co/Qwen/Qwen3-TTS-12Hz-1.7B-VoiceDesign `5ecdb673` |
| Qwen3-TTS-12Hz-1.7B-Base, Alibaba Qwen team | every story line, spoken after those recordings | Apache-2.0 | https://huggingface.co/Qwen/Qwen3-TTS-12Hz-1.7B-Base `fd4b2543` |
| Kokoro-82M, hexgrad | the coach's cues (voice `bf_emma`), and the plain reference recording of the characters that have a `kokoro` voice, or an even mixture of two, in `tools/voice/voices.toml` | Apache-2.0 | https://huggingface.co/hexgrad/Kokoro-82M `f3ff3571` |

Kokoro-82M was trained on public domain, permissively licensed and synthetic speech. Its authors credit two sets under CC BY: Koniwa `tnc` (CC BY 3.0, https://github.com/koniwa/koniwa) and SIWIS (CC BY 4.0, https://datashare.ed.ac.uk/handle/10283/2353).

## Accents

`story/cast.md` gives many characters a Scottish, Irish, Welsh, Indian or Nigerian accent. The voices do not have them. VoiceDesign mostly speaks American English, whatever accent the description asks for. What a check of the reference recordings by a program says (nobody with an ear for accents has judged them yet):

- English: the coach, Iona, Hester, Femi, Vane, Crane, Tull, Thwaite, Miss Aldridge, Moira, Rao, Grace, Cathal, Tam, Fintan and the announcer. The plain recordings of all but the last three come from Kokoro voices.
- English too, in the short series and the special days: Marlow, Suri, Ned, Draught and Lady Harcourt, from Kokoro voices, and Vole, Grummet and Cinder.
- American, though the script says otherwise: Nuala, Jem, Dilys, Idris, Lowrie and Bee, and mostly Doctor Pillai. Granny is between English and American.
- American in the short series, though the script says otherwise: Kitty, Wenna, Odile and mostly Finch. The Miller sounds Australian.
- American as written: Roz.

Whispered, shouted or urgent lines may lean to American also where the plain voice is English. The app and its texts must not promise more than that.

## Models that only checked the clips

| Model | Used for | Licence | Source and revision |
|---|---|---|---|
| Whisper large-v3, OpenAI | writes down every clip, to compare it with the script | Apache-2.0 | https://huggingface.co/openai/whisper-large-v3 `06f233fe` |
| ECAPA-TDNN for speaker verification, SpeechBrain | measures whether two clips are the same person | Apache-2.0 | https://huggingface.co/speechbrain/spkrec-ecapa-voxceleb `0f99f2d0` |
| CommonAccent ECAPA, Juan Zuluaga-Gomez and others | names the accent of a recording | MIT | https://huggingface.co/Jzuluaga/accent-id-commonaccent_ecapa `14bebf44` |

## Programs used to make the packs

None of them is part of the app.

| Program | Licence |
|---|---|
| PyTorch, torchaudio | BSD-3-Clause, BSD-2-Clause |
| qwen-tts, transformers, speechbrain, kokoro | Apache-2.0 |
| misaki, spaCy with en_core_web_sm, pyloudnorm | MIT |
| librosa | ISC |
| NumPy, SciPy, soundfile | BSD-3-Clause |
| opusenc from opus-tools, libopus | BSD-2-Clause, BSD-3-Clause |

The radio sound (narrow band, overdrive, hiss, crackle) is made by our own code in `tools/voice/sound.py`.
