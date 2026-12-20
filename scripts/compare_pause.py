#!/usr/bin/env python3
"""Measure the visible pause label on Xvfb for the small save and full Kale."""

import argparse
from hashlib import sha256
import json
import math
from pathlib import Path
import statistics
import time

import compare_game_clock as clock
from gameplay_x11 import Session

F1 = 0xFFBE
HZ = 30
KALE = clock.ROOT / "save/Kale_TitleGame.sav"
# SHA-256 prefixes of the visible BGR glyphs PAUSED (16.0 en) / Pausado (port es).
LABEL = {
    True: ((284, 468, 72, 11), "7ab17e498b49d562"),
    False: ((296, 455, 48, 15), "5a2b25722aea387e"),
}


def sample(game):
    box, expected = LABEL[game.native]
    stamp, bgr = game.snap(box)
    # Mesa RADV rounds the same UI colour one unit lower than llvmpipe.
    # Keep the rectangle and the exact rendered glyphs fixed for each path.
    if not game.native and game.hardware:
        expected = "2d412589c45a2641"
    return stamp, sha256(bgr.tobytes()).hexdigest().startswith(expected)


def first_change(samples, expected, delay_ns=0):
    """One detector for the real frames and for the delayed/missing controls."""
    previous = None
    onset = None
    for stamp, paused in samples:
        if paused == expected:
            if onset is None:
                onset = stamp
            if stamp - onset >= delay_ns:
                return stamp, stamp - previous if previous is not None else 0
        else:
            onset = None
        previous = stamp
    raise TimeoutError(f"Missing visible change to {expected}")


def wait_change(game, expected, timeout=2):
    def frames():
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            yield sample(game)
            time.sleep(0.001)

    return first_change(frames(), expected)


def press(game, paused):
    if sample(game)[1] == paused:
        raise ValueError("Already at target")
    start = game.key(F1, True)
    try:
        present, precision = wait_change(game, paused)
    finally:
        game.key(F1, False)
    return start, present, precision


def prepare(game, kale):
    game.ready()
    if kale and game.native and not game.ticks:
        # The native title save initially has the pause flag. Wait out link-graph jobs.
        time.sleep(3.5)
        if not game.ticks:
            game.key(F1, True)
            time.sleep(0.08)
            game.key(F1, False)
    deadline = time.monotonic() + 30
    count = len(game.ticks)
    while len(game.ticks) < count + 12:
        if time.monotonic() > deadline:
            raise TimeoutError("Game never started")
        time.sleep(0.03)
    if game.display.size() != [640, 480] or sample(game)[1]:
        raise ValueError("Initial state invalid")


def measure(game, num, kale):
    time.sleep(0.18 + (num % 5) * 0.007)
    if not game.ticks or time.monotonic_ns() - game.ticks[-1][0] > 500_000_000:
        raise ValueError("Simulation stalled before F1")
    before = game.ticks[-1][1]
    start, present, precision = press(game, True)
    stopped = game.ticks[-1][1]
    initial_view = game.last_view
    # Sample a held label for twice the animation period or two full seconds in Kale.
    hold = 2 if kale else 0.09
    acted = False
    labels = 0
    samples = [(start, False), (present, True)]
    while (time.monotonic_ns() - present) / 1e9 < hold:
        stamp, active = sample(game)
        if not active or game.ticks[-1][1] != stopped:
            raise ValueError(f"Pause did not persist at tick {stopped}")
        samples.append((stamp, active))
        labels += 1
        if kale and not acted and stamp - present > 160_000_000:
            game.key(0xFF53 if num % 2 else 0xFF51, True)
            time.sleep(0.12)
            game.key(0xFF53 if num % 2 else 0xFF51, False)
            acted = True
        time.sleep(0.004)
    end = time.monotonic_ns()
    if game.ticks[-1][1] != stopped or not sample(game)[1]:
        raise ValueError("Extra transition")
    if kale and initial_view == game.last_view:
        raise ValueError("Camera stuck during pause")
    after_view = game.last_view
    # Replay the sampled label and hold it back at the observer only.
    delayed, _ = first_change(samples, True, round(1e9 / HZ))
    try:
        first_change(((stamp, False) for stamp, _ in samples), True)
    except TimeoutError:
        pass
    else:
        raise AssertionError("Accepted a missing response")
    press(game, False)
    return dict(
        id=num,
        keydown_ns=start,
        visible_ns=present,
        latency_ms=(present - start) / 1e6,
        sample_interval_ns=precision,
        delayed_ns=delayed,
        visible_period=math.ceil((present - start) * HZ / 1e9),
        prior_tick=before,
        paused_tick=stopped,
        observed_ms=(end - present) / 1e6,
        visible_samples=labels,
        view_before=initial_view,
        view_after=after_view,
    )


