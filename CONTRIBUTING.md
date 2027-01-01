# Help with Paceborne

Thank you for looking in. You can help a lot without writing any code, and small changes are welcome.

## Without code

- **Try a device.** Almost nothing in [docs/DEVICES.md](docs/DEVICES.md) has been tried with a real device yet. Tell us what you connected, on which phone or computer, and what you saw.
- **Try an account export.** The archives in [docs/IMPORT.md](docs/IMPORT.md) were only tested with made-up files. Bring in your own on your own device and tell us which files or columns were left out: names only, no values.
- **Listen to the missions.** Tell us which line sounds wrong: the mission, the person, the words, and what you heard.
- **Write a mission.** It is a plain text file. [docs/MISSIONS.md](docs/MISSIONS.md) shows how.
- **Read it in German, Spanish or French.** Nobody who grew up with these languages has read the texts yet. Tell us which one sounds wrong and what you would say, or correct it in `crates/words/lists`: the English text, and below it, after a tab, the translation.
- **Use the app with a screen reader** or with very large text, and tell us where you got stuck.

## Report a bug

Open an issue and say:

- what you did, what you expected and what happened
- the version of Paceborne, and your phone or computer with its system
- the words of any error message

**Never attach health data, locations or a full export.** Issues are public. That includes activity files, backups, databases, and pictures that show a map or your numbers. If a file is needed to show the bug, make a small one with invented values. `--sample` (below) starts the app with a made-up person, which is good for pictures.

## Build and run

You need Rust 1.90 or newer. On Ubuntu 24.04 you also need a C compiler (`build-essential`) and these packages:

```
sudo apt-get install -y --no-install-recommends libwebkit2gtk-4.1-dev libgtk-3-dev libssl-dev libasound2-dev libdbus-1-dev
```

Then start the app with made-up data. Nothing is saved:

```
cargo run -p paceborne-app -- --sample
```

Add `--screen health` to open on one screen, or `--size 393x895` for a window like a phone. `--help` lists the rest. [INSTALL.md](INSTALL.md) says how to build the Android package and the others.

## Before you send a change

These are the checks that run on every pull request:

```
cargo xtask check
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny check licenses bans sources
```

The last one needs `cargo install --locked cargo-deny`. The packages for each system and the server are built there too; you do not have to build them all yourself. To test one part, name it: `cargo test -p paceborne-food`.

## Where things are

| Folder | What is in it |
|---|---|
| `crates/app` | the screens |
| `crates/core`, `crates/session`, `crates/tracker` | recording; one run with its story and voice; what keeps it going in the background |
| `crates/story`, `crates/audio`, `story` | how missions are read and played; the missions and the cast |
| `crates/route`, `crates/map` | routes, turns and segments; the map |
| `crates/formats`, `crates/files` | reading and writing files; import, export and backup |
| `crates/device`, `crates/desk` | values from Bluetooth sensors; sound and Bluetooth on computers |
| `crates/android`, `android` | the Rust and the Kotlin side of the Android app |
| `crates/health`, `crates/train`, `crates/food` and others | what the numbers mean, one subject each |
| `crates/words` | the text of the app in other languages |
| `crates/store`, `crates/server` | the database on the device; the server that you can run yourself |
| `crates/xtask` | the checks and the packages |

## House rules

- Source files begin with the line `SPDX-License-Identifier: Apache-2.0`, as a comment.
- No pictures, sounds, fonts, archives or other binary files in git. `cargo xtask check` looks for these and for the licence line. Icons are drawn by code, and recorded voices live in the releases.
- The user's data stays on the device. Nothing is sent anywhere unless the user asks for it.
- The story, the names and the texts are our own. Do not copy words, pictures, sounds or designs from other apps.
- A health or training number needs a published method. The app names its source next to the number. These texts are in `crates/health/src/explain` and `crates/train/src/explain.rs`; [docs/HEALTH.md](docs/HEALTH.md) and [docs/TRAINING.md](docs/TRAINING.md) hold the same, and a test compares them.
- Paceborne is not a medical device. Do not write as if it could find or treat an illness.
- Write the text of a page in English, in the source. `cargo xtask words` then lists what German, Spanish and French lack, and a test fails until they have it. If you do not speak them, say so in the pull request and we add the translations.
- New libraries need a licence that `deny.toml` allows.

## Pull requests

- For anything large, comment on the issue first, or open one, so that we can agree on the way before you spend your time.
- Keep it small, with one topic.
- Say what you tested and on which device or system. "Not tried on a phone" is a fine thing to say.
- If a line in [docs/FEATURES.md](docs/FEATURES.md) is no longer true after your change, correct it.

What you contribute is shared under the [Apache-2.0](LICENSE) licence, like the rest of the project.
