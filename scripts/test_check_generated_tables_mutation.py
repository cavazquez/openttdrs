#!/usr/bin/env python3
"""Mutación sintética: el check de tablas generadas debe fallar (#119)."""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "scripts" / "generated_tables_manifest.json"
POP_OUT = ROOT / "crates" / "openttdrs-core" / "src" / "sav" / "house_population_generated.rs"
UPSTREAM = ROOT / "reference" / "openttd-upstream" / "src" / "table" / "town_land.h"


def run(cmd: list[str], env: dict[str, str] | None = None) -> subprocess.CompletedProcess[str]:
    merged = os.environ.copy()
    if env:
        merged.update(env)
    return subprocess.run(
        cmd,
        cwd=ROOT,
        text=True,
        capture_output=True,
        check=False,
        env=merged,
    )


def check_sprite_tables() -> None:
    """Comprueba las tablas de 16.0 que se pueden validar sin descargar las hojas."""
    from gen_field_draw_data import parse_fence_mods
    from gen_industry_anim_state import parse_anim_state

    sprites = ROOT / "crates/openttdrs-client/src/sprites"
    headers = UPSTREAM.parent
    industry = (sprites / "industry_anim_state_generated.rs").read_text()
    flags = parse_anim_state((headers / "build_industry.h").read_text())
    actual = re.findall(r"\b(?:true|false)\b", industry.split(" = [", 1)[1])
    if actual != [str(flag).lower() for flag in flags]:
        raise SystemExit("DRIFT en INDUSTRY_TILE_ANIM_STATE")

    fields = (sprites / "field_draw_data_generated.rs").read_text()
    for side, values in parse_fence_mods((headers / "clear_land.h").read_text()).items():
        name = f"FENCE_MOD_BY_TILEH_{side.upper()}"
        table = fields.split(name, 1)[1].split(" = [", 1)[1].split("];", 1)[0]
        if [int(v) for v in re.findall(r"\d+", table)] != values:
            raise SystemExit(f"DRIFT en {name}")
    print("OK animación industrial y pendientes de cercas con la referencia fijada")


def main() -> int:
    if not UPSTREAM.is_file():
        print(
            "FAIL: hace falta OpenTTD pin local para este test "
            "(CI usa --fetch-upstream antes)",
            file=sys.stderr,
        )
        return 1

    check_sprite_tables()
    clean = run([sys.executable, "scripts/check_generated_tables.py", "--check"])
    if clean.returncode != 0:
        print(clean.stdout)
        print(clean.stderr, file=sys.stderr)
        print("FAIL: check limpio debería pasar", file=sys.stderr)
        return 1

    original = POP_OUT.read_text(encoding="utf-8")
    try:
        POP_OUT.write_text(original + "// mutation\n", encoding="utf-8")
        dirty = run([sys.executable, "scripts/gen_house_population.py", "--check"])
        if dirty.returncode == 0:
            print("FAIL: --check no detectó mutación en house_population", file=sys.stderr)
            return 1
        blob = dirty.stderr + dirty.stdout
        if "DRIFT" not in blob:
            print("FAIL: mensaje DRIFT ausente", file=sys.stderr)
            print(blob, file=sys.stderr)
            return 1
    finally:
        POP_OUT.write_text(original, encoding="utf-8")

    # Hash: manifiesto temporal con sha256 falso en pilots hash-only.
    man = json.loads(MANIFEST.read_text(encoding="utf-8"))
    hash_ids = {"house_draw_data", "vehicle_gfx_data", "tile_atlas"}
    found = 0
    for p in man["pilots"]:
        if p["id"] in hash_ids:
            p["output_sha256"] = "0" * 64
            found += 1
    if found != len(hash_ids):
        print(f"FAIL: pilots hash incompletos ({found}/{len(hash_ids)})", file=sys.stderr)
        return 1

    with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False, encoding="utf-8") as fh:
        json.dump(man, fh)
        bogus_manifest = fh.name
    try:
        hash_dirty = run(
            [sys.executable, "scripts/check_generated_tables.py", "--check"],
            env={"OPENTTDRS_GENERATED_TABLES_MANIFEST": bogus_manifest},
        )
        if hash_dirty.returncode == 0:
            print("FAIL: check no detectó sha256 falso de pilots hash", file=sys.stderr)
            print(hash_dirty.stdout, hash_dirty.stderr, file=sys.stderr)
            return 1
    finally:
        Path(bogus_manifest).unlink(missing_ok=True)

    # Restaurar: working tree intacto.
    again = run([sys.executable, "scripts/check_generated_tables.py", "--check"])
    if again.returncode != 0:
        print("FAIL: working tree quedó sucio tras mutación", file=sys.stderr)
        print(again.stderr, file=sys.stderr)
        return 1

    print("OK: mutación detectada (regenerate + hash) y working tree limpio")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
