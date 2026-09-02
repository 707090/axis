#!/usr/bin/env python3
"""Apply board territory calibration offsets to the ruleset SVG and geometry labels.

Use this after dragging territories in the client board UI and copying the
`offsets` array from the browser console.

## Enable drag calibration in the client

1. Open `client/src/board/Board.tsx`.
2. Set `TERRITORY_DRAG_CALIBRATION_ENABLED` to `true`.
3. Reload the app. Territories can be dragged; the whole overlay moves when
   dragging the map background. Offsets are logged to the console on every
   change as `offsets [...]`.
4. Copy the final `offsets` JSON array from the console.
5. Set `TERRITORY_DRAG_CALIBRATION_ENABLED` back to `false` when finished.

## Apply offsets

The ruleset SVG and JSON under `server/config/` are hard-linked to
`client/src/data/aa_1942.svg` and `client/src/data/aa_1942.json`. This script
updates each pair once via the server paths only.

From a JSON file:

    python3 scripts/apply_board_offsets.py offsets.json

From stdin (paste the array, then Ctrl-D):

    python3 scripts/apply_board_offsets.py

From a shell variable:

    python3 scripts/apply_board_offsets.py <<< '[[0,1.0,2.0],["overlay",0,0]]'

## Offset format

Console output is a JSON array of `[id, dx, dy]` entries in SVG viewBox units
(1024×667). Territory ids are numbers; the last entry may be
`["overlay", dx, dy]` for whole-layer shifts (ignored by this script).

Only non-zero `dx`/`dy` pairs are applied. Each run adds deltas to the current
path coordinates and `ruleset.geometry.labels` positions.

## Example workflow

1. Enable drag calibration in `Board.tsx` and reload.
2. Drag misaligned territories over the board image.
3. Copy the last `offsets` line from the devtools console.
4. Save it to `offsets.json` (just the JSON array).
5. Disable drag calibration in `Board.tsx`.
6. Run this script on `offsets.json`.
7. Reload the app and verify alignment. Repeat if needed.
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SVG_PATH = ROOT / "server/config/aa_1942.svg"
JSON_PATH = ROOT / "server/config/aa_1942.json"

NUM_RE = re.compile(r"-?\d+(?:\.\d+)?")


def shift_path(d: str, dx: float, dy: float) -> str:
    nums = [float(n) for n in NUM_RE.findall(d)]
    if len(nums) % 2 != 0:
        raise ValueError(f"Odd coordinate count in path: {d!r}")

    shifted: list[float] = []
    for i in range(0, len(nums), 2):
        shifted.append(round(nums[i] + dx, 2))
        shifted.append(round(nums[i + 1] + dy, 2))

    it = iter(shifted)
    parts = re.split(r"([MLZ])", d)
    out: list[str] = []
    for part in parts:
        if part in ("M", "L", "Z"):
            out.append(part)
        elif part.strip():
            pairs: list[str] = []
            count = len(NUM_RE.findall(part)) // 2
            for _ in range(count):
                x = next(it)
                y = next(it)
                pairs.append(f"{x:.2f} {y:.2f}")
            out.append(" " + " ".join(pairs) + " ")
    return "".join(out).strip()


def parse_offsets(raw: str) -> dict[int, tuple[float, float]]:
    entries = json.loads(raw)
    offsets: dict[int, tuple[float, float]] = {}
    for entry in entries:
        if entry[0] == "overlay":
            continue
        territory_id, dx, dy = entry
        if dx != 0 or dy != 0:
            offsets[int(territory_id)] = (dx, dy)
    return offsets


def apply_offsets(offsets: dict[int, tuple[float, float]]) -> None:
    if not offsets:
        print("No non-zero offsets to apply.")
        return

    text = SVG_PATH.read_text()
    for territory_id in sorted(offsets):
        dx, dy = offsets[territory_id]
        pattern = rf'(<path id="t-{territory_id}"[^>]* d=")([^"]+)(")'
        match = re.search(pattern, text)
        if not match:
            raise RuntimeError(f"Missing territory {territory_id} in {SVG_PATH}")
        new_d = shift_path(match.group(2), dx, dy)
        text = text[: match.start(2)] + new_d + text[match.end(2) :]
    SVG_PATH.write_text(text)

    data = json.loads(JSON_PATH.read_text())
    labels = data["ruleset"]["geometry"]["labels"]
    for territory_id, (dx, dy) in offsets.items():
        x, y = labels[territory_id]
        labels[territory_id] = [round(x + dx, 2), round(y + dy, 2)]
    JSON_PATH.write_text(json.dumps(data, indent=2) + "\n")

    print(f"Applied {len(offsets)} territory offset(s) to:")
    print(f"  {SVG_PATH}")
    print(f"  {JSON_PATH}")


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Apply board territory calibration offsets to aa_1942.svg/json.",
    )
    parser.add_argument(
        "offsets_file",
        nargs="?",
        help="JSON file containing the offsets array (default: read stdin)",
    )
    args = parser.parse_args()

    if args.offsets_file:
        raw = Path(args.offsets_file).read_text()
    elif not sys.stdin.isatty():
        raw = sys.stdin.read()
    else:
        parser.error("Provide an offsets JSON file or pipe offsets on stdin.")

    offsets = parse_offsets(raw)
    apply_offsets(offsets)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
