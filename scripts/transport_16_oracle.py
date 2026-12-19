#!/usr/bin/env python3
"""Isolate transport decisions from the pinned 16.0 source on tiny test maps.

Use the original overtake check and road status multiplier for two SW trucks,
the depot height expression, ship reversal and the town station count. The stubs supply
only the fixed settings, flat road layout and vehicle data used in each case.
"""
import argparse
import json
from pathlib import Path
import re
import subprocess
import tempfile

from temperate_payment_oracle import ROOT, REFERENCE_MANIFEST, extract_function, git_output

FIXTURES = ROOT / "crates/openttdrs-core/tests/fixtures/parity"


def overtake(src):
    road = src("roadveh_cmd.cpp")
    mult = re.search(r"const uint drd_to_multiplier\[\] = [^;]+;", src("road_cmd.cpp"))[0]
    side = re.search(r"\bRVS_DRIVE_SIDE\s*=\s*(\d+)", src("roadveh.h"))[1]
    return r"""
#include <iostream>
#include <initializer_list>
using uint = unsigned;
using Tile = int;
using TileIndex = int;
using Trackdir = int;
enum class VehicleType { Road };
enum class TransportType { Road };
enum class Track { Upper, Lower, Left, Right };
enum class VehState { Stopped };
enum class AccelerationModel { Original };
struct { struct { AccelerationModel roadveh_acceleration_model; } vehicle; } _settings_game{};
constexpr int RVSB_DRIVE_SIDE = 1 << """ + side + r""";
constexpr int RVSB_IN_ROAD_STOP = 32, RVSB_TRACKDIR_MASK = 15, RV_OVERTAKE_TIMEOUT = 35;
struct Vehicle {
    VehicleType type = VehicleType::Road;
    const Vehicle *First() const { return this; }
};
struct RoadVehicle : Vehicle {
    int tile, cur_speed, limit;
    int direction=5, roadtype=0, compatible_roadtypes=1, state=8, overtaking=0, overtaking_ctr=0;
    struct { bool Test(VehState) const { return false; } } vehstatus;
    int GetCurrentMaxSpeed() const { return limit; }
    bool HasArticulatedPart() const { return false; }
    int GetAcceleration() const { return 1; }
};
enum class TileType { Station };
bool RoadTypeIsTram(int) { return false; }
bool IsTileType(int, TileType) { return false; }
bool IsDiagonalDirection(int d) { return d == 5; }
bool IsStraightRoadTrackdir(int d) { return d == 8; }
int DirToDiagDir(int) { return 2; }
int DiagDirToDiagTrackdir(int) { return 8; }
int TileOffsByDiagDir(int) { return 1; }
int m5[3];
bool HasTileAnyRoadType(int, int) { return true; }
int GetRoadTramType(int) { return 0; }
bool IsNormalRoadTile(int t) { return t < 3 && m5[t] < 64; }
struct Mask {
    uint bits;
    bool Test(int index) const { return bits & (1 << index); }
    bool Any() const { return bits != 0; }
    bool Any(std::initializer_list<Track>) const { return (bits & 0x3c) != 0; }
};
Mask GetDisallowedRoadDirections(int t) { return {uint(m5[t] >> 4) & 3}; }
using TrackBits = Mask;
struct TrackStatus { Mask trackdirs, signals; };
Mask TrackdirBitsToTrackBits(Mask m) { return {(m.bits | m.bits >> 8) & 63}; }
TrackStatus GetTileTrackStatus(int t, TransportType, int) {
    """ + mult + r"""
    uint bits = m5[t] & 15;
    // Straight X, full junction or missing NE exit. No crossings in the sample.
    uint tracks = bits == 15 ? 0x3f : bits == 10 ? 1 : 0;
    return {{tracks * drd_to_multiplier[GetDisallowedRoadDirections(t).bits]}, {0}};
}
template<class F> bool HasVehicleOnTile(int, F) { return false; }
""" + extract_function(src("road_map.h"), "inline bool IsOneWayRoadTile(") + \
        extract_function(road, "struct OvertakeData {") + ";\n" + \
        extract_function(road, "static bool CheckRoadBlockedForOvertaking(") + \
        extract_function(road, "static void RoadVehCheckOvertake(") + r"""
int main() {
    std::cout << "current\tnext\texit\tovertaking\n";
    for (auto [a,b,c] : {std::tuple{15,10,10}, {15,26,10}, {15,42,10}, {10,15,10},
                          {10,15,26}, {10,10,10}, {10,2,10}, {10,58,10}}) {
        m5[0]=a; m5[1]=b; m5[2]=c;
        RoadVehicle v{{},0,40,100}, u{{},1,30,90};
        RoadVehCheckOvertake(&v, &u);
        std::cout << a << '\t' << b << '\t' << c << '\t' << v.overtaking << '\n';
    }
}
"""


