#!/usr/bin/env python3
"""Replay two controlled line ends against OpenTTD 16 with passes.patch."""

import argparse
from hashlib import sha256
import lzma
import os
from pathlib import Path
import subprocess
import tempfile

from parse_sav import decompress

FIXTURES = Path(__file__).resolve().parents[1] / "crates/openttdrs-core/tests/fixtures"
BASE = FIXTURES / "train_consist_2wagon_pbs_15_3.sav"
SHA = "f0b68bb1a14529fcbed3cc964cbdbfcfbfb10ca50392572d0352260e817d689a"


def save_with_end(cab):
    raw = BASE.read_bytes()
    # Fixed offsets in the uncompressed v362 VEHS table only apply to this file.
    if sha256(raw).hexdigest() != SHA:
        raise ValueError("Unknown train consist layout")
    data = bytearray(decompress(raw)[0])

    def put(pos, value, size):
        data[pos : pos + size] = value.to_bytes(size, "big")

    def tile(key, x, value, size=1):
        put(data.index(key) + 8 + (37 * 64 + x) * size, value, size)

    for x in (43, 44, 45, 47):
        tile(b"MAP2", x, 0, 2)
    tile(b"MAPE", 42, 0)
    for key, value in [(b"MAPT", 0), (b"MAP5", 3), (b"M3HI", 0)]:
        tile(key, 45, value)

    head, wagon, tail = 62156, 63203, 63434
    for i, base in enumerate((head, wagon, tail)):
        x = 46 * 16 + 3 + i * 8
        put(base + 13, 37 * 64 + x // 16, 4)
        put(base + 21, x, 4)
    put(head + 37, 0, 2)  # speed
    put(head + 39, 255, 1)  # subspeed
    put(head + 45, 191, 1)  # progress immediately before the first pass
    if cab:
        put(tail + 4, 8, 1)  # GVSF_ENGINE without GVSF_FRONT
        put(tail + 34, 1, 1)
        put(tail + 35, 9, 2)
    else:
        put(wagon + 5, 0, 4)  # terminate chain and remove third VEHS record
        del data[63432:63663]
    return b"OTTX" + raw[4:8] + lzma.compress(data)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    for name, ticks in (("flip", 9), ("cab", 9), ("long", 500)):
        stem = f"train_line_end_{name}_16_0"
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            sav, trace, cfg = (
                folder / "test.sav",
                folder / "test.trace",
                folder / "test.cfg",
            )
            sav.write_bytes(
                BASE.read_bytes() if name == "long" else save_with_end(name == "cab")
            )
            cfg.write_text("[gui]\nautosave_interval = 0\n")
            subprocess.run(
                [
                    args.binary.resolve(),
                    "-c",
                    cfg,
                    "-x",
                    "-X",
                    "-v",
                    f"null:ticks={ticks}",
                    "-s",
                    "null",
                    "-m",
                    "null",
                    "-g",
                    sav,
                ],
                env=dict(os.environ, OPENTTDRS_TRAIN_PASSES=str(trace), HOME=tmp),
                cwd=tmp,
                check=True,
                timeout=30,
            )
            rows = trace.read_text().splitlines()
            if [line.split()[0] for line in rows] != ["0", "1", "2"] * ticks:
                raise ValueError(f"Incomplete trace for {stem}")
            if name == "long":
                # Store all 500 end-of-tick snapshots and the loaded snapshot.
                trace.write_text("\n".join(rows[:1] + rows[2::3]) + "\n")
            outputs = [(trace, FIXTURES / "parity" / f"{stem}.trace")]
            if name != "long":
                outputs.append((sav, FIXTURES / f"{stem}.sav"))
            for original, dest in outputs:
                if args.write:
                    dest.write_bytes(original.read_bytes())
                elif original.read_bytes() != dest.read_bytes():
                    raise ValueError(f"Mismatch in {dest}")
            print(stem, len(rows))


if __name__ == "__main__":
    main()
