#!/usr/bin/env python3
"""Compare first-arrival papers under Xvfb using the 16.0 clock.patch build."""

import argparse
from hashlib import sha256
import lzma
from pathlib import Path
import struct
import tempfile
import time

import numpy as np
from compare_camera_16 import camera, wheel
from gameplay_x11 import Session
from train_reversal_16 import BASE, SHA, decompress

CENTER = (-150, -1240)
WIDTH, HEIGHT = 430, 132
FRAME = np.ones((HEIGHT, WIDTH), dtype=bool)
FRAME[60:130, 2:-2] = False


def sonwood(path):
    raw = BASE.read_bytes()
    if sha256(raw).hexdigest() != SHA:
        raise ValueError("Unexpected Sonwood fixture")
    data = bytearray(decompress(raw)[0])
    view = data.index(b"VIEW") + 20
    struct.pack_into(
        ">iiB", data, view, 4 * (CENTER[0] - 320), 4 * (-CENTER[1] - 240), 2
    )
    path.write_bytes(b"OTTX" + raw[4:8] + lzma.compress(data))


def wait_for(check, timeout=2):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if check():
            return
        time.sleep(0.02)
    raise TimeoutError(f"Condition failed at line {check.__code__.co_firstlineno}")


def click(game, x, y):
    game.move(x, y)
    time.sleep(0.12)
    game.button(1, True)
    time.sleep(0.08)
    game.button(1, False)
    time.sleep(0.27)


def run(game, lang, out):
    game.ready()
    top = 336 if game.native else 314
    label = ("openttd" if game.native else "port") + "-" + lang
    if game.display.size() != [640, 480] or camera(game.last_view) != (*CENTER, 1):
        raise ValueError((label, game.last_view))

    def read():
        return game.snap((105, top, WIDTH, HEIGHT))[1]

    def visible():
        img = read()
        return np.all(img[0] == 16) and np.all(img[1, 1:365] == 252)

    wait_for(visible, 12)
    first = read()
    start = game.ticks[-1][1]
    print(label, "visible", start, flush=True)
    if out:
        game.dump(out / f"{label}.png")
    if not np.all(first[FRAME, 0] == first[FRAME, 1]) or not np.all(
        first[FRAME, 0] == first[FRAME, 2]
    ):
        raise ValueError("Unexpected colored frame")
    # White steam near the locomotive in this particular save. Comparing
    # the frame alone would miss the loss of a running vehicle's effects.
    steam = int(np.count_nonzero(first[66:105, 170:259, 0] > 210))
    print(label, "bright pixels around locomotive", steam, flush=True)
    if steam < 35:
        raise ValueError("Missing steam from Sonwood's locomotive")
    time.sleep(0.65)
    motion = int(np.count_nonzero((first != read()).any(axis=2) & ~FRAME))
    if motion == 0:
        raise ValueError("Frozen report")
    click(game, 320, top + 80)
    if camera(game.last_view) != (*CENTER, 1):
        raise ValueError("Click leaked through the picture")
    click(game, 320, top + 22)
    wait_for(
        lambda: camera(game.last_view)[0] < CENTER[0] - 20
        and camera(game.last_view)[1] < CENTER[1] - 20
    )
    game.move(320, 240)
    time.sleep(0.12)
    for button, scale in [
        (4, 0.5),
        (4, 0.25),
        (5, 0.5),
        (5, 1),
        (5, 2),
        (5, 4),
        (5, 8),
    ]:
        wheel(game, button)
        wait_for(lambda: camera(game.last_view)[2] == scale)
        time.sleep(0.22)
        frame = read()
        if not np.array_equal(frame[FRAME], first[FRAME]):
            raise ValueError((label, scale, "Frame changed with map zoom"))
        photo = frame[~FRAME]
        if (
            np.ptp(photo) < 40
            or (photo[:, 0] != photo[:, 1]).any()
            or (photo[:, 0] != photo[:, 2]).any()
        ):
            raise ValueError((label, scale, "Missing or colored scene"))
    print(label, "6 zooms", motion, "moving pixels", flush=True)
    if lang == "en":
        click(game, 113, top + 8)
    else:
        game.key(0x20, True)
        time.sleep(0.1)
        game.key(0x20, False)
    wait_for(lambda: not visible())
    time.sleep(0.3)
    if visible():
        raise ValueError("Duplicate paper")
    return first


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native", required=True, type=Path)
    parser.add_argument("--client", required=True, type=Path)
    parser.add_argument("--screens", type=Path)
    args = parser.parse_args()
    if args.screens:
        args.screens.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as tmp:
        save = Path(tmp) / "sonwood.sav"
        sonwood(save)
        for lang in ("en", "es"):
            results = []
            for native, binary in [(True, args.native), (False, args.client)]:
                game = Session(
                    binary.resolve(),
                    native,
                    30,
                    save,
                    ",".join(map(str, CENTER)),
                    language=lang,
                )
                try:
                    results.append(run(game, lang, args.screens))
                finally:
                    game.close()
            diff = (results[0] != results[1]).any(axis=2)
            changed = np.count_nonzero(diff & FRAME)
            print(
                lang,
                "frame differences",
                changed,
                "of",
                np.count_nonzero(FRAME),
                flush=True,
            )
            if changed:
                raise ValueError("Newspaper frame differs from 16.0")


if __name__ == "__main__":
    main()
