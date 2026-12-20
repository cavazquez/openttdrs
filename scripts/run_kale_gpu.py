#!/usr/bin/env python3
"""Run a Kale input comparison on a temporary, GPU-backed X11 display."""

import argparse
import os
from pathlib import Path
import secrets
import subprocess
import sys
import tempfile
import time


def free_display():
    # Never reuse the user's display, even if the compositor cannot start.
    for number in range(224, 500):
        if not any(
            Path(name).exists()
            for name in (f"/tmp/.X11-unix/X{number}", f"/tmp/.X{number}-lock")
        ):
            return f":{number}"
    raise RuntimeError("No display number available")


def wait_ready(process, ready, name):
    for _ in range(250):
        if process.poll() is not None:
            raise RuntimeError(f"{name} terminated during startup")
        if ready():
            return
        time.sleep(0.02)
    raise TimeoutError(name)


def run(args, runtime):
    display = free_display()
    auth = runtime / "Xauthority"
    auth.touch(mode=0o600)
    env = dict(
        os.environ,
        XDG_RUNTIME_DIR=str(runtime),
        WAYLAND_DISPLAY="wayland-kale",
        XAUTHORITY=str(auth),
    )
    for key in ("DISPLAY", "WAYLAND_SOCKET", "LIBGL_ALWAYS_SOFTWARE"):
        env.pop(key, None)
    # Keep cookie and configuration in the private directory. XTEST events
    # must only ever target this server.
    subprocess.run(
        ["xauth", "source", "-"],
        input=f"add {display} MIT-MAGIC-COOKIE-1 {secrets.token_hex(16)}\n",
        text=True,
        env=env,
        check=True,
    )
    weston = subprocess.Popen(
        [
            "weston",
            "--no-config",
            "--backend=headless",
            "--renderer=gl",
            "--width=640",
            "--height=480",
            "--refresh-rate=30000",
            "--shell=kiosk-shell.so",
            "--idle-time=0",
            "--socket=" + env["WAYLAND_DISPLAY"],
        ],
        env=env,
    )
    xserver = None
    try:
        wait_ready(weston, (runtime / env["WAYLAND_DISPLAY"]).is_socket, "Weston")
        xserver = subprocess.Popen(
            [
                "Xwayland",
                display,
                "-geometry",
                "640x480",
                "-nolisten",
                "tcp",
                "-auth",
                str(auth),
                "-noreset",
                "-glamor",
                "gl",
            ],
            env=env,
        )
        env.pop("WAYLAND_DISPLAY")
        env["DISPLAY"] = display

        def ready():
            info = subprocess.run(
                ["xdpyinfo"], capture_output=True, text=True, env=env, timeout=3
            )
            if info.returncode:
                return False
            if not all(k in info.stdout for k in ("DRI3", "XTEST", "640x480 pixels")):
                raise RuntimeError("Expected a 640x480 X11 server with DRI3 and XTEST")
            return True

        wait_ready(xserver, ready, "Xwayland")
        script = (
            "compare_kale_drag.py"
            if args.action == "drag"
            else "compare_kale_train_16.py"
        )
        command = [
            sys.executable,
            str(Path(__file__).with_name(script)),
            "--native",
            str(args.native),
            "--client",
            str(args.client),
            "--out",
            str(args.out),
            "--action",
            args.action,
            "--hardware",
        ]
        if args.action == "window":
            command += ["--repeat", "3"]
        return subprocess.call(command, env=env)
    finally:
        for process in (xserver, weston):
            if process is not None:
                process.terminate()
                try:
                    process.wait(timeout=5)
                except subprocess.TimeoutExpired:
                    process.kill()
                    process.wait()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--action", choices=["drag", "window", "follow"], required=True)
    for arg in ("native", "client", "out"):
        parser.add_argument("--" + arg, type=Path, required=True)
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="kale-weston-") as folder:
        return run(args, Path(folder))


if __name__ == "__main__":
    sys.exit(main())
