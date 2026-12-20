#!/usr/bin/env python3
"""Compare local gameplay clocks on an isolated 640x480 Xvfb server (#633).

Launch with xvfb-run. Use a fresh display with no other windows. The native
binary needs patches/openttd-16.0-clock/clock.patch and OpenGFX. We measure
actual X server updates, not monitor scanout or just render loop iterations.
"""

import argparse
import ctypes as c
import hashlib
import json
import os
from pathlib import Path
import platform
import selectors
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
SAVE = ROOT / "crates/openttdrs-core/tests/fixtures/mvp_openttd_rich.sav"
SECOND = 1_000_000_000


class Display:
    """XDamage raw rectangles on a private root window. No polling of pixels."""

    def __init__(self):
        x = self.x = c.CDLL("libX11.so.6")
        damage = c.CDLL("libXdamage.so.1")
        x.XOpenDisplay.restype = c.c_void_p
        self.display = d = c.c_void_p(x.XOpenDisplay(None))
        if not d:
            raise RuntimeError("No X display")
        self.fd = x.XConnectionNumber(d)
        self.event = (c.c_long * 24)()
        event_base, error = c.c_int(), c.c_int()
        if not damage.XDamageQueryExtension(d, c.byref(event_base), c.byref(error)):
            raise RuntimeError("XDamage is required")
        self.event_base = event_base.value
        root = c.c_ulong(x.XDefaultRootWindow(d))
        self.root = root
        self.window = None
        damage.XDamageCreate(d, root, 0)
        x.XSync(d, False)
        self.drain()

    def size(self):
        x, d = self.x, self.display
        parent = c.c_ulong()
        if not self.window:
            children = c.POINTER(c.c_ulong)()
            n = c.c_uint()
            x.XQueryTree(
                d,
                self.root,
                c.byref(parent),
                c.byref(parent),
                c.byref(children),
                c.byref(n),
            )
            try:
                for i in range(n.value):
                    child = c.c_ulong(children[i])
                    values = [c.c_int() for _ in range(6)]
                    if (
                        x.XGetGeometry(
                            d, child, c.byref(parent), *[c.byref(v) for v in values]
                        )
                        and values[2].value >= 640
                        and values[3].value >= 480
                    ):
                        self.window = child
            finally:
                x.XFree(children)
            if not self.window:
                raise RuntimeError("Game window missing")
        values = [c.c_int() for _ in range(6)]
        if not x.XGetGeometry(
            d, self.window, c.byref(parent), *[c.byref(v) for v in values]
        ):
            raise RuntimeError("XGetGeometry failed")
        return [v.value for v in values[2:4]]

    def prepare(self):
        if self.size() != [640, 480]:
            self.x.XResizeWindow(self.display, self.window, 640, 480)
        self.x.XSetInputFocus(self.display, self.window, 2, 0)
        self.x.XSync(self.display, False)
        if self.size() != [640, 480]:
            raise RuntimeError("Window resize failed")

    def drain(self):
        changes = []
        while self.x.XPending(self.display):
            self.x.XNextEvent(self.display, self.event)
            if self.event[0] == self.event_base:
                changes.append(time.monotonic_ns())
        return changes

    def close(self):
        self.x.XCloseDisplay(self.display)


