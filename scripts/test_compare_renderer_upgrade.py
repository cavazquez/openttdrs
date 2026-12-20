"""Fail-closed regression checks for all-zoom renderer comparisons."""

from pathlib import Path
import tempfile
import unittest

from compare_renderer_upgrade import (
    SCALES,
    apply_budget,
    check_objects,
    compare,
    metrics,
)
from window_visual_regression import PngImage, write_png


class RendererGateTests(unittest.TestCase):
    @staticmethod
    def frame(*values):
        return PngImage(
            len(values),
            1,
            bytes(
                channel for value in values for channel in (value, value, value, 255)
            ),
        )

    def test_improvements_cannot_hide_lost_correct_pixels(self):
        result = metrics(self.frame(0, 20), self.frame(20, 0), self.frame(0, 0))
        self.assertEqual(result["native_before"], result["native_after"])
        self.assertEqual(result["lost_correct_pixels"], 1)
        self.assertFalse(result["passed"])

    def test_identical_or_strictly_improved_frames_pass(self):
        self.assertTrue(
            metrics(self.frame(0, 20), self.frame(0, 20), self.frame(0, 0))["passed"]
        )
        self.assertTrue(
            metrics(self.frame(0, 20), self.frame(0, 0), self.frame(0, 0))["passed"]
        )

    def test_dimension_mismatch_is_rejected(self):
        with self.assertRaises(ValueError):
            metrics(self.frame(0), self.frame(0, 0), self.frame(0))

    def test_already_wrong_pixels_that_get_worse_are_counted(self):
        result = metrics(
            self.frame(10, 10, 10), self.frame(20, 5, 10), self.frame(0, 0, 0)
        )
        self.assertEqual(result["lost_correct_pixels"], 0)
        self.assertEqual(result["worsened_pixels"], 1)
        self.assertEqual(result["improved_pixels"], 1)

    def test_exclusive_budget_does_not_replace_the_strict_result(self):
        for count, accepted in ((999, True), (1000, False)):
            report = {"passed": False, "zooms": [{"worsened_pixels": count}]}
            apply_budget(report, "worsened_pixels", 1000)
            self.assertFalse(report["passed"])
            self.assertEqual(report["budget_passed"], accepted)

    def test_budget_can_count_improvements_when_explicitly_requested(self):
        report = {
            "passed": True,
            "zooms": [{"changed_pixels": 2800, "worsened_pixels": 0}],
        }
        self.assertFalse(apply_budget(report, "changed_pixels", 1000)["budget_passed"])
        self.assertTrue(apply_budget(report, "worsened_pixels", 1000)["budget_passed"])


class ObjectPositionTests(unittest.TestCase):
    points = {(2, 1), (3, 1), (4, 1), (2, 2), (2, 3), (3, 3)}
    spec = {"id": "wagon", "box": [0, 0, 8, 6], "colors": [[20, 40, 60], [40, 80, 120]]}

    @staticmethod
    def frame(points, color=(20, 40, 60)):
        return PngImage(
            8,
            6,
            bytes(
                channel
                for y in range(6)
                for x in range(8)
                for channel in ((*color, 255) if (x, y) in points else (0, 0, 0, 255))
            ),
        )

    def test_shift_on_either_axis_missing_duplicate_and_rotation_fail(self):
        native = self.frame(self.points)
        for dx, dy in [(1, 0), (0, -1)]:
            moved = self.frame({(x + dx, y + dy) for x, y in self.points})
            (check,) = check_objects(native, moved, [self.spec])
            self.assertFalse(check["passed"])
            self.assertEqual(check["translation"], [dx, dy])
        for points in [
            set(),
            self.points | {(6, 4)},
            {(6 - x, y) for x, y in self.points},
        ]:
            (check,) = check_objects(native, self.frame(points), [self.spec])
            self.assertFalse(check["passed"])
        self.assertTrue(
            check_objects(native, self.frame(self.points, (40, 80, 120)), [self.spec])[
                0
            ]["passed"]
        )

    def test_water_forbids_even_a_single_pixel(self):
        water = self.frame(set())
        spec = {**self.spec, "empty": True}
        self.assertTrue(check_objects(water, water, [spec])[0]["passed"])
        self.assertFalse(
            check_objects(water, self.frame({(1, 1)}), [spec])[0]["passed"]
        )

    def test_bad_oracle_or_hidden_region_never_succeeds(self):
        img = self.frame(self.points)
        for specs in [
            [],
            [self.spec] * 2,
            [{**self.spec, "colors": []}],
            [{**self.spec, "box": [5, 2, 2, 2]}],
            [{**self.spec, "box": [0, 0, 9, 6]}],
            [{**self.spec, "empty": True}],
        ]:
            with self.assertRaises(ValueError):
                check_objects(img, img, specs)
        with self.assertRaises(ValueError):
            compare(None, None, None, {"1": [self.spec]})

    def test_preexisting_shift_at_one_zoom_overrides_a_zero_pixel_delta(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            for scale in SCALES:
                for name in ["native", "port"]:
                    path = root / name / scale
                    path.mkdir(parents=True)
                    dx = int(name == "port" and scale == "8")
                    write_png(
                        path / "world.png",
                        self.frame({(x + dx, y) for x, y in self.points}),
                    )
            port = root / "port"
            result = compare(
                port, port, root / "native", {s: [self.spec] for s in SCALES}
            )
            apply_budget(result, "worsened_pixels", 1000)
            self.assertEqual(sum(row["worsened_pixels"] for row in result["zooms"]), 0)
            self.assertFalse(result["passed"])
            self.assertFalse(result["budget_passed"])
            self.assertEqual(
                [row["scale"] for row in result["zooms"] if not row["objects_passed"]],
                ["8"],
            )


if __name__ == "__main__":
    unittest.main()
