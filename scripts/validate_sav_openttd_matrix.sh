#!/usr/bin/env bash
# Ejecuta la matriz de SAV contra el binario oficial OpenTTD fijado.
#
# Es un gate estricto: el binario es obligatorio y cada fixture deja log. El
# modo local opcional sigue disponible mediante los scripts individuales.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
ARTIFACT_DIR="${OPENTTDRS_OTTD_ARTIFACT_DIR:-$ROOT/artifacts/openttd-validation}"
LOG_DIR="${OPENTTDRS_OTTD_LOG_DIR:-$ARTIFACT_DIR/logs}"
SUMMARY="$ARTIFACT_DIR/summary.tsv"

mkdir -p "$ARTIFACT_DIR" "$LOG_DIR"
printf 'fixture\tmode\topenttd_version\tresult\tlog\n' >"$SUMMARY"

LOAD_FIXTURES=(
  mvp_openttd_load.sav
  mvp_openttd_stations.sav
  mvp_openttd_train.sav
  mvp_openttd_rich.sav
  mvp_openttd_ship.sav
  demo_openttd.sav
)
ROUNDTRIP_FIXTURES=(mvp_openttd_rich.sav)

export OPENTTDRS_REQUIRE_OPENTTD=1
export OPENTTDRS_OTTD_LOG_DIR="$LOG_DIR"
export OPENTTDRS_OTTD_ARTIFACT_DIR="$ARTIFACT_DIR"
# shellcheck source=lib/openttd_reference.sh
source "$ROOT/scripts/lib/openttd_reference.sh"
OPENTTD_VERSION="$(openttd_manifest_get "$ROOT" tag)"
OPENTTDRS_EXPECTED_SAVE_VERSION="$(openttd_manifest_get "$ROOT" savegame_version)"
export OPENTTDRS_EXPECTED_SAVE_VERSION
if [[ "${OPENTTDRS_OTTD_VERSION:-$OPENTTD_VERSION}" != "$OPENTTD_VERSION" ]]; then
  echo "FAIL: la versión solicitada no coincide con el manifiesto ($OPENTTD_VERSION)" >&2
  exit 1
fi
if [[ -z "${OPENTTD:-}" && -x "$ROOT/reference/openttd-upstream/build/openttd" ]]; then
  export OPENTTD="$ROOT/reference/openttd-upstream/build/openttd"
fi
version_output="$("${OPENTTD:-openttd}" --version 2>&1 || true)"
actual="${version_output%%$'\n'*}"
if [[ "$actual" != "OpenTTD $OPENTTD_VERSION" ]]; then
  echo "FAIL: se exige OpenTTD $OPENTTD_VERSION, el binario informa '$actual'" >&2
  exit 1
fi

for index in "${!LOAD_FIXTURES[@]}"; do
  fixture="${LOAD_FIXTURES[$index]}"
  sav="$ROOT/crates/openttdrs-core/tests/fixtures/$fixture"
  OPENTTD_SMOKE_PORT="$((3979 + index))" \
    bash "$ROOT/scripts/validate_sav_openttd.sh" "$sav"
  printf '%s\tload\t%s\tpass\tlogs/%s.load.log\n' \
    "$fixture" "$OPENTTD_VERSION" "${fixture%.sav}" >>"$SUMMARY"
done

for fixture in "${ROUNDTRIP_FIXTURES[@]}"; do
  sav="$ROOT/crates/openttdrs-core/tests/fixtures/$fixture"
  OPENTTD_SMOKE_PORT=3990 OPENTTDRS_V1_SAV_ORDL=1 \
    bash "$ROOT/scripts/roundtrip_sav_openttd.sh" "$sav"
  printf '%s\troundtrip\t%s\tpass\tlogs/%s.roundtrip.log\n' \
    "$fixture" "$OPENTTD_VERSION" "${fixture%.sav}" >>"$SUMMARY"
done

echo "OK: matriz OpenTTD $OPENTTD_VERSION completada; resumen: $SUMMARY"