def launch(
    binary,
    native,
    hz,
    folder,
    save=SAVE,
    center="0,-2006",
    quick_save=False,
    trace_ui=False,
    language=None,
    blitter=None,
    hardware=False,
):
    env = {k: v for k, v in os.environ.items() if not k.startswith("OPENTTDRS_")}
    env.pop("WAYLAND_DISPLAY", None)
    for name in (
        "HOME",
        "XDG_RUNTIME_DIR",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
        "XDG_STATE_HOME",
    ):
        env[name] = str(folder)
    if native:
        cfg = folder / "openttd.cfg"
        languages = {"en": "english", "es": "spanish"}
        cfg.write_text(
            f"[gui]\nrefresh_rate = {hz}\nautosave_interval = 0\n"
            f"[misc]\nvideo_hw_accel = {str(hardware).lower()}\nvideo_vsync = false\n"
            + (f"language = {languages[language]}.lng\n" if language else "")
        )
        env.update(
            SDL_VIDEODRIVER="x11",
            SDL_RENDER_DRIVER="opengl" if hardware else "software",
        )
        command = [
            binary,
            "-c",
            cfg,
            "-x",
            "-X",
            "-v",
            "sdl-opengl" if hardware else "sdl",
            "-s",
            "null",
            "-m",
            "null",
            "-r",
            "640x480",
            "-g",
            save,
        ]
        if blitter:
            command[1:1] = ["-b", blitter]
    else:
        # Normal zoom, native scroll (-1280,7064) in 1/4 pixels on 640x480.
        env.update(
            OPENTTDRS_CLOCK_HZ=str(hz),
            OPENTTDRS_CLOCK_CENTER=center,
            OPENTTDRS_SAV_LOAD=str(save),
            OPENTTDRS_ASSET_ROOT=str(ROOT),
            OPENTTDRS_SHOT_RES="640x480",
            OPENTTDRS_DISABLE_AUDIO="1",
            OPENTTDRS_PERF_OUT=str(folder / "perf.csv"),
            OPENTTDRS_PERF_WARMUP="100000",
            WINIT_UNIX_BACKEND="x11",
            WGPU_BACKEND="vulkan",
        )
        command = [binary]
    if language:
        env["OPENTTDRS_LANGUAGE"] = language
    if trace_ui:
        env["OPENTTDRS_CLOCK_UI"] = "1"
    if quick_save:
        # Both paths belong to an initially empty temporary working directory.
        env["OPENTTDRS_CLOCK_SAVE" if native else "OPENTTDRS_JSON_SAVE"] = str(
            folder / "snapshot.sav"
        )
    return subprocess.Popen(
        command,
        cwd=folder,
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.PIPE,
        bufsize=0,
    )


def capture(process, display, seconds, trace):
    ticks, frames, changes, sizes = [], [], [], []
    errors, view, buf = [], None, b""
    start = None
    deadline = time.monotonic_ns() + 45 * SECOND
    with selectors.DefaultSelector() as poll:
        poll.register(process.stderr, selectors.EVENT_READ)
        poll.register(display.fd, selectors.EVENT_READ)
        while time.monotonic_ns() < deadline:
            for key, _ in poll.select(0.05):
                if key.fd == display.fd:
                    changes.extend(display.drain())
                    continue
                chunk = os.read(key.fd, 65536)
                if not chunk:
                    raise RuntimeError("Game stopped\n" + "\n".join(errors[-15:]))
                lines = (buf + chunk).split(b"\n")
                buf = lines.pop()
                for raw in lines:
                    line = raw.decode(errors="replace")
                    if line.startswith("VIEW,"):
                        view = line.split(",")[1:]
                    elif line.startswith("CLOCK,"):
                        _, kind, stamp, value = line.split(",")
                        stamp, value = int(stamp), int(value)
                        if kind == "tick":
                            ticks.append((stamp, value))
                            if start is None:
                                # Use engine timestamps for ticks and paint. Align the
                                # X observer to the first tick with a separate epoch.
                                display.prepare()
                                start = stamp + 5 * SECOND
                                xstart = time.monotonic_ns() + 5 * SECOND
                                deadline = xstart + (seconds + 1) * SECOND
                        else:
                            frames.append((stamp, value, view))
                            if start and stamp >= start:
                                sizes.append(display.size())
                    else:
                        errors.append(line)
    if start is None:
        raise RuntimeError("Missing gameplay clock\n" + "\n".join(errors[-15:]))
    payload = dict(
        start=start,
        xstart=xstart,
        ticks=ticks,
        frames=frames,
        changes=changes,
        sizes=sizes,
    )
    trace.write_text(json.dumps(payload))
    return analyze(seconds, **payload)


