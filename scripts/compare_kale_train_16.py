#!/usr/bin/env python3
"""X11 comparison for Kale train 138. Enter follow through real clicks only."""

import argparse
import json
import lzma
import math
from pathlib import Path
import struct
import tempfile
import time

import numpy as np

from compare_camera_16 import camera, frame_phase
from compare_pause import F1, HZ, KALE, clock, summarize
from compare_platform_16 import click, ui
from gameplay_x11 import Session
from parse_sav import decompress

CENTER = {True: (452, 30), False: (170, 267)}
TRAIN = "2902"


def train_save(path):
    """Change only the initial viewport of a disposable copy of Kale."""
    raw = KALE.read_bytes()
    d = bytearray(decompress(raw)[0])
    view = d.index(b"VIEW") + 20
    if struct.unpack_from(">iiB", d, view) != (-11048, 18882, 2):
        raise ValueError("Unexpected Kale viewport")
    struct.pack_into(">iiB", d, view, 4 * (-1440 - 320), 4 * (928 - 240), 2)
    path.write_bytes(b"OTTX" + raw[4:8] + lzma.compress(d))


def wait_for(test, seconds=3):
    limit = time.monotonic() + seconds
    while not (val := test()):
        if time.monotonic() > limit:
            raise TimeoutError("No visible response")
        time.sleep(0.002)
    return val


def open_train(g):
    wait_for(lambda: len(g.draws) >= 3, 40)
    g.display.prepare()
    g.move(395, 189)
    if not g.native:
        wait_for(lambda: len(g.ticks) >= 3, 20)
        g.key(F1, True)
        time.sleep(0.13)
        g.key(F1, False)
    g.ready()
    if camera(g.last_view) != (-1440, -928, 1):
        raise ValueError(g.last_view)
    # Both the wagon and the locomotive belong to train 138.
    click(g, (314, 239))
    if ui(g)[0] != TRAIN or g.events["TRAIN"][-1][1][:2] != [TRAIN, "138"]:
        raise ValueError((ui(g), g.events.get("TRAIN", [])[-1:]))
    if g.native:
        # The native save starts with its link-graph update running.
        time.sleep(3.4)
    # A GPU can change glyph antialiasing, so do not infer the pause
    # state from an exact software-rendered label. The port was paused
    # before opening the window. OpenTTD can resume on its own.
    ticks = len(g.ticks)
    time.sleep(0.2)
    if len(g.ticks) == ticks:
        g.key(F1, True)
        time.sleep(0.10)
        g.key(F1, False)
    n = len(g.ticks)
    wait_for(lambda: len(g.ticks) >= n + 10, 15)
    if ui(g)[3] != "-1":
        raise ValueError("Unexpected preconfigured following")


def at(ns):
    while (left := ns - time.monotonic_ns()) > 0:
        time.sleep(min(0.01, left / 1e9))


def position(row):
    id, unit, speed, x, y, cx, cy, _ = row
    if [id, unit] != [TRAIN, "138"]:
        raise ValueError(row)
    return list(map(float, (x, y, cx, cy, speed)))


def distance(t):
    return max(abs(t[0] - t[2]), abs(t[1] - t[3]))


