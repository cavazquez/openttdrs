#!/usr/bin/env python3
"""Empaqueta assets/opengfx/tiles/*.png en un texture atlas.

Bevy 2D solo agrupa en un draw call sprites consecutivos (en orden Z) que
comparten textura; con ~2300 PNGs sueltos cada tesela corta el batch. Este
script deduplica por contenido (muchos archivos son aliases), empaqueta las
imágenes únicas en páginas de atlas (shelf packing) y genera:

  - assets/opengfx/atlas/tiles_atlas_{p}.png      (páginas base)
  - assets/opengfx/atlas/tiles_atlas_{p}_out{2,4,8}.png (páginas reducidas)
  - crates/openttdrs-client/src/sprites/tile_atlas_generated.rs (committed)

Correr después de scripts/descargar_graficos.sh.

Uso:
  python3 scripts/gen_tile_atlas.py
  python3 scripts/gen_tile_atlas.py --check   # compara metadata y píxeles de páginas (no escribe)
"""

from __future__ import annotations

import argparse
import hashlib
import io
import os
import re
import sys
from pathlib import Path

from PIL import Image

ROOT = Path(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
TILES_DIR = ROOT / "assets" / "opengfx" / "tiles"
ATLAS_DIR = ROOT / "assets" / "opengfx" / "atlas"
OUT_RS = ROOT / "crates" / "openttdrs-client" / "src" / "sprites" / "tile_atlas_generated.rs"

PAGE_W = 2048
PAGE_H = 4096
# 1 px de separación: con sampler nearest y sin mipmaps evita el bleeding.
PAD = 1
NATIVE_ZOOM_LEVELS = (2, 4, 8)
LEGACY_WATER_FRAME_RE = re.compile(
    r"(?:water|shore_full_\d{2})_anim_\d{2}\.png$"
)


def shelf_pack(items):
    """items: [(key, w, h)] -> {key: (page, x, y)}; shelf packing por filas."""
    placed = {}
    page = 0
    x = y = shelf_h = 0
    for key, w, h in items:
        if w + 2 * PAD > PAGE_W or h + 2 * PAD > PAGE_H:
            raise SystemExit(f"sprite {key} ({w}x{h}) no entra en una página")
        if x + w + 2 * PAD > PAGE_W:
            x = 0
            y += shelf_h
            shelf_h = 0
        if y + h + 2 * PAD > PAGE_H:
            page += 1
            x = y = shelf_h = 0
        placed[key] = (page, x + PAD, y + PAD)
        x += w + 2 * PAD
        shelf_h = max(shelf_h, h + 2 * PAD)
    return placed, page + 1


# Place new groups in available row tails first. Repacking the original
# shelves changes normalized texture coordinates at half-texel zooms.
EXTENSIONS = ("vehicle_wagon_iron_ore_",)


def extend_shelves(placed, items, dimensions):
    """Use the padding-safe space at row ends before adding a new page."""
    rows = {}
    for key, (page, x, y) in placed.items():
        w, h = dimensions[key].size
        end, height = rows.get((page, y), (0, 0))
        rows[(page, y)] = max(end, x + w + PAD), max(height, h)
    overflow = []
    for key, w, h in items:
        for row, (end, height) in rows.items():
            if h <= height and end + w + 2 * PAD <= PAGE_W:
                page, y = row
                placed[key] = (page, end + PAD, y)
                rows[row] = (end + w + 2 * PAD, height)
                break
        else:
            overflow.append((key, w, h))
    if overflow:
        first = max((page for page, _ in rows), default=-1) + 1
        extra, _ = shelf_pack(overflow)
        for key, (page, x, y) in extra.items():
            placed[key] = (page + first, x, y)


def assets_available() -> bool:
    return TILES_DIR.is_dir() and any(TILES_DIR.glob("*.png"))


def native_zoom_variant(image: Image.Image, zoom: int) -> Image.Image:
    """Replicate the 8bpp-simple root-sprite sampling at an out zoom.

    OpenTTD keeps a fully expanded root sprite for the paletted blitter and
    advances the source pointer by ``2**zoom`` for each destination pixel.
    The atlas stores the normal-resolution RGBA equivalent, so preserving
    the first source pixel in every block and expanding it back to the source
    footprint makes Bevy's nearest sampler select the same value after the
    orthographic reduction. The page and rect dimensions stay unchanged.
    """
    if zoom < 2 or zoom & (zoom - 1):
        raise ValueError("zoom debe ser una potencia de dos >= 2")

    factor = zoom
    source = image.load()
    variant = Image.new("RGBA", image.size, (0, 0, 0, 0))
    target = variant.load()
    width, height = image.size
    for y in range(0, height, factor):
        for x in range(0, width, factor):
            colour = source[x, y]
            for yy in range(y, min(y + factor, height)):
                for xx in range(x, min(x + factor, width)):
                    target[xx, yy] = colour
    return variant


def build_atlas():
    """Devuelve (rs_text, pages, used_h, files, unique) sin escribir disco."""
    files = sorted(
        f
        for f in os.listdir(TILES_DIR)
        if f.endswith(".png") and not LEGACY_WATER_FRAME_RE.fullmatch(f)
    )
    if not files:
        raise SystemExit(f"No hay PNGs en {TILES_DIR}; corré descargar_graficos.sh")

    unique: dict[str, Image.Image] = {}
    name_to_hash: dict[str, str] = {}
    base = set()
    for f in files:
        # The client can rematerialize a tile with a different PNG encoder.
        # Canonicalize encoding before ordering, keeping the Pillow layout
        # used by the original extraction scripts.
        with Image.open(TILES_DIR / f) as source:
            image = source.convert("RGBA")
        data = io.BytesIO()
        image.save(data, format="PNG")
        h = hashlib.sha1(data.getvalue()).hexdigest()
        name_to_hash[f] = h
        unique.setdefault(h, image)
        if not f.startswith(EXTENSIONS):
            base.add(h)

    items = sorted(
        ((h, im.width, im.height) for h, im in unique.items()),
        key=lambda t: (-t[2], -t[1], t[0]),
    )
    placed, _ = shelf_pack(item for item in items if item[0] in base)
    extend_shelves(placed, (item for item in items if item[0] not in base), unique)
    page_count = 1 + max(page for page, _, _ in placed.values())

    used_h = [0] * page_count
    for h, im in unique.items():
        page, _x, y = placed[h]
        used_h[page] = max(used_h[page], y + im.height + PAD)

    pages = [Image.new("RGBA", (PAGE_W, used_h[p]), (0, 0, 0, 0)) for p in range(page_count)]
    native_pages = {
        zoom: [
            Image.new("RGBA", (PAGE_W, used_h[p]), (0, 0, 0, 0))
            for p in range(page_count)
        ]
        for zoom in NATIVE_ZOOM_LEVELS
    }
    for h, im in unique.items():
        page, x, y = placed[h]
        pages[page].paste(im, (x, y))
        for zoom in NATIVE_ZOOM_LEVELS:
            native_pages[zoom][page].paste(native_zoom_variant(im, zoom), (x, y))

    hashes_by_page: list[list[str]] = [[] for _ in range(page_count)]
    for h in unique:
        hashes_by_page[placed[h][0]].append(h)
    for lst in hashes_by_page:
        lst.sort(key=lambda key: (key not in base, key))

    rects = []
    rect_index: dict[str, int] = {}
    ranges = []
    for p, lst in enumerate(hashes_by_page):
        start = len(rects)
        for h in lst:
            im = unique[h]
            _page, x, y = placed[h]
            rect_index[h] = len(rects)
            rects.append((p, x, y, im.width, im.height))
        ranges.append((start, len(rects)))

    names = sorted((f, rect_index[name_to_hash[f]]) for f in files)

    lines = [
        "//! GENERADO por scripts/gen_tile_atlas.py — no editar a mano.\n"
        "//!\n"
        "//! Metadata del texture atlas de assets/opengfx/tiles. Las páginas\n"
        "//! (assets/opengfx/atlas/tiles_atlas_{p}.png) se regeneran con el\n"
        "//! script; este archivo se commitea para que el cliente compile la\n"
        "//! tabla de lookup sin leer los PNGs.\n"
        "#![cfg_attr(rustfmt, rustfmt_skip)]\n\n",
        f"pub(crate) const TILE_ATLAS_PAGE_COUNT: usize = {page_count};\n\n",
        "/// Dimensiones `(ancho, alto)` de cada página del atlas.\n"
        "pub(crate) static TILE_ATLAS_PAGE_SIZES: &[(u32, u32)] = &[\n",
    ]
    for p in range(page_count):
        lines.append(f"    ({PAGE_W}, {used_h[p]}),\n")
    lines.append("];\n\n")
    lines.append(
        "/// Rects únicos `(página, x, y, w, h)`, agrupados por página.\n"
        "pub(crate) static TILE_ATLAS_RECTS: &[(u16, u16, u16, u16, u16)] = &[\n"
    )
    for r in rects:
        lines.append(f"    ({r[0]}, {r[1]}, {r[2]}, {r[3]}, {r[4]}),\n")
    lines.append("];\n\n")
    lines.append(
        "/// Rango `[inicio, fin)` de `TILE_ATLAS_RECTS` por página.\n"
        "pub(crate) static TILE_ATLAS_PAGE_RANGES: &[(u32, u32)] = &[\n"
    )
    for a, b in ranges:
        lines.append(f"    ({a}, {b}),\n")
    lines.append("];\n\n")
    lines.append(
        "/// `(archivo, índice en TILE_ATLAS_RECTS)`, ordenado por nombre\n"
        "/// (apto para búsqueda binaria). Incluye aliases: varios nombres\n"
        "/// pueden apuntar al mismo rect.\n"
        "pub(crate) static TILE_ATLAS_NAMES: &[(&str, u32)] = &[\n"
    )
    for f, idx in names:
        lines.append(f'    ("{f}", {idx}),\n')
    lines.append("];\n")

    rs_text = "".join(lines)
    return rs_text, pages, native_pages, used_h, files, unique


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check",
        action="store_true",
        help="empaqueta en memoria y compara metadata + páginas versionadas (no escribe)",
    )
    args = parser.parse_args(argv)

    if not assets_available():
        if args.check:
            print(
                "SKIP: --check de tile_atlas requiere assets/opengfx/tiles/*.png",
                file=sys.stderr,
            )
            return 2
        raise SystemExit(f"No hay PNGs en {TILES_DIR}; corré descargar_graficos.sh")

    rs_text, pages, native_pages, used_h, files, unique = build_atlas()

    if args.check:
        current = OUT_RS.read_text(encoding="utf-8")
        problems: list[str] = []
        if current != rs_text:
            problems.append("tile_atlas_generated.rs no coincide con el generador")
        for p, expected in enumerate(pages):
            page_path = ATLAS_DIR / f"tiles_atlas_{p}.png"
            if not page_path.is_file():
                problems.append(f"falta {page_path.relative_to(ROOT)}")
                continue
            actual = Image.open(page_path).convert("RGBA")
            if actual.size != expected.size or actual.tobytes() != expected.tobytes():
                problems.append(f"{page_path.relative_to(ROOT)} no coincide píxel a píxel")
        for zoom, variant_pages in native_pages.items():
            for p, expected in enumerate(variant_pages):
                page_path = ATLAS_DIR / f"tiles_atlas_{p}_out{zoom}.png"
                if not page_path.is_file():
                    problems.append(f"falta {page_path.relative_to(ROOT)}")
                    continue
                actual = Image.open(page_path).convert("RGBA")
                if actual.size != expected.size or actual.tobytes() != expected.tobytes():
                    problems.append(
                        f"{page_path.relative_to(ROOT)} no coincide píxel a píxel"
                    )
        if problems:
            print(
                "DRIFT: " + "; ".join(problems) + ".",
                file=sys.stderr,
            )
            print("  Regenerá con: python3 scripts/gen_tile_atlas.py", file=sys.stderr)
            return 1
        print(
            f"OK: {OUT_RS.relative_to(ROOT)} y {len(pages)} página(s) coinciden "
            f"píxel a píxel ({len(files)} archivos)"
        )
        return 0

    ATLAS_DIR.mkdir(parents=True, exist_ok=True)
    for p, img in enumerate(pages):
        img.save(ATLAS_DIR / f"tiles_atlas_{p}.png", optimize=True)
    for zoom, variant_pages in native_pages.items():
        for p, img in enumerate(variant_pages):
            img.save(ATLAS_DIR / f"tiles_atlas_{p}_out{zoom}.png", optimize=True)
    OUT_RS.write_text(rs_text, encoding="utf-8")

    total = sum(im.width * im.height for im in unique.values())
    page_count = len(pages)
    print(
        f"atlas: {len(files)} archivos, {len(unique)} únicos, "
        f"{page_count} página(s) de {PAGE_W}px de ancho "
        f"(alturas {used_h}), ocupación {total / (PAGE_W * sum(used_h)):.0%}"
        f" + variantes nativas Out{','.join(map(str, NATIVE_ZOOM_LEVELS))}x"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
