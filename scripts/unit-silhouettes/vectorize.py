#!/usr/bin/env python3
"""Split unit-silhouette sheets into per-unit PNGs and/or trace those PNGs to SVG.

Usage (from repo root):

    python3 scripts/unit-silhouettes/vectorize.py --split
    python3 scripts/unit-silhouettes/vectorize.py

`--split` reads each `*-original.png` in this folder (labels are dropped by taking
only large ink blobs). Default traces each `{name}.png` into `client/src/units/icons/`.
"""

from __future__ import annotations

import argparse
import subprocess
import sys
from pathlib import Path

import cv2
import numpy as np
from PIL import Image

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
ICON_DIR = ROOT / "client" / "src" / "units" / "icons"
DEPS = HERE / ".deps"

# Each sheet is cropped top→bottom, left→right within a row.
SHEETS: list[tuple[str, list[str]]] = [
    (
        "original.png",
        [
            "infantry",
            "mechanized-infantry",
            "artillery",
            "tank",
            "antiaircraft-artillery",
        ],
    ),
    (
        "naval-original.png",
        [
            "submarine",
            "transport",
            "destroyer",
            "cruiser",
            "aircraft-carrier",
            "battleship",
        ],
    ),
    (
        "air-original.png",
        [
            "fighter",
            "tactical-bomber",
            "heavy-bomber",
        ],
    ),
]
UNIT_NAMES = [name for _sheet, names in SHEETS for name in names]
NAVAL_NAMES = frozenset(
    {
        "transport",
        "submarine",
        "destroyer",
        "cruiser",
        "aircraft-carrier",
        "battleship",
    }
)

CROP_PAD = 12
THRESHOLD = 128
# Letters on the sheet are ~100px; wheels are ~1800px. Scale with image area.
MIN_AREA_FRAC = 0.002
MERGE_GAP_FRAC = 0.04
TRACE_BORDER = 8
VIEWBOX_PAD = 2.0


def fmt(n: float) -> str:
    s = f"{n:.2f}".rstrip("0").rstrip(".")
    return s if s else "0"


def load_potrace_bitmap():
    if DEPS.is_dir() and str(DEPS) not in sys.path:
        sys.path.insert(0, str(DEPS))
    try:
        from potrace import Bitmap

        return Bitmap
    except ImportError:
        pass
    DEPS.mkdir(parents=True, exist_ok=True)
    subprocess.check_call(
        [sys.executable, "-m", "pip", "install", "--target", str(DEPS), "--no-deps", "potracer"],
    )
    if str(DEPS) not in sys.path:
        sys.path.insert(0, str(DEPS))
    from potrace import Bitmap

    return Bitmap


def boxes_near(a: tuple[int, int, int, int], b: tuple[int, int, int, int], gap: int) -> bool:
    ax1, ay1, aw, ah = a
    bx1, by1, bw, bh = b
    ax2, ay2 = ax1 + aw, ay1 + ah
    bx2, by2 = bx1 + bw, by1 + bh
    return not (ax2 + gap < bx1 or bx2 + gap < ax1 or ay2 + gap < by1 or by2 + gap < ay1)


def cluster_component_ids(
    items: list[tuple[int, tuple[int, int, int, int]]],
    gap: int,
) -> list[list[int]]:
    parent = list(range(len(items)))

    def find(i: int) -> int:
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    for i in range(len(items)):
        for j in range(i + 1, len(items)):
            a, b = items[i][1], items[j][1]
            if not boxes_near(a, b, gap):
                continue
            # Neighboring aircraft wing-tips can make AABBs almost touch while
            # the ink stays separate. Stacked parts of one unit (wheels, tracks)
            # overlap in x; side-by-side units do not.
            ax1, _ay1, aw, _ah = a
            bx1, _by1, bw, _bh = b
            if min(ax1 + aw, bx1 + bw) <= max(ax1, bx1):
                continue
            parent[find(i)] = find(j)
    groups: dict[int, list[int]] = {}
    for i in range(len(items)):
        groups.setdefault(find(i), []).append(items[i][0])
    return list(groups.values())


