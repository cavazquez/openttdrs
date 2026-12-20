#!/usr/bin/env python3
"""Time Kale's first two readable train numbers and open the first train on Xvfb."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import time

from compare_camera_16 import frame_phase
from compare_pause import HZ, KALE, clock, prepare, summarize
from compare_platform_16 import click, ui
from gameplay_x11 import Session

# Hash just the visible text of the first two rows. Omit moving speeds.
ROWS = {
    True: [
        ((291, 63, 7, 8), "033ad00fd534dfc6"),
        ((291, 99, 11, 8), "f14864cf28faa244"),
    ],
    False: [
        ((48, 209, 98, 10), "fde47d0724d3467b"),
        ((48, 235, 98, 10), "850b0b689bd6f4d2"),
    ],
}


def visible(g):
    for box, digest in ROWS[g.native]:
        t, img = g.snap(box)
        if not sha256(img.tobytes()).hexdigest().startswith(digest):
            return None
    return t


def opened(g, i):
    if ui(g)[0] != "-1" or ui(g)[2] != "false" or visible(g):
        raise ValueError(("not closed", i, ui(g)))
    click(g, (326, 10) if g.native else (275, 37))
    point = (398, 27) if g.native else (121, 87)
    g.move(*point)
    time.sleep(0.13)
    frame_phase(g, i)
    if ui(g)[2] != "false" or visible(g):
        raise ValueError(("list opened before selecting trains", i, ui(g)))
    start = g.button(1, True)
    try:
        while time.monotonic_ns() - start < 1_000_000_000:
            stamp = visible(g)
            if stamp:
                break
            time.sleep(0.001)
        else:
            raise TimeoutError((i, ui(g), g.events.get("FLEET", [])[-1:]))
    finally:
        g.button(1, False)
    click(g, (358, 72) if g.native else (107, 221))
    # The clock above stops on the first visible rows. Give the opening
    # animation and the separate vehicle window time to complete a draw.
    until = time.monotonic() + 1
    while ui(g)[0] == "-1" and time.monotonic() < until:
        time.sleep(0.002)
    fleet = g.events["FLEET"][-1][1]
    if fleet != ["0", "151", "1", "29"] or ui(g)[0] != "29":
        raise ValueError((i, fleet, ui(g)))
    changes = []
    previous = ("-1", "false")
    for t, status in g.events["UI"]:
        if t >= start:
            current = (status[0], status[2])
            if current != previous:
                changes.append(current)
                previous = current
    if changes != [("-1", "true"), ("29", "true")]:
        raise ValueError((i, changes))
    if g.native:
        g.key(0xFFFF, True)
        time.sleep(0.11)
        g.key(0xFFFF, False)
        time.sleep(0.18)
    else:
        # Let the vehicle panel settle next to the list before closing it.
        time.sleep(0.18)
        click(g, (333, 90))
        time.sleep(0.15)
        click(g, (9, 90))
        time.sleep(0.15)
    if ui(g)[0] != "-1" or ui(g)[2] != "false":
        raise ValueError(("did not close", i, ui(g)))
    return dict(
        id=i,
        point=point,
        input_ns=start,
        visible_ns=stamp,
        latency_ms=(stamp - start) / 1e6,
        train=int(fleet[3]),
        count=int(fleet[1]),
        transitions=changes,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ["native", "client", "out"]:
        parser.add_argument("--" + arg, type=Path, required=True)
    parser.add_argument("--repeat", type=int, default=20)
    args = parser.parse_args()
    data = dict(hz=HZ, resolution=[640, 480], save=clock.digest(KALE), passed=False)
    for key, binary in [("native", args.native), ("client", args.client)]:
        native = key == "native"
        g = Session(binary.resolve(), native, HZ, KALE, "-2442,-4960.5", trace_ui=True)
        try:
            prepare(g, True)
            if not native:
                click(g, (490, 39))
            rows = []
            for i in range(1, args.repeat + 1):
                row = opened(g, i)
                rows.append(row)
                print(key, i, row["latency_ms"], flush=True)
            data[key] = dict(
                sha256=clock.digest(binary),
                version="OpenTTD 16.0" if native else "alpha.6+fleet",
                company=0,
                unit=1,
                rows=rows,
                first_ms=rows[0]["latency_ms"],
                reopen=summarize(rows[1:]),
                missing=0,
                duplicate=0,
                **summarize(rows),
            )
        finally:
            g.close()
        args.out.write_text(json.dumps(data, indent=2) + "\n")
    a, b = data["native"], data["client"]
    data["first_different_frame"] = next(
        (
            x["id"]
            for x, y in zip(a["rows"], b["rows"], strict=True)
            if int(x["latency_ms"] * HZ / 1000) != int(y["latency_ms"] * HZ / 1000)
        ),
        None,
    )
    data["passed"] = args.repeat >= 20 and b["p95_ms"] - a["p95_ms"] <= 1000 / HZ
    args.out.write_text(json.dumps(data, indent=2) + "\n")
    if not data["passed"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
