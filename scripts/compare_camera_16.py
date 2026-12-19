#!/usr/bin/env python3
"""Compare a fixed drag, right-arrow release or wheel pair on dedicated Xvfb."""

import argparse
from hashlib import sha256
import json
import lzma
import math
from pathlib import Path
import statistics
import struct
import tempfile
import time

import numpy as np
from compare_pause import HZ, press, sample, summarize
from gameplay_x11 import Session
from train_reversal_16 import BASE, SHA, decompress

# Marker on NE slope at (27,33). Local (8,8) is 12px above sea level.
MARK = (192, -964)
CENTER = (160, -964)
CURSOR = (352, 240)


def save_view(path):
    raw = BASE.read_bytes()
    if sha256(raw).hexdigest() != SHA:
        raise ValueError("Unknown fixture layout")
    data = bytearray(decompress(raw)[0])
    index = data.index(b"MAPH") + 8 + 33 * 64 + 27
    if [data[index + i] for i in [0, 1, 64, 65]] != [2, 1, 2, 1]:
        raise ValueError("Expected the marked slope")
    view = data.index(b"VIEW") + 20
    if data[view : view + 4] != bytes.fromhex("fffff3c9"):
        raise ValueError("Unexpected viewport table")
    struct.pack_into(
        ">iiB", data, view, 4 * (CENTER[0] - 320), 4 * (-CENTER[1] - 240), 2
    )
    path.write_bytes(b"OTTX" + raw[4:8] + lzma.compress(data))


def camera(raw):
    if len(raw) == 3:
        return raw
    x, y, level, w, h = raw
    if (w, h) != (640, 480):
        raise ValueError("Wrong viewport")
    scale = 2 ** (level - 2)
    return x / 4 + w / 2 * scale, -y / 4 - h / 2 * scale, scale


def point(view):
    cx, cy, s = view
    return 320 + (MARK[0] - cx) / s, 240 + (cy - MARK[1]) / s


def wheel(g, b):
    start = g.button(b, True)
    g.button(b, False)
    return start


def sample_area(g):
    return g.snap((230, 168, 180, 144))


def read_change(g, old, start, timeout=0.8):
    # Require significant movement inside the map, away from animated labels.
    while True:
        stamp, bgr = sample_area(g)
        if np.count_nonzero(old != bgr) > old.size * 0.045:
            return stamp
        if stamp - start > timeout * 1e9:
            raise TimeoutError(f"Map stuck {camera(g.last_view)}")
        time.sleep(0.001)


def changed(g, start, view):
    last = view
    changes = []
    for t, raw in g.views:
        if t < start:
            continue
        curr = camera(raw)
        if curr != last:
            changes.append([round((t - start) / 1e6, 3), curr])
            last = curr
    return changes


def row(g, number, start, visible, before):
    changes = changed(g, start, before)
    end = camera(g.last_view)
    return dict(
        id=number,
        input_ns=start,
        visible_ns=visible,
        latency_ms=(visible - start) / 1e6,
        initial=before,
        final=end,
        marker=point(end),
        changes=changes,
    )


def frame_phase(g, number=None):
    """Sweep ten phases of the display period or hold a key between frames."""
    n = len(g.draws)
    deadline = time.monotonic() + 2
    while n == len(g.draws):
        if time.monotonic() > deadline:
            raise TimeoutError("No new frame")
        time.sleep(0.0005)
    delay = 0.007 if number is None else ((number - 1) % 10 + 0.5) / (10 * HZ)
    time.sleep(delay)


def drag(g, number, sign=1):
    g.move(320, 240)
    time.sleep(0.09)
    before = camera(g.last_view)
    g.button(3, True)
    time.sleep(0.08)
    if number:
        frame_phase(g, number)
    old = sample_area(g)[1]
    start = g.move(320 + 160 * sign, 240)
    try:
        visible = read_change(g, old, start)
        time.sleep(0.04)
    finally:
        g.button(3, False)
    time.sleep(0.12)
    info = row(g, number, start, visible, before)
    info["travel"] = (before[0] - info["final"][0]) / before[2]
    if (
        abs(info["travel"] - 160 * sign) > 1
        or before[1:] != info["final"][1:]
        or len(info["changes"]) != 1
    ):
        raise ValueError(f"Unexpected drag {info}")
    return info


def zoom(g, number, b):
    if number:
        frame_phase(g, number)
    before = camera(g.last_view)
    old = sample_area(g)[1]
    start = wheel(g, b)
    visible = read_change(g, old, start)
    time.sleep(0.11)
    info = row(g, number, start, visible, before)
    if (
        info["final"][2] != before[2] * (0.5 if b == 4 else 2)
        or len(info["changes"]) != 1
    ):
        raise ValueError(f"Unexpected zoom {info}")
    return info


def arrow(g, number):
    g.move(320, 240)
    time.sleep(0.1)
    frame_phase(g)
    before = camera(g.last_view)
    old = sample_area(g)[1]
    start = g.key(0xFF53, True)
    try:
        visible = read_change(g, old, start)
        time.sleep(max(0, 0.5 - (time.monotonic_ns() - start) / 1e9))
    finally:
        release = g.key(0xFF53, False)
    at_release = camera(g.last_view)
    time.sleep(0.7)
    info = row(g, number, start, visible, before)
    end = info["final"]
    info.update(
        release_ns=release,
        at_release=at_release,
        residual=(end[0] - at_release[0]) / end[2],
        settled_ms=info["changes"][-1][0] - (release - start) / 1e6,
    )
    if not 0.49 < (release - start) / 1e9 < 0.51 or info["settled_ms"] >= 650:
        raise ValueError("Invalid press or no rest")
    # Restore the initial X using a separate drag, excluded from measurement.
    delta = round(end[0] - before[0])
    g.move(150, 240)
    time.sleep(0.08)
    g.button(3, True)
    time.sleep(0.08)
    g.move(150 + delta, 240)
    time.sleep(0.12)
    g.button(3, False)
    time.sleep(0.12)
    if abs(camera(g.last_view)[0] - before[0]) > 1:
        raise ValueError("Failed to restore the camera")
    return info


