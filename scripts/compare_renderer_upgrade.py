#!/usr/bin/env python3
"""Gate a renderer upgrade at all six zooms against a baseline and native oracle.

Each input directory contains SCALE/world.png. Compare the complete RGBA frames
without alignment or crops. The default gate is strict. An explicitly selected
exclusive pixel budget is reported separately, preserving the strict result.
With --objects, each zoom also checks fixed foreground masks against the
native frame. A misplaced or missing object fails independently of the budget.
"""

import argparse
import csv
import hashlib
import json
from pathlib import Path

from window_visual_regression import PngImage, read_png

SCALES = ("0.25", "0.5", "1", "2", "4", "8")


def metrics(before, after, native):
    if (before.width, before.height) != (after.width, after.height) or (
        before.width,
        before.height,
    ) != (native.width, native.height):
        raise ValueError("all frames must have identical dimensions")
    counts = dict(
        changed_pixels=0,
        worsened_pixels=0,
        improved_pixels=0,
        equally_wrong_changed_pixels=0,
        native_before=0,
        native_after=0,
        lost_correct_pixels=0,
        gained_correct_pixels=0,
    )
    blocks = set()
    for index in range(before.width * before.height):
        offset = index * 4
        old = before.rgba[offset : offset + 4]
        new = after.rgba[offset : offset + 4]
        ref = native.rgba[offset : offset + 4]
        if old != new:
            counts["changed_pixels"] += 1
            blocks.add(((index % before.width) // 4, (index // before.width) // 4))
            old_error = sum(abs(a - b) for a, b in zip(old, ref))
            new_error = sum(abs(a - b) for a, b in zip(new, ref))
            counts["worsened_pixels"] += new_error > old_error
            counts["improved_pixels"] += new_error < old_error
            counts["equally_wrong_changed_pixels"] += new_error == old_error
        counts["native_before"] += old != ref
        counts["native_after"] += new != ref
        counts["lost_correct_pixels"] += old == ref and new != ref
        counts["gained_correct_pixels"] += old != ref and new == ref
    counts["changed_blocks_4x4"] = len(blocks)
    counts["total_pixels"] = before.width * before.height
    counts["passed"] = (
        counts["lost_correct_pixels"] == 0
        and counts["native_after"] <= counts["native_before"]
    )
    return counts


def check_object(native: PngImage, candidate: PngImage, spec):
    """Compare a foreground mask in absolute screen coordinates, never recenter it."""
    if (candidate.width, candidate.height) != (native.width, native.height):
        raise ValueError("all frames must have identical dimensions")
    if not isinstance(spec, dict) or set(spec) - {"id", "box", "colors", "empty"}:
        raise ValueError("invalid object specification")
    name = spec.get("id")
    box = spec.get("box")
    colors = spec.get("colors")
    empty = spec.get("empty", False)
    if not isinstance(name, str) or not name.strip() or not isinstance(empty, bool):
        raise ValueError("expected an object id and optional boolean empty")
    if (
        not isinstance(box, list)
        or len(box) != 4
        or any(type(n) is not int for n in box)
    ):
        raise ValueError(f"{name} requires an [x, y, width, height] box")
    x, y, w, h = box
    if min(x, y) < 0 or min(w, h) < 1 or x + w > native.width or y + h > native.height:
        raise ValueError(f"{name} outside the captured viewport")
    if (
        not isinstance(colors, list)
        or not colors
        or any(
            not isinstance(c, list)
            or len(c) != 3
            or any(type(n) is not int or not 0 <= n <= 255 for n in c)
            for c in colors
        )
    ):
        raise ValueError(f"{name} requires RGB foreground colors")
    palette = {bytes(c) for c in colors}

    def mask(frame):
        points = set()
        for j in range(y, y + h):
            for i in range(x, x + w):
                offset = (j * frame.width + i) * 4
                if (
                    frame.rgba[offset + 3]
                    and frame.rgba[offset : offset + 3] in palette
                ):
                    points.add((i, j))
        return points

    expected, found = mask(native), mask(candidate)
    if (not expected) != empty:
        raise ValueError(
            f"{name} invalid foreground in the oracle, check camera and palette"
        )
    missing, extra = expected - found, found - expected
    shift = None
    if expected and len(expected) == len(found):
        left, top = min(expected)
        dx, dy = min(found)
        dx, dy = dx - left, dy - top
        if all((i + dx, j + dy) in found for i, j in expected):
            shift = [dx, dy]
    return dict(
        id=name,
        box=box,
        expected=len(expected),
        found=len(found),
        missing=len(missing),
        extra=len(extra),
        translation=shift,
        first_missing=min(missing, default=None),
        first_extra=min(extra, default=None),
        passed=expected == found,
    )


def check_objects(native, candidate, specs):
    if not isinstance(specs, list) or not specs:
        raise ValueError("each zoom needs a nonempty list of objects")
    checks = [check_object(native, candidate, spec) for spec in specs]
    if len({check["id"] for check in checks}) != len(checks):
        raise ValueError("duplicate object id at this zoom")
    return checks


def apply_budget(report, metric, exclusive_limit):
    if metric not in ("changed_pixels", "worsened_pixels") or exclusive_limit <= 0:
        raise ValueError(
            "budget requires a positive exclusive limit and a known metric"
        )
    report["acceptance"] = {"metric": metric, "exclusive_limit": exclusive_limit}
    for row in report["zooms"]:
        row["budget_passed"] = row[metric] < exclusive_limit and row.get(
            "objects_passed", True
        )
    report["budget_passed"] = all(row["budget_passed"] for row in report["zooms"])
    return report


def compare(baseline, candidate, oracle, objects=None):
    if objects is not None and (
        not isinstance(objects, dict) or set(objects) != set(SCALES)
    ):
        raise ValueError("object profile must cover exactly all six scales")
    results = []
    for scale in SCALES:
        paths = [root / scale / "world.png" for root in (baseline, candidate, oracle)]
        before, after, native = (read_png(path) for path in paths)
        row = {"scale": scale, **metrics(before, after, native)}
        if objects is not None:
            row["objects"] = check_objects(native, after, objects[scale])
            row["objects_passed"] = all(check["passed"] for check in row["objects"])
            row["passed"] &= row["objects_passed"]
        for label, path in zip(("baseline", "candidate", "oracle"), paths):
            row[f"{label}_sha256"] = hashlib.sha256(path.read_bytes()).hexdigest()
        results.append(row)
    result = {
        "schema": 1,
        "alignment": [0, 0],
        "passed": all(row["passed"] for row in results),
        "zooms": results,
    }
    if objects is not None:
        result["objects_passed"] = all(row["objects_passed"] for row in results)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--baseline", required=True, type=Path)
    parser.add_argument("--candidate", required=True, type=Path)
    parser.add_argument("--oracle", required=True, type=Path)
    parser.add_argument("--report", required=True, type=Path)
    parser.add_argument("--csv", type=Path)
    parser.add_argument(
        "--objects", type=Path, help="JSON foreground masks for all six scales"
    )
    budget = parser.add_mutually_exclusive_group()
    budget.add_argument("--max-changed-pixels-exclusive", type=int)
    budget.add_argument("--max-worsened-pixels-exclusive", type=int)
    args = parser.parse_args()
    objects = None
    if args.objects is not None:
        objects = json.loads(args.objects.read_text())
        if not isinstance(objects, dict):
            parser.error("expected an object profile keyed by scale")
    report = compare(args.baseline, args.candidate, args.oracle, objects)
    if args.max_changed_pixels_exclusive is not None:
        apply_budget(report, "changed_pixels", args.max_changed_pixels_exclusive)
    elif args.max_worsened_pixels_exclusive is not None:
        apply_budget(report, "worsened_pixels", args.max_worsened_pixels_exclusive)
    args.report.write_text(json.dumps(report, indent=2) + "\n")
    if args.csv:
        with args.csv.open("w", newline="") as stream:
            writer = csv.DictWriter(
                stream, fieldnames=list(report["zooms"][0]), lineterminator="\n"
            )
            writer.writeheader()
            for row in report["zooms"]:
                if "objects" in row:
                    row = {**row, "objects": json.dumps(row["objects"])}
                writer.writerow(row)
    print(
        json.dumps(
            {
                "strict_passed": report["passed"],
                "objects_passed": report.get("objects_passed"),
                "failed_objects": [
                    [row["scale"], obj["id"]]
                    for row in report["zooms"]
                    for obj in row.get("objects", [])
                    if not obj["passed"]
                ],
                "budget_passed": report.get("budget_passed"),
                "zooms": [
                    {
                        key: row[key]
                        for key in (
                            "scale",
                            "changed_pixels",
                            "worsened_pixels",
                            "improved_pixels",
                            "lost_correct_pixels",
                            "gained_correct_pixels",
                            "passed",
                        )
                    }
                    for row in report["zooms"]
                ],
            }
        )
    )
    return 0 if report.get("budget_passed", report["passed"]) else 1


if __name__ == "__main__":
    raise SystemExit(main())