def analyze(seconds, start, xstart, ticks, frames, changes, sizes):
    if not sizes or any(size != [640, 480] for size in sizes):
        raise ValueError("Incorrect game window geometry")
    end = start + seconds * SECOND
    if ticks[-1][0] < end or frames[-1][0] < end:
        raise RuntimeError("Incomplete trace")
    samples = [(ns, tick) for ns, tick in ticks if start <= ns < end]
    draws = [(ns, rate, v) for ns, rate, v in frames if start <= ns < end]
    presents = [ns for ns in changes if xstart <= ns < xstart + seconds * SECOND]
    if not samples or not draws or not presents:
        raise RuntimeError("Missing samples")
    gaps = [(a, b) for (_, a), (_, b) in zip(samples, samples[1:]) if b != a + 1]
    views = sorted({tuple(v or []) for _, _, v in draws})
    return dict(
        first_tick=samples[0][1],
        last_tick=samples[-1][1],
        ticks=len(samples),
        jumps=gaps,
        draws=len(draws),
        window=sizes[0],
        xdamage=len(presents),
        rates=sorted({rate for _, rate, _ in draws}),
        views=views[:3],
        view_count=len(views),
    )


def run(binary, native, hz, seconds, path):
    with tempfile.TemporaryDirectory() as folder:
        observer = Display()
        proc = launch(binary, native, hz, Path(folder))
        try:
            return capture(proc, observer, seconds, path)
        finally:
            proc.kill()
            proc.wait(timeout=10)
            observer.close()


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--native", type=Path, required=True)
    parser.add_argument(
        "--client", type=Path, default=ROOT / "target/ci/openttdrs-client"
    )
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--seconds", type=int, default=60)
    parser.add_argument("--repeat", type=int, default=3)
    parser.add_argument(
        "--replay", type=Path, help="recompute using the raw traces in this folder"
    )
    parser.add_argument(
        "--require-draw-target",
        action="store_true",
        help="also fail if render iterations deviate by more than 1 percent",
    )
    args = parser.parse_args()
    args.out.mkdir(parents=True, exist_ok=False)
    binaries = {"native": args.native.resolve(), "client": args.client.resolve()}
    report = dict(
        native="OpenTTD 16.0",
        client="openttdrs 0.1.0-alpha.6 + #633",
        resolution=[640, 480],
        display="Xvfb",
        warmup_s=5,
        input=[],
        system=platform.system(),
        arch=platform.machine(),
        save=SAVE.name,
        sha256={name: digest(path) for name, path in dict(binaries, save=SAVE).items()},
        duration_s=args.seconds,
        repeats=args.repeat,
        pairs=[],
        passed=False,
    )
    receipt = args.out / "clock.json"
    valid = args.seconds == 60 and args.repeat >= 3
    draw_target = True
    if args.replay:
        original = json.loads((args.replay / "clock.json").read_text())
        if any(
            original[key] != value
            for key, value in report.items()
            if key not in ("pairs", "passed")
        ):
            raise ValueError("Original run metadata, save or binary hashes differ")
    for trial in range(1, args.repeat + 1):
        for hz in (30, 60):
            row = dict(trial=trial, hz=hz)
            for name in binaries if trial % 2 else reversed(binaries):
                path = args.out / f"{trial}-{hz}-{name}.json"
                if args.replay:
                    raw = args.replay / path.name
                    path.write_bytes(raw.read_bytes())
                    data = analyze(args.seconds, **json.loads(path.read_text()))
                else:
                    data = run(binaries[name], name == "native", hz, args.seconds, path)
                row[name] = data
                data["raw_sha256"] = digest(path)
                print(trial, hz, name, data, flush=True)
                expected = (
                    ("-1280", "7064", "2", "640", "480")
                    if name == "native"
                    else ("0", "-2006", "1")
                )
                valid &= (
                    not data["jumps"]
                    and data["views"] == [expected]
                    and data["rates"] == [hz]
                )
                draw_target &= abs(data["draws"] / args.seconds - hz) <= hz * 0.01
            diff = abs(row["client"]["ticks"] / row["native"]["ticks"] - 1)
            row["delta_pct"] = round(diff * 100, 4)
            valid &= diff <= 0.01
            report["pairs"].append(row)
            receipt.write_text(json.dumps(report, indent=2) + "\n")
    report["clock_passed"] = valid
    report["draw_target_met"] = draw_target
    report["passed"] = valid and draw_target
    receipt.write_text(json.dumps(report, indent=2) + "\n")
    raise SystemExit(
        0 if valid and (draw_target or not args.require_draw_target) else 1
    )


if __name__ == "__main__":
    main()
