#!/usr/bin/env python3
"""Genera o verifica los corpus V1-PAY/V1-COAL-TRANSFER nativos.

El harness extrae el cuerpo literal de ``GetTransportedGoodsIncome`` desde el
checkout OpenTTD fijado, lo compila con stubs mínimos de ``CargoSpec`` y emite
los 198 pagos Temperate, los dos vectores originales de carbón y 512 pagos
por distancia y edad. Los TSV de 15.3 son inmutables. El modo --write sólo
registra su verificación con el pin actual. La prueba se limita a la fórmula
de ingresos y usa el cuerpo original de C++.

Uso:
  python3 scripts/temperate_payment_oracle.py reference/openttd-upstream --check
  python3 scripts/temperate_payment_oracle.py reference/openttd-upstream --write
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile


ROOT = Path(__file__).resolve().parents[1]
FIXTURE = ROOT / "crates/openttdrs-core/tests/fixtures/parity/temperate_payment_15_3.tsv"
PROVENANCE = ROOT / "crates/openttdrs-core/tests/fixtures/parity/temperate_payment_15_3.provenance.json"
TRANSFER_FIXTURE = ROOT / "crates/openttdrs-core/tests/fixtures/parity/coal_transfer_15_3.tsv"
TRANSFER_PROVENANCE = (
    ROOT / "crates/openttdrs-core/tests/fixtures/parity/coal_transfer_15_3.provenance.json"
)
TRANSFER_INCOME_FIXTURE = ROOT / "crates/openttdrs-core/tests/fixtures/parity/coal_transfer_income_15_3.tsv"
TRANSFER_INCOME_PROVENANCE = TRANSFER_INCOME_FIXTURE.with_suffix(".provenance.json")
REFERENCE_MANIFEST = ROOT / "docs/parity/openttd-reference.json"
ECONOMY_CPP = Path("src/economy.cpp")
MATH_HPP = Path("src/core/math_func.hpp")
ECONOMY_SETTINGS = Path("src/table/settings/economy_settings.ini")
VERIFICATION = FIXTURE.with_name("payment_16_0.provenance.json")
AGING_FIXTURE = FIXTURE.with_name("coal_aging_16_0.tsv")
AGING_CASES = tuple((str(rate), "COAL", 4, 40, 31) for rate in (0, 50, 100, 250))
CARGO_CONST_H = Path("src/table/cargo_const.h")
INFLATION_PAYMENT = 1 << 16
COUNTS = (0, 1, 100)
DISTANCES = (1, 32)
TRANSIT_DAYS = (0, 30, 100)
TRANSFER_TRACE_CASES = (
    ("transfer", "COAL", 4, 20, 7),
    ("final", "COAL", 4, 40, 24),
)
# Income inputs only: this harness does not execute a native vehicle journey.
TRANSFER_INCOME_CASES = tuple(
    (phase, "COAL", 4, distance, periods)
    for phase, distance in (("transfer", 20), ("final", 40))
    for periods in range(256)
)


def default_source() -> Path:
    """Return the pinned checkout, optionally selected for a local isolated run."""
    configured = os.environ.get("OPENTTDRS_PAYMENT_ORACLE_SOURCE")
    if not configured:
        return ROOT / "reference/openttd-upstream"
    source = Path(configured)
    return source if source.is_absolute() else ROOT / source

# Orden y labels que usa el catálogo Temperate original; el índice es el
# CargoType sintético del harness, no una tabla Rust.
TEMPERATE_CARGOS = (
    ("PASS", "CT_PASSENGERS"),
    ("COAL", "CT_COAL"),
    ("MAIL", "CT_MAIL"),
    ("OIL_", "CT_OIL"),
    ("LVST", "CT_LIVESTOCK"),
    ("GOOD", "CT_GOODS"),
    ("GRAI", "CT_GRAIN"),
    ("WOOD", "CT_WOOD"),
    ("IORE", "CT_IRON_ORE"),
    ("STEL", "CT_STEEL"),
    ("VALU", "CT_VALUABLES"),
)

ENTRY_RE = re.compile(
    r"^\s*MK\(\s*(?:0x[0-9A-Fa-f]+|\d+),\s*"
    r"(?P<label>CT_[A-Z_]+),\s*\d+,\s*\d+,\s*0x[0-9A-Fa-f]+,\s*"
    r"(?P<payment>\d+),\s*(?P<fast>\d+),\s*(?P<slow>\d+),",
    re.MULTILINE,
)


PREAMBLE = r"""
#include <algorithm>
#include <array>
#include <cstdint>
#include <iostream>
#include <limits>

