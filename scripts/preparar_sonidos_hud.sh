#!/usr/bin/env bash
# Extrae WAV del HUD y noticias desde OpenSFX (requiere opensfx.cat).
#
# Mapeo (SoundFx OpenTTD → índice baseset vía _sound_idx → osfx_NN):
#   hud_soft.wav      ← osfx_21  SND_15_BEEP (error UI; si ya existe no se sobrescribe)
#   build_ok.wav      ← osfx_31  SND_31_BUBBLE_GENERATOR_SUCCESS
#   income.wav        ← osfx_20  SND_14_CASHTILL
#   news_ticker.wav   ← osfx_22  SND_16_NEWS_TICKER ("Morse")
#   news_applause.wav ← osfx_29  SND_1D_APPLAUSE
#   news_chime.wav    ← osfx_02  SND_BEGIN (noticias genéricas; mismo slot que agua)
#
# Uso:
#   ./scripts/descargar_sonidos.sh --opensfx   # descarga + prepara
#   ./scripts/preparar_sonidos_hud.sh            # solo copia (opensfx ya en disco)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="${OPENSFX_VERSION:-1.0.3}"
OPENSFX_BASE="${ROOT}/assets/opensfx/opensfx-${VERSION}"
CAT_FILE="${OPENSFX_BASE}/opensfx.cat"
WAV_DIR="${OPENSFX_BASE}/src/wav"
OUT_DIR="${ROOT}/assets/sounds"

mkdir -p "${OUT_DIR}"
python3 "${ROOT}/scripts/extract_opensfx.py" "${CAT_FILE}" "${WAV_DIR}"

cp "${WAV_DIR}/osfx_31.wav" "${OUT_DIR}/build_ok.wav"
cp "${WAV_DIR}/osfx_20.wav" "${OUT_DIR}/income.wav"
cp "${WAV_DIR}/osfx_22.wav" "${OUT_DIR}/news_ticker.wav"
cp "${WAV_DIR}/osfx_29.wav" "${OUT_DIR}/news_applause.wav"
cp "${WAV_DIR}/osfx_02.wav" "${OUT_DIR}/news_chime.wav"
if [[ ! -f "${OUT_DIR}/hud_soft.wav" ]]; then
  cp "${WAV_DIR}/osfx_21.wav" "${OUT_DIR}/hud_soft.wav"
  echo "hud_soft.wav creado desde osfx_21 (Beep)"
else
  echo "hud_soft.wav ya existe; no se sobrescribe"
fi

echo ""
echo "Sonidos HUD en ${OUT_DIR}/:"
ls -1 "${OUT_DIR}/"*.wav