def layout_rows(clusters: list[dict], img_h: int) -> list[dict]:
    """Split units into rows at large gaps in centroid y, then sort each row by x."""
    if len(clusters) <= 1:
        return clusters
    ordered = sorted(clusters, key=lambda c: c["cy"])
    gaps = [ordered[i + 1]["cy"] - ordered[i]["cy"] for i in range(len(ordered) - 1)]
    median_gap = sorted(gaps)[len(gaps) // 2]
    threshold = max(img_h * 0.08, median_gap * 2.5)
    rows: list[list[dict]] = [[ordered[0]]]
    for i, gap in enumerate(gaps):
        if gap > threshold:
            rows.append([])
        rows[-1].append(ordered[i + 1])
    laid_out: list[dict] = []
    for row in rows:
        laid_out.extend(sorted(row, key=lambda c: c["cx"]))
    return laid_out


def curve_to_d(curve) -> str:
    start = curve.start_point
    parts = [f"M {fmt(start.x)} {fmt(start.y)}"]
    for segment in curve:
        ex, ey = segment.end_point.x, segment.end_point.y
        if segment.is_corner:
            cx, cy = segment.c.x, segment.c.y
            parts.append(f"L {fmt(cx)} {fmt(cy)} L {fmt(ex)} {fmt(ey)}")
        else:
            parts.append(
                f"C {fmt(segment.c1.x)} {fmt(segment.c1.y)} {fmt(segment.c2.x)} {fmt(segment.c2.y)} {fmt(ex)} {fmt(ey)}"
            )
    parts.append("Z")
    return " ".join(parts)


def path_bbox(path) -> tuple[float, float, float, float]:
    xs: list[float] = []
    ys: list[float] = []
    for curve in path:
        xs.append(curve.start_point.x)
        ys.append(curve.start_point.y)
        for segment in curve:
            xs.append(segment.end_point.x)
            ys.append(segment.end_point.y)
            if segment.is_corner:
                xs.append(segment.c.x)
                ys.append(segment.c.y)
            else:
                xs.extend([segment.c1.x, segment.c2.x])
                ys.extend([segment.c1.y, segment.c2.y])
    return min(xs), min(ys), max(xs), max(ys)


def write_svg(path, dest: Path, *, wide: bool = False) -> None:
    d = " ".join(curve_to_d(curve) for curve in path)
    minx, miny, maxx, maxy = path_bbox(path)
    x = minx - VIEWBOX_PAD
    y = miny - VIEWBOX_PAD
    w = (maxx - minx) + VIEWBOX_PAD * 2
    h = (maxy - miny) + VIEWBOX_PAD * 2
    # Land: square. Naval: 2:1, tall enough that the path contain-fits after centering.
    box_h = max(h, w / 2) if wide else max(w, h)
    box_w = 2 * box_h if wide else box_h
    x -= (box_w - w) / 2
    y -= (box_h - h) / 2
    dest.write_text(
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="{fmt(x)} {fmt(y)} {fmt(box_w)} {fmt(box_h)}">\n'
        f'  <path fill="currentColor" fill-rule="evenodd" d="{d}"/>\n'
        f"</svg>\n"
    )


def split_sheet(sheet_name: str, names: list[str]) -> None:
    src = HERE / sheet_name
    if not src.is_file():
        raise SystemExit(f"missing sheet image: {src}")
    rgba = np.array(Image.open(src).convert("RGBA"))
    h_img, w_img = rgba.shape[:2]
    gray = np.array(Image.fromarray(rgba).convert("L"))
    mask = (gray < THRESHOLD).astype(np.uint8) * 255
    min_area = max(500, int(w_img * h_img * MIN_AREA_FRAC))
    merge_gap = max(16, int(min(w_img, h_img) * MERGE_GAP_FRAC))

    n_labels, labels, stats, _ = cv2.connectedComponentsWithStats(mask, connectivity=8)
    items: list[tuple[int, tuple[int, int, int, int]]] = []
    for i in range(1, n_labels):
        x, y, w, h, area = stats[i]
        if area >= min_area:
            items.append((i, (int(x), int(y), int(w), int(h))))
    if not items:
        raise SystemExit(f"no ink blobs large enough to be units in {sheet_name}")

    clusters = []
    for ids in cluster_component_ids(items, merge_gap):
        xs, ys = [], []
        for i in ids:
            x, y, w, h, _ = stats[i]
            xs.extend([x, x + w])
            ys.extend([y, y + h])
        x1, y1, x2, y2 = min(xs), min(ys), max(xs), max(ys)
        clusters.append({"cx": (x1 + x2) / 2, "cy": (y1 + y2) / 2, "bbox": (x1, y1, x2, y2)})

    clusters = layout_rows(clusters, h_img)
    if len(clusters) != len(names):
        raise SystemExit(f"{sheet_name}: expected {len(names)} units, got {len(clusters)}")

    for i, (name, cluster) in enumerate(zip(names, clusters)):
        x1, y1, x2, y2 = cluster["bbox"]
        x1 = max(0, x1 - CROP_PAD)
        y1 = max(0, y1 - CROP_PAD)
        x2 = min(w_img, x2 + CROP_PAD)
        y2 = min(h_img, y2 + CROP_PAD)
        # Tight wing-tips sit inside CROP_PAD of the neighbor; don't ingest that ink.
        for j, other in enumerate(clusters):
            if i == j:
                continue
            ox1, oy1, ox2, oy2 = other["bbox"]
            if ox1 >= cluster["bbox"][2]:
                x2 = min(x2, ox1)
            if ox2 <= cluster["bbox"][0]:
                x1 = max(x1, ox2)
            if oy1 >= cluster["bbox"][3]:
                y2 = min(y2, oy1)
            if oy2 <= cluster["bbox"][1]:
                y1 = max(y1, oy2)
        crop = Image.fromarray(rgba[y1:y2, x1:x2])
        dest = HERE / f"{name}.png"
        crop.save(dest)
        print(f"wrote {dest.relative_to(ROOT)} ({crop.size[0]}×{crop.size[1]})")


def vectorize() -> None:
    Bitmap = load_potrace_bitmap()
    ICON_DIR.mkdir(parents=True, exist_ok=True)
    for name in UNIT_NAMES:
        src = HERE / f"{name}.png"
        if not src.is_file():
            raise SystemExit(f"missing {src.name}; run with --split first")
        gray = np.array(Image.open(src).convert("L"))
        ink = (gray < THRESHOLD).astype(np.uint8) * 255
        if int(ink.sum()) == 0:
            raise SystemExit(f"{src.name} has no ink to trace")
        padded = cv2.copyMakeBorder(
            ink, TRACE_BORDER, TRACE_BORDER, TRACE_BORDER, TRACE_BORDER, cv2.BORDER_CONSTANT, value=0
        )
        luma = Image.fromarray(255 - padded).convert("L")
        traced = Bitmap(luma).trace(turdsize=2, alphamax=1.0, opticurve=True, opttolerance=0.2)
        if not traced:
            raise SystemExit(f"no paths traced for {name}")
        dest = ICON_DIR / f"{name}.svg"
        write_svg(traced, dest, wide=name in NAVAL_NAMES)
        print(f"{name}: {len(traced)} curves -> {dest.relative_to(ROOT)}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--split", action="store_true", help="crop *-original.png sheets into per-unit PNGs")
    parser.add_argument("--vectorize", action="store_true", help="trace per-unit PNGs to SVG (default)")
    args = parser.parse_args()
    do_split = args.split
    do_vectorize = args.vectorize or not args.split
    if do_split:
        for sheet_name, names in SHEETS:
            split_sheet(sheet_name, names)
    if do_vectorize:
        vectorize()


if __name__ == "__main__":
    main()
