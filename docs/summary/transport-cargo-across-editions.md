# Transport and carrier cargo rules across A&A editions

Scott asked how transport and aircraft-carrier capacity and composition rules differ across published Axis & Allies board games (retail editions, not custom scenarios). The goal was to inform how the Axis engine should model cargo abilities beyond a flat `capacity` field—whether other units can carry cargo, and whether constraints ever differ from the common “1 infantry + 1 land” transport and “2 fighters” carrier patterns.

## Transport capacity by edition

| Edition | Transport capacity |
|---|---|
| Nova Games (1981) | Any **2 land units** (industrial complexes never loadable) |
| Classic (1984 MB) | **2 infantry** OR **1** other land unit |
| Classic 2nd Ed (1986) | **2 inf** OR **1 armor** OR **1 AA gun** (three exclusive choices) |
| Europe / Pacific (1999–2001) | **1 armor** OR **2 other land units** (not 2 armor) |
| Revised (2004) → 1941 / 1942 / 50th Anniv. | **1 infantry + 1 other land unit** |
| Global / Europe / Pacific 1940 | Same as Revised; mechanized infantry counts as the “other land unit” |
| 1914 | **2 land units and/or fighters** — no slot-pairing rule |
| Guadalcanal | **2 slots**, each = 1 land unit **or** 1 supply token |
| Battle of the Bulge | **Trucks**: 6 spaces for infantry, artillery, and/or supply (no tanks) |
| D-Day | Abstract beachhead reinforcement capacity, not transport pieces |

**1914** is a major outlier: there are **no aircraft carriers**, and **fighters ride transports** alongside land units.

**Guadalcanal** uses flat 2-slot capacity without the infantry-plus-one pattern.

## Carrier (ACC) constraints

Carriers are **not** “any aircraft” in any edition:

| Edition | Carrier capacity |
|---|---|
| Classic through 1942 / 50th Anniv. | **2 fighters only** |
| 1940 family (Europe, Pacific, Global) | **2 air units**: fighters **or tactical bombers** |
| Guadalcanal | **2 fighters only** (explicit: no bombers) |
| 1914 | **No carriers** |

**Strategic bombers never land on carriers** in official rules. The closest to “any aircraft” is the 1940 fighter + tactical bomber mix, still capped at 2.

Historical note: in the **Nova Games edition**, defending bombers on a carrier were cargo (lost with the carrier). That disappeared in later rules.

## Other units that carry cargo

1. **Japanese destroyers** — Pacific and Revised (optional “Tokyo Express”): carry **1 infantry**.
2. **Destroyers (both sides)** — Guadalcanal: **1 land unit or supply token**.
3. **Trucks** — Battle of the Bulge: **6 cargo spaces** for infantry, artillery, and/or supply. Tanks cannot ride trucks.
4. **Transports as fighter carriers** — 1914 only.
5. **Bombers carrying infantry** — some Classic 3rd-edition printings; not in the main Global/Revised line.

Industrial complexes are never transportable in any edition.

## Other carrying-adjacent rules

- **Pacific**: Chinese infantry cannot load transports.
- **Cargo behavior**: on most transports/destroyers, cargo dies with the ship; on **Guadalcanal carriers**, fighters **survive** a carrier hit and must find a new landing spot.
- **Guadalcanal**: load-before-move only.

## Implications for Axis

Official rules use several patterns, not a single `capacity: N`:

1. **Flat capacity** — Guadalcanal, 1914, Nova (“any 2”).
2. **Slot/composition rules** — Revised+ (“1 inf + 1 land”), Classic (“2 inf OR 1 other”), Europe/Pacific (“1 armor OR 2 non-armor”).
3. **Type-restricted carriers** — fighters only vs fighters + tactical bombers.
4. **Multiple carrier unit types** — transport, ACC, destroyer-as-transport, truck.
5. **Non-unit cargo** — Guadalcanal/Bulge supply tokens.

This research led to the **unit-id layout/slot `Cargo` ability** design: `layouts` (OR) of `slots` (AND) with `Include`/`Exclude` unit-id filters, count-partitioning over `UnitStacks`, and contextual load rules deferred to backlog.
