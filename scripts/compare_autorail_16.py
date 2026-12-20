#!/usr/bin/env python3
"""Compare autorail preview, commit and Escape under Xvfb with clock.patch + ui.patch."""

import argparse
from hashlib import sha256
import json
import lzma
from pathlib import Path
import struct
import tempfile
import time

import numpy as np
import compare_game_clock as clock
from compare_camera_16 import camera, frame_phase
from compare_pause import F1, HZ, press, sample, summarize
from gameplay_x11 import Session
from train_reversal_16 import BASE, SHA, decompress

ESC = 0xFF1B
SHIFT = 0xFFE1


def fixture(path):
    raw = BASE.read_bytes()
    if sha256(raw).hexdigest() != SHA:
        raise ValueError("Unknown Sonwood layout")
    data = bytearray(decompress(raw)[0])
    view = data.index(b"VIEW") + 20
    for key, value, n in [
        (b"M3HI", 0, 1),
        (b"M3LO", 0, 1),
        (b"MAP2", 0, 2),
        (b"MAP5", 3, 1),
    ]:
        z = data.index(key) + 8 + (42 * 64 + 12) * n
        data[z : z + 12 * n] = bytes([value]) * 12 * n
    struct.pack_into(">iiB", data, view, 4 * (780 - 320), 4 * (944 - 240), 2)
    path.write_bytes(b"OTTX" + raw[4:8] + lzma.compress(data))


def tap(g, sym):
    g.key(sym, True)
    time.sleep(0.09)
    g.key(sym, False)
    time.sleep(0.12)


def arm(g):
    if g.native:
        tap(g, ord("a"))
    else:
        g.key(SHIFT, True)
        time.sleep(0.05)
        tap(g, F1)
        g.key(SHIFT, False)


def tile(i):
    return (500 - 32 * i, 168 + 16 * i)


def state(g):
    mask, cash, n, bar, tool = g.events["RAIL"][-1][1]
    return int(mask), int(cash), int(n), bar == "true", tool == "true"


def screen(g):
    t, im = g.snap((138, 158, 373, 197))
    cells = np.stack(
        [im[16 * i : 16 * i + 21, 352 - 32 * i : 373 - 32 * i] for i in range(12)]
    )
    return t, cells


def selected(cells):
    # 151–167 bright pixels on a white rail. Hover at either end may occlude some.
    return np.count_nonzero((cells > 140).all(axis=3), axis=(1, 2)) > 100


def measure(g, start, check):
    while time.monotonic_ns() - start < 900_000_000:
        stamp, cells = screen(g)
        if check(cells):
            return dict(
                input_ns=start, visible_ns=stamp, latency_ms=(stamp - start) / 1e6
            )
        time.sleep(0.0015)
    raise TimeoutError((state(g), selected(screen(g)[1]).tolist()))


def prepare(g, paused):
    g.ready()
    if sample(g)[1] != paused:
        press(g, paused)
    g.move(60, 240)
    time.sleep(0.10)
    if camera(g.last_view) != (780, -944, 1) or state(g)[0] != 0:
        raise ValueError((g.last_view, state(g)))


def begin(g):
    arm(g)
    g.move(*tile(0))
    time.sleep(0.14)
    initial = state(g)
    if initial[0] != 0 or initial[2:] != (1, True, True):
        raise ValueError(initial)
    return initial


def preview(g, number):
    g.move(60, 240)
    arm(g)
    before = state(g)
    if before[0] != 0 or before[2:] != (1, True, True) or selected(screen(g)[1]).any():
        raise ValueError(before)
    frame_phase(g, number)
    series = []
    deadline = g.move(*tile(0))
    g.button(1, True)
    try:
        for i in range(12):
            if i:
                time.sleep(
                    max(0, (deadline + 250_000_000 * i - time.monotonic_ns()) / 1e9)
                )
                start = g.move(*tile(i))
            else:
                start = deadline

            def check(cells):
                mask = selected(cells)
                count = int(mask.sum())
                if not np.array_equal(mask, np.arange(12) < count) or count not in (
                    i,
                    i + 1,
                ):
                    raise ValueError(("Skipped or reversed", i, mask))
                return count == i + 1

            row = measure(g, start, check)
            row.update(tile=i, center=tile(i))
            series.append(row)
        tap(g, ESC)
    finally:
        g.button(1, False)
    time.sleep(0.11)
    if state(g) != (*before[:4], False) or selected(screen(g)[1]).any():
        raise ValueError(("Unexpected build", state(g)))
    return series


