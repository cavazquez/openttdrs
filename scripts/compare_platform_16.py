#!/usr/bin/env python3
"""Measure the first readable window or order on Sonwood's four-tile platform."""

import argparse
from hashlib import sha256
import json
import lzma
from pathlib import Path
import struct
import tempfile
import time

import compare_game_clock as clock
from compare_camera_16 import camera, frame_phase
from compare_pause import HZ, press, sample, summarize
from gameplay_x11 import Session
from train_reversal_16 import BASE, SHA, decompress

# Vehicle 2, station 0. First and last platform centres at normal zoom.
FRONT = (224, 350)
FIRST = (224, 352)
LAST = (128, 403)
# Hash the visible title or text of the second order, excluding the cursor.
LABEL = {
    "select": {
        True: ((320, 25, 90, 10), "f11b74fae4fb48db"),
        False: ((37, 84, 159, 12), "8673cd1666bc889b"),
    },
    "order": {
        True: ((270, 63, 180, 9), "d8c7370c4371efc0"),
        False: ((267, 166, 315, 16), "1dce75a4993c3787"),
    },
}


def platform(path):
    raw = BASE.read_bytes()
    if sha256(raw).hexdigest() != SHA:
        raise ValueError("Unknown Sonwood layout")
    data = bytearray(decompress(raw)[0])
    # Copy station 0 to three adjacent straight tiles and park the train.
    for key, size in [
        (b"MAPT", 1),
        (b"MAPO", 1),
        (b"M3HI", 1),
        (b"M3LO", 1),
        (b"MAP2", 2),
        (b"MAP5", 1),
        (b"MAPE", 1),
    ]:
        z = data.index(key) + 8 + (37 * 64 + 42) * size
        data[z + size : z + 4 * size] = data[z : z + size] * 3
    view = data.index(b"VIEW") + 20
    struct.pack_into(">iiB", data, view, 4 * (-64 - 320), 4 * (1160 - 240), 2)
    for i, base in enumerate((62156, 63203, 63434)):
        x = 42 * 16 + 8 + i * 8
        struct.pack_into(">I", data, base + 13, 37 * 64 + x // 16)
        struct.pack_into(">I", data, base + 21, x)
    data[62156 + 37 : 62156 + 40] = bytes(3)
    data[62156 + 45] = 0
    data[62156 + 46] |= 2
    path.write_bytes(b"OTTX" + raw[4:8] + lzma.compress(data))


def ui(g):
    return g.events["UI"][-1][1]


def click(g, point):
    g.move(*point)
    time.sleep(0.10)
    g.button(1, True)
    time.sleep(0.08)
    g.button(1, False)
    time.sleep(0.13)


def test_click(g, point, i, selecting):
    box, digest = LABEL["select" if selecting else "order"][g.native]
    g.move(*point)
    time.sleep(0.09)
    frame_phase(g, i)
    if sha256(g.snap(box)[1].tobytes()).hexdigest().startswith(digest):
        raise ValueError("Expected label already visible")
    start = g.button(1, True)
    try:
        while time.monotonic_ns() - start < 900_000_000:
            present, bgr = g.snap(box)
            if sha256(bgr.tobytes()).hexdigest().startswith(digest):
                break
            time.sleep(0.001)
        else:
            raise TimeoutError((i, point, ui(g)))
        time.sleep(0.06)
    finally:
        g.button(1, False)
    time.sleep(0.10)
    field = 0 if selecting else 5
    previous = "-1" if selecting else "1"
    changes = []
    for t, row in g.events["UI"]:
        if t >= start and row[field] != previous:
            changes.append(row[field])
            previous = row[field]
    status = ui(g)
    if (
        changes != ["2"]
        or status[0] != "2"
        or (not selecting and status[4:7] != ["2", "2", "0"])
    ):
        raise ValueError((i, changes, status))
    if not selecting and not g.native and status[7] != "2":
        raise ValueError("Editor and committed order counts differ")
    return dict(
        id=i,
        point=point,
        input_ns=start,
        visible_ns=present,
        latency_ms=(present - start) / 1e6,
        changes=changes,
        vehicle=2,
        station=None if selecting else 0,
    )


def exercise(g, action, count):
    g.ready()
    if not sample(g)[1]:
        press(g, True)
    time.sleep(0.20)
    if camera(g.last_view) != (-64, -1160, 1) or g.display.size() != [640, 480]:
        raise ValueError(g.last_view)
    # A manually stopped train is not a first service.
    if not g.native and (g.snap((105, 315, 430, 1))[1] == 252).all(axis=2).sum() > 350:
        raise ValueError("Unexpected arrival newspaper")
    rows = []
    if action == "select":
        for i in range(1, count + 1):
            rows.append(test_click(g, FRONT, i, True))
            click(g, (257, 30) if g.native else (9, 90))
            if ui(g)[0] != "-1":
                raise ValueError(ui(g))
        if g.native and ui(g)[1] != "-1":
            click(g, (5, 30))
        if ui(g)[1] != "-1":
            raise ValueError("Station still open")
        click(g, LAST)
        if ui(g)[:2] != ["-1", "0"]:
            raise ValueError(("Empty platform", ui(g)))
    else:
        click(g, FRONT)
        click(g, (492, 102) if g.native else (50, 267))
        # OpenTTD enables quick_goto when the train has <2 stations.
        if not g.native:
            click(g, (526, 303))
            click(g, (98, 371))
        for i in range(1, count + 1):
            if ui(g)[4:7] != ["2", "1", "0"]:
                raise ValueError(("Expected original order", ui(g)))
            rows.append(test_click(g, FIRST if action == "first" else LAST, i, False))
            if i < count:
                # Restore just the one initial order before repeating the click.
                click(g, (332, 66) if g.native else (334, 174))
                click(g, (431, 134) if g.native else (344, 305))
                if g.native:
                    click(g, (555, 132))
    return dict(
        rows=rows,
        missed=count - len(rows),
        duplicate=sum(len(r["changes"]) - 1 for r in rows),
        **summarize(rows),
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ["native", "client", "out"]:
        parser.add_argument("--" + arg, type=Path, required=True)
    parser.add_argument("--repeat", type=int, default=20)
    parser.add_argument(
        "--action", choices=["select", "first", "last", "all"], default="all"
    )
    args = parser.parse_args()
    actions = ["select", "first", "last"] if args.action == "all" else [args.action]
    result = dict(hz=HZ, resolution=[640, 480], repeat=args.repeat, passed=False)
    with tempfile.TemporaryDirectory() as tmp:
        save = Path(tmp) / "platform.sav"
        platform(save)
        result["save"] = clock.digest(save)
        for name, binary in [("native", args.native), ("client", args.client)]:
            native = name == "native"
            result[name] = dict(
                sha256=clock.digest(binary),
                version="OpenTTD 16.0" if native else "alpha.6+platform",
            )
            for action in actions:
                g = Session(
                    binary.resolve(), native, HZ, save, "-64,-1160", trace_ui=True
                )
                try:
                    block = exercise(g, action, args.repeat)
                    result[name][action] = block
                    print(name, action, block["p95_ms"], flush=True)
                    args.out.write_text(json.dumps(result, indent=2) + "\n")
                finally:
                    g.close()
    result["passed"] = args.repeat >= 20
    for action in actions:
        a, b = (result[n][action] for n in ("native", "client"))
        b["delta_p95_ms"] = b["p95_ms"] - a["p95_ms"]
        b["first_different_frame"] = next(
            (
                [x["id"], x["latency_ms"], y["latency_ms"]]
                for x, y in zip(a["rows"], b["rows"], strict=True)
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