def depot(src):
    const = re.search(r"static constexpr uint8_t MINIMAL_DEPOT_BRIDGE_HEIGHT = \d+;", src("depot_type.h"))[0]
    expr = re.search(r"int height_diff = GetTileMaxZ\(tile\) \+ MINIMAL_DEPOT_BRIDGE_HEIGHT [^;]+;\s+if \(height_diff > 0\)", src("rail_cmd.cpp"))[0]
    return const + r"""
int GetTileMaxZ(int tile) { return tile; }
int GetSouthernBridgeEnd(int tile) { return tile; }
int deck;
int GetBridgeHeight(int) { return deck; }
bool build(int tile) {
    """ + expr + r""" return false;
    return true;
}
int main() {
    std::cout << "ground\tdeck\tallowed\n";
    for (auto [g,d] : {std::pair{1,3}, {1,4}, {2,4}}) {
        deck = d;
        std::cout << g << '\t' << d << '\t' << build(g) << '\n';
    }
}
"""


def ship(src):
    engine = re.search(r"\bIsDoubleEnded\s*=\s*(\d+)", src("engine_type.h"))[1]
    second = re.search(r"\bSecondEndFacingForward\s*=\s*(\d+)", src("ship.h"))[1]
    cmds = src("ship_cmd.cpp")
    visual = next(line for line in cmds.splitlines() if "if (this->flags.Test(VehicleShipFlag::SecondEndFacingForward)) direction" in line)
    return r"""
#include <vector>
enum class ExtraEngineFlag { IsDoubleEnded = """ + engine + r""" };
enum class VehicleShipFlag { SecondEndFacingForward = """ + second + r""" };
struct Flags {
    int bits = 0;
    bool Test(auto f) const { return bits & (1 << int(f)); }
    void Flip(auto f) { bits ^= 1 << int(f); }
};
int ReverseDir(int d) { return (d + 4) & 7; }
struct Ship {
    struct { struct { Flags extra_flags; } info; } engine;
    Flags flags;
    int direction=5, rotation=5, x_pos=24, y_pos=24, rotation_x_pos=0, rotation_y_pos=0, cur_speed=0;
    std::vector<int> path;
    void UpdatePosition() {}
    void UpdateViewport(bool,bool) {}
    auto GetEngine() { return &engine; }
    int visual() const {
        int direction = rotation;
""" + visual + r"""
        return direction;
    }
};
""" + extract_function(cmds, "static void ReverseShip(Ship *v)") + r"""
int main() {
    std::cout << "extra_flags\tdirection\trotation\tflags\tvisible\n";
    for (int bits : {0,32}) {
        Ship s;
        s.engine.info.extra_flags.bits = bits;
        ReverseShip(&s);
        std::cout << bits << '\t' << s.direction << '\t' << s.rotation << '\t'
                  << s.flags.bits << '\t' << s.visual() << '\n';
    }
}
"""


def town(src):
    radius = re.search(r"static constexpr uint CA_BUS = \d+;", src("station_type.h"))[0]
    lookup = next(line for line in src("newgrf_town.cpp").splitlines() if "case 0x43:" in line)
    station = src("station.cpp")
    begin = station.index("if (IsTileType(tile, TileType::House))", station.index("/* Search catchment tiles"))
    insert = station[begin:station.index("if (IsTileType(tile, TileType::Industry))", begin)]
    return r"""
#include <algorithm>
#include <set>
using uint = unsigned;
""" + radius + r"""
struct Station;
struct Town {
    std::set<const Station *> stations_near;
    static Town *GetByTile(int) { static Town town; return &town; }
};
enum class TileType { House };
bool IsTileType(int t, TileType) { return t == 12*32+12 || t == 13*32+12; }
struct Station {
    void update(int x) {
        for (int i=x-CA_BUS; i<=x+int(CA_BUS); ++i) for (int j=9; j<=15; ++j) {
            int tile = j*32+i;
""" + insert + r"""
        }
    }
};
template<class T> uint ClampTo(size_t x) { return std::min<size_t>(x,UINT16_MAX); }
struct Resolver {
    Town *t;
    uint get(int var) {
        switch(var) {
""" + lookup + r"""
        default: return 0;
        }
    }
};
int main() {
    Station a,b,c;
    a.update(9); b.update(15); c.update(16);
    std::cout << "nearby\n" << Resolver{Town::GetByTile(0)}.get(0x43) << '\n';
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

    for emit in (overtake, depot, ship, town):
        fixture = FIXTURES / f"{emit.__name__}_16_0.tsv"
        body = "#include <cstdint>\n#include <iostream>\n#include <tuple>\n" + emit(source)
        with tempfile.TemporaryDirectory() as tmp:
            binary = Path(tmp) / "probe"
            subprocess.run(["c++", "-std=c++20", "-x", "c++", "-", "-o", binary],
                           input=body, text=True, check=True)
            result = subprocess.check_output([binary], text=True)
        if args.write:
            fixture.write_text(result)
        if fixture.read_text() != result:
            raise SystemExit(f"Mismatch in {fixture.name}")
        print(result, end="")


if __name__ == "__main__":
    main()
