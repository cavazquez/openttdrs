#!/usr/bin/env python3
"""Compare wire layers against 16.0 + patches/openttd-16.0-tram/ramp.patch."""

import argparse
from hashlib import sha256
import json
import lzma
import os
from pathlib import Path
import subprocess
import tempfile

from PIL import Image
import numpy as np

from parse_sav import decompress
from train_reversal_16 import BASE, SHA

ROOT = Path(__file__).resolve().parents[1]
CASES = ("on", "off", "road")


def fixture(tram):
    raw = BASE.read_bytes()
    if sha256(raw).hexdigest() != SHA:
        raise ValueError("Unknown base map")
    data = bytearray(decompress(raw)[0])
    for x in range(31, 36):
        index = 34 * 64 + x

        def put(key, value, n=1):
            start = data.index(key) + 8 + index * n
            data[start : start + n] = value.to_bytes(n, "big")

        if x in (31, 35):
            for key in (b"MAPO", b"M3LO", b"M3HI", b"MAPE", b"MAP7"):
                put(key, 0)
            put(b"MAPT", 0x90)
            put(b"MAP5", 0x86 if x == 31 else 0x84)
            put(b"MAP2", 0, 2)
            put(b"MAP8", (1 if tram else 63) << 6, 2)
        else:
            put(b"MAPT", data[data.index(b"MAPT") + 8 + index] | 4)
    return b"OTTX" + raw[4:8] + lzma.compress(data)


def capture(folder, save, bin_path, native, blitter, case, level):
    directory = folder / (("native-" if native else "client-") + case)
    directory.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as home:
        env = {k: v for k, v in os.environ.items() if not k.startswith("OPENTTDRS_")}
        for k in (
            "HOME",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_STATE_HOME",
            "XDG_CACHE_HOME",
            "XDG_RUNTIME_DIR",
        ):
            env[k] = home
        env.pop("WAYLAND_DISPLAY", None)
        if native:
            cfg = Path(home) / "openttd.cfg"
            cfg.write_text("[gui]\nautosave_interval = 0\n")
            env.update(
                SDL_RENDER_DRIVER="software",
                SDL_VIDEODRIVER="x11",
                OPENTTDRS_RAMP_ORACLE=str(directory),
            )
            if case == "off":
                env["OPENTTDRS_RAMP_OFF"] = "1"
            cmd = [
                bin_path,
                "-c",
                cfg,
                "-x",
                "-X",
                "-v",
                "sdl",
                "-b",
                blitter,
                "-s",
                "null",
                "-m",
                "null",
                "-g",
                save,
            ]
        else:
            env.update(
                WINIT_UNIX_BACKEND="x11",
                WGPU_BACKEND="vulkan",
                OPENTTDRS_ASSET_ROOT=str(ROOT),
                OPENTTDRS_SAV_LOAD=str(save),
                OPENTTDRS_MAP_SHOT=str(directory / f"ramp-{level}.png"),
                OPENTTDRS_MAP_SHOT_CENTER="31,34",
                OPENTTDRS_MAP_SHOT_DIRECT_CENTER="1",
                OPENTTDRS_MAP_SHOT_SCALE=str(2 ** (level - 2)),
                OPENTTDRS_SHOT_RES="640x480",
                OPENTTDRS_MAP_SHOT_CLEAN="1",
                OPENTTDRS_MAP_SHOT_NATIVE_ZOOM="1",
                OPENTTDRS_MAP_SHOT_SETTLE_FRAMES="12",
                OPENTTDRS_DISABLE_AUDIO="1",
                OPENTTDRS_WORLD_DRAW_OUT=str(directory / f"layers-{level}.json"),
                OPENTTDRS_WORLD_DRAW_REGION="0,0,63,63",
            )
            if case == "off":
                env["OPENTTDRS_MAP_SHOT_HIDE_BRIDGE_WIRE"] = "31,34"
            if blitter == "32bpp-optimized":
                env["OPENTTDRS_MAP_SHOT_OPTIMIZED_BLITTER"] = "1"
            cmd = [bin_path]
        with (directory / f"log-{level}.txt").open("w") as log:
            subprocess.run(
                cmd, cwd=home, env=env, stdout=log, stderr=log, check=True, timeout=100
            )