def summarize(rows):
    ms = sorted(r["latency_ms"] for r in rows)
    return dict(
        median_ms=statistics.median(ms),
        p95_ms=ms[math.ceil(0.95 * len(ms)) - 1],
        max_ms=ms[-1],
    )


def control(rows):
    extra = [(row["delayed_ns"] - row["visible_ns"]) / 1e6 for row in rows]
    if min(extra) < round(1e9 / HZ) / 1e6 or max(extra) > 2 * 1000 / HZ:
        raise AssertionError("Failed to detect one additional period")
    return dict(
        min_ms=min(extra),
        median_ms=statistics.median(extra),
        max_ms=max(extra),
        missing_rejected=len(rows),
    )


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--native", type=Path, required=True)
    p.add_argument("--client", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--kale", action="store_true")
    p.add_argument("--repeat", type=int, default=20)
    args = p.parse_args()
    save = KALE if args.kale else clock.SAVE
    result = dict(
        save=save.name,
        sha256=clock.digest(save),
        resolution=[640, 480],
        hz=HZ,
        clock="monotonic_ns",
        resolution_ns=time.get_clock_info("monotonic").resolution * 1e9,
        passed=False,
    )
    for native, binary in [(True, args.native), (False, args.client)]:
        name = "native" if native else "client"
        block = result[name] = dict(
            sha256=clock.digest(binary),
            version="16.0" if native else "alpha.6+F1",
            samples=[],
        )
        game = Session(
            binary.resolve(),
            native,
            HZ,
            save,
            "-2442,-4960.5" if args.kale else "0,-2006",
        )
        try:
            prepare(game, args.kale)
            for i in range(args.repeat):
                row = measure(game, i + 1, args.kale)
                block["samples"].append(row)
                print(name, i + 1, row["latency_ms"], row["paused_tick"], flush=True)
                args.out.write_text(json.dumps(result, indent=2) + "\n")
        finally:
            game.close()
        block.update(summarize(block["samples"]))
        block["missed"] = args.repeat - len(block["samples"])
        block["duplicate"] = len(block["samples"]) - len(
            {row["id"] for row in block["samples"]}
        )
        block["negative_control_ms"] = control(block["samples"])
    result["delta_p95_ms"] = result["client"]["p95_ms"] - result["native"]["p95_ms"]
    result["first_different_period"] = next(
        (
            dict(id=a["id"], native=a["visible_period"], client=b["visible_period"])
            for a, b in zip(
                result["native"]["samples"], result["client"]["samples"], strict=True
            )
            if a["visible_period"] != b["visible_period"]
        ),
        None,
    )
    result["passed"] = (
        args.repeat >= 20
        and result["delta_p95_ms"] <= 1000 / HZ
        and all(
            not result[key]["missed"] and not result[key]["duplicate"]
            for key in ("native", "client")
        )
    )
    args.out.write_text(json.dumps(result, indent=2) + "\n")
    print(result["delta_p95_ms"])
    raise SystemExit(0 if result["passed"] else 1)


if __name__ == "__main__":
    main()
