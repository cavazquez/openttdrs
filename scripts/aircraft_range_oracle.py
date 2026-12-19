#!/usr/bin/env python3
"""Check range and order copying against the pinned 16.0 C++ functions.

The stubs model two ordinary destination orders with known tile coordinates.
The property bytes are little endian as in GRFFile::ReadWord. No GRF callbacks.
"""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile

from temperate_payment_oracle import ROOT, REFERENCE_MANIFEST, extract_function, git_output

FIXTURE = ROOT / "crates/openttdrs-core/tests/fixtures/parity/aircraft_range_16_0.tsv"
PRE = r"""
#include <algorithm>
#include <array>
#include <cassert>
#include <cstdint>
#include <iostream>
using uint = unsigned;
using VehicleOrderID = unsigned;
enum class VehicleType { Aircraft };
enum { OT_GOTO_STATION, OT_GOTO_WAYPOINT, OT_GOTO_DEPOT, OT_CONDITIONAL };
enum { PROP_AIRCRAFT_RANGE = 0x1f, PROP_AIRCRAFT_MAIL_CAPACITY = 0x11 };
struct TileIndex { int x, y; bool operator==(const TileIndex &) const = default; };
constexpr TileIndex INVALID_TILE{-1,-1};
int TileX(TileIndex t) { return t.x; }
int TileY(TileIndex t) { return t.y; }
struct AircraftVehicleInfo { uint16_t max_range; uint8_t mail_capacity; };
struct { struct { bool aircraft_range; } vehicle; } _settings_game;
uint16_t GetEngineProperty(int, int, uint16_t fallback) { return fallback; }
#define NOT_REACHED() std::abort()
struct Engine {
    int index = 0;
    VehicleType type = VehicleType::Aircraft;
    AircraftVehicleInfo info{};
    template<class T> const T& VehInfo() const { return info; }
    uint16_t GetRange() const;
};
uint DistanceManhattan(TileIndex, TileIndex) { std::abort(); }
struct Vehicle;
struct Order {
    TileIndex tile;
    int GetType() const { return OT_GOTO_STATION; }
    bool IsType(int type) const { return type == GetType(); }
    int GetConditionSkipToOrder() const { return 0; }
    TileIndex GetLocation(const Vehicle *, bool) const { return tile; }
};
struct OrderList {
    std::array<Order,2> list;
    auto GetOrders() const { return list; }
    unsigned GetNext(unsigned i) const { return (i + 1) % list.size(); }
    unsigned GetNumOrders() const { return list.size(); }
};
struct Vehicle {
    OrderList *orders;
    VehicleType type = VehicleType::Aircraft;
    unsigned GetNumOrders() const { return orders->GetNumOrders(); }
};
struct Aircraft : Vehicle { struct { uint32_t cached_max_range, cached_max_range_sqr; } acache; };
uint GetOrderDistance(VehicleOrderID, VehicleOrderID, const Vehicle *, int = 0);
struct Buffer {
    const uint8_t *cur;
    uint8_t ReadByte() { return *cur++; }
    uint16_t ReadWord() { uint16_t lo = ReadByte(); return lo | (ReadByte() << 8); }
};
"""
MAIN = r"""
int main() {
    uint8_t stream[] = {0x1f, 0, 0, 1, 2, 0x11, 7, 9};
    Buffer buf{stream};
    Engine engines[2];
    for (int i=0; i<2; ++i) {
        auto prop = buf.ReadByte();
        for (auto &engine : engines) {
            auto *avi = &engine.info;
            switch (prop) {
                PROPERTIES
                default: std::abort();
            }
        }
    }
    _settings_game.vehicle.aircraft_range = true;
    std::cout << "range\tmail\n";
    for (auto &e : engines) std::cout << e.GetRange() << '\t' << int(e.info.mail_capacity) << '\n';
    std::cout << "dx\tdy\tenabled\tlimit\taccepted\n";
    Engine e;
    e.info.max_range = 10;
    for (auto delta : {TileIndex{10,0}, TileIndex{11,0}, TileIndex{6,8}, TileIndex{7,8}}) {
        OrderList route;
        route.list[0].tile = {2,2};
        route.list[1].tile = {2+delta.x,2+delta.y};
        Vehicle src{&route};
        for (bool enabled : {false,true}) {
            _settings_game.vehicle.aircraft_range = enabled;
            uint limit = e.GetRange();
            Aircraft copy{};
            copy.acache = {limit, limit * limit};
            std::cout << delta.x << '\t' << delta.y << '\t' << enabled << '\t' << limit
                      << '\t' << CheckAircraftOrderDistance(&copy, &src) << '\n';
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

    props = source("newgrf/newgrf_act0_aircraft.cpp")
    pieces = []
    for name in ("RANGE", "MAIL_CAPACITY"):
        start = props.index(f"case PROP_AIRCRAFT_{name}:")
        pieces.append(props[start:props.index("break;", start) + 6])
    orders = source("order_cmd.cpp")
    body = PRE + extract_function(source("engine.cpp"), "uint16_t Engine::GetRange() const")
    body += extract_function(source("map.cpp"), "uint DistanceSquare(TileIndex t0, TileIndex t1)")
    body += extract_function(orders, "uint GetOrderDistance(VehicleOrderID prev,")
    body += extract_function(orders, "static bool CheckAircraftOrderDistance(")
    body += MAIN.replace("PROPERTIES", "\n".join(pieces))
    with tempfile.TemporaryDirectory() as tmp:
        binary = Path(tmp) / "range"
        subprocess.run(["c++", "-std=c++20", "-x", "c++", "-", "-o", binary],
                       input=body, text=True, check=True)
        result = subprocess.check_output([binary], text=True)
    if args.write:
        FIXTURE.write_text(result)
    if FIXTURE.read_text() != result:
        raise SystemExit("Aircraft range differs from fixture")
    print(result, end="")


if __name__ == "__main__":
    main()
