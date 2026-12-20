#!/usr/bin/env python3
"""Measure visible map movement during a real right drag on isolated X11."""

import argparse
import json
import math
from pathlib import Path
import statistics
import subprocess
import time

import numpy as np

from compare_camera_16 import camera
from compare_pause import HZ, KALE, clock, prepare, press
from gameplay_x11 import Session

CENTER = "-2442,-4960.5"
F5 = 0xFFC2
SLICE = (204, 136, 224, 84)


def pointer(i, saving):
    # The cursor stays clear of the toolbar, notifications and minimap.
    # 120 px/s. Every 3 s return to the starting point.
    return (110 + 2 * i if saving else 320 + 90 - abs((2 * i + 90) % 360 - 180), 253)


def moved(previous, current):
    # Ignore animation and isolated vehicle changes. Real translation on
    # Kale changes the ground and station roofs throughout this region.
    return (
        np.count_nonzero(previous[:, :, 1] != current[:, :, 1])
        > previous.shape[0] * previous.shape[1] * 0.2
    )


def trajectory(g, mode, seconds):
    saving = mode in ("save", "control")
    output = Path(g.folder.name) / "snapshot.sav"
    if output.exists():
        raise ValueError("Refusing to overwrite")
    g.move(*pointer(0, saving))
    time.sleep(0.17)
    g.button(3, True)
    time.sleep(0.14)
    before = camera(g.last_view)
    if before != (-2442.0, -4960.5, 1.0):
        raise ValueError(f"Invalid camera {before}")
    frames, inputs, ticks = [], [], len(g.ticks)
    start, old = g.snap(SLICE)
    previous = start
    worst_poll = 0
    save_start = save_end = 0
    i = 1
    try:
        while True:
            now = time.monotonic_ns()
            if i <= seconds * 60 and now >= start + i * 1_000_000_000 // 60:
                x, y = pointer(i, saving)
                inputs.append((g.move(x, y) - start, x, y))
                if mode == "save":
                    if i == 50:
                        save_start = g.key(F5, True)
                    if i == 56:
                        g.key(F5, False)
                i += 1
            stamp, current = g.snap(SLICE)
            worst_poll = max(worst_poll, stamp - previous)
            previous = stamp
            if moved(old, current):
                frames.append(stamp - start)
                old = current
            if save_start and not save_end and output.exists():
                save_end = stamp
            if stamp - start > seconds * 1e9 + 220_000_000:
                break
            time.sleep(0.001)
    finally:
        g.button(3, False)
    time.sleep(0.11)
    after = camera(g.last_view)
    expected = before[0] + pointer(0, saving)[0] - pointer(seconds * 60, saving)[0]
    if (
        abs(after[0] - expected) > 1
        or before[1:] != after[1:]
        or len(inputs) != 60 * seconds
    ):
        raise ValueError(f"Incorrect travel {before} -> {after}, expected x={expected}")
    elapsed_ticks = len(g.ticks) - ticks
    if (mode == "paused") != (elapsed_ticks == 0):
        raise ValueError(f"Unexpected tick count {elapsed_ticks}")
    intervals = [(b - a) / 1e6 for a, b in zip(frames, frames[1:])]
    if (
        not intervals
        or frames[0] > 300_000_000
        or frames[-1] < seconds * 1e9 - 300_000_000
    ):
        raise ValueError("Missing movement at a boundary")
    row = dict(
        mode=mode,
        initial=before,
        final=after,
        ticks=elapsed_ticks,
        inputs=inputs,
        start_ns=start,
        frames_ns=frames,
        max_poll_ms=worst_poll / 1e6,
        median_ms=statistics.median(intervals),
        p99_ms=sorted(intervals)[math.ceil(len(intervals) * 0.99) - 1],
        max_ms=max(intervals),
        over100=sum(t > 100 for t in intervals),
        first_over100=next((i + 2 for i, t in enumerate(intervals) if t > 100), None),
    )
    if mode == "save":
        if not save_end or (g.native and "SAVE,true" not in g.buf):
            raise ValueError(f"Missing completed save {g.buf[-6:]}")

        def peak(lo, hi):
            return max(
                t
                for j, t in enumerate(intervals)
                if frames[j] < hi and frames[j + 1] > lo
            )

        row.update(
            saved_sha256=clock.digest(output),
            save_ns=[save_start - start, save_end - start],
            prior_peak_ms=peak(0, save_start - start),
            save_peak_ms=peak(save_start - start, save_end - start),
        )
    return row


