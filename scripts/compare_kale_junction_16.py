#!/usr/bin/env python3
"""Replay Kale train 138 on a dedicated 640x480 X11 display with clock probes."""

import argparse
import json
from pathlib import Path
import tempfile
import time

import numpy as np

from compare_camera_16 import camera
from compare_kale_coast import SIDE
from compare_kale_train_16 import HZ, Session, open_train, position, train_save

# Keep the initial camera fixed. The train crosses the middle of this rectangle.
# Neither the train window nor the news popup intersects it.
BOX = (88, 336, 60, 43)
VIEW = (-1440, -928, 1)
BALLAST = [(76, 40, 16), (96, 52, 24)]
RAILS = [(65, 64, 65), (82, 80, 82), (98, 101, 98), (115, 117, 115), (148, 149, 148)]


def mask(image, colors):
    return np.logical_or.reduce([np.all(image == color, axis=-1) for color in colors])


def capture(binary, native, save, folder):
    game = Session(binary.resolve(), native, HZ, save, "-1440,-928", trace_ui=True)
    frames = []
    try:
        open_train(game)
        game.move(545, 265)
        time.sleep(0.15)
        game.dump(folder / "window.png")
        first = game.ticks[-1][1]
        deadline = time.monotonic() + 40
        draw = -1
        while game.ticks[-1][1] - first < 600:
            if time.monotonic() > deadline or game.proc.poll() is not None:
                raise RuntimeError("Incomplete junction replay")
            if draw == len(game.draws):
                time.sleep(0.002)
                continue
            if camera(game.last_view) != VIEW:
                raise ValueError(("Camera moved", game.last_view))
            draw = len(game.draws)
            _, bgr = game.snap(BOX)
            frames.append(bgr[:, :, ::-1])
        if position(game.events["TRAIN"][-1][1])[0] > -1900:
            raise ValueError("Train did not pass the switches")
        game.dump(folder / "clear.png")
        return np.array(frames)
    finally:
        game.close()


def measure(frames, clear):
    # Only OpenTTD's empty junction determines where to expect metal.
    # The train and its reservation can darken these pixels, never uncover ballast.
    rails = mask(clear, RAILS)
    gravel = (mask(frames, BALLAST) & rails).sum(axis=(1, 2))
    changed = np.any(frames != clear, axis=-1)
    # Two branches outside the moving consist. Neither may become reserved.
    branches = changed[:, 0:6, :12].sum(axis=(1, 2)) + changed[:, 3:30, 38:].sum(
        axis=(1, 2)
    )
    blue = mask(frames[:, 8:25, 18:33], SIDE).sum(axis=(1, 2))
    return dict(
        samples=len(frames),
        rail_pixels=int(rails.sum()),
        ballast_frames=int(np.count_nonzero(gravel)),
        max_exposed_ballast=int(gravel.max()),
        wrong_branch_frames=int(np.count_nonzero(branches)),
        max_wrong_branch=int(branches.max()),
        wagon_frames=int(np.count_nonzero(blue)),
        after_passage=int(changed[-10:].sum(axis=(1, 2)).max()),
    )


def window_check(path):
    from PIL import Image

    with Image.open(path) as image:
        pixels = np.asarray(image.convert("RGB"))
    # Frame below the preview, alongside the train-specific action row.
    border = pixels[90, 0]
    edges = pixels[216:320, [0, 249]]
    # In the default profile the ten 28x28 buttons form two rows, 7 + 3.
    # Detect a lost train action even if the background still covers the map.
    button = pixels[261, 7]
    rows = [(261, 7), (291, 3)]
    complete = all(
        np.all(pixels[y : y + 28, x] == button)
        and np.all(pixels[y : y + 28, x + 27] == button)
        for y, count in rows
        for x in range(7, 7 + 30 * count, 30)
    )
    return dict(
        actions_visible=bool(complete and not np.array_equal(button, pixels[265, 2])),
        frame_intact=bool(
            np.all(edges == border)
            and np.any(np.all(pixels[320:336, :250] == border, axis=(1, 2)))
        ),
        # Cunfingway is entirely inside the map. Neither the previous blue
        # nor the black clear colour may show through the ground here.
        exposed_background=int(
            mask(pixels[116:198, 10:228], [(56, 97, 133), (0, 0, 0)]).sum()
        ),
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("native", "client", "out"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as tmp:
        save = Path(tmp) / "kale.sav"
        train_save(save)
        report = dict(box=BOX, passed=False)
        for name in ("native", "client"):
            folder = args.out / name
            folder.mkdir(parents=True, exist_ok=True)
            frames = capture(getattr(args, name), name == "native", save, folder)
            if name == "native":
                clear = frames[-1]
            report[name] = measure(frames, clear)
    report["window"] = window_check(args.out / "client/window.png")
    report["passed"] = all(
        row["samples"] >= 100
        and row["rail_pixels"] > 500
        and row["wagon_frames"] > 0
        and row["ballast_frames"]
        == row["wrong_branch_frames"]
        == row["after_passage"]
        == 0
        for row in (report["native"], report["client"])
    ) and report["window"] == dict(
        actions_visible=True, frame_intact=True, exposed_background=0
    )
    print(report)
    (args.out / "result.json").write_text(json.dumps(report, indent=2) + "\n")
    raise SystemExit(0 if report["passed"] else 1)


if __name__ == "__main__":
    main()
