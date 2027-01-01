# SPDX-License-Identifier: Apache-2.0
"""Encodes the coach's clips and collects them in one file. See README.md for the format.

pack.py --work DIR
pack.py --unpack voices-coach.pack DIR

Stops when a cue has no good clip. Prints the entry for assets.toml.
"""
import argparse
import concurrent.futures
import hashlib
import json
import pathlib
import subprocess

from words import cues

MAGIC = b"PBPACK1\n"


def encode(path):
    """Opus, mono, 24 kbit/s, tuned for speech. The serial is fixed so that the same clip gives the same bytes.

    The band ends at 8 kHz (control 4004, value 1103). Then only the speech part of Opus is used, which the app decodes
    a hundred times faster than the part for music."""
    command = ["opusenc", "--quiet", "--speech", "--bitrate", "24", "--framesize", "20", "--serial", "1", "--set-ctl-int", "4004=1103",
               "--discard-comments", "--discard-pictures", str(path), "-"]
    return subprocess.run(command, check=True, capture_output=True).stdout


def pack(blobs):
    index, at = {}, 0
    for name, blob in blobs.items():
        index[name] = [at, len(blob)]
        at += len(blob)
    head = json.dumps(index, separators=(",", ":")).encode()
    return MAGIC + len(head).to_bytes(4, "little") + head + b"".join(blobs.values())


def unpack(data):
    assert data[:8] == MAGIC, "not a voice pack"
    start = 12 + int.from_bytes(data[8:12], "little")
    index = json.loads(data[12:start])
    return {name: data[start + at : start + at + size] for name, (at, size) in index.items()}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--work")
    p.add_argument("--unpack", nargs=2, metavar=("PACK", "DIR"))
    a = p.parse_args()
    if a.unpack:
        for name, blob in unpack(pathlib.Path(a.unpack[0]).read_bytes()).items():
            (pathlib.Path(a.unpack[1]) / name).write_bytes(blob)
        return
    work = pathlib.Path(a.work)
    names = [f"cue-{name}" for name in cues()[0]]
    paths = [work / "clips" / f"{n}.wav" for n in names]
    missing = [p.stem for p in paths if not p.exists()]
    if missing:
        raise SystemExit(f"{len(missing)} of {len(names)} clips are missing: {' '.join(missing[:20])}")
    with concurrent.futures.ThreadPoolExecutor(8) as pool:
        blobs = dict(zip(names, pool.map(encode, paths)))
    data = pack(blobs)
    assert unpack(data) == blobs
    out = work / "voices-coach.pack"
    out.write_bytes(data)
    print(f'name = "{out.name}"\nsha256 = "{hashlib.sha256(data).hexdigest()}"\nsize = {len(data)}')


if __name__ == "__main__":
    main()
