#!/usr/bin/env python3
"""Valida el manifiesto de referencia OpenTTD (#109)."""
from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "docs" / "parity" / "openttd-reference.json"
SHA1_RE = re.compile(r"^[0-9a-f]{40}$")

REQUIRED = (
    "schema_version",
    "name",
    "url",
    "commit",
    "tag",
    "pinned_at",
    "savegame_version",
    "license_spdx",
    "clone_path",
    "update_policy",
)


def check_local_changes() -> bool:
    """Un checkout instrumentado debe quedar intacto incluso si cambia el pin."""
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        for src in (MANIFEST, ROOT / "scripts/fetch-openttd-reference.sh",
                    ROOT / "scripts/lib/openttd_reference.sh"):
            dest = root / src.relative_to(ROOT)
            dest.parent.mkdir(exist_ok=True, parents=True)
            shutil.copyfile(src, dest)
        repo = root / "reference/openttd-upstream"
        repo.mkdir(parents=True)
        subprocess.run(["git", "init", "-q"], cwd=repo, check=True)
        local = repo / "instrumentation.cpp"
        local.write_text("// local")
        result = subprocess.run(
            ["bash", "scripts/fetch-openttd-reference.sh"], cwd=root, text=True,
            capture_output=True, env=dict(os.environ, OPENTTD_UPSTREAM_URL=str(repo)),
        )
        return (result.returncode != 0 and "hay cambios locales" in result.stderr
                and local.read_text() == "// local")


def main() -> int:
    if not MANIFEST.is_file():
        print(f"FAIL: falta {MANIFEST}", file=sys.stderr)
        return 1
    data = json.loads(MANIFEST.read_text(encoding="utf-8"))
    missing = [k for k in REQUIRED if k not in data]
    if missing:
        print(f"FAIL: campos ausentes: {missing}", file=sys.stderr)
        return 1
    if data["schema_version"] != 1:
        print(f"FAIL: schema_version inesperado: {data['schema_version']}", file=sys.stderr)
        return 1
    if type(data["savegame_version"]) is not int or not 0 < data["savegame_version"] < 65536:
        print("FAIL: versión SAV inválida", file=sys.stderr)
        return 1
    legacy = json.loads(MANIFEST.with_name("openttd-reference-15.3.json").read_text(encoding="utf-8"))
    if (legacy["tag"], legacy["commit"]) != ("15.3", "14ec60f248547d4d062a1160f0fc26d742319888"):
        print("FAIL: cambió la referencia histórica de los parches", file=sys.stderr)
        return 1
    if not check_local_changes():
        print("FAIL: se debe proteger la copia de OpenTTD con cambios locales", file=sys.stderr)
        return 1
    commit = data["commit"]
    if not SHA1_RE.match(commit):
        print(f"FAIL: commit no es SHA-1 de 40 hex: {commit}", file=sys.stderr)
        return 1
    if not str(data["url"]).startswith("https://"):
        print(f"FAIL: url debe ser https: {data['url']}", file=sys.stderr)
        return 1
    if data["clone_path"] != "reference/openttd-upstream":
        print(f"FAIL: clone_path inesperado: {data['clone_path']}", file=sys.stderr)
        return 1
    print(
        f"OK: OpenTTD reference tag={data['tag']} commit={commit} "
        f"license={data['license_spdx']} pinned_at={data['pinned_at']}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