def run(g, action, count, result):
    g.ready()
    if not sample(g)[1]:
        press(g, True)
    time.sleep(0.30)
    if g.display.size() != [640, 480] or camera(g.last_view) != (*CENTER, 1):
        raise ValueError(f"Unexpected initial camera {g.last_view}")
    groups = result["series"] = {}
    if action == "arrow":
        groups["normal"] = []
        for i in range(count):
            info = arrow(g, i + 1)
            groups["normal"].append(info)
            print(
                g.native, i + 1, info["residual"], round(info["settled_ms"]), flush=True
            )
    else:
        g.move(*CURSOR)
        time.sleep(0.12)
        for _ in range(2):
            zoom(g, 0, 4)
        for level in range(6 if action == "drag" else 5):
            groups[str(level)] = series = []
            for i in range(count):
                if action == "drag":
                    info = drag(g, i + 1)
                    drag(g, 0, -1)
                else:
                    info = zoom(g, i + 1, 5)
                    info["return"] = zoom(g, i + 1, 4)
                series.append(info)
            print(g.native, level, summarize(series), flush=True)
            if level < 5:
                g.move(*CURSOR)
                time.sleep(0.1)
                zoom(g, 0, 5)
    if not sample(g)[1]:
        raise ValueError("Lost pause")
    result["summary"] = {key: summarize(rows) for key, rows in groups.items()}


def compare(result):
    failures = []
    for key, rows in result["native"]["series"].items():
        clients = result["client"]["series"][key]
        if len(rows) != len(clients) or len(rows) < 20:
            failures.append([key, "count"])
        if not rows or len(clients) != len(rows):
            continue
        for side in ("out", "return") if result["action"] == "zoom" else ("out",):
            a, b = (
                [r[side] if side == "return" else r for r in engine]
                for engine in (rows, clients)
            )
            for engine, trials in (("native", a), ("client", b)):
                ids = [r["id"] for r in trials]
                if ids != list(range(1, len(trials) + 1)):
                    failures.append([key, side, engine, "unexpected ids"])
                summary = summarize(trials)
                summary["duplicate"] = len(ids) - len(set(ids))
                summary["missing"] = len(set(range(1, len(ids) + 1)) - set(ids))
                result[engine]["summary"][
                    key + ("_return" if side == "return" else "")
                ] = summary
            delta = summarize(b)["p95_ms"] - summarize(a)["p95_ms"]
            if delta > 1000 / HZ:
                failures.append([key, side, "latency", delta])
            for native, client in zip(a, b, strict=True):
                if result["action"] == "arrow":
                    error = abs(native["residual"] - client["residual"])
                    if any(
                        r["final"][0] - r["initial"][0] != 300
                        or r["final"][1:] != r["initial"][1:]
                        for r in (native, client)
                    ):
                        failures.append([key, side, "distance", client["id"]])
                elif result["action"] == "drag":
                    error = abs(native["travel"] - client["travel"])
                else:
                    error = math.dist(native["marker"], client["marker"])
                if error > 1:
                    failures.append([key, side, "position", client["id"], error])
                # See the first unequal frame even when the difference fits the margin.
                entry = result.setdefault("first_different_period", None)
                ta, tb = (
                    math.ceil(q["latency_ms"] * HZ / 1000) for q in (native, client)
                )
                if entry is None and ta != tb:
                    result["first_different_period"] = dict(
                        level=key, direction=side, id=client["id"], native=ta, client=tb
                    )
        if result["action"] == "arrow":
            for sample_set, engine in ((rows, "native"), (clients, "client")):
                result[engine]["summary"]["normal"].update(
                    median_residual=statistics.median(
                        r["residual"] for r in sample_set
                    ),
                    median_settled_ms=statistics.median(
                        r["settled_ms"] for r in sample_set
                    ),
                )
    result.update(failures=failures, passed=not failures)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["zoom", "drag", "arrow"])
    parser.add_argument("--native", type=Path, required=True)
    parser.add_argument("--client", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--count", type=int, default=20)
    args = parser.parse_args()
    report = dict(
        action=args.action,
        base=SHA,
        resolution=[640, 480],
        hz=HZ,
        tile=[27, 33],
        marker_world=MARK,
        passed=False,
    )
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "camera.sav"
        save_view(path)
        report["save_sha256"] = sha256(path.read_bytes()).hexdigest()
        for name, binary in [("native", args.native), ("client", args.client)]:
            result = report[name] = dict(
                binary_sha256=sha256(binary.read_bytes()).hexdigest()
            )
            game = Session(
                binary.resolve(), name == "native", HZ, path, ",".join(map(str, CENTER))
            )
            try:
                run(game, args.action, args.count, result)
            finally:
                game.close()
                args.out.write_text(json.dumps(report, indent=2) + "\n")
    compare(report)
    args.out.write_text(json.dumps(report, indent=2) + "\n")
    print(report["failures"][:4])
    raise SystemExit(0 if report["passed"] else 1)


if __name__ == "__main__":
    main()
