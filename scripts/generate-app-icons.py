#!/usr/bin/env python3
"""Rasterize client/public/favicon.svg into PWA / install icon PNGs.

Usage (from repo root):

    python3 scripts/generate-app-icons.py

Writes (under client/public/):

    icon-192.png
    icon-512.png
    icon-maskable-192.png
    icon-maskable-512.png
    apple-touch-icon.png   (180×180, opaque)

Needs system Python 3 with PyGObject Rsvg + cairo:

    gir1.2-rsvg-2.0, python3-gi, python3-cairo
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

import cairo
import gi

gi.require_version("Rsvg", "2.0")
from gi.repository import Rsvg  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
PUBLIC = ROOT / "client" / "public"
DEFAULT_SVG = PUBLIC / "favicon.svg"

# Match client/src/index.css page background; glyph fill in favicon.svg is #1a1a1a.
BG_RGB = (232 / 255, 235 / 255, 227 / 255)  # #e8ebe3

# Maskable safe zone is the central 80% → 10% padding on each side.
MASKABLE_PAD_FRAC = 0.10
# Slight inset for "any" / apple-touch so the silhouette is not edge-clipped.
ANY_PAD_FRAC = 0.06

SIZES = [
    ("icon-192.png", 192, ANY_PAD_FRAC, True),
    ("icon-512.png", 512, ANY_PAD_FRAC, True),
    ("icon-maskable-192.png", 192, MASKABLE_PAD_FRAC, True),
    ("icon-maskable-512.png", 512, MASKABLE_PAD_FRAC, True),
    ("apple-touch-icon.png", 180, ANY_PAD_FRAC, True),
]


def viewbox(handle: Rsvg.Handle) -> Rsvg.Rectangle:
    dim = handle.get_intrinsic_dimensions()
    if not dim.out_has_viewbox:
        raise SystemExit("favicon.svg has no viewBox; add one before regenerating icons")
    return dim.out_viewbox


def render_png(
    handle: Rsvg.Handle,
    vb: Rsvg.Rectangle,
    *,
    size: int,
    pad_frac: float,
    opaque_bg: bool,
    dest: Path,
) -> None:
    surface = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
    ctx = cairo.Context(surface)
    if opaque_bg:
        ctx.set_source_rgb(*BG_RGB)
        ctx.paint()

    content = size * (1.0 - 2.0 * pad_frac)
    ox = size * pad_frac
    oy = size * pad_frac
    scale = content / max(vb.width, vb.height)
    draw_w = vb.width * scale
    draw_h = vb.height * scale
    x0 = ox + (content - draw_w) / 2.0
    y0 = oy + (content - draw_h) / 2.0

    ctx.translate(x0, y0)
    ctx.scale(scale, scale)
    ctx.translate(-vb.x, -vb.y)

    viewport = Rsvg.Rectangle()
    viewport.x = vb.x
    viewport.y = vb.y
    viewport.width = vb.width
    viewport.height = vb.height
    if not handle.render_document(ctx, viewport):
        raise SystemExit(f"rsvg failed to render into {dest.name}")

    dest.parent.mkdir(parents=True, exist_ok=True)
    surface.write_to_png(str(dest))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument(
        "--svg",
        type=Path,
        default=DEFAULT_SVG,
        help=f"source SVG (default: {DEFAULT_SVG.relative_to(ROOT)})",
    )
    parser.add_argument(
        "--out-dir",
        type=Path,
        default=PUBLIC,
        help=f"output directory (default: {PUBLIC.relative_to(ROOT)})",
    )
    args = parser.parse_args()

    svg = args.svg.resolve()
    out_dir = args.out_dir.resolve()
    if not svg.is_file():
        print(f"error: SVG not found: {svg}", file=sys.stderr)
        return 1

    handle = Rsvg.Handle.new_from_file(str(svg))
    if handle is None:
        print(f"error: could not load SVG: {svg}", file=sys.stderr)
        return 1
    vb = viewbox(handle)

    for name, size, pad, opaque in SIZES:
        dest = out_dir / name
        render_png(handle, vb, size=size, pad_frac=pad, opaque_bg=opaque, dest=dest)
        print(f"wrote {dest.relative_to(ROOT)} ({size}×{size})")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