def trial(g, i):
    center = CENTER[g.native]
    g.move(*center)
    time.sleep(0.12)
    # One click centres the map. It must stay at that fixed point even
    # while the tracked train's position changes.
    click(g, center)
    time.sleep(0.35)
    if ui(g)[3] != "-1":
        raise ValueError("Single click entered follow")
    first_sample = position(g.events["TRAIN"][-1][1])
    time.sleep(0.26)
    single = position(g.events["TRAIN"][-1][1])
    if single[2:4] != first_sample[2:4] or single[2:4] == [-1440, -928]:
        raise ValueError(("Single click", first_sample, single))
    frame_phase(g, i)
    first = g.button(1, True)
    at(first + 75_000_000)
    g.button(1, False)
    at(first + 150_000_000)
    second = g.button(1, True)
    at(second + 75_000_000)
    g.button(1, False)
    wait_for(lambda: ui(g)[3] == TRAIN, 1)
    engaged = next(t for t, r in g.events["UI"] if t >= second and r[3] == TRAIN)
    stamp = next(
        t for t, r in g.events["TRAIN"] if t >= second and distance(position(r)) <= 0.01
    )
    stamp = max(engaged, stamp)
    at(stamp + 10_050_000_000)
    readings = [(t, position(r)) for t, r in g.events["TRAIN"] if t >= stamp]
    if not readings or readings[-1][0] - stamp < 9_950_000_000:
        raise ValueError("Incomplete following")
    points = [p for _, p in readings]
    errors = [distance(p) for p in points]
    moving = sum(p[4] > 0 for p in points)
    if (
        not moving
        or not all(math.isfinite(e) and e <= 1 for e in errors)
        or len({tuple(p[:2]) for p in points}) < 10
        or ui(g)[3] != TRAIN
    ):
        raise ValueError(
            (
                "Follow lost",
                moving,
                max(errors),
                points[errors.index(max(errors))],
                ui(g),
            )
        )
    follow = dict(
        id=i,
        first_ns=first,
        input_ns=second,
        interval_ms=(second - first) / 1e6,
        latency_ms=(stamp - second) / 1e6,
        update_ns=stamp,
        single=single,
        frames=len(points),
        moving=moving,
        max_offset=max(errors),
        series=readings,
    )
    # Right drag, clear of the minimap, title, station and other windows.
    g.move(301, 374)
    time.sleep(0.11)
    down = g.button(3, True)
    time.sleep(0.1)
    frame_phase(g, i)
    before = camera(g.last_view)
    box = (264, 185, 150, 100)
    previous = g.snap(box)[1]
    start = g.move(400, 374)
    try:
        while time.monotonic_ns() - start < 900_000_000:
            present, current = g.snap(box)
            if (
                np.count_nonzero(previous != current) > current.size * 0.55
                and abs(camera(g.last_view)[0] - before[0]) > 65
            ):
                break
            time.sleep(0.001)
        else:
            raise TimeoutError(("Release", ui(g), before, g.last_view))
        time.sleep(0.065)
    finally:
        lift = g.button(3, False)
    time.sleep(0.1)
    end = camera(g.last_view)
    if ui(g)[3] != "-1" or abs(before[0] - end[0] - 99) > 6:
        raise ValueError(("Drag", before, end, ui(g)))
    time.sleep(5)
    during = [(t, position(r)) for t, r in g.events["TRAIN"] if t >= lift]
    changes = []
    prev = "-1"
    for t, r in g.events["UI"]:
        if t >= first and prev != r[3]:
            changes.append([t, r[3]])
            prev = r[3]
    if (
        [z[1] for z in changes] != [TRAIN, "-1"]
        or changes[-1][0] < down
        or len({tuple(p[2:4]) for _, p in during}) != 1
        or len({tuple(p[:2]) for _, p in during}) < 2
    ):
        raise ValueError(("Manual pan", down, start, changes, during[:1], during[-1:]))
    drag = dict(
        id=i,
        input_ns=start,
        visible_ns=present,
        latency_ms=(present - start) / 1e6,
        initial=before,
        final=end,
        down_ns=down,
        lift_ns=lift,
        changes=changes,
        series=during,
    )
    return dict(follow=follow, release=drag)