struct { struct { std::uint8_t cargo_aging_rate = 100; } economy; } _settings_game;

using uint = unsigned int;
using Money = std::int64_t;
using CargoType = std::uint8_t;

enum class CargoCallbackMask { ProfitCalc };

struct CargoCallbackMasks {
    bool Test(CargoCallbackMask) const { return false; }
};

struct CargoSpec {
    Money current_payment;
    int transit_periods[2];
    CargoCallbackMasks callback_mask;

    bool IsValid() const { return true; }
    static const CargoSpec *Get(CargoType type);
};

std::array<CargoSpec, 11> g_cargo_specs;

const CargoSpec *CargoSpec::Get(CargoType type)
{
    return &g_cargo_specs.at(type);
}

constexpr std::uint16_t CALLBACK_FAILED = 0xFFFF;
constexpr int CBID_CARGO_PROFIT_CALC = 0;

template <typename Target, typename Value>
constexpr Target ClampTo(Value value)
{
    return static_cast<Target>(std::min<Value>(value, std::numeric_limits<Target>::max()));
}

template <typename Value>
constexpr Value GB(Value value, int start, int count)
{
    return static_cast<Value>((value >> start) & ((Value{1} << count) - 1));
}

template <typename Value>
constexpr bool HasBit(Value value, int bit)
{
    return (value & (Value{1} << bit)) != 0;
}

inline std::uint16_t GetCargoCallback(int, int, std::uint32_t, const CargoSpec *)
{
    return CALLBACK_FAILED;
}

template <typename Left, typename Right>
constexpr Money BigMulS(Left left, Right right, int shift)
{
    return static_cast<Money>((static_cast<__int128>(left) * static_cast<__int128>(right)) >> shift);
}
"""


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def sha256_file(path: Path) -> str:
    return sha256_bytes(path.read_bytes())


def extract_function(source: str, signature: str) -> str:
    start = source.index(signature)
    body = source.index("{", start)
    depth = 1
    end = body + 1
    while depth:
        if end >= len(source):
            raise ValueError(f"función sin cierre: {signature}")
        depth += (source[end] == "{") - (source[end] == "}")
        end += 1
    return source[start:end] + "\n"


def reference_manifest() -> dict[str, object]:
    return json.loads(REFERENCE_MANIFEST.read_text(encoding="utf-8"))


def git_output(source: Path, *args: str) -> str:
    try:
        return subprocess.check_output(
            ["git", "-C", str(source), *args], text=True, stderr=subprocess.STDOUT
        ).strip()
    except subprocess.CalledProcessError as exc:
        raise RuntimeError(f"no se pudo verificar el checkout {source}: {exc.output.strip()}") from exc


def verify_source(source: Path, manifest: dict[str, object]) -> None:
    expected = str(manifest["commit"])
    actual = git_output(source, "rev-parse", "HEAD")
    if actual != expected:
        raise RuntimeError(f"OpenTTD HEAD={actual} no coincide con el pin {expected}")
    for relative in (ECONOMY_CPP, CARGO_CONST_H, MATH_HPP, ECONOMY_SETTINGS):
        if not (source / relative).is_file():
            raise RuntimeError(f"falta fuente nativa requerida: {source / relative}")
        for diff_args in (("diff", "--quiet", "--", str(relative)), ("diff", "--cached", "--quiet", "--", str(relative))):
            proc = subprocess.run(["git", "-C", str(source), *diff_args], check=False)
            if proc.returncode != 0:
                raise RuntimeError(f"la fuente nativa relevante tiene cambios locales: {relative}")


def parse_temperate_specs(cargo_const: Path) -> list[tuple[str, int, int, int]]:
    found: dict[str, tuple[int, int, int]] = {}
    for match in ENTRY_RE.finditer(cargo_const.read_text(encoding="utf-8")):
        label = match.group("label")
        found.setdefault(
            label,
            (
                int(match.group("payment")),
                int(match.group("fast")),
                int(match.group("slow")),
            ),
        )

    specs: list[tuple[str, int, int, int]] = []
    for cargo_label, native_label in TEMPERATE_CARGOS:
        try:
            payment, fast, slow = found[native_label]
        except KeyError as exc:
            raise RuntimeError(f"no se encontró {native_label} en {cargo_const}") from exc
        specs.append((cargo_label, payment, fast, slow))
    return specs


def harness_main(specs: list[tuple[str, int, int, int]]) -> str:
    names = ", ".join(f'"{name}"' for name, _, _, _ in specs)
    cargo_specs = ",\n        ".join(
        f"CargoSpec{{{payment}, {{{fast}, {slow}}}, CargoCallbackMasks{{}}}}"
        for _, payment, fast, slow in specs
    )
    return f"""