def compare(folder, level):
    def pixels(which, case):
        path = folder / (which + "-" + case) / f"ramp-{level}.png"
        with Image.open(path) as f:
            if f.size != (640, 480):
                raise ValueError("Wrong viewport")
            return np.asarray(f.convert("RGB"))

    a, b = (pixels("native", case) for case in CASES[:2])
    c, d = (pixels("client", case) for case in CASES[:2])
    required = np.any(a != b, axis=2)
    actual = np.any(c != d, axis=2)
    missing = int((required & ~actual).sum())
    extra = int((~required & actual).sum())
    wrong = int((required & np.any(c != a, axis=2)).sum())
    y, x = np.where(required)
    if len(x) == 0:
        raise ValueError("Native control did not remove any pixels")

    def trace(case):
        path = folder / f"client-{case}" / f"layers-{level}.json"
        draws = []
        with path.open() as f:
            for text in f:
                item = json.loads(text)
                if item["kind"] == "draw" and (item["x"], item["y"]) == (31, 34):
                    if item["fallback"]:
                        raise ValueError("Missing layer")
                    draws.append([item["sprite"]["id"], item["parent_ordinal"]])
        return draws

    layers = {case: trace(case) for case in CASES}
    base = [[3981, None], [2530, None]]
    target = base + [[6003, 1], [6086, 1], [6090, None]]
    if layers != {"on": target, "off": target[:3], "road": base}:
        raise ValueError(f"Unexpected draw order {layers}")
    native_control = pixels("native", "road")
    port_control = pixels("client", "road")
    if np.array_equal(port_control, c) or np.array_equal(native_control, a):
        raise ValueError("Road-only control has no visible effect")
    # There must be no cable pixels in the bare road control where the
    # native image shows sky/terrain clear of both the overlay and wire.
    testable = required & np.all(native_control == b, axis=2)
    leaked = int((testable & np.all(port_control == a, axis=2)).sum())
    row = dict(
        level=level,
        bounds=[int(x.min()), int(y.min()), int(x.max()), int(y.max())],
        expected=len(x),
        actual=int(actual.sum()),
        missing=missing,
        extra=extra,
        wrong=wrong,
        mask_sha256=sha256(required.tobytes()).hexdigest(),
        wire_sha256=sha256(a[required].tobytes()).hexdigest(),
        layers=layers,
        road_leaks=leaked,
        layers_match=missing == 0 and wrong == 0 and extra == 0 and leaked == 0,
    )
    return row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native", type=Path, required=True)
    parser.add_argument("--client", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument(
        "--blitter", choices=["8bpp-simple", "32bpp-optimized"], default="8bpp-simple"
    )
    parser.add_argument("--replay", action="store_true")
    args = parser.parse_args()
    folder = args.out.resolve()
    folder.mkdir(parents=True, exist_ok=True)
    report = dict(
        base=SHA,
        blitter=args.blitter,
        native=sha256(args.native.read_bytes()).hexdigest(),
        client=sha256(args.client.read_bytes()).hexdigest(),
        rows=[],
        passed=False,
    )
    if not args.replay:
        for case in CASES:
            save = folder / ("road.sav" if case == "road" else "tram.sav")
            save.write_bytes(fixture(case != "road"))
            capture(folder, save, args.native.resolve(), True, args.blitter, case, 0)
    for level in range(6):
        if not args.replay:
            for case in CASES:
                save = folder / ("road.sav" if case == "road" else "tram.sav")
                capture(
                    folder,
                    save,
                    args.client.resolve(),
                    False,
                    args.blitter,
                    case,
                    level,
                )
        row = compare(folder, level)
        print(level, row, flush=True)
        report["rows"].append(row)
    report["passed"] = all(r["layers_match"] for r in report["rows"])
    (folder / "result.json").write_text(json.dumps(report, indent=2) + "\n")
    raise SystemExit(0 if report["passed"] else 1)


if __name__ == "__main__":
    main()
