#!/usr/bin/env python3
"""Isolated GenerateTrees probe for pinned 16.0 and 15.3 clones (#611).

Use --install on a disposable checkout, build OpenTTD there, then --binary
to compare traced and untraced runs. The full 15.3 snapshot exporter is
independent from the small probe and uses the same placement hook.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

from temperate_payment_oracle import ROOT, extract_function, git_output
from tree_phase_parity import read_tree_trace

INTEGRATOR = ROOT / "patches/openttd-15.3-snapshot-export"
sys.path.insert(0, str(INTEGRATOR))
from tree_placements import integrate_tree_placements

SNAPSHOT = r"""
static void TreePhaseDump(const char *key) {
    const char *path = std::getenv(key);
    if (path == nullptr) return;
    std::ofstream out(path, std::ios::binary);
    out << Map::SizeX() << " " << Map::SizeY() << " " << _random.state[0]
        << " " << _random.state[1] << " " << int(_settings_game.game_creation.landscape)
        << " " << _settings_game.game_creation.generation_seed << "\n";
    for (uint i=0; i<Map::Size(); ++i) {
        Tile t(i);
        auto byte = [&](uint n) { out.put(static_cast<char>(n & 255)); };
        byte(t.type()); byte(t.height()); byte(t.m1()); byte(t.m2()); byte(t.m2() >> 8);
        byte(t.m3()); byte(t.m4()); byte(t.m5()); byte(t.m6()); byte(t.m7());
        byte(t.m8()); byte(t.m8() >> 8);
    }
    out.close();
    if (!out) std::abort();
}
"""


def install(dest):
    pins = {json.loads((ROOT / "docs/parity" / name).read_text())["commit"]
            for name in ("openttd-reference.json", "openttd-reference-15.3.json")}
    if git_output(dest, "rev-parse", "HEAD") not in pins:
        raise SystemExit("Use a pinned 15.3 or 16.0 checkout")
    genworld = dest / "src/genworld.cpp"
    header = dest / "src/snapshot_export.h"
    if header.exists() or git_output(dest, "status", "--porcelain", "--",
                                     "src/genworld.cpp", "src/tree_cmd.cpp"):
        raise SystemExit("Use a fresh clone without other tree probes")
    cpp = (INTEGRATOR / "src/snapshot_export.cpp").read_text()
    code = cpp[cpp.index("struct TreeGenerationTraceState"):cpp.index("} // namespace", cpp.index("struct TreeGenerationTraceState"))]
    code += extract_function(cpp, "void OpenttdrsTraceTreePlacement(") + SNAPSHOT
    original = genworld.read_text()
    anchor = "\t\t\t\tGenerateTrees();"
    if original.count(anchor) != 1:
        raise SystemExit("Unexpected GenerateTrees call")
    instrumented = original.replace(anchor, "\n".join("\t" * 4 + line for line in (
        'TreePhaseDump("OPENTTDRS_TREES_BEFORE");', "StartTreeGenerationTrace();",
        "GenerateTrees();", "StopTreeGenerationTrace();",
        'TreePhaseDump("OPENTTDRS_TREES_AFTER");')))
    key = '#include "safeguards.h"'
    if instrumented.count(key) != 1:
        raise SystemExit("Missing safeguards")
    instrumented = instrumented.replace(key, '#include <fstream>\n#include "snapshot_export.h"\n' + code + "\n" + key)
    integrate_tree_placements(dest)
    shutil.copyfile(INTEGRATOR / "src/snapshot_export.h", header)
    genworld.write_text(instrumented)


def run(binary, folder, traced):
    folder.mkdir(mode=0o700)
    cfg = folder / "openttd.cfg"
    cfg.write_text("[game_creation]\nmap_x = 6\nmap_y = 6\nlandscape = 2\n"
                   "[misc]\nno_multithreading = true\n")
    env = {key: value for key, value in os.environ.items() if not key.startswith("OPENTTDRS_")}
    env.update(HOME=str(folder), XDG_CONFIG_HOME=str(folder), XDG_DATA_HOME=str(folder),
               XDG_CACHE_HOME=str(folder), OPENTTDRS_TREES_BEFORE=str(folder / "before"),
               OPENTTDRS_TREES_AFTER=str(folder / "after"))
    if traced:
        env["OPENTTDRS_TREE_TRACE_OUT"] = str(folder / "trees.jsonl")
    command = [binary, "-c", cfg, "-x", "-X", "-v", "null:ticks=1",
               "-s", "null", "-m", "null", "-G", "42", "-g"]
    subprocess.run(command, env=env, cwd=folder, check=True, timeout=60)
    return [(folder / name).read_bytes() for name in ("before", "after")]


def measure(binary, out):
    baseline = run(binary, out / "baseline", False)
    traced = run(binary, out / "traced", True)
    meta, rows = read_tree_trace(out / "traced/trees.jsonl")
    rainforest = sum(row["origin"] == "rainforest" for row in rows)
    if not rainforest:
        raise SystemExit("No rainforest placement observed")
    result = dict(seed=42, size=64, climate=2, placements=len(rows), rainforest=rainforest,
                  trace_sha256=hashlib.sha256((out / "traced/trees.jsonl").read_bytes()).hexdigest())
    for name, original, probe in zip(("before", "after"), baseline, traced):
        header, tiles = original.split(b"\n", 1)
        check, observed = probe.split(b"\n", 1)
        w, h, r0, r1, climate, seed = map(int, header.split())
        if (w, h, climate, seed) != (64, 64, 2, 42) or len(tiles) != w*h*12:
            raise SystemExit(f"Invalid phase {header!r}")
        if name == "before" and meta["random_state"] != [r0, r1]:
            raise SystemExit("Trace starts outside the tree phase")
        changed = [i for i in range(w*h) if tiles[i*12:i*12+12] != observed[i*12:i*12+12]]
        blocks = {(i % w // 4, i // w // 4) for i in changed}
        result[name] = dict(rng=[r0, r1], sha256=hashlib.sha256(tiles).hexdigest(),
                            changed_tiles=len(changed), changed_blocks=len(blocks))
        if changed or header != check or tiles != observed:
            raise SystemExit(f"Tree trace changed {name}: {result[name]}")
    if baseline[0] == baseline[1]:
        raise SystemExit("No change during GenerateTrees")
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group(required=True)
    action.add_argument("--install", type=Path)
    action.add_argument("--binary", type=Path)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    if args.install:
        install(args.install)
    else:
        with tempfile.TemporaryDirectory() as tmp:
            result = measure(args.binary.resolve(), Path(tmp))
        text = json.dumps(result, indent=2) + "\n"
        if args.out:
            args.out.write_text(text)
        print(text, end="")


if __name__ == "__main__":
    main()