int main()
{{
    const char *cargo_names[] = {{{names}}};
    g_cargo_specs = std::array<CargoSpec, 11>{{
        {cargo_specs}
    }};

    std::cout << "cargo\\tcount\\tdistance\\ttransit_days\\tincome\\n";
    for (int cargo = 0; cargo < 11; ++cargo) {{
        for (uint count : {{{", ".join(str(value) for value in COUNTS)}}}) {{
            for (uint distance : {{{", ".join(str(value) for value in DISTANCES)}}}) {{
                for (uint16_t transit_days : {{{", ".join(str(value) for value in TRANSIT_DAYS)}}}) {{
                    std::cout << cargo_names[cargo] << '\\t' << count << '\\t' << distance << '\\t'
                              << transit_days << '\\t'
                              << GetTransportedGoodsIncome(count, distance, transit_days, static_cast<CargoType>(cargo))
                              << '\\n';
                }}
            }}
        }}
    }}
}}
"""


def transfer_trace_harness_main(
    specs: list[tuple[str, int, int, int]], cases=TRANSFER_TRACE_CASES
) -> str:
    cargo_indices = {name: index for index, (name, _, _, _) in enumerate(specs)}
    rows = ",\n        ".join(
        "TraceCase{"
        f'"{phase}", static_cast<CargoType>({cargo_indices[cargo]}), {count}, {distance}, {transit}, '
        f'{int(phase) if phase.isdigit() else 100}'
        "}"
        for phase, cargo, count, distance, transit in cases
    )
    cargo_specs = ",\n        ".join(
        f"CargoSpec{{{payment}, {{{fast}, {slow}}}, CargoCallbackMasks{{}}}}"
        for _, payment, fast, slow in specs
    )
    return f"""
struct TraceCase {{
    const char *phase;
    CargoType cargo;
    uint count;
    uint distance;
    uint16_t transit_days;
    uint8_t percent;
}};

