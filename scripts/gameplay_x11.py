"""Inputs and root-window samples on a dedicated X11 display only."""

import ctypes as c
from pathlib import Path
import time
import tempfile
import threading
import numpy as np
import compare_game_clock as clock


class XImage(c.Structure):
    _fields_ = [(key, c.c_int) for key in ("width", "height", "offset", "format")] + [
        ("data", c.c_void_p)
    ]


class Session:
    def __init__(
        self,
        binary,
        native,
        hz=30,
        save=None,
        center="0,-2006",
        quick_save=False,
        trace_ui=False,
        language=None,
        blitter=None,
        hardware=False,
    ):
        self.folder = tempfile.TemporaryDirectory()
        self.display = clock.Display()
        x = self.x = self.display.x
        x.XGetImage.restype = c.POINTER(XImage)
        self.xt = c.CDLL("libXtst.so.6")
        self.d = self.display.display
        self.root = c.c_ulong(self.x.XDefaultRootWindow(self.d))
        self.native = native
        self.hardware = hardware
        self.buf = []
        self.ticks = []
        self.views = []
        self.last_view = None
        self.draws = []
        self.events = {}
        self.proc = clock.launch(
            binary,
            native,
            hz,
            Path(self.folder.name),
            save or clock.SAVE,
            center,
            quick_save,
            trace_ui,
            language,
            blitter,
            hardware,
        )
        self.io = threading.Thread(target=self.read, daemon=True)
        self.io.start()

    def read(self):
        for raw in self.proc.stderr:
            now = time.monotonic_ns()
            line = raw.decode(errors="replace").strip()
            if line.startswith("CLOCK,tick,"):
                self.ticks.append((now, int(line.split(",")[-1])))
            elif line.startswith("CLOCK,draw,"):
                self.draws.append((now, self.last_view))
            elif line.startswith("VIEW,"):
                self.last_view = tuple(map(float, line.split(",")[1:]))
                self.views.append((now, self.last_view))
            elif line.startswith(("RAIL,", "UI,", "TRAIN,", "FLEET,")):
                key, *fields = line.split(",")
                self.events.setdefault(key, []).append((now, fields))
            else:
                self.buf.append(line)

    def ready(self):
        start = time.monotonic()
        while len(self.draws) < 40:
            if self.proc.poll() is not None or time.monotonic() - start > 40:
                raise RuntimeError(self.buf[-15:])
            time.sleep(0.04)
        self.display.prepare()
        self.move(374, 272)
        time.sleep(0.7)
        self.display.drain()

    def close(self):
        self.proc.kill()
        self.proc.wait()
        self.io.join(timeout=2)
        self.display.close()
        self.folder.cleanup()

    def move(self, x, y):
        now = time.monotonic_ns()
        self.xt.XTestFakeMotionEvent(self.d, 0, x, y, 0)
        self.x.XFlush(self.d)
        return now

    def button(self, b, down):
        now = time.monotonic_ns()
        self.xt.XTestFakeButtonEvent(self.d, b, down, 0)
        self.x.XFlush(self.d)
        return now

    def key(self, sym, down):
        code = self.x.XKeysymToKeycode(self.d, sym)
        if not code:
            raise ValueError(sym)
        now = time.monotonic_ns()
        self.xt.XTestFakeKeyEvent(self.d, code, down, 0)
        self.x.XFlush(self.d)
        return now

    def snap(self, r=(0, 0, 640, 480)):
        x, y, w, h = r
        ptr = self.x.XGetImage(self.d, self.root, x, y, w, h, c.c_ulong(-1), 2)
        stamp = time.monotonic_ns()
        if not ptr:
            raise ValueError("XGetImage failed")
        data = c.string_at(ptr.contents.data, 4 * w * h)
        self.x.XDestroyImage(ptr)
        return stamp, np.frombuffer(data, dtype=np.uint8).reshape(h, w, 4)[:, :, :3]

    def dump(self, path):
        from PIL import Image

        stamp, data = self.snap()
        Image.fromarray(data[:, :, ::-1]).save(path)
        print(path, len(self.ticks), len(self.draws), self.last_view, flush=True)
