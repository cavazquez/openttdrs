#!/usr/bin/env python3
"""Regresión del recorte de suelo rocoso en OpenGFX 8bpp y OpenGFX2 32bpp."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from PIL import Image

import crop_clear_land_sprites as generator
import audit_sp3_assets as audit
from gen_field_draw_data import parse_fence_mods


SPRITES = ((4023, "terrain_rocky_1_00.png"), (4024, "terrain_rocky_1_01.png"))
WATER_SPRITES = tuple(
    (generator.WATER_BASE + offset, f"terrain_water_{offset:02}.png")
    for offset in range(19)
)


def nfo_rows(mode: str, prefix: str, sprites: tuple[tuple[int, str], ...]) -> str:
    lines: list[str] = []
    for index, (sprite_id, _name) in enumerate(sprites):
        lines.append(
            f"{sprite_id} {prefix}00.png 8bpp {index * 2} 0 2 1 {-index - 7} {-index - 8} normal\n"
        )
        if mode == "32bpp":
            lines.append(
                f"    | {prefix}00.32.png 32bpp {index * 3} 0 3 2 {-index - 17} {-index - 18} normal\n"
            )
            lines.append(f"    | {prefix}00.32.png 32bpp 0 3 12 8 -99 -99 zi4\n")
    return "".join(lines)


class ClearLandSpriteVariantsTest(unittest.TestCase):
    def test_slope_array_preserves_all_valid_fence_offsets(self):
        for size, prefix, suffix in ((31, "SlopeIndexArray<uint8_t>", ""), (32, "uint8_t", "[32]")):
            text = ""
            expected = {}
            for index, side in enumerate(("sw", "se", "ne", "nw")):
                values = [(index + i) % 6 for i in range(size)]
                body = ", ".join(map(str, values))
                text += f"{prefix} _fence_mod_by_tileh_{side}{suffix} = {{{body},}};\n"
                expected[side] = values if size == 32 else values + [values[0]]
            self.assertEqual(parse_fence_mods(text), expected)
            with self.assertRaises(SystemExit):
                parse_fence_mods(text.replace("0, ", "", 1))

    def make_repo(self, mode: str, sprites_to_crop: tuple[tuple[int, str], ...]) -> Path:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        repo = Path(temporary.name)
        opengfx = repo / "assets" / "opengfx"
        opengfx.mkdir(parents=True)
        (opengfx / ".graphics_mode").write_text(mode, encoding="utf-8")
        sprites = (
            opengfx / "opengfx-8.0" / "sprites"
            if mode == "8bpp"
            else opengfx / "opengfx2-32ez" / "sprites"
        )
        sprites.mkdir(parents=True)
        prefix = "ogfx1_base" if mode == "8bpp" else "ogfx21_base_32ez"
        (sprites / f"{prefix}.nfo").write_text(
            nfo_rows(mode, prefix, sprites_to_crop), encoding="utf-8"
        )

        image8 = Image.new("RGBA", (len(sprites_to_crop) * 2, 1), (0, 0, 0, 0))
        for index in range(len(sprites_to_crop)):
            image8.paste((index + 8, 20, 30, 255), (index * 2, 0, index * 2 + 2, 1))
        image8.save(sprites / f"{prefix}00.png")
        if mode == "32bpp":
            image32 = Image.new("RGBA", (len(sprites_to_crop) * 3, 11), (0, 0, 0, 0))
            for index in range(len(sprites_to_crop)):
                image32.paste(
                    (index + 32, 120, 130, 255),
                    (index * 3, 0, index * 3 + 3, 2),
                )
            image32.save(sprites / f"{prefix}00.32.png")
        return repo

    def test_rocky_crops_use_the_active_normal_variant(self) -> None:
        original = generator.SPRITES
        self.addCleanup(setattr, generator, "SPRITES", original)
        generator.SPRITES = SPRITES
        for mode, expected_size, expected_pixel in (
            ("8bpp", (2, 1), (8, 20, 30, 255)),
            ("32bpp", (3, 2), (32, 120, 130, 255)),
        ):
            repo = self.make_repo(mode, SPRITES)
            count, failures = generator.crop_clear_land_sprites(repo, force=True)
            self.assertEqual(count, len(SPRITES), mode)
            self.assertEqual(failures, [], mode)
            for index, (_sprite_id, name) in enumerate(SPRITES):
                with Image.open(repo / "assets" / "opengfx" / "tiles" / name) as crop:
                    self.assertEqual(crop.size, expected_size, f"{mode} {name}")
                    self.assertEqual(
                        crop.convert("RGBA").getpixel((0, 0)),
                        (index + expected_pixel[0], expected_pixel[1], expected_pixel[2], 255),
                        f"{mode} {name}",
                    )

    def test_void_water_crops_use_the_active_normal_variant(self) -> None:
        original = generator.SPRITES
        self.addCleanup(setattr, generator, "SPRITES", original)
        generator.SPRITES = WATER_SPRITES
        for mode, expected_size, expected_pixel in (
            ("8bpp", (2, 1), (8, 20, 30, 255)),
            ("32bpp", (3, 2), (32, 120, 130, 255)),
        ):
            repo = self.make_repo(mode, WATER_SPRITES)
            count, failures = generator.crop_clear_land_sprites(repo, force=True)
            self.assertEqual(count, len(WATER_SPRITES), mode)
            self.assertEqual(failures, [], mode)
            for index, (_sprite_id, name) in enumerate(WATER_SPRITES):
                with Image.open(repo / "assets" / "opengfx" / "tiles" / name) as crop:
                    self.assertEqual(crop.size, expected_size, f"{mode} {name}")
                    self.assertEqual(
                        crop.convert("RGBA").getpixel((0, 0)),
                        (index + expected_pixel[0], expected_pixel[1], expected_pixel[2], 255),
                        f"{mode} {name}",
                    )

    def test_void_transparent_slope_entries_are_not_download_placeholders(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            png = Path(temporary) / "sprite.png"
            Image.new("RGBA", (1, 1), (0, 0, 0, 0)).save(png)
            self.assertFalse(
                audit.is_placeholder(
                    png, "assets/opengfx/tiles/terrain_water_15.png"
                )
            )
            self.assertFalse(
                audit.is_placeholder(
                    png, "assets/opengfx/tiles/terrain_water_17.png"
                )
            )
            self.assertTrue(
                audit.is_placeholder(
                    png, "assets/opengfx/tiles/terrain_water_00.png"
                )
            )


if __name__ == "__main__":
    unittest.main()