def cancel(g, number):
    before = begin(g)
    g.button(1, True)
    time.sleep(0.10)
    g.move(*tile(7))
    time.sleep(0.13)
    if not np.array_equal(selected(screen(g)[1]), np.arange(12) < 8):
        raise ValueError("Incomplete drag")
    frame_phase(g, number)
    start = g.key(ESC, True)
    try:
        row = measure(g, start, lambda cells: not selected(cells).any())
    finally:
        g.key(ESC, False)
        g.button(1, False)
    time.sleep(0.12)
    g.move(*tile(10))
    time.sleep(0.10)
    g.button(1, True)
    time.sleep(0.08)
    g.button(1, False)
    time.sleep(0.12)
    if state(g) != (*before[:4], False) or selected(screen(g)[1]).any():
        raise ValueError(("Stale drag", state(g)))
    row.update(before=before, after=state(g))
    return row


def build(g, number):
    grass = screen(g)[1].astype(np.int16)
    begin(g)
    g.button(1, True)
    time.sleep(0.10)
    g.move(*tile(11))
    time.sleep(0.16)
    if not selected(screen(g)[1]).all():
        raise ValueError("Preview incomplete")
    frame_phase(g, number)
    before = state(g)
    start = g.button(1, False)

    def rails(cells):
        changed = np.count_nonzero(np.abs(cells - grass).max(axis=3) > 19, axis=(1, 2))
        return not selected(cells)[:-1].any() and (changed > 300).all()

    row = measure(g, start, rails)
    g.move(60, 240)
    time.sleep(0.16)
    after = state(g)
    cells = screen(g)[1]
    if (
        not rails(cells)
        or selected(cells).any()
        or after != (4095, after[1], *before[2:])
    ):
        raise ValueError(("Missing committed track", before, after))
    states = [(int(s[0]), int(s[1])) for t, s in g.events["RAIL"] if t >= start]
    changes = [
        v for prev, v in zip([(0, before[1])] + states, states) if prev[0] != v[0]
    ]
    if len(changes) != 1 or changes[0][0] != 4095:
        raise ValueError(("Incorrect transitions", changes))
    # The currency and price models differ. Allow up to two units of running costs.
    price = 1080 if g.native else 1200
    if (
        abs(before[1] - changes[0][1] - price) > 2
        or abs(before[1] - after[1] - price) > 3
    ):
        raise ValueError(("Incorrect charge", before, after, changes))
    row.update(before=before, after=after, changes=changes)
    return row


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--native", required=True, type=Path)
    p.add_argument("--client", required=True, type=Path)
    p.add_argument("--out", required=True, type=Path)
    p.add_argument("--repeat", type=int, default=20)
    p.add_argument(
        "--action", choices=["preview", "cancel", "build", "all"], default="all"
    )
    args = p.parse_args()
    result = dict(
        hz=HZ, resolution=[640, 480], base=SHA, repeat=args.repeat, passed=False
    )
    with tempfile.TemporaryDirectory() as tmp:
        save = Path(tmp) / "level.sav"
        fixture(save)
        result["save"] = clock.digest(save)
        actions = (
            ["preview", "cancel", "build"] if args.action == "all" else [args.action]
        )
        for name, binary in [("native", args.native), ("client", args.client)]:
            native = name == "native"
            result[name] = dict(
                sha256=clock.digest(binary),
                version="OpenTTD 16.0" if native else "alpha.6+autorail",
            )
            for action in actions:
                g = None
                block = result[name][action] = dict(rows=[])
                rows = block["rows"]
                try:
                    for i in range(1, args.repeat + 1):
                        if g is None:
                            g = Session(
                                binary.resolve(),
                                native,
                                HZ,
                                save,
                                "780,-944",
                                trace_ui=True,
                            )
                            prepare(g, action != "build")
                        if action == "preview":
                            batch = preview(g, i)
                        elif action == "cancel":
                            batch = [cancel(g, i)]
                        else:
                            batch = [build(g, i)]
                            g.close()
                            g = None
                        for row in batch:
                            row["id"] = i
                        rows.extend(batch)
                        print(name, action, i, summarize(rows), flush=True)
                        args.out.write_text(json.dumps(result, indent=2) + "\n")
                finally:
                    if g is not None:
                        g.close()
                block.update(summarize(rows))
                ids = {(r["id"], r.get("tile")) for r in rows}
                block["missed"] = args.repeat * (
                    12 if action == "preview" else 1
                ) - len(ids)
                block["duplicate"] = len(rows) - len(ids)
    result["passed"] = True
    for action in actions:
        a, b = (result[name][action] for name in ["native", "client"])
        b["delta_p95_ms"] = b["p95_ms"] - a["p95_ms"]
        b["first_different_frame"] = next(
            (
                [i, x["latency_ms"], y["latency_ms"]]
                for i, (x, y) in enumerate(zip(a["rows"], b["rows"], strict=True))
                if int(x["latency_ms"] * HZ / 1000) != int(y["latency_ms"] * HZ / 1000)
            ),
            None,
        )
        if b["delta_p95_ms"] > 1000 / HZ or any(
            q["missed"] or q["duplicate"] for q in (a, b)
        ):
            result["passed"] = False
    args.out.write_text(json.dumps(result, indent=2) + "\n")
    if not result["passed"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
