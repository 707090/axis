# Edition-specific structure catalogs

## Problem

Only `aa_1942.json` defines a structure catalog (`Industrial Complex`) and starting IC placements. Other A&A editions use different structure types and setup patterns.

## Why deferred

1942 2e is the active ruleset; other editions are reference-only until those rulesets are authored.

## Suggested approach

| Edition | Catalog entries | Notes |
|---|---|---|
| 1940 Europe/Pacific/Global | Minor IC, Major IC, Air Base, Naval Base | Requires [`structure-1940-abilities.md`](structure-1940-abilities.md) |
| 1914 | Naval Base | Theater-specific |
| Guadalcanal | Airfield | Per-slot control can diverge from island control — see [`structure-ownership-by-edition.md`](../summary/structure-ownership-by-edition.md) |
| D-Day | Blockhouse | Combat units, not territory fixtures — see research summary |
| North Africa | Land Mine, Sea Mine | Hazards / power-owned tokens, not territory-keyed structures — see research summary |

Author per-edition `structures` arrays and `structure_setup` in ruleset JSON. Document which backlog items each edition needs before gameplay logic is complete.

## File references

- [`server/config/aa_1942.json`](../../server/config/aa_1942.json) — reference 1942 catalog + setup
- [`server/config/tiny.json`](../../server/config/tiny.json) — empty structures pattern
- [`openapi/schemas/domain/Structure.yaml`](../../openapi/schemas/domain/Structure.yaml)
