#!/usr/bin/env python3
"""Recompute acceptance from the input events and presented frames in Kale."""

import json
import lzma
import math
from pathlib import Path
import statistics
import unittest

TRACES = Path(__file__).resolve().parents[1] / "docs/parity/traces"
SAVE = "584d98c3d1dc389e938ce92aa357cc4a1c179bf9849133f9b85d2e956f3e0a69"
PERIOD = 1000 / 30


def percentile(values, p):
    return sorted(values)[math.ceil(p * len(values)) - 1]


class KaleTests(unittest.TestCase):
    def trace(self, action):
        with lzma.open(TRACES / f"kale-{action}-16.json.xz") as raw:
            data = json.load(raw)
        self.assertEqual(data["action"], action)
        self.assertEqual(data["hz"], 30)
        self.assertEqual(data["resolution"], [640, 480])
        self.assertEqual(data.get("sha256", data)["save"], SAVE)
        self.assertTrue(data["passed"])
        return data

    def check_latency(self, data, name, samples):
        p95 = {}
        for engine, values in samples.items():
            summary = data[engine][name]
            self.assertEqual((summary["missed"], summary["duplicate"]), (0, 0))
            self.assertGreater(min(values), 0)
            p95[engine] = percentile(values, 0.95)
            self.assertAlmostEqual(p95[engine], summary["p95_ms"])
            self.assertAlmostEqual(max(values), summary["max_ms"])
            self.assertAlmostEqual(statistics.median(values), summary["median_ms"])
        self.assertLessEqual(p95["client"] - p95["native"], PERIOD)

    def test_follow_then_return_manual_control(self):
        data = self.trace("follow")
        follow = {}
        manual = {}
        for engine in ("native", "client"):
            rows = data[engine]["rows"]
            self.assertEqual(len(rows), 20)
            follow[engine], manual[engine] = [], []
            for i, row in enumerate(rows, 1):
                f, r = row["follow"], row["release"]
                self.assertEqual((f["id"], r["id"]), (i, i))
                self.assertAlmostEqual(
                    (f["input_ns"] - f["first_ns"]) / 1e6, 150, delta=2
                )
                self.assertEqual([v for _, v in r["changes"]], ["2902", "-1"])
                self.assertGreaterEqual(r["changes"][0][0], f["input_ns"])
                self.assertGreaterEqual(r["changes"][1][0], r["down_ns"])
                self.assertGreaterEqual(f["series"][-1][0] - f["update_ns"], 9.95e9)
                self.assertGreaterEqual(r["series"][-1][0] - r["lift_ns"], 5e9)
                self.assertGreaterEqual(len({tuple(v[:2]) for _, v in f["series"]}), 10)
                self.assertGreater(len({tuple(v[:2]) for _, v in r["series"]}), 1)
                for _, (x, y, cx, cy, _) in f["series"]:
                    self.assertLessEqual(max(abs(x - cx), abs(y - cy)), 1)
                self.assertEqual(
                    {tuple(v[2:4]) for _, v in r["series"]}, {tuple(r["final"][:2])}
                )
                self.assertAlmostEqual(r["initial"][0] - r["final"][0], 99, delta=6)
                follow[engine].append((f["update_ns"] - f["input_ns"]) / 1e6)
                manual[engine].append((r["visible_ns"] - r["input_ns"]) / 1e6)
        self.check_latency(data, "follow", follow)
        self.check_latency(data, "release", manual)

    def test_title_motion_and_release(self):
        data = self.trace("window")
        samples = {}
        for engine in ("native", "client"):
            rows = data[engine]["rows"]
            self.assertEqual(len(rows), 3)
            samples[engine] = []
            for row in rows:
                w = row["window"]
                self.assertAlmostEqual(w["end"] - w["base"], 300, delta=1)
                self.assertGreater(w["ticks"], 0)
                self.assertEqual(w["map"], w["final_map"])
                self.assertEqual([x for _, x in w["inputs"]], list(range(5, 301, 5)))
                self.assertEqual(len(w["series"]), len(w["gaps"]))
                self.assertAlmostEqual(w["series"][-1][1], 300, delta=1)
                for (stamp, x), gap in zip(w["series"], w["gaps"], strict=True):
                    inputs = [(t, v) for t, v in w["inputs"] if t <= stamp]
                    self.assertEqual(inputs[-1][1] - x, gap)
                    event = next(t for t, value in inputs if abs(value - x) <= 1)
                    samples[engine].append((stamp - event) / 1e6)
        self.check_latency(data, "window", samples)

    def test_station_pan_with_and_without_motion(self):
        data = self.trace("drag")
        self.assertEqual(data["seconds"], 30)
        self.assertEqual(data["repeat"], 3)
        for mode in ("running", "paused"):
            tails, gaps = {}, {}
            for engine in ("native", "client"):
                rows = [r for r in data[engine] if r["mode"] == mode]
                self.assertEqual(len(rows), 3)
                p99 = []
                gaps[engine] = 0
                for row in rows:
                    self.assertEqual(row["initial"], [-2442.0, -4960.5, 1.0])
                    self.assertEqual(row["initial"], row["final"])
                    self.assertEqual(mode == "paused", row["ticks"] == 0)
                    self.assertEqual(len(row["inputs"]), 1800)
                    for i, (_, x, y) in enumerate(row["inputs"], 1):
                        self.assertEqual(
                            (x, y), (410 - abs((2 * i + 90) % 360 - 180), 253)
                        )
                    t = row["frames_ns"]
                    self.assertLessEqual(t[0], 0.3e9)
                    self.assertGreaterEqual(t[-1], 29.7e9)
                    dt = [(b - a) / 1e6 for a, b in zip(t, t[1:])]
                    self.assertGreater(min(dt), 0)
                    p99.append(percentile(dt, 0.99))
                    self.assertAlmostEqual(p99[-1], row["p99_ms"])
                    self.assertAlmostEqual(max(dt), row["max_ms"])
                    gaps[engine] += sum(ms > 100 for ms in dt)
                tails[engine] = statistics.median(p99)
            self.assertLessEqual(tails["client"] - tails["native"], PERIOD)
            self.assertLessEqual(gaps["client"], gaps["native"])


if __name__ == "__main__":
    unittest.main()
