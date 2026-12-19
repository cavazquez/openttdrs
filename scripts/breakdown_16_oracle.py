#!/usr/bin/env python3
"""Compile CheckVehicleBreakdown and the RNG from the pinned 16.0 checkout.

One vehicle per case. Stubs provide the station order, active engine maximum,
difficulty, speed and UI hooks. No routing or movement is run here.
"""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from temperate_payment_oracle import ROOT, REFERENCE_MANIFEST, extract_function, git_output

FIXTURE = ROOT / "crates/openttdrs-core/tests/fixtures/parity/breakdown_16_0.tsv"
PRE = r"""
#include <algorithm>
#include <bit>
#include <cstdint>
#include <iostream>
#include <limits>
template <class T> T ClampTo(int value) { return std::clamp(value, 0, int(std::numeric_limits<T>::max())); }
uint32_t GB(uint32_t value, int shift, int width) { return (value >> shift) & ((1u << width) - 1); }
#include <cassert>
enum class GameMode { Menu, Normal };
GameMode _game_mode = GameMode::Normal;
enum class VehicleBreakdowns { None, Reduced, Normal };
enum class WindowClass { VehicleDetails };
enum class VehState { Stopped };
enum class VehicleType { Ship, Road };
constexpr int OT_LOADING = 1;
struct {
    struct { VehicleBreakdowns vehicle_breakdowns; } difficulty;
    struct { bool no_servicing_if_no_breakdowns = false; } order;
} _settings_game;
struct Vehicle {
    struct { bool active; bool IsType(int) { return active; } } current_order;
    struct { bool Test(VehState) { return false; } } vehstatus;
    VehicleType type = VehicleType::Road;
    int cur_speed, index = 0, engine_type = 0;
    uint16_t reliability, reliability_spd_dec = 80;
    uint8_t breakdown_ctr = 0, breakdown_chance = 0, breakdown_delay = 0;
};
struct Engine {
    int reliability = 39321; // 60 percent
    static Engine *Get(int) { static Engine engine; return &engine; }
};
void SetWindowDirty(WindowClass, int) {}
int Clamp(int n, int lo, int hi) { return std::clamp(n, lo, hi); }
struct Randomizer { uint32_t state[2] = {7,7}; uint32_t Next(); } rng;
uint32_t Random() { return rng.Next(); }
"""

MAIN = r"""
int main()
{
    std::cout << "phase\tlevel\tinitial\tmaximum\tdecay\tfinal\trng0\trng1\n";
    for (auto phase : {"load", "unload", "running"}) {
        bool loading = phase[0] != 'r';
        for (int level : {1, 2}) {
            for (int rel : {26214, 52428}) {
                rng = Randomizer{};
                Vehicle v{};
                v.current_order.active = loading;
                v.cur_speed = loading ? 0 : 24;
                v.reliability = rel;
                _settings_game.difficulty.vehicle_breakdowns = static_cast<VehicleBreakdowns>(level);
                CheckVehicleBreakdown(&v);
                std::cout << phase << '\t' << level << '\t' << rel << '\t'
                          << Engine::Get(0)->reliability << '\t' << v.reliability_spd_dec
                          << '\t' << v.reliability << '\t' << rng.state[0]
                          << '\t' << rng.state[1] << '\n';
            }
        }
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

    vehicles = source("vehicle.cpp")
    table_start = vehicles.index("static const uint8_t _breakdown_chance[64]")
    body = PRE + extract_function(source("core/random_func.cpp"), "uint32_t Randomizer::Next()")
    body += extract_function(source("core/random_func.hpp"), "inline bool Chance16I(")
    body += vehicles[table_start:vehicles.index("};", table_start) + 2] + "\n"
    body += extract_function(vehicles, "void CheckVehicleBreakdown(Vehicle *v)")
    with tempfile.TemporaryDirectory() as tmp:
        binary = Path(tmp) / "breakdown"
        subprocess.run(["c++", "-std=c++20", "-x", "c++", "-", "-o", binary],
                       input=body + MAIN, text=True, check=True)
        result = subprocess.check_output([binary], text=True)
    if args.write:
        FIXTURE.write_text(result)
    if FIXTURE.read_text() != result:
        raise SystemExit("CheckVehicleBreakdown differs from fixture")
    print(result, end="")


if __name__ == "__main__":
    main()
