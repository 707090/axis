#!/usr/bin/env python3
"""Generate OpenAPI YAML for play-action error enums (one file per variant + union roots)."""

from __future__ import annotations

import os
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1] / "openapi" / "schemas" / "domain" / "errors"
REF_TERRITORY = "../../game_config/catalogs/TerritoryId.yaml"
REF_UNIT = "../../game_config/catalogs/UnitId.yaml"
REF_STRUCTURE = "../../game_config/catalogs/StructureId.yaml"
REF_POWER = "../../game_config/catalogs/PowerId.yaml"
REF_ALLIANCE = "../../game_config/catalogs/AllianceId.yaml"
REF_BATTLE_KIND = "../BattleKind.yaml"
REF_TURN_PHASE = "../TurnPhase.yaml"
REF_STRUCTURE_REPAIR = "./StructureRepairReason.yaml"
REF_TERRITORY_KEY_CTX = "./TerritoryKeyContext.yaml"
REF_BOARD_LAYER = "../BoardLayer.yaml"


def ref(path: str) -> str:
    return f"    $ref: '{path}'"


def u16(name: str) -> list[str]:
    return [
        f"  {name}:",
        "    type: integer",
        "    format: uint16",
    ]


def string_field(name: str) -> list[str]:
    return [f"  {name}:", "    type: string"]


def id_field(name: str, ref_path: str) -> list[str]:
    return [f"  {name}:", ref(ref_path)]


def nullable_id_field(name: str, ref_path: str) -> list[str]:
    return [f"  {name}:", "    nullable: true", ref(ref_path)]


def write_variant(enum_name: str, variant: str, fields: list[tuple[str, str]]) -> None:
    """fields: list of (field_name, type) where type is territory|unit|structure|power|alliance|u16|string|battle_kind|structure_repair|territory_key_ctx|nullable_territory|board_layer"""
    path = ROOT / f"{enum_name}{variant}.yaml"
    prop_names = [f[0] for f in fields if f[1] != "nullable_territory"]
    required = ["kind", *prop_names]
    lines = [
        "type: object",
        "required: [" + ", ".join(required) + "]",
    ]
    lines.extend(
        [
            "additionalProperties: false",
            "properties:",
            "  kind:",
            "    type: string",
            f"    enum: [{variant}]",
        ]
    )
    for fname, ftype in fields:
        if ftype == "territory":
            lines.extend(id_field(fname, REF_TERRITORY))
        elif ftype == "nullable_territory":
            lines.extend(nullable_id_field(fname, REF_TERRITORY))
        elif ftype == "unit":
            lines.extend(id_field(fname, REF_UNIT))
        elif ftype == "structure":
            lines.extend(id_field(fname, REF_STRUCTURE))
        elif ftype == "power":
            lines.extend(id_field(fname, REF_POWER))
        elif ftype == "alliance":
            lines.extend(id_field(fname, REF_ALLIANCE))
        elif ftype == "u16":
            lines.extend(u16(fname))
        elif ftype == "string":
            lines.extend(string_field(fname))
        elif ftype == "battle_kind":
            lines.extend(id_field(fname, REF_BATTLE_KIND))
        elif ftype == "structure_repair":
            lines.extend(id_field(fname, REF_STRUCTURE_REPAIR))
        elif ftype == "territory_key_ctx":
            lines.extend(id_field(fname, REF_TERRITORY_KEY_CTX))
        elif ftype == "board_layer":
            lines.extend(id_field(fname, REF_BOARD_LAYER))
        else:
            raise ValueError(ftype)
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def write_union(enum_name: str, variants: list[str], wrapped: str | None = None) -> None:
    path = ROOT / f"{enum_name}.yaml"
    lines = ["oneOf:"]
    mapping = []
    for v in variants:
        ref_file = f"./{enum_name}{v}.yaml"
        lines.append(f"  - $ref: '{ref_file}'")
        mapping.append(f"    {v}: '{ref_file}'")
    lines.append("discriminator:")
    lines.append("  propertyName: kind")
    lines.append("  mapping:")
    lines.extend(mapping)
    if wrapped:
        lines.append(
            "description: >\n  Internally tagged union keyed by `kind`."
        )
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def write_wrap(enum_name: str, variant: str, inner_enum: str) -> None:
    path = ROOT / f"{enum_name}{variant}.yaml"
    text = f"""type: object
required: [kind, error]
additionalProperties: false
properties:
  kind:
    type: string
    enum: [{variant}]
  error:
    $ref: './{inner_enum}.yaml'
"""
    path.write_text(text, encoding="utf-8")


