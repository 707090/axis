#!/usr/bin/env python3
"""Generate engine/src/domain/api/convert/play_error.rs from schema variant tables."""

from __future__ import annotations

from pathlib import Path

OUT = Path(__file__).resolve().parents[1] / "engine" / "src" / "domain" / "api" / "convert" / "play_error.rs"

# Same tables as generate_play_error_schemas.py (variant, fields)
# field: name or (name, id_type) where id_type in territory, unit, structure, power, alliance, u16, string, battle_kind, structure_repair, territory_key_ctx, nullable_territory

def norm_fields(fields):
    out = []
    for f in fields:
        if isinstance(f, str):
            out.append((f, "territory"))
        else:
            out.append(f)
    return out

NEEDS_CONTINUATION = [
    ("Incomplete", [("territory", "territory")]),
    ("AircraftLanding", [("unit", "unit"), ("destination", "territory"), ("remaining", "u16")]),
    ("HostileUnload", []),
]

NEEDS_COMPANION = [
    ("TransportUnloadForBombard", [("sea", "territory"), ("arriving", "u16"), ("cap", "u16")]),
    ("LoneTransportDisengagingSub", [("sea", "territory")]),
    ("EscortWithoutBomber", [("destination", "territory")]),
]

MOVEMENT = [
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

MOVEMENT_WRAPS = [
    ("NeedsContinuation", "NeedsContinuation"),
    ("NeedsCompanion", "NeedsCompanion"),
]

# Wire still splits NoUnitsToRetreat into InPlace/To; domain is Option — special-cased below.
COMBAT = [
    ("BadCasualties", []),
    ("InvalidUnitMovement", []),
    ("NonActingPowerUnits", []),
    ("TransportBeforeWarship", []),
    ("NoActiveBattle", []),
    ("NoDefenderActor", []),
    ("InvalidSubmerge", []),
    ("InvalidRetreat", [("territory", "territory")]),
    ("LandSeaUnitsRequireRetreatDestination", []),
    ("NotContested", [("territory", "territory")]),
    ("MustResolveFirst", [("territory", "territory"), ("battle_kind", "battle_kind"), ("required", "battle_kind")]),
    ("InvalidBombingTarget", [("territory", "territory")]),
    ("InvalidBombardmentSelection", []),
    ("BombardOverCap", [("sea", "territory"), ("land", "territory"), ("selected", "u16"), ("cap", "u16")]),
    ("BombardBelowMinArrived", [("sea", "territory"), ("land", "territory"), ("selected", "u16"), ("min", "u16")]),
]

PURCHASE = [
    ("CostOverflow", []),
    ("InsufficientIpc", [("need", "u16"), ("have", "u16")]),
    ("ForeignPlacement", []),
    ("NonEmptyCargo", []),
    ("InvalidStructureRepair", [("territory", "territory"), ("structure", "structure"), ("reason", "structure_repair")]),
    ("ExceedsDeployCapacity", [("count", "u16"), ("cap", "u16")]),
    ("ExceedsSeaDeployCapacity", [("count", "u16"), ("cap", "u16")]),
    ("UnitCountOverflow", []),
]

MOBILIZATION = [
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

CONVERT = [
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


def domain_pattern(enum: str, variant: str, fields: list[tuple[str, str]]) -> str:
    if not fields:
        if enum == "ConvertError" and variant in ("UnknownPower", "UnknownUnit", "UnknownTerritory", "UnknownStructure"):
            f = variant.replace("Unknown", "").lower()
            if f == "power":
                return f"ConvertError::{variant}({f})"
            return f"ConvertError::{variant}({f.title() if f != 'unit' else 'Unit'}Id::from({f}))"
        if len(fields) == 0 and variant in (
            "PassedHostileTerritory",
            "InvalidMovementDestination",
            "NotBombingTarget",
        "InvalidAirLandingDestination",
        "Incomplete",
        "ImpassableTerritory",
        "InvalidRetreat",
        "NotContested",
        "InvalidBombingTarget",
        "NoMobilizeStructure",
        "UnownedPlacement",
        "NotControlledSinceTurnStart",
    ):
            pass
    # tuple single territory variants
    single_territory = {
        "PassedHostileTerritory",
        "InvalidMovementDestination",
        "NotBombingTarget",
        "InvalidAirLandingDestination",
        "Incomplete",
        "ImpassableTerritory",
        "InvalidRetreat",
        "NotContested",
        "InvalidBombingTarget",
        "NoMobilizeStructure",
        "UnownedPlacement",
        "NotControlledSinceTurnStart",
        "NotLandTerritory",
    }
    if not fields and variant not in single_territory:
        return f"{enum}::{variant}"
    if variant in single_territory and len(fields) == 1:
        return f"{enum}::{variant}(territory)"
    if variant == "MissingFuelAbility" and len(fields) == 1:
        return f"{enum}::{variant}(unit)"
    if variant in ("UnknownPower", "UnknownUnit", "UnknownTerritory", "UnknownStructure"):
        idname = {"UnknownPower": "id", "UnknownUnit": "id", "UnknownTerritory": "id", "UnknownStructure": "id"}
        # actually domain uses ConvertError::UnknownPower(PowerId)
        t = variant.replace("Unknown", "")
        return f"ConvertError::{variant}({t.lower() if t != 'Unit' else 'unit'})"
    if variant == "InvalidWire" and enum == "ConvertError":
        return "ConvertError::InvalidWire(message)"
    if variant == "InvalidStructureRepairKey":
        return "ConvertError::InvalidStructureRepairKey(key)"
    parts = []
    for fname, ftype in fields:
        if ftype == "nullable_territory":
            parts.append(f"{fname}")
        else:
            parts.append(fname)
    if len(parts) == 1 and variant in single_territory:
        return f"{enum}::{variant}({parts[0]})"
    inner = ", ".join(f"{n}: {n}" for n in parts)
    return f"{enum}::{variant} {{ {inner} }}"


def to_wire_expr(fname: str, ftype: str, prefix: str = "") -> str:
    v = prefix + fname
    if ftype == "territory":
        return f"{v}.get()"
    if ftype == "unit" or ftype == "structure" or ftype == "power" or ftype == "alliance":
        return f"{v}.get()"
    if ftype == "battle_kind":
        return f"battle_kind_to_openapi({v})"
    if ftype == "structure_repair":
        return f"structure_repair_reason_to_openapi({v})"
    if ftype == "territory_key_ctx":
        return f"territory_key_context_to_openapi({v})"
    if ftype == "board_layer":
        return f"board_layer_to_openapi({v})"
    if ftype == "nullable_territory":
        return f"{v}.map(|id| id.get())"
    return v


def from_wire_expr(fname: str, ftype: str, prefix: str = "inner.") -> str:
    v = prefix + fname
    if ftype in ("territory", "unit", "structure", "power", "alliance"):
        id_type = {
            "territory": "TerritoryId",
            "unit": "UnitId",
            "structure": "StructureId",
            "power": "PowerId",
            "alliance": "AllianceId",
        }[ftype]
        return f"{id_type}::from({v})"
    if ftype == "battle_kind":
        return f"battle_kind_from_openapi({v})"
    if ftype == "structure_repair":
        return f"structure_repair_reason_from_openapi({v})"
    if ftype == "territory_key_ctx":
        return f"territory_key_context_from_openapi({v})"
    if ftype == "board_layer":
        return f"board_layer_from_openapi(&{v})"
    if ftype == "nullable_territory":
        return f"{v}.map(TerritoryId::from)"
    return v


def to_snake(name: str) -> str:
    out = []
    for i, ch in enumerate(name):
        if ch.isupper() and i > 0:
            out.append("_")
        out.append(ch.lower())
    return "".join(out)


def gen_enum_to_openapi(domain_enum: str, wire_enum: str, variants: list, wraps: list | None = None) -> str:
    lines = [f"fn {to_snake(domain_enum)}_to_openapi(err: {domain_enum}) -> openapi_gen::{wire_enum} {{"]
    lines.append("    match err {")
    for variant, fields in variants:
        pat = domain_arm_pattern(domain_enum, variant, fields)
        wire = f"openapi_gen::{wire_enum}::{wire_enum}{variant}"
        if not fields:
            lines.append(f"        {pat} => openapi_gen::{wire_enum}::{wire_enum}{variant}(openapi_gen::{wire_enum}{variant} {{}}),")
            continue
        if is_single_tuple(domain_enum, variant, fields):
            ftype = fields[0][1]
            fname = fields[0][0]
            inner = to_wire_expr(fname, ftype, "")
            lines.append(f"        {pat} => {wire}(openapi_gen::{wire_enum}{variant} {{ {fname}: {inner} }}),")
            continue
        if variant == "MustResolveFirst":
            lines.append(
                "        CombatError::MustResolveFirst { territory, kind, required } => openapi_gen::CombatError::CombatErrorMustResolveFirst(openapi_gen::CombatErrorMustResolveFirst { territory: territory.get(), battle_kind: battle_kind_to_openapi(kind), required: battle_kind_to_openapi(required) }),"
            )
            continue
        struct_fields = ", ".join(f"{n}: {to_wire_expr(n, t, '')}" for n, t in fields)
        lines.append(f"        {pat} => {wire}(openapi_gen::{wire_enum}{variant} {{ {struct_fields} }}),")
    if domain_enum == "CombatError":
        lines.append(
            "        CombatError::NoUnitsToRetreat(None) => openapi_gen::CombatError::CombatErrorNoUnitsToRetreatInPlace(openapi_gen::CombatErrorNoUnitsToRetreatInPlace {}),"
        )
        lines.append(
            "        CombatError::NoUnitsToRetreat(Some(territory)) => openapi_gen::CombatError::CombatErrorNoUnitsToRetreatTo(openapi_gen::CombatErrorNoUnitsToRetreatTo { territory: territory.get() }),"
        )
    for wrap_variant, inner_enum in wraps or []:
        lines.append(
            f"        {domain_enum}::{wrap_variant}(err) => openapi_gen::{wire_enum}::{wire_enum}{wrap_variant}(openapi_gen::{wire_enum}{wrap_variant} {{ error: {to_snake(inner_enum)}_to_openapi(err) }}),"
        )
    lines.append("    }")
    lines.append("}")
    return "\n".join(lines)


def is_single_tuple(domain_enum: str, variant: str, fields: list) -> bool:
    single = {
        "PassedHostileTerritory",
        "InvalidMovementDestination",
        "NotBombingTarget",
        "InvalidAirLandingDestination",
        "Incomplete",
        "ImpassableTerritory",
        "InvalidRetreat",
        "NotContested",
        "InvalidBombingTarget",
        "NoMobilizeStructure",
        "UnownedPlacement",
        "NotControlledSinceTurnStart",
        "NotLandTerritory",
    }
    return len(fields) == 1 and variant in single and fields[0][0] in ("territory",)


def domain_arm_pattern(domain_enum: str, variant: str, fields: list) -> str:
    if not fields:
        return f"{domain_enum}::{variant}"
    if domain_enum == "ConvertError":
        if variant == "UnknownPower":
            return "ConvertError::UnknownPower(power)"
        if variant == "UnknownUnit":
            return "ConvertError::UnknownUnit(unit)"
        if variant == "UnknownTerritory":
            return "ConvertError::UnknownTerritory(territory)"
        if variant == "UnknownStructure":
            return "ConvertError::UnknownStructure(structure)"
        if variant == "InvalidStructureRepairKey":
            return "ConvertError::InvalidStructureRepairKey(key)"
        if variant == "InvalidWire":
            return "ConvertError::InvalidWire(message)"
    if is_single_tuple(domain_enum, variant, fields):
        return f"{domain_enum}::{variant}(territory)"
    if variant == "MissingFuelAbility":
        return f"{domain_enum}::MissingFuelAbility(unit)"
    if variant == "NoUnitsToRetreat":
        return f"{domain_enum}::NoUnitsToRetreat(territory)"
    if variant == "MustResolveFirst":
        return "CombatError::MustResolveFirst { territory, kind, required }"
    if variant == "MissingFuelAbility":
        return f"{domain_enum}::MissingFuelAbility(unit)"
    inner = ", ".join(f"{n}" for n, _ in fields)
    return f"{domain_enum}::{variant} {{ {inner} }}"


def gen_enum_from_openapi(domain_enum: str, wire_enum: str, variants: list, wraps: list | None = None) -> str:
    fn = f"{to_snake(domain_enum)}_from_openapi"
    lines = [f"fn {fn}(err: openapi_gen::{wire_enum}) -> {domain_enum} {{"]
    lines.append("    match err {")
    for variant, fields in variants:
        if not fields:
            lines.append(
                f"        openapi_gen::{wire_enum}::{wire_enum}{variant}(_) => {domain_enum}::{variant},"
            )
            continue
        wire = f"openapi_gen::{wire_enum}::{wire_enum}{variant}(inner)"
        if is_single_tuple(domain_enum, variant, fields):
            fname, ftype = fields[0]
            lines.append(f"        {wire} => {domain_enum}::{variant}({from_wire_expr(fname, ftype)}),")
            continue
        if variant == "MustResolveFirst":
            lines.append(
                "        openapi_gen::CombatError::CombatErrorMustResolveFirst(inner) => CombatError::MustResolveFirst { territory: TerritoryId::from(inner.territory), kind: battle_kind_from_openapi(inner.battle_kind), required: battle_kind_from_openapi(inner.required) },"
            )
            continue
        if domain_enum == "ConvertError" and variant.startswith("Unknown"):
            fname, ftype = fields[0]
            idt = {"power": "PowerId", "unit": "UnitId", "territory": "TerritoryId", "structure": "StructureId"}[fname]
            lines.append(f"        {wire} => {domain_enum}::{variant}({idt}::from(inner.{fname})),")
            continue
        if domain_enum == "ConvertError" and variant in ("InvalidStructureRepairKey", "InvalidWire"):
            fname = fields[0][0]
            lines.append(f"        {wire} => {domain_enum}::{variant}(inner.{fname}),")
            continue
        inner_assign = ", ".join(f"{n}: {from_wire_expr(n, t)}" for n, t in fields)
        lines.append(f"        {wire} => {domain_enum}::{variant} {{ {inner_assign} }},")
    if domain_enum == "CombatError":
        lines.append(
            "        openapi_gen::CombatError::CombatErrorNoUnitsToRetreatInPlace(_) => CombatError::NoUnitsToRetreat(None),"
        )
        lines.append(
            "        openapi_gen::CombatError::CombatErrorNoUnitsToRetreatTo(inner) => CombatError::NoUnitsToRetreat(Some(TerritoryId::from(inner.territory))),"
        )
    for wrap_variant, inner_enum in wraps or []:
        lines.append(
            f"        openapi_gen::{wire_enum}::{wire_enum}{wrap_variant}(inner) => {domain_enum}::{wrap_variant}({to_snake(inner_enum)}_from_openapi(inner.error)),"
        )
    lines.append("    }")
    lines.append("}")
    return "\n".join(lines)


def main() -> None:
    header = """//! Play-action rules errors ↔ OpenAPI wire types.

use crate::action::error::NextPhaseError;
use crate::action::mobilization::MobilizationError;
use crate::action::movement::{MovementError, NeedsCompanion, NeedsContinuation};
use crate::action::purchase::PurchaseError;
use crate::domain::api::convert::error::{ConvertError, TerritoryKeyContext};
use crate::domain::api::openapi_gen;
use crate::domain::catalog::{AllianceId, PowerId, StructureId, TerritoryId, UnitId};
use crate::domain::combat::CombatError;
use crate::domain::structure::StructureRepairReason;

use super::{
    battle_kind_from_openapi, battle_kind_to_openapi, board_layer_from_openapi, board_layer_to_openapi, turn_phase_from_openapi, turn_phase_to_openapi,
};

fn structure_repair_reason_to_openapi(reason: StructureRepairReason) -> openapi_gen::StructureRepairReason {
    match reason {
        StructureRepairReason::NoStructure => openapi_gen::StructureRepairReason::NoStructure,
        StructureRepairReason::StructureMismatch => openapi_gen::StructureRepairReason::StructureMismatch,
        StructureRepairReason::NoDamage => openapi_gen::StructureRepairReason::NoDamage,
        StructureRepairReason::OverRepair => openapi_gen::StructureRepairReason::OverRepair,
        StructureRepairReason::NotControlled => openapi_gen::StructureRepairReason::NotControlled,
    }
}

fn structure_repair_reason_from_openapi(reason: openapi_gen::StructureRepairReason) -> StructureRepairReason {
    match reason {
        openapi_gen::StructureRepairReason::NoStructure => StructureRepairReason::NoStructure,
        openapi_gen::StructureRepairReason::StructureMismatch => StructureRepairReason::StructureMismatch,
        openapi_gen::StructureRepairReason::NoDamage => StructureRepairReason::NoDamage,
        openapi_gen::StructureRepairReason::OverRepair => StructureRepairReason::OverRepair,
        openapi_gen::StructureRepairReason::NotControlled => StructureRepairReason::NotControlled,
    }
}

fn territory_key_context_to_openapi(ctx: TerritoryKeyContext) -> openapi_gen::TerritoryKeyContext {
    use TerritoryKeyContext::*;
    match ctx {
        UnitSetup => openapi_gen::TerritoryKeyContext::UnitSetup,
        StructureSetup => openapi_gen::TerritoryKeyContext::StructureSetup,
        UnitStackPlacements => openapi_gen::TerritoryKeyContext::UnitStackPlacements,
        StructureMobilizationPlacements => openapi_gen::TerritoryKeyContext::StructureMobilizationPlacements,
        TurnHistoryControl => openapi_gen::TerritoryKeyContext::TurnHistoryControl,
        TurnHistoryAttackSources => openapi_gen::TerritoryKeyContext::TurnHistoryAttackSources,
        GameStateControl => openapi_gen::TerritoryKeyContext::GameStateControl,
        GameStateBoardDefault => openapi_gen::TerritoryKeyContext::GameStateBoardDefault,
        GameStateBoardAirspace => openapi_gen::TerritoryKeyContext::GameStateBoardAirspace,
        GameStateBoardBeaches => openapi_gen::TerritoryKeyContext::GameStateBoardBeaches,
        GameStateBoardRetreated => openapi_gen::TerritoryKeyContext::GameStateBoardRetreated,
        GameStateStructures => openapi_gen::TerritoryKeyContext::GameStateStructures,
    }
}

fn territory_key_context_from_openapi(ctx: openapi_gen::TerritoryKeyContext) -> TerritoryKeyContext {
    use openapi_gen::TerritoryKeyContext as W;
    use TerritoryKeyContext::*;
    match ctx {
        W::UnitSetup => UnitSetup,
        W::StructureSetup => StructureSetup,
        W::UnitStackPlacements => UnitStackPlacements,
        W::StructureMobilizationPlacements => StructureMobilizationPlacements,
        W::TurnHistoryControl => TurnHistoryControl,
        W::TurnHistoryAttackSources => TurnHistoryAttackSources,
        W::GameStateControl => GameStateControl,
        W::GameStateBoardDefault => GameStateBoardDefault,
        W::GameStateBoardAirspace => GameStateBoardAirspace,
        W::GameStateBoardBeaches => GameStateBoardBeaches,
        W::GameStateBoardRetreated => GameStateBoardRetreated,
        W::GameStateStructures => GameStateStructures,
    }
}

"""
    parts = [header]
    for domain, wire, table, wraps in [
        ("NeedsContinuation", "NeedsContinuation", NEEDS_CONTINUATION, None),
        ("NeedsCompanion", "NeedsCompanion", NEEDS_COMPANION, None),
        ("MovementError", "MovementError", MOVEMENT, MOVEMENT_WRAPS),
        ("CombatError", "CombatError", COMBAT, None),
        ("PurchaseError", "PurchaseError", PURCHASE, None),
        ("MobilizationError", "MobilizationError", MOBILIZATION, None),
        ("ConvertError", "ConvertError", CONVERT, None),
    ]:
        parts.append(gen_enum_to_openapi(domain, wire, table, wraps))
        parts.append("")
        parts.append(gen_enum_from_openapi(domain, wire, table, wraps))
        parts.append("")

    parts.append(
        """pub fn next_phase_error_to_openapi(err: NextPhaseError) -> openapi_gen::NextPhaseError {
    match err {
        NextPhaseError::WrongPhase { expected } => {
            openapi_gen::NextPhaseError::NextPhaseErrorWrongPhase(openapi_gen::NextPhaseErrorWrongPhase {
                expected: turn_phase_to_openapi(expected),
            })
        }
        NextPhaseError::MovementError(err) => openapi_gen::NextPhaseError::NextPhaseErrorMovement(openapi_gen::NextPhaseErrorMovement {
            error: movement_error_to_openapi(err),
        }),
        NextPhaseError::Mobilization(err) => openapi_gen::NextPhaseError::NextPhaseErrorMobilization(openapi_gen::NextPhaseErrorMobilization {
            error: mobilization_error_to_openapi(err),
        }),
        NextPhaseError::Purchase(err) => openapi_gen::NextPhaseError::NextPhaseErrorPurchase(openapi_gen::NextPhaseErrorPurchase {
            error: purchase_error_to_openapi(err),
        }),
        NextPhaseError::Combat(err) => openapi_gen::NextPhaseError::NextPhaseErrorCombat(openapi_gen::NextPhaseErrorCombat {
            error: combat_error_to_openapi(err),
        }),
        NextPhaseError::Convert(err) => openapi_gen::NextPhaseError::NextPhaseErrorConvert(openapi_gen::NextPhaseErrorConvert {
            error: convert_error_to_openapi(err),
        }),
        NextPhaseError::InvalidWire(message) => {
            openapi_gen::NextPhaseError::NextPhaseErrorInvalidWire(openapi_gen::NextPhaseErrorInvalidWire { message })
        }
        NextPhaseError::GameOver { victor } => openapi_gen::NextPhaseError::NextPhaseErrorGameOver(openapi_gen::NextPhaseErrorGameOver {
            victor: victor.get(),
        }),
    }
}

pub fn next_phase_error_from_openapi(err: openapi_gen::NextPhaseError) -> NextPhaseError {
    match err {
        openapi_gen::NextPhaseError::NextPhaseErrorWrongPhase(inner) => NextPhaseError::WrongPhase {
            expected: turn_phase_from_openapi(inner.expected),
        },
        openapi_gen::NextPhaseError::NextPhaseErrorMovement(inner) => NextPhaseError::MovementError(movement_error_from_openapi(inner.error)),
        openapi_gen::NextPhaseError::NextPhaseErrorMobilization(inner) => NextPhaseError::Mobilization(mobilization_error_from_openapi(inner.error)),
        openapi_gen::NextPhaseError::NextPhaseErrorPurchase(inner) => NextPhaseError::Purchase(purchase_error_from_openapi(inner.error)),
        openapi_gen::NextPhaseError::NextPhaseErrorCombat(inner) => NextPhaseError::Combat(combat_error_from_openapi(inner.error)),
        openapi_gen::NextPhaseError::NextPhaseErrorConvert(inner) => NextPhaseError::Convert(convert_error_from_openapi(inner.error)),
        openapi_gen::NextPhaseError::NextPhaseErrorInvalidWire(inner) => NextPhaseError::InvalidWire(inner.message),
        openapi_gen::NextPhaseError::NextPhaseErrorGameOver(inner) => NextPhaseError::GameOver {
            victor: AllianceId::from(inner.victor),
        },
    }
}
"""
    )
    OUT.write_text("\n".join(parts) + "\n", encoding="utf-8")
    print("Wrote", OUT)


if __name__ == "__main__":
    main()