int main()
{{
    g_cargo_specs = std::array<CargoSpec, 11>{{
        {cargo_specs}
    }};
    const std::array<TraceCase, {len(cases)}> cases{{{{
        {rows}
    }}}};

    std::cout << "phase\\tcargo\\tcount\\tdistance\\ttransit_days\\tincome\\n";
    for (const TraceCase &row : cases) {{
        _settings_game.economy.cargo_aging_rate = row.percent;
        std::cout << row.phase << '\\t' << "COAL" << '\\t' << row.count << '\\t'
                  << row.distance << '\\t' << row.transit_days << '\\t'
                  << GetTransportedGoodsIncome(row.count, row.distance, row.transit_days, row.cargo)
                  << '\\n';
    }}
}}
"""


def run_native_harness(literal_function: str, harness: str) -> str:
    with tempfile.TemporaryDirectory(prefix="temperate-payment-oracle-") as directory:
        temp = Path(directory)
        source_file = temp / "oracle.cpp"
        binary = temp / "oracle"
        source_file.write_text(PREAMBLE + literal_function + harness, encoding="utf-8")
        subprocess.run(["c++", "-std=c++20", str(source_file), "-o", str(binary)], check=True)
        return subprocess.check_output([str(binary)], text=True)


def native_harness_inputs(source: Path) -> tuple[str, list[tuple[str, int, int, int]]]:
    economy = (source / ECONOMY_CPP).read_text(encoding="utf-8")
    settings = (source / ECONOMY_SETTINGS).read_text(encoding="utf-8")
    if not re.search(r"var\s*=\s*economy\.cargo_aging_rate\s*\n[^\[]*?\bdef\s*=\s*100\b", settings):
        raise RuntimeError("verificar valor predeterminado de economy.cargo_aging_rate")
    scale = extract_function(
        (source / MATH_HPP).read_text(encoding="utf-8"),
        "template <typename T, typename U>\nconstexpr T ScaleByPercentage(",
    )
    literal_function = scale + extract_function(
        economy,
        "Money GetTransportedGoodsIncome(uint num_pieces, uint dist, uint16_t transit_periods, CargoType cargo_type)",
    )
    return literal_function, parse_temperate_specs(source / CARGO_CONST_H)


def native_table(source: Path) -> str:
    literal_function, specs = native_harness_inputs(source)
    return run_native_harness(literal_function, harness_main(specs))


def native_transfer_trace(source: Path, cases=TRANSFER_TRACE_CASES) -> str:
    literal_function, specs = native_harness_inputs(source)
    return run_native_harness(literal_function, transfer_trace_harness_main(specs, cases))


def fixture_case_count(table: str) -> int:
    lines = table.splitlines()
    if not lines or lines[0] != "cargo\tcount\tdistance\ttransit_days\tincome":
        raise RuntimeError("la tabla nativa no tiene el encabezado V1-PAY")
    expected = len(TEMPERATE_CARGOS) * len(COUNTS) * len(DISTANCES) * len(TRANSIT_DAYS)
    if len(lines) - 1 != expected:
        raise RuntimeError(f"la tabla nativa tiene {len(lines) - 1} casos; se esperaban {expected}")
    return expected


def transfer_trace_case_count(trace: str, cases=TRANSFER_TRACE_CASES) -> int:
    lines = trace.splitlines()
    if not lines or lines[0] != "phase\tcargo\tcount\tdistance\ttransit_days\tincome":
        raise RuntimeError("la traza nativa no tiene el encabezado V1-COAL-TRANSFER")
    if len(lines) - 1 != len(cases):
        raise RuntimeError(
            f"la traza nativa tiene {len(lines) - 1} casos; se esperaban {len(cases)}"
        )
    return len(cases)


def oracle_provenance(source: Path, manifest: dict[str, object]) -> dict[str, object]:
    return {
        "openttd_tag": manifest["tag"],
        "openttd_commit": git_output(source, "rev-parse", "HEAD"),
        "function": "GetTransportedGoodsIncome",
        "cargo_aging_rate": 100,
        "scale_function": "ScaleByPercentage",
        "execution": "literal C++ body extracted and compiled with CargoSpec stubs",
        "source_sha256": {
            str(ECONOMY_CPP): sha256_file(source / ECONOMY_CPP),
            str(MATH_HPP): sha256_file(source / MATH_HPP),
            str(ECONOMY_SETTINGS): sha256_file(source / ECONOMY_SETTINGS),
            str(CARGO_CONST_H): sha256_file(source / CARGO_CONST_H),
        },
    }


def first_difference(expected: str, actual: str) -> str:
    expected_lines = expected.splitlines()
    actual_lines = actual.splitlines()
    for index, (left, right) in enumerate(zip(expected_lines, actual_lines), start=1):
        if left != right:
            return f"línea {index}: esperado {left!r}; actual {right!r}"
    return f"cantidad de líneas: esperado {len(expected_lines)}, actual {len(actual_lines)}"


def check_fixture(fixture: Path, provenance: Path, table: str, count: int) -> dict[str, object]:
    """Require byte identity and retain the original, independently recorded hashes."""
    original = json.loads(provenance.read_text(encoding="utf-8"))
    if fixture.read_bytes() != table.encode("utf-8"):
        raise RuntimeError(f"DRIFT {fixture.name}: {first_difference(table, fixture.read_text())}")
    details = {"path": str(fixture.relative_to(ROOT)), "sha256": sha256_file(fixture), "cases": count}
    if original["fixture"] != details or original["oracle"]["openttd_tag"] != "15.3":
        raise RuntimeError(f"DRIFT {fixture.name}: la procedencia histórica no coincide")
    details["provenance_sha256"] = sha256_file(provenance)
    return details


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "source",
        nargs="?",
        type=Path,
        default=default_source(),
        help=(
            "checkout OpenTTD fijado (default: reference/openttd-upstream; "
            "override local: OPENTTDRS_PAYMENT_ORACLE_SOURCE)"
        ),
    )
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="comparar contra fixture/procedencia versionadas")
    mode.add_argument("--write", action="store_true", help="registrar verificación del corpus histórico con la referencia actual")
    args = parser.parse_args(argv)

    try:
        manifest = reference_manifest()
        verify_source(args.source, manifest)
        table = native_table(args.source)
        trace = native_transfer_trace(args.source)
        income_sweep = native_transfer_trace(args.source, TRANSFER_INCOME_CASES)
        aging = native_transfer_trace(args.source, AGING_CASES).replace("phase\t", "percent\t", 1)
        if args.check or args.write:
            fixtures = [
                check_fixture(FIXTURE, PROVENANCE, table, fixture_case_count(table)),
                check_fixture(TRANSFER_FIXTURE, TRANSFER_PROVENANCE, trace, transfer_trace_case_count(trace)),
                check_fixture(TRANSFER_INCOME_FIXTURE, TRANSFER_INCOME_PROVENANCE, income_sweep,
                              transfer_trace_case_count(income_sweep, TRANSFER_INCOME_CASES)),
            ]
            if args.write:
                AGING_FIXTURE.write_text(aging, encoding="utf-8")
            elif AGING_FIXTURE.read_text(encoding="utf-8") != aging:
                raise RuntimeError("DRIFT: " + str(AGING_FIXTURE))
            fixtures.append(dict(path=str(AGING_FIXTURE.relative_to(ROOT)),
                                 cases=len(AGING_CASES), sha256=sha256_file(AGING_FIXTURE),
                                 cargo_aging_rates=[int(case[0]) for case in AGING_CASES]))
            evidence = {
                "schema_version": 1,
                "generator": "scripts/temperate_payment_oracle.py",
                "oracle": oracle_provenance(args.source, manifest),
                "fixtures": fixtures,
            }
            if args.write:
                VERIFICATION.write_text(json.dumps(evidence, indent=2, sort_keys=True) + "\n", encoding="utf-8")
            elif json.loads(VERIFICATION.read_text(encoding="utf-8")) != evidence:
                raise RuntimeError("DRIFT: la procedencia de la verificación no coincide con el pin")
            for fixture in fixtures:
                print(f"OK: {fixture['path']} ({fixture['cases']} casos, {fixture['sha256']})")
        else:
            print(table, end="")
            print(trace, end="")
            print(income_sweep, end="")
            print(aging, end="")
    except (OSError, RuntimeError, ValueError, subprocess.CalledProcessError) as exc:
        print(f"FAIL V1-PAY: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
