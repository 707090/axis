# Unit silhouettes

Turn labeled silhouette **sheets** into per-unit PNGs, then into SVGs used by board chips and unit lists.

All commands below are from the **repo root**.

```bash
python3 scripts/unit-silhouettes/vectorize.py --split
python3 scripts/unit-silhouettes/vectorize.py
```

`--split` only crops masters into `{name}.png`. No flags (or `--vectorize`) traces those PNGs into `client/src/data/`. Both:

```bash
python3 scripts/unit-silhouettes/vectorize.py --split --vectorize
```

Needs system **Python 3** with **OpenCV**, **NumPy**, and **Pillow**. The first vectorize run installs a local copy of **potracer** into `.deps/` (gitignored; `--no-deps` so it uses the system NumPy).

## Layout

| File | Role |
| --- | --- |
| `vectorize.py` | Split + potrace |
| `original.png` | Land sheet (master) |
| `naval-original.png` | Naval sheet (master) |
| `air-original.png` | Air sheet (master) |
| `{unit}.png` | One unit, labels stripped |
| `.deps/` | Local potracer (not committed) |

Masters are kept. Crops are the source of truth for tracing — vectorize does **not** re-cluster the sheet.

Client SVGs live in `client/src/data/`. The bake script maps catalog names onto those files and writes `aspect`, `view_box`, and `path` into the playtime geometry catalog. Board chips read that catalog.

## Process we ran

1. Drop a labeled black-on-white sheet into this folder as `*-original.png`.
2. Add a `SHEETS` entry in `vectorize.py`: filename plus unit names in **top→bottom, left→right within each row**.
3. `--split` finds large ink blobs (caption letters are ignored), merges nearby parts of the **same** unit (wheels, tracks), groups rows by vertical gaps, and writes `{name}.png` with a small pad that stops at the neighbor’s box.
4. Default run traces each crop with potrace (`fill="currentColor"`, even-odd holes).
5. Land and air SVGs get a **square** viewBox. Naval SVGs get a **2:1** viewBox (same height as land, twice the width).
6. Map catalog names in `UNIT_SYMBOLS` in the bake script. Names that are not in 1942 2e yet stay as SVG files in `src/data/` until a catalog id exists.

Sheets we processed:

| Master | Grid | Units (order) |
| --- | --- | --- |
| `original.png` | 3 on top, 2 below | infantry, mechanized-infantry, artillery, tank, antiaircraft-artillery |
| `naval-original.png` | 3 rows × 2 | submarine, transport, destroyer, cruiser, aircraft-carrier, battleship |
| `air-original.png` | 1 row × 3 | fighter, tactical-bomber, heavy-bomber |

## Catalog mapping

| Catalog name | SVG | Slot |
| --- | --- | --- |
| Infantry | `infantry.svg` | 1:1 |
| Artillery | `artillery.svg` | 1:1 |
| Tank | `tank.svg` | 1:1 |
| Antiaircraft Artillery | `antiaircraft-artillery.svg` | 1:1 |
| Mechanized Infantry | `mechanized-infantry.svg` | 1:1 (not in 1942 2e) |
| Fighter | `fighter.svg` | 1:1 |
| Bomber | `heavy-bomber.svg` | 1:1 (1942 2e four-engine) |
| Tactical Bomber | `tactical-bomber.svg` | 1:1 (not in 1942 2e) |
| Transport | `transport.svg` | 2:1 |
| Submarine | `submarine.svg` | 2:1 |
| Destroyer | `destroyer.svg` | 2:1 |
| Cruiser | `cruiser.svg` | 2:1 |
| Aircraft Carrier | `aircraft-carrier.svg` | 2:1 |
| Battleship | `battleship.svg` | 2:1 |

After adding a name, register it in `UNIT_SYMBOLS` in the bake script and, if it is naval, in `NAVAL_NAMES` in `vectorize.py`.

## Adding another sheet

1. Save the labeled PNG here as `{domain}-original.png`.
2. Append `(filename, [names…])` to `SHEETS`. Names must match the reading order above.
3. If the units are ships, add those names to `NAVAL_NAMES`.
4. Run `--split --vectorize` and check the crops (no captions, no neighbor ink).
5. Add the catalog name to `UNIT_SYMBOLS` in `client/scripts/bake-territory-outlines.mjs` and re-bake.

## Split behavior (when crops look wrong)

- **Captions** are small; they are dropped by area (`MIN_AREA_FRAC`).
- **Wheels / tracks** merge only when boxes are close **and overlap in x**. Side-by-side aircraft whose wing-tips almost touch are **not** merged (that was required for the air sheet).
- **Rows** split on a large gap in centroid *y*, then each row is sorted by *x*.
- Crop padding is clipped so it cannot include the next unit’s bounding box.

`naval-original-alternate.png` is an extra master that is **not** in `SHEETS`; `--split` ignores it until you add an entry.