def main() -> None:
    ROOT.mkdir(parents=True, exist_ok=True)

    # Shared enums
    (ROOT / "StructureRepairReason.yaml").write_text(
        """type: string
enum:
  - NoStructure
  - StructureMismatch
  - NoDamage
  - OverRepair
  - NotControlled
""",
        encoding="utf-8",
    )
    (ROOT / "TerritoryKeyContext.yaml").write_text(
        """type: string
enum:
  - UnitSetup
  - StructureSetup
  - UnitStackPlacements
  - StructureMobilizationPlacements
  - TurnHistoryControl
  - TurnHistoryAttackSources
  - GameStateControl
  - GameStateBoardDefault
  - GameStateBoardAirspace
  - GameStateBoardBeaches
  - GameStateBoardRetreated
  - GameStateStructures
""",
        encoding="utf-8",
    )

    needs_continuation = [
        ("Incomplete", [("territory", "territory")]),
        ("AircraftLanding", [("unit", "unit"), ("destination", "territory"), ("remaining", "u16")]),
        ("HostileUnload", []),
    ]
    for name, fields in needs_continuation:
        write_variant("NeedsContinuation", name, fields)
    write_union("NeedsContinuation", [n for n, _ in needs_continuation])

    needs_companion = [
        ("TransportUnloadForBombard", [("sea", "territory"), ("arriving", "u16"), ("cap", "u16")]),
        ("LoneTransportDisengagingSub", [("sea", "territory")]),
        ("EscortWithoutBomber", [("destination", "territory")]),
    ]
    for name, fields in needs_companion:
        write_variant("NeedsCompanion", name, fields)
    write_union("NeedsCompanion", [n for n, _ in needs_companion])

    movement = [
        ("DomainMismatch", [("unit", "unit"), ("territory", "territory")]),
        ("InvalidPath", []),
        ("NotAdjacent", [("from", "territory"), ("to", "territory")]),
        ("CanalClosed", [("canal", "string"), ("from", "territory"), ("to", "territory"), ("blocker", "territory")]),
        ("PassedHostileTerritory", [("territory", "territory")]),
        ("InvalidMovementDestination", [("territory", "territory")]),
        ("InvalidDestinationLayer", [("layer", "board_layer")]),
        ("ExceedsMovement", [("unit", "unit"), ("hops", "u16"), ("movement_limit", "u16")]),
        ("InsufficientFuel", [("unit", "unit"), ("need", "u16"), ("have", "u16")]),
        ("MissingFuelAbility", [("unit", "unit")]),
        ("NonGenericStack", []),
        ("AlreadyMoved", [("territory", "territory"), ("unit", "unit")]),
        ("StackOvercommitted", [("origin", "territory"), ("unit", "unit"), ("need", "u16"), ("have", "u16")]),
        ("NotBombingTarget", [("territory", "territory")]),
        ("IneligibleForStructureAirspace", [("unit", "unit")]),
        ("NoAircraftLandingReachable", [("unit", "unit"), ("destination", "territory"), ("remaining", "u16")]),
        ("InvalidAirLandingDestination", [("territory", "territory")]),
        ("AirNotLanded", [("unit", "unit"), ("territory", "territory")]),
        ("NotStrandedOwner", [("unit", "unit")]),
        ("NoStrandedAircraft", []),
        ("NoMoveLoading", [("unit", "unit")]),
        ("NonCarrierUnit", [("unit", "unit")]),
        ("LoadInNonFriendlySea", [("territory", "territory")]),
        ("UnloadToNonHostileInCombat", [("territory", "territory")]),
        ("UnloadToNonFriendlyInNoncombat", [("territory", "territory")]),
        ("InvalidCargoComposition", []),
        ("UnitAlreadyMoved", [("unit", "unit")]),
        ("EmptyCargo", []),
        ("CargoNotPresent", [("territory", "territory"), ("unit", "unit")]),
        ("LandNotAdjacent", [("at", "territory"), ("land", "territory")]),
        ("NotLandTerritory", [("territory", "territory")]),
        ("ForeignCargo", []),
        ("ForeignCarrier", []),
        ("ForeignStack", [("unit", "unit")]),
        ("NotCarrierOwner", []),
        ("AllyCarrierSameTurnLoadUnload", []),
        ("InvalidLoadPhase", []),
        ("InsufficientUnits", [("territory", "territory"), ("unit", "unit"), ("need", "u16"), ("have", "u16")]),
        ("MultipleUnloadSteps", []),
        ("UnloadNotLast", []),
        ("AntiAircraftCombatMove", [("unit", "unit")]),
        ("ImpassableTerritory", [("territory", "territory")]),
        ("DisengageNoEnemies", [("territory", "territory")]),
        ("DisengageNotEligible", [("territory", "territory")]),
        ("DisengageNoAttackers", [("territory", "territory")]),
    ]
    for name, fields in movement:
        write_variant("MovementError", name, fields)
    write_wrap("MovementError", "NeedsContinuation", "NeedsContinuation")
    write_wrap("MovementError", "NeedsCompanion", "NeedsCompanion")
    # Insert wraps after AirNotLanded / ImpassableTerritory to keep a stable reading order.
    movement_variants = [n for n, _ in movement]
    air_idx = movement_variants.index("AirNotLanded") + 1
    movement_variants.insert(air_idx, "NeedsContinuation")
    impassable_idx = movement_variants.index("ImpassableTerritory") + 1
    movement_variants.insert(impassable_idx, "NeedsCompanion")
    write_union("MovementError", movement_variants)

    # Remove superseded flat obligation schemas from earlier generators.
    for stale in [
        "MovementErrorNeedsContinuationAircraftLanding.yaml",
        "MovementErrorNeedsHostileUnload.yaml",
        "MovementErrorNeedsCompanionTransportUnloadForBombard.yaml",
        "MovementErrorNeedsCompanionLoneTransportDisengagingSub.yaml",
        "MovementErrorNeedsCompanionEscortWithoutBomber.yaml",
    ]:
        stale_path = ROOT / stale
        if stale_path.exists():
            stale_path.unlink()

    combat = [
        ("BadCasualties", []),
        ("InvalidUnitMovement", []),
        ("NonActingPowerUnits", []),
        ("TransportBeforeWarship", []),
        ("NoActiveBattle", []),
        ("NoDefenderActor", []),
        ("InvalidSubmerge", []),
        ("InvalidRetreat", [("territory", "territory")]),
        ("LandSeaUnitsRequireRetreatDestination", []),
        ("NoUnitsToRetreatInPlace", []),
        ("NoUnitsToRetreatTo", [("territory", "territory")]),
        ("NotContested", [("territory", "territory")]),
        ("MustResolveFirst", [("territory", "territory"), ("battle_kind", "battle_kind"), ("required", "battle_kind")]),
        ("InvalidBombingTarget", [("territory", "territory")]),
        ("InvalidBombardmentSelection", []),
        ("BombardOverCap", [("sea", "territory"), ("land", "territory"), ("selected", "u16"), ("cap", "u16")]),
        ("BombardBelowMinArrived", [("sea", "territory"), ("land", "territory"), ("selected", "u16"), ("min", "u16")]),
    ]
    for name, fields in combat:
        write_variant("CombatError", name, fields)
    write_union("CombatError", [n for n, _ in combat])

    purchase = [
        ("CostOverflow", []),
        ("InsufficientIpc", [("need", "u16"), ("have", "u16")]),
        ("ForeignPlacement", []),
        ("NonEmptyCargo", []),
        ("InvalidStructureRepair", [("territory", "territory"), ("structure", "structure"), ("reason", "structure_repair")]),
        ("ExceedsDeployCapacity", [("count", "u16"), ("cap", "u16")]),
        ("ExceedsSeaDeployCapacity", [("count", "u16"), ("cap", "u16")]),
        ("UnitCountOverflow", []),
    ]
    for name, fields in purchase:
        write_variant("PurchaseError", name, fields)
    write_union("PurchaseError", [n for n, _ in purchase])

    mobilization = [
        ("NoMobilizeStructure", [("territory", "territory")]),
        ("ExceedsMobilizeCapacity", [("territory", "territory"), ("count", "u16"), ("cap", "u16")]),
        ("InvalidMobilizeDestination", [("factory", "territory"), ("destination", "territory")]),
        ("PurchaseMismatch", []),
        ("StructurePurchaseMismatch", []),
        ("InvalidStructurePlacement", [("territory", "territory"), ("reason", "string")]),
        ("UnownedPlacement", [("territory", "territory")]),
        ("NotControlledSinceTurnStart", [("territory", "territory")]),
        ("DomainMismatch", [("unit", "unit"), ("territory", "territory")]),
        ("NoSeaLanding", [("territory", "territory"), ("unit", "unit")]),
        ("UnitCountOverflow", []),
    ]
    for name, fields in mobilization:
        write_variant("MobilizationError", name, fields)
    write_union("MobilizationError", [n for n, _ in mobilization])

    convert = [
        ("UnknownPower", [("power", "power")]),
        ("UnknownUnit", [("unit", "unit")]),
        ("UnknownTerritory", [("territory", "territory")]),
        ("UnknownStructure", [("structure", "structure")]),
        ("InvalidStructureRepairKey", [("key", "string")]),
        ("EmptyMovementPath", []),
        ("MovementPathTooLong", []),
        ("InvalidTerritoryKey", [("key", "string"), ("context", "territory_key_ctx")]),
        ("NonCarrierLoadUnload", [("unit", "unit")]),
        ("InvalidWire", [("message", "string")]),
    ]
    for name, fields in convert:
        write_variant("ConvertError", name, fields)
    write_union("ConvertError", [n for n, _ in convert])

    # NextPhaseError top level
    (ROOT / "NextPhaseErrorWrongPhase.yaml").write_text(
        f"""type: object
required: [kind, expected]
additionalProperties: false
properties:
  kind:
    type: string
    enum: [WrongPhase]
  expected:
    $ref: '{REF_TURN_PHASE}'
""",
        encoding="utf-8",
    )
    (ROOT / "NextPhaseErrorInvalidWire.yaml").write_text(
        """type: object
required: [kind, message]
additionalProperties: false
properties:
  kind:
    type: string
    enum: [InvalidWire]
  message:
    type: string
""",
        encoding="utf-8",
    )
    (ROOT / "NextPhaseErrorGameOver.yaml").write_text(
        f"""type: object
required: [kind, victor]
additionalProperties: false
properties:
  kind:
    type: string
    enum: [GameOver]
  victor:
    $ref: '{REF_ALLIANCE}'
""",
        encoding="utf-8",
    )
    for wrap, inner in [
        ("Movement", "MovementError"),
        ("Mobilization", "MobilizationError"),
        ("Purchase", "PurchaseError"),
        ("Combat", "CombatError"),
        ("Convert", "ConvertError"),
    ]:
        write_wrap("NextPhaseError", wrap, inner)

    next_variants = [
        "WrongPhase",
        "Movement",
        "Mobilization",
        "Purchase",
        "Combat",
        "Convert",
        "InvalidWire",
        "GameOver",
    ]
    write_union("NextPhaseError", next_variants)

    api = Path(__file__).resolve().parents[1] / "openapi" / "schemas" / "api"
    (api / "PlayActionErrorBody.yaml").write_text(
        """type: object
required: [error]
additionalProperties: false
properties:
  error:
    $ref: '../domain/errors/NextPhaseError.yaml'
""",
        encoding="utf-8",
    )
    print("Wrote error schemas to", ROOT)


if __name__ == "__main__":
    main()
