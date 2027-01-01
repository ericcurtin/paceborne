# The coach's voice

These tools speak the cues in `crates/session/cues.txt`. They run on a computer with an NVIDIA GPU. The app does not contain them: it only plays the finished pack.

`cues.py` speaks with Kokoro-82M (by hexgrad, Apache License 2.0). A cue that something follows is spoken with an open end, one that closes a sentence with a falling end, so that joined cues sound like one sentence. Those that were not understood that way have their own entry under `[say]` in `coach.toml`.

## How a clip is checked

Silence at the ends is cut and loudness is brought to -18 LUFS with peaks below -1.5 dBFS.

Then Whisper large-v3 writes down what it hears, for each clip alone and in joined sentences. Numbers are compared as numbers, everything else word by word. A clip that fails is spoken again in another way at another pace. A clip that says something else is never kept. `WORK/cues.tsv` lists every clip.

## Run it

The models are listed with their sources in [NOTICE-voices.md](../../NOTICE-voices.md). Put each in a folder below `MODELS`: `whisper`, `kokoro`.

```
docker build -t paceborne-voice - < tools/voice/Dockerfile
docker run --rm --gpus all -v $PWD:/src -v MODELS:/models -v WORK:/work -w /src/tools/voice paceborne-voice \
  python cues.py --models /models --work /work
```

`pack.py --work /work` is started in the same way. `pack.py --unpack` writes a pack back into files.

## The pack

The pack holds the clips in one file.

| Bytes | Content |
|---|---|
| 8 | `PBPACK1` and a newline |
| 4 | Length of the index, unsigned, little-endian |
| that many | The index, JSON in UTF-8: `{"clip id": [offset, length], ...}` |
| the rest | The clips one after the other. Offsets count from the end of the index. |

A clip is an Ogg file with Opus, mono, about 24 kbit/s, with a band of 8 kHz, which the app decodes quickly. Its name is `cue-` and the id in `crates/session/cues.txt`.

`assets.toml` at the root of the repository names the published pack with release, size and SHA-256. It goes into every package of the app. A published pack is never replaced: changed or new clips go into a new pack in a new release.

## Joining cues

Play the clips with 60 ms between them. Cues below `# level` in `crates/session/cues.txt` have an open end and need something after them, those below `# end` close a sentence. For units inside a sentence there are open ones such as `minutes-mid`.

| Said | Clips |
|---|---|
| Distance, five point two kilometres | `distance n-5 point n-2 kilometres` |
| Time, twenty-five minutes, three seconds | `time n-25 minutes-mid n-3 seconds` |
| Average pace, five oh seven per kilometre | `average-pace n-5 oh n-7 per-kilometre` |
| Heart rate, one fifty-two beats per minute | `heart-rate n-1 n-52 beats-per-minute` |
| In fifty metres, turn left | `in n-50 metres-mid turn-left` |
