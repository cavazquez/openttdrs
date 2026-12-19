#!/usr/bin/env python3
"""Contrato del gate OpenTTD de release (#294).

Evita que el workflow de release vuelva a aceptar un `SKIP` local: debe
recuperar el binario oficial fijado, ejecutar la matriz estricta y publicar
sus logs/SAV incluso cuando el job falla.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
WORKFLOW = ROOT / ".github" / "workflows" / "release.yml"
MATRIX = ROOT / "scripts" / "validate_sav_openttd_matrix.sh"
LOAD = ROOT / "scripts" / "validate_sav_openttd.sh"
ROUNDTRIP = ROOT / "scripts" / "roundtrip_sav_openttd.sh"


def expect(text: str, needle: str, errors: list[str], source: Path) -> None:
    if needle not in text:
        errors.append(f"{source.relative_to(ROOT)}: falta {needle!r}")


def main() -> int:
    errors: list[str] = []
    manifest = json.loads((ROOT / "docs/parity/openttd-reference.json").read_text())
    tag = manifest["tag"]
    workflow = WORKFLOW.read_text(encoding="utf-8")
    matrix = MATRIX.read_text(encoding="utf-8")
    load = LOAD.read_text(encoding="utf-8")
    roundtrip = ROUNDTRIP.read_text(encoding="utf-8")

    for needle in (
        "openttd-validation:",
        "Dependencias Linux de la validación SAV",
        "uses: ./.github/composite/linux-build-deps",
        f'OPENTTD_VERSION: "{tag}"',
        f'OPENTTDRS_OTTD_VERSION: "{tag}"',
        f"OPENTTD_ARCHIVE: openttd-{tag}-linux-generic-amd64.tar.xz",
        # The gate requires caching, not a stale action major after Dependabot.
        "uses: actions/cache@",
        "curl --fail --location --retry 3 --retry-all-errors",
        "sha256sum --check --strict",
        'mkdir -p "$RUNNER_TEMP/openttd-validation/baseset"',
        "./scripts/validate_sav_openttd_matrix.sh",
        "OPENTTD: ${{ runner.temp }}/openttd-validation/openttd",
        f"name: openttd-{tag}-sav-validation",
        "if: always()",
        "path: artifacts/openttd-validation",
        "needs: [validate, build, openttd-validation]",
    ):
        expect(workflow, needle, errors, WORKFLOW)

    for needle in (
        "export OPENTTDRS_REQUIRE_OPENTTD=1",
        "mvp_openttd_load.sav",
        "mvp_openttd_stations.sav",
        "mvp_openttd_train.sav",
        "mvp_openttd_rich.sav",
        "mvp_openttd_ship.sav",
        "demo_openttd.sav",
        "ROUNDTRIP_FIXTURES=(mvp_openttd_rich.sav)",
        "OPENTTDRS_V1_SAV_ORDL=1",
        "summary.tsv",
        "openttd_version",
        'openttd_manifest_get "$ROOT" savegame_version',
    ):
        expect(matrix, needle, errors, MATRIX)

    for script in (LOAD, ROUNDTRIP):
        text = load if script == LOAD else roundtrip
        expect(text, 'OPENTTDRS_REQUIRE_OPENTTD:-0', errors, script)
        expect(text, "OpenTTD requerido pero no encontrado", errors, script)

    for needle in (
        "OPENTTDRS_EXPECTED_SAVE_VERSION",
        "sav_v1_ordl_roundtrip",
        "OPENTTDRS_V1_CANDIDATE_SHA",
        "ordl-evidence.json",
        'if [[ "$SAV" != /* ]]; then',
        'SAV="$(cd "$(dirname "$SAV")" && pwd)/$(basename "$SAV")"',
        "native_resave_preserves_v1_edited_station_order",
    ):
        expect(roundtrip, needle, errors, ROUNDTRIP)

    if "continue-on-error" in workflow:
        errors.append(f"{WORKFLOW.relative_to(ROOT)}: el gate oficial no puede usar continue-on-error")

    # Evitar certificar partidas con un ejecutable de otra versión.
    with tempfile.TemporaryDirectory() as directory:
        fake = Path(directory) / "openttd"
        fake.write_text("#!/bin/sh\necho 'OpenTTD 0.0'\n")
        fake.chmod(0o755)
        env = dict(os.environ, OPENTTD=str(fake), OPENTTDRS_OTTD_VERSION=tag,
                   OPENTTDRS_OTTD_ARTIFACT_DIR=directory, OPENTTDRS_OTTD_LOG_DIR=directory)
        result = subprocess.run(["bash", str(MATRIX)], env=env, capture_output=True, text=True)
        if result.returncode == 0 or "OpenTTD 0.0" not in result.stderr:
            errors.append("La matriz debe rechazar una versión incorrecta antes de abrir partidas")

        # opntitle.dat también produce una línea de carga al iniciar el juego.
        fake.write_text("#!/bin/sh\necho 'Loading savegame version 365'\n")
        env.update(TMPDIR=directory, OPENTTDRS_EXPECTED_SAVE_VERSION=str(manifest["savegame_version"]))
        result = subprocess.run(["bash", str(LOAD)], env=env, capture_output=True, text=True)
        if result.returncode == 0 or "falta evidencia de lectura" not in result.stderr:
            errors.append("El menú inicial por sí solo no acredita la carga de la partida")

    if errors:
        print(f"FAIL: contrato de validación OpenTTD {tag}", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1

    print(f"OK: release exige OpenTTD {tag}, matriz SAV sin SKIP y artefactos reproducibles")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