def trial(args, native, mode):
    g = Session(
        (args.native if native else args.client).resolve(),
        native,
        HZ,
        KALE,
        CENTER,
        quick_save=mode == "save",
        hardware=args.hardware,
    )
    try:
        prepare(g, True)
        if mode == "paused":
            press(g, True)
        seconds = 2 if args.action == "save" else args.seconds
        row = trajectory(g, mode, seconds)
        if mode == "save":
            # Load all chunks and materialize the simulation from the new file.
            result = subprocess.run(
                [args.reader, Path(g.folder.name) / "snapshot.sav", "--ticks", "0"],
                check=True,
                capture_output=True,
                text=True,
                timeout=45,
            )
            if not native:
                snapshot = next(line for line in g.buf if line.startswith("SAVE,"))
                _, tick, vehicles, stations = snapshot.split(",")
                if (
                    f"vehículos: {vehicles} (" not in result.stdout
                    or f"estaciones: {stations}\n" not in result.stdout
                ):
                    raise ValueError(
                        f"Snapshot lost vehicles or stations at tick {tick}"
                    )
                row["snapshot"] = [int(tick), int(vehicles), int(stations)]
            row["reopen"] = [
                line
                for line in result.stdout.splitlines()
                if line.startswith(("SLV ", "vehículos:", "estaciones:"))
            ]
            if not row["reopen"] or "256×256" not in row["reopen"][0]:
                raise ValueError("Unexpected reopened map")
        return row
    finally:
        g.close()


def summary(data):
    def group(engine, mode):
        samples = [row for row in data[engine] if row["mode"] == mode]
        return dict(
            p99_ms=statistics.median(s["p99_ms"] for s in samples),
            max_ms=max(s["max_ms"] for s in samples),
            over100=sum(s["over100"] for s in samples),
        )

    metrics = {
        key: {mode: group(key, mode) for mode in data["modes"]}
        for key in ("native", "client")
    }
    a, b = metrics.values()
    if data["action"] == "save":
        for item in metrics.values():
            item["extra_ms"] = max(
                0, item["save"]["max_ms"] - item["control"]["max_ms"]
            )
        passed = b["extra_ms"] - a["extra_ms"] <= 1000 / HZ
    else:
        passed = data["seconds"] >= 30 and all(
            b[m]["p99_ms"] - a[m]["p99_ms"] <= 1000 / HZ
            and b[m]["over100"] <= a[m]["over100"]
            for m in data["modes"]
        )
    data.update(metrics=metrics, passed=passed and data["repeat"] >= 3)
    for mode in data["modes"]:
        a, b = [
            next(r for r in data[key] if r["mode"] == mode)["frames_ns"]
            for key in ("native", "client")
        ]
        data.setdefault("first_different_period", {})[mode] = next(
            (
                i + 1
                for i, (x, y) in enumerate(zip(a, b))
                if math.ceil(x * HZ / 1e9) != math.ceil(y * HZ / 1e9)
            ),
            None,
        )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--action", choices=["drag", "save"], required=True)
    for opt in ("native", "client", "out", "reader"):
        parser.add_argument("--" + opt, type=Path, required=opt != "reader")
    parser.add_argument("--repeat", type=int, default=3)
    parser.add_argument("--seconds", type=int, default=30)
    parser.add_argument(
        "--hardware",
        action="store_true",
        help="Use OpenTTD SDL OpenGL and the Vulkan GPU on a dedicated DRI3 display",
    )
    args = parser.parse_args()
    if args.action == "save" and args.reader is None:
        parser.error("--reader sav_profile is required for --action save")
    data = dict(
        action=args.action,
        repeat=args.repeat,
        hz=HZ,
        video="sdl-opengl/vulkan" if args.hardware else "sdl/vulkan",
        resolution=[640, 480],
        seconds=args.seconds if args.action == "drag" else 2,
        passed=False,
        sha256={
            k: clock.digest(v)
            for k, v in dict(native=args.native, client=args.client, save=KALE).items()
        },
        modes=["control", "save"] if args.action == "save" else ["running", "paused"],
        native=[],
        client=[],
    )
    for i in range(args.repeat):
        for mode in data["modes"]:
            for key in ("native", "client"):
                row = trial(args, key == "native", mode)
                data[key].append(row)
                print(
                    key,
                    i + 1,
                    mode,
                    {k: v for k, v in row.items() if k not in ("frames_ns", "inputs")},
                    flush=True,
                )
                args.out.write_text(json.dumps(data) + "\n")
    if data["sha256"]["save"] != clock.digest(KALE):
        raise ValueError("Source save altered")
    summary(data)
    print(data["metrics"], flush=True)
    args.out.write_text(json.dumps(data) + "\n")
    return 0 if data["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
