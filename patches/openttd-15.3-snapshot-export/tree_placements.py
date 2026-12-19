"""Insert the placement hooks shared by the 15.3 and 16.0 tree probes."""

from pathlib import Path


def integrate_tree_placements(dest: Path) -> None:
    tree_cmd = dest / "src" / "tree_cmd.cpp"
    text = tree_cmd.read_text(encoding="utf-8")
    if '#include "snapshot_export.h"' not in text:
        anchor = '#include "stdafx.h"\n'
        if anchor not in text:
            raise SystemExit("no encuentro include stdafx.h en tree_cmd.cpp")
        text = text.replace(anchor, anchor + '#include "snapshot_export.h"\n', 1)
    legacy_trace = "\t\tOpenttdrsTraceTreePlacement(static_cast<uint32_t>(TileX(tile)), static_cast<uint32_t>(TileY(tile)), r);\n"
    text = text.replace(legacy_trace, "", 1)
    if 'OpenttdrsTraceTreePlacement("group"' not in text:
        group_marker = (
            "\t\t\tif (!CanPlantTreesOnTile(cur_tile, true)) continue;\n"
            "\t\t\tif (!IsPointInStarShapedPolygon(x, y, grove)) continue;\n"
            "\n"
            "\t\t\tPlaceTree(cur_tile, r);\n"
        )
        group_replacement = (
            "\t\t\tif (!CanPlantTreesOnTile(cur_tile, true)) continue;\n"
            "\t\t\tif (!IsPointInStarShapedPolygon(x, y, grove)) continue;\n"
            "\n"
            "\t\t\tOpenttdrsTraceTreePlacement(\"group\", static_cast<uint32_t>(TileX(cur_tile)), static_cast<uint32_t>(TileY(cur_tile)), r,\n"
            "\t\t\t\tstatic_cast<uint32_t>(TileX(center_tile)), static_cast<uint32_t>(TileY(center_tile)), true);\n"
            "\t\t\tPlaceTree(cur_tile, r);\n"
        )
        if group_marker not in text:
            raise SystemExit("no encuentro colocación de grupo en tree_cmd.cpp")
        text = text.replace(group_marker, group_replacement, 1)

        same_height_marker = "\t\t/* Place one tree and quit */\n\t\tPlaceTree(cur_tile, r);\n"
        same_height_replacement = (
            "\t\t/* Place one tree and quit */\n"
            "\t\tOpenttdrsTraceTreePlacement(\"same_height\", static_cast<uint32_t>(TileX(cur_tile)), static_cast<uint32_t>(TileY(cur_tile)), r,\n"
            "\t\t\tstatic_cast<uint32_t>(TileX(tile)), static_cast<uint32_t>(TileY(tile)), true);\n"
            "\t\tPlaceTree(cur_tile, r);\n"
        )
        if same_height_marker not in text:
            raise SystemExit("no encuentro colocación misma altura en tree_cmd.cpp")
        text = text.replace(same_height_marker, same_height_replacement, 1)

        random_marker = "\t\tif (CanPlantTreesOnTile(tile, true)) {\n\t\t\tPlaceTree(tile, r);\n"
        random_replacement = (
            "\t\tif (CanPlantTreesOnTile(tile, true)) {\n"
            "\t\t\tOpenttdrsTraceTreePlacement(\"random\", static_cast<uint32_t>(TileX(tile)), static_cast<uint32_t>(TileY(tile)), r, 0, 0, false);\n"
            "\t\t\tPlaceTree(tile, r);\n"
        )
        if random_marker not in text:
            raise SystemExit("no encuentro colocación aleatoria en tree_cmd.cpp")
        text = text.replace(random_marker, random_replacement, 1)
        print("tree_cmd: traza de colocaciones GenerateTrees")
    else:
        print("tree_cmd: traza de colocaciones ya presente")
    if 'OpenttdrsTraceTreePlacement("rainforest"' not in text:
        markers = [
            f"\t\t\tif (GetTropicZone(tile) == {zone} && CanPlantTreesOnTile(tile, false)) {{\n"
            "\t\t\t\tPlaceTree(tile, r);\n"
            "\t\t\t}\n"
            for zone in ("TROPICZONE_RAINFOREST", "TropicZone::Rainforest")
        ]
        if sum(text.count(marker) for marker in markers) != 1:
            raise SystemExit("se esperaba una única colocación rainforest en tree_cmd.cpp")
        marker = next(marker for marker in markers if marker in text)
        hook = (
            'OpenttdrsTraceTreePlacement("rainforest", static_cast<uint32_t>(TileX(tile)), '
            'static_cast<uint32_t>(TileY(tile)), r, 0, 0, false);\n\t\t\t\t'
        )
        text = text.replace(marker, marker.replace("PlaceTree(tile, r);", hook + "PlaceTree(tile, r);"), 1)
        print("tree_cmd: traza de pase rainforest")
    else:
        print("tree_cmd: traza de pase rainforest ya presente")
    tree_cmd.write_text(text, encoding="utf-8")
