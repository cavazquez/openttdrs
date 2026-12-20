#!/usr/bin/env python3
"""Check the sea and the visible iron ore wagons at Kale's coastal tower in all six zooms."""

import argparse
from hashlib import sha256
import json
import lzma
import math
import os
from pathlib import Path
import struct
import subprocess
import tempfile
import time

from compare_renderer_upgrade import SCALES, check_objects, read_png

ROOT = Path(__file__).resolve().parents[1]
KALE = ROOT / "save/Kale_TitleGame.sav"
SAVE_SHA = "584d98c3d1dc389e938ce92aa357cc4a1c179bf9849133f9b85d2e956f3e0a69"
PBS = [[16, 16, 16], [32, 32, 32], [48, 48, 48], [82, 80, 82]]
SIDE = [
    [40, 92, 164],
    [20, 52, 124],
    [28, 68, 140],
    [12, 36, 104],
    [56, 120, 188],
    [72, 152, 216],
]
FENCE = [[52, 60, 72], [68, 76, 92], [88, 96, 112], [132, 140, 152], [156, 160, 172]]
CENTER = (-4832, -3392)


def profile(scale):
    s = float(scale)
    top, bottom = round(240 - 52 / s), round(240 - 37 / s)
    checks = []
    for side, a, b in [("west", -118, -24), ("east", 24, 144)]:
        left, right = max(0, round(320 + a / s)), min(640, round(320 + b / s))
        checks.append(
            dict(
                id="sea-" + side,
                box=[left, top, right - left, bottom - top],
                colors=PBS,
                empty=True,
            )
        )
    # Screen origin from OpenTTD 16.0, train 1690, image 2799 (29 by 12).
    # The right-hand wagon is off-screen at 4x magnification.
    for unit, dx in [(1699, -54), (1704, 106)]:
        x, y = 320 + math.ceil(dx / s), 240 + math.ceil(-27 / s)
        w, h = math.ceil(29 / s), math.ceil(12 / s)
        if x + w <= 640:
            checks.append(dict(id=f"wagon-{unit}", box=[x, y, w, h], colors=SIDE))
    # The close views retain the individual foreground posts. A flat
    # track drawing above sortable objects can erase all 36 pixels.
    if s <= 1:
        checks.append(
            dict(
                id="fence",
                box=[320 - int(36 / s), 240 + int(1 / s), int(16 / s), int(6 / s)],
                colors=FENCE,
            )
        )
    return checks


def capture_native(binary, path, zoom):
    from compare_camera_16 import camera
    from gameplay_x11 import Session
    from parse_sav import decompress

    raw = KALE.read_bytes()
    if sha256(raw).hexdigest() != SAVE_SHA:
        raise ValueError("Unexpected Kale save")
    data = bytearray(decompress(raw)[0])
    offset = data.index(b"VIEW") + 20
    if struct.unpack_from(">iiB", data, offset) != (-11048, 18882, 2):
        raise ValueError("Unexpected initial viewport")
    s = 2 ** (zoom - 2)
    cx, cy = CENTER
    struct.pack_into(
        ">iiB", data, offset, int(4 * (cx - 320 * s)), int(4 * (-cy - 240 * s)), zoom
    )
    with tempfile.TemporaryDirectory() as folder:
        save = Path(folder) / "coast.sav"
        save.write_bytes(b"OTTX" + raw[4:8] + lzma.compress(data))
        game = Session(binary, True, 30, save, blitter="8bpp-simple")
        try:
            game.ready()
            game.move(26, 453)
            time.sleep(0.15)
            game.dump(path)
            if game.ticks or camera(game.last_view) != (cx, cy, s):
                raise ValueError(
                    "Native capture must be paused at the specified camera"
                )
        finally:
            game.close()


def capture_client(binary, path, scale):
    if sha256(KALE.read_bytes()).hexdigest() != SAVE_SHA:
        raise ValueError("Unexpected Kale save")
    with tempfile.TemporaryDirectory() as folder:
        env = {k: v for k, v in os.environ.items() if not k.startswith("OPENTTDRS_")}
        env.pop("WAYLAND_DISPLAY", None)
        for k in (
            "HOME",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_STATE_HOME",
            "XDG_CACHE_HOME",
            "XDG_RUNTIME_DIR",
        ):
            env[k] = folder
        env.update(
            OPENTTDRS_ASSET_ROOT=str(ROOT),
            OPENTTDRS_SAV_LOAD=str(KALE),
            OPENTTDRS_SHOT_RES="640x480",
            OPENTTDRS_DISABLE_AUDIO="1",
            OPENTTDRS_MAP_SHOT_CLEAN="vehicles",
            OPENTTDRS_MAP_SHOT_DIRECT_CENTER="1",
            OPENTTDRS_MAP_SHOT_CENTER="181,30",
            OPENTTDRS_MAP_SHOT_SETTLE_FRAMES="20",
            OPENTTDRS_MAP_SHOT_SCALE=scale,
            OPENTTDRS_MAP_SHOT=str(path),
            WINIT_UNIX_BACKEND="x11",
            WGPU_BACKEND="vulkan",
        )
        subprocess.run([binary], env=env, cwd=folder, check=True, timeout=100)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--native", type=Path, help="OpenTTD 16.0 with the clock patch")
    parser.add_argument("--client", type=Path)
    parser.add_argument(
        "--existing",
        action="store_true",
        help="Check an existing capture pair under --out",
    )
    args = parser.parse_args()
    if not args.existing and not (args.native and args.client):
        parser.error("provide --native and --client or use --existing")
    folder = args.out.resolve()
    folder.mkdir(parents=True, exist_ok=True)
    specs = {s: profile(s) for s in SCALES}
    (folder / "objects.json").write_text(json.dumps(specs, indent=2) + "\n")
    report = dict(save_sha256=SAVE_SHA, center=CENTER, blitter="8bpp-simple", zooms=[])
    for zoom, scale in enumerate(SCALES):
        native, client = [
            folder / name / scale / "world.png" for name in ("native", "client")
        ]
        if not args.existing:
            for path in (native, client):
                path.parent.mkdir(parents=True, exist_ok=True)
                if path.exists():
                    raise FileExistsError(path)
            capture_native(args.native.resolve(), native, zoom)
            capture_client(args.client.resolve(), client, scale)
        a, b = read_png(native), read_png(client)
        if (a.width, a.height) != (640, 480):
            raise ValueError("Wrong resolution")
        checks = check_objects(a, b, specs[scale])
        report["zooms"].append(
            dict(
                scale=scale,
                objects=checks,
                native_sha256=sha256(native.read_bytes()).hexdigest(),
                client_sha256=sha256(client.read_bytes()).hexdigest(),
                passed=all(c["passed"] for c in checks),
            )
        )
        print(scale, [(c["id"], c["missing"], c["extra"]) for c in checks], flush=True)
    report["passed"] = all(row["passed"] for row in report["zooms"])
    (folder / "coast.json").write_text(json.dumps(report, indent=2) + "\n")
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