def drag_window(g, i):
    # The native station window shares the colour of the title. Dismiss
    # just that window, then position the train clear of both frames.
    if g.native:
        click(g, (6, 30))
    old = camera(g.last_view)
    start_x = 250 if g.native else 0
    title_y = 30 if g.native else 90
    g.move(start_x + 90, title_y)
    time.sleep(0.12)
    g.button(1, True)
    time.sleep(0.14)
    g.move(130, 178)
    time.sleep(0.21)
    g.button(1, False)
    time.sleep(0.25)
    # Compare the same left edge, including the title's X offset. Only the
    # quantised blue channel differs on Mesa RADV versus llvmpipe (BGR).
    color = (140, 68, 28) if g.native else (71 if g.hardware else 72, 61, 158)
    offset = 28 if g.native else 17

    def left():
        ns, image = g.snap((0, 172 if g.native else 169, 640, 1))
        columns = np.flatnonzero((image[0] == color).all(axis=1))
        if len(columns) < 150:
            raise ValueError(("Title missing", len(columns), ui(g)))
        return ns, int(columns[0]) - offset

    _, base = left()
    if abs(base - 40) > 1:
        raise ValueError(("Start", base))
    g.button(1, True)
    time.sleep(0.15)
    frame_phase(g, i)
    ticks = len(g.ticks)
    origin = time.monotonic_ns()
    inputs = []
    series = []
    current = base
    for k in range(1, 61):
        target = origin + k * 1_000_000_000 // 60
        while time.monotonic_ns() < target:
            stamp, x = left()
            if x != current:
                series.append([stamp, x - base])
                current = x
            time.sleep(0.001)
        inputs.append([g.move(130 + 5 * k, 178), 5 * k])
    until = time.monotonic() + 0.17
    while time.monotonic() < until:
        stamp, x = left()
        if x != current:
            series.append([stamp, x - base])
            current = x
        time.sleep(0.001)
    lift = g.button(1, False)
    time.sleep(0.24)
    _, final = left()
    if (
        len(g.ticks) == ticks
        or abs(final - base - 300) > 1
        or camera(g.last_view) != old
        or ui(g)[0] != TRAIN
    ):
        raise ValueError(("End", final, base, old, camera(g.last_view)))
    latencies = []
    gaps = []
    for stamp, dx in series:
        ack = next(t for t, d in inputs if abs(dx - d) <= 1)
        latencies.append(dict(latency_ms=(stamp - ack) / 1e6))
        gaps.append(next(d for t, d in reversed(inputs) if t <= stamp) - dx)
    return dict(
        window=dict(
            id=i,
            base=base,
            end=final,
            title_bgr=color,
            ticks=len(g.ticks) - ticks,
            final_map=camera(g.last_view),
            inputs=inputs,
            series=series,
            release=lift,
            map=old,
            latency_ms=latencies[0]["latency_ms"],
            motion=latencies,
            max_gap=max(gaps),
            gaps=gaps,
            **summarize(latencies),
        )
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ["native", "client", "out"]:
        parser.add_argument("--" + arg, type=Path, required=True)
    parser.add_argument("--repeat", type=int, default=20)
    parser.add_argument("--action", choices=["follow", "window"], default="follow")
    parser.add_argument(
        "--reference",
        type=Path,
        help="Reuse a complete native run with identical binary, save and settings",
    )
    parser.add_argument(
        "--hardware",
        action="store_true",
        help="Use OpenTTD SDL OpenGL and the Vulkan GPU on a dedicated DRI3 display",
    )
    args = parser.parse_args()
    data = dict(
        hz=HZ,
        video="sdl-opengl/vulkan" if args.hardware else "sdl/vulkan",
        resolution=[640, 480],
        save=clock.digest(KALE),
        passed=False,
        action=args.action,
    )
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp) / "kale-view.sav"
        train_save(path)
        data["viewport_copy"] = clock.digest(path)
        for key, binary in [("native", args.native), ("client", args.client)]:
            native = key == "native"
            if native and args.reference:
                previous = json.loads(args.reference.read_text())
                ref = previous[key]
                if (
                    any(
                        data[k] != previous[k]
                        for k in ("hz", "resolution", "save", "action", "viewport_copy")
                    )
                    or data["video"] != previous.get("video", "sdl/vulkan")
                    or ref["sha256"] != clock.digest(binary)
                    or len(ref["rows"]) != args.repeat
                    or any(
                        name not in ref or ref[name]["missed"] or ref[name]["duplicate"]
                        for name in ref["rows"][0]
                    )
                ):
                    raise ValueError("Incomplete or incompatible native comparison")
                data[key] = ref
                continue
            entry = data[key] = dict(
                sha256=clock.digest(binary),
                version="16.0" if native else "alpha.6+follow",
                rows=[],
            )
            for i in range(1, args.repeat + 1):
                g = Session(
                    binary.resolve(),
                    native,
                    HZ,
                    path,
                    "-1440,-928",
                    trace_ui=True,
                    hardware=args.hardware,
                )
                try:
                    open_train(g)
                    result = (
                        trial(g, i) if args.action == "follow" else drag_window(g, i)
                    )
                    entry["rows"].append(result)
                    print(
                        key, i, [x["latency_ms"] for x in result.values()], flush=True
                    )
                finally:
                    g.close()
                args.out.write_text(json.dumps(data) + "\n")
            for name in entry["rows"][0]:
                entry[name] = dict(
                    missed=args.repeat - len(entry["rows"]),
                    duplicate=0,
                    **summarize(
                        [
                            frame
                            for r in entry["rows"]
                            for frame in r[name].get("motion", [r[name]])
                        ]
                    ),
                )
    data["passed"] = args.repeat >= (20 if args.action == "follow" else 3)
    for name in data["native"]["rows"][0]:
        a, b = data["native"], data["client"]
        b[name]["delta_p95_ms"] = b[name]["p95_ms"] - a[name]["p95_ms"]
        b[name]["first_different_frame"] = next(
            (
                x[name]["id"]
                for x, y in zip(a["rows"], b["rows"], strict=True)
                if int(x[name]["latency_ms"] * HZ / 1000)
                != int(y[name]["latency_ms"] * HZ / 1000)
            ),
            None,
        )
        data["passed"] &= b[name]["delta_p95_ms"] <= 1000 / HZ
    args.out.write_text(json.dumps(data) + "\n")
    if not data["passed"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
