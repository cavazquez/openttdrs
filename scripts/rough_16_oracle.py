#!/usr/bin/env python3
"""Generate the 64x64 rough phase with the original GenerateRough and PRNG.

Flat clear interior, one-tile void border. Stop immediately before rocks.
"""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from temperate_payment_oracle import ROOT, REFERENCE_MANIFEST, extract_function, git_output

FIXTURE = ROOT / "crates/openttdrs-core/tests/fixtures/parity/rough_16_0.tsv"
PRE = r"""
#include <bit>
#include <cstdint>
#include <iostream>
using uint = unsigned;
using TileIndex = int;
enum class DiagDirection { NE, SE, SW, NW, End };
enum class TileType { Clear };
enum class ClearGround { Desert, Rough };
enum class GenWorldProgress { RoughAndRocks };
constexpr uint32_t seed = 42;
struct Randomizer { uint32_t state[2]{seed, seed}; uint32_t Next(); } rng;
uint Random() { return rng.Next(); }
struct Map {
    static uint ScaleBySize(uint n) { return (n + 15) / 16; }
};
uint GB(uint n, int start, int count) { return n >> start & ((1u << count) - 1); }
int RandomTileSeed(uint r) { return r & 4095; }
bool IsTileType(int tile, TileType) {
    return tile % 64 > 0 && tile % 64 < 63 && tile / 64 > 0 && tile / 64 < 63;
}
bool rough[4096]{};
bool IsClearGround(int, ClearGround) { return false; }
void SetClearGroundDensity(int tile, ClearGround, int) { rough[tile] = true; }
void MarkTileDirtyByTile(int) {}
int TileOffsByDiagDir(uint dir) { constexpr int offset[] = {-1,64,1,-64}; return offset[dir]; }
void SetGeneratingWorldProgress(GenWorldProgress, uint) {}
void IncreaseGeneratingWorldProgress(GenWorldProgress) {}
"""
MAIN = r"""
int main() {
    GenerateClearTile();
    std::cout << "seed\trng0\trng1\n" << seed << '\t' << rng.state[0] << '\t' << rng.state[1] << "\nx\ty\n";
    for (int tile=0; tile<4096; tile++) {
        if (rough[tile]) std::cout << (tile % 64) << '\t' << (tile / 64) << '\n';
    }
}
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=ROOT / "reference/openttd-upstream")
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    pin = json.loads(REFERENCE_MANIFEST.read_text())["commit"]

    def source(name):
        return git_output(args.source, "show", f"{pin}:src/{name}")

    clear = source("clear_cmd.cpp")
    body = PRE + extract_function(source("core/random_func.cpp"), "uint32_t Randomizer::Next()")
    body += extract_function(source("core/random_func.hpp"), "static constexpr uint32_t ScaleToLimit(")
    body += "uint RandomRange(DiagDirection end) { return ScaleToLimit(Random(), uint(end)); }\n"
    body += extract_function(clear, "static bool TileMayHaveRough(")
    body += extract_function(clear, "static void GenerateRough(")
    phase = extract_function(clear, "void GenerateClearTile()")
    body += phase[:phase.index("/* Add rocky tiles. */")] + "}\n" + MAIN
    with tempfile.TemporaryDirectory() as tmp:
        binary = Path(tmp) / "rough"
        subprocess.run(["c++", "-std=c++20", "-x", "c++", "-", "-o", binary],
                       input=body, text=True, check=True)
        result = subprocess.check_output([binary], text=True)
    if args.write:
        FIXTURE.write_text(result)
    if FIXTURE.read_text() != result:
        raise SystemExit("Rough generation differs from fixture")
    print(result.splitlines()[1], len(result.splitlines()) - 3, "rough tiles")


if __name__ == "__main__":
    main()
