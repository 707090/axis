//! Convert between engine types and generated OpenAPI models.
//!
//! Encoding maps borrowed [`GameState`] + ruleset → OpenAPI (no intermediate snapshot DTO).
//! Catalog and ID-stack conversions are free functions (`*_from_openapi` / `*_to_openapi`).

use std::collections::{BTreeMap, BTreeSet};

use crate::Session;
use crate::action::{BattleKind, PendingBattle, TurnPhase};
use crate::combat::{ActiveBattle, CombatHits};
use crate::dto::stack::{
    AircraftStackIds, CarrierStackIds, GenericStackIds, PlacedUnitStacksIds, UnitMoveIds,
    UnitMovementIds, UnitStackIds, UnitStacksIds,
};
use crate::ids::{AllianceId, PowerId, TerritoryId, UnitId};
use crate::openapi_gen;
use crate::power::{Alliance, Power};
use crate::ruleset::{BoardGeometry, Ruleset, ValidateError};
use crate::stack::{PlacedUnitStacks, UnitMove, UnitStacks};
use crate::state::GameState;
use crate::territory::{Territory, TerritoryTrait};
use crate::unit::{CombatStats, HitConstraint, Unit, UnitAbility, UnitDomain};

#[derive(Debug)]
pub struct ConvertError(String);

impl ConvertError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl std::fmt::Display for ConvertError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConvertError {}

fn turn_phase_to_openapi(phase: TurnPhase) -> openapi_gen::TurnPhase {
    match phase {
        TurnPhase::Purchase => openapi_gen::TurnPhase::Purchase,
        TurnPhase::CombatMove => openapi_gen::TurnPhase::CombatMove,
        TurnPhase::CombatSelectBattle => openapi_gen::TurnPhase::CombatSelectBattle,
        TurnPhase::CombatAaaCasualties => openapi_gen::TurnPhase::CombatAaaCasualties,
        TurnPhase::CombatAttackerSubmerge => openapi_gen::TurnPhase::CombatAttackerSubmerge,
        TurnPhase::CombatDefenderSubmerge => openapi_gen::TurnPhase::CombatDefenderSubmerge,
        TurnPhase::CombatDefenderFirstStrikeCasualties => {
            openapi_gen::TurnPhase::CombatDefenderFirstStrikeCasualties
        }
        TurnPhase::CombatAttackerFirstStrikeCasualties => {
            openapi_gen::TurnPhase::CombatAttackerFirstStrikeCasualties
        }
        TurnPhase::CombatDefenderCasualties => openapi_gen::TurnPhase::CombatDefenderCasualties,
        TurnPhase::CombatAttackerDecision => openapi_gen::TurnPhase::CombatAttackerDecision,
        TurnPhase::NoncombatMove => openapi_gen::TurnPhase::NoncombatMove,
        TurnPhase::Mobilization => openapi_gen::TurnPhase::Mobilization,
    }
}

fn battle_kind_to_openapi(kind: BattleKind) -> openapi_gen::BattleKind {
    match kind {
        BattleKind::Amphibious => openapi_gen::BattleKind::Amphibious,
        BattleKind::StrategicBombing => openapi_gen::BattleKind::StrategicBombing,
        BattleKind::Regular => openapi_gen::BattleKind::Regular,
    }
}

fn hit_constraint_from_openapi(constraint: openapi_gen::HitConstraint) -> HitConstraint {
    match constraint {
        openapi_gen::HitConstraint::Any => HitConstraint::Any,
        openapi_gen::HitConstraint::Air => HitConstraint::Air,
        openapi_gen::HitConstraint::Sea => HitConstraint::Sea,
        openapi_gen::HitConstraint::NonSubmersible => HitConstraint::NonSubmersible,
    }
}

fn hit_constraint_to_openapi(constraint: HitConstraint) -> openapi_gen::HitConstraint {
    match constraint {
        HitConstraint::Any => openapi_gen::HitConstraint::Any,
        HitConstraint::Air => openapi_gen::HitConstraint::Air,
        HitConstraint::Sea => openapi_gen::HitConstraint::Sea,
        HitConstraint::NonSubmersible => openapi_gen::HitConstraint::NonSubmersible,
    }
}

fn combat_hits_to_openapi(hits: &CombatHits) -> openapi_gen::CombatHits {
    let mut additional_properties = BTreeMap::new();
    for (constraint, count) in &hits.by_constraint {
        additional_properties.insert(
            hit_constraint_to_openapi(*constraint).as_str().to_string(),
            *count,
        );
    }
    openapi_gen::CombatHits {
        by_constraint: openapi_gen::CombatHitsByConstraint {
            additional_properties,
        },
    }
}

fn borrowed_unit_stacks_to_openapi(
    ruleset: &Ruleset,
    stacks: &UnitStacks<'_>,
) -> openapi_gen::UnitStacks {
    unit_stacks_to_openapi(&ruleset.stacks_ids(stacks))
}

fn placed_stacks_to_game_state(
    ruleset: &Ruleset,
    stacks: &PlacedUnitStacks<'_>,
) -> openapi_gen::GameStateStacks {
    let mut additional_properties = BTreeMap::new();
    for (territory, unit_stacks) in stacks.iter() {
        additional_properties.insert(
            territory.get().to_string(),
            Box::new(borrowed_unit_stacks_to_openapi(ruleset, unit_stacks)),
        );
    }
    openapi_gen::GameStateStacks {
        additional_properties,
    }
}

fn pending_battle_to_openapi(battle: &PendingBattle) -> openapi_gen::PendingBattle {
    openapi_gen::PendingBattle {
        territory: battle.territory.get(),
        kind: battle_kind_to_openapi(battle.kind),
    }
}

fn active_battle_to_openapi(
    ruleset: &Ruleset,
    battle: &ActiveBattle<'_>,
) -> openapi_gen::ActiveBattle {
    openapi_gen::ActiveBattle {
        territory: battle.territory.get(),
        round: battle.round,
        attacker_hits: combat_hits_to_openapi(&battle.attacker_hits),
        defender_hits: combat_hits_to_openapi(&battle.defender_hits),
        submerged: Box::new(borrowed_unit_stacks_to_openapi(ruleset, &battle.submerged)),
    }
}

pub fn game_state_to_openapi(
    ruleset: &Ruleset,
    state: &GameState<'_>,
) -> Result<openapi_gen::GameState, ConvertError> {
    Ok(openapi_gen::GameState {
        control: state
            .control
            .iter()
            .map(|owner| owner.map(|power| ruleset.power_id(power).get()))
            .collect(),
        stacks: placed_stacks_to_game_state(ruleset, &state.stacks),
        ipc: state.ipc.clone(),
        current_power: ruleset.power_id(state.current_power).get(),
        phase: turn_phase_to_openapi(state.phase),
        pending_purchases: Box::new(borrowed_unit_stacks_to_openapi(
            ruleset,
            &state.pending_purchases,
        )),
        rng_seed: state.rng_seed,
        active_battle: state
            .active_battle
            .as_ref()
            .map(|battle| active_battle_to_openapi(ruleset, battle)),
        pending_battles: state
            .pending_battles()
            .iter()
            .map(pending_battle_to_openapi)
            .collect(),
    })
}

pub fn game_response(
    id: uuid::Uuid,
    session: &Session<'_>,
) -> Result<openapi_gen::GameResponse, ConvertError> {
    Ok(openapi_gen::GameResponse {
        id,
        state: game_state_to_openapi(session.ruleset, &session.state)?,
        history_len: u64::try_from(session.history.len())
            .map_err(|_| ConvertError::new("history_len exceeds u64"))?,
    })
}

fn generic_stack_from_openapi(stack: &openapi_gen::GenericStack) -> GenericStackIds {
    GenericStackIds {
        power: PowerId::new(stack.power),
        unit: UnitId::new(stack.unit),
        count: stack.count,
        moved: stack.moved.unwrap_or(false),
    }
}

fn generic_stack_to_openapi(stack: &GenericStackIds) -> openapi_gen::GenericStack {
    openapi_gen::GenericStack {
        power: stack.power.get(),
        unit: stack.unit.get(),
        count: stack.count,
        moved: Some(stack.moved),
    }
}

pub fn unit_stack_from_openapi(stack: &openapi_gen::UnitStack) -> UnitStackIds {
    match stack {
        openapi_gen::UnitStack::UnitStackGeneric(stack) => UnitStackIds::Generic(GenericStackIds {
            power: PowerId::new(stack.power),
            unit: UnitId::new(stack.unit),
            count: stack.count,
            moved: stack.moved.unwrap_or(false),
        }),
        openapi_gen::UnitStack::UnitStackCarrier(stack) => UnitStackIds::Carrier(CarrierStackIds {
            power: PowerId::new(stack.power),
            unit: UnitId::new(stack.unit),
            cargo: unit_stacks_from_openapi(&stack.cargo),
            moved: stack.moved.unwrap_or(false),
        }),
        openapi_gen::UnitStack::UnitStackAircraft(stack) => {
            UnitStackIds::Aircraft(AircraftStackIds {
                stack: generic_stack_from_openapi(&stack.stack),
                fuel: stack.fuel,
            })
        }
    }
}

pub fn unit_stack_to_openapi(stack: &UnitStackIds) -> openapi_gen::UnitStack {
    match stack {
        UnitStackIds::Generic(stack) => {
            openapi_gen::UnitStack::UnitStackGeneric(openapi_gen::UnitStackGeneric {
                power: stack.power.get(),
                unit: stack.unit.get(),
                count: stack.count,
                moved: Some(stack.moved),
            })
        }
        UnitStackIds::Carrier(stack) => {
            openapi_gen::UnitStack::UnitStackCarrier(Box::new(openapi_gen::UnitStackCarrier {
                power: stack.power.get(),
                unit: stack.unit.get(),
                cargo: Box::new(unit_stacks_to_openapi(&stack.cargo)),
                moved: Some(stack.moved),
            }))
        }
        UnitStackIds::Aircraft(stack) => {
            openapi_gen::UnitStack::UnitStackAircraft(openapi_gen::UnitStackAircraft {
                stack: generic_stack_to_openapi(&stack.stack),
                fuel: stack.fuel,
            })
        }
    }
}

pub fn unit_stacks_from_openapi(stacks: &openapi_gen::UnitStacks) -> UnitStacksIds {
    UnitStacksIds::from_vec(
        stacks
            .iter()
            .map(|stack| unit_stack_from_openapi(stack))
            .collect(),
    )
}

pub fn unit_stacks_to_openapi(stacks: &UnitStacksIds) -> openapi_gen::UnitStacks {
    stacks
        .iter()
        .map(|stack| Box::new(unit_stack_to_openapi(stack)))
        .collect()
}

pub fn unit_move_from_openapi(mv: &openapi_gen::UnitMove) -> UnitMoveIds {
    UnitMoveIds {
        path: mv.path.iter().copied().map(TerritoryId::new).collect(),
        unit: UnitId::new(mv.unit),
        count: mv.count,
    }
}

pub fn unit_move_to_openapi(mv: &UnitMoveIds) -> openapi_gen::UnitMove {
    openapi_gen::UnitMove {
        path: mv.path.iter().map(|t| t.get()).collect(),
        unit: mv.unit.get(),
        count: mv.count,
    }
}

pub fn unit_movement_from_openapi(movement: &openapi_gen::UnitMovement) -> UnitMovementIds {
    UnitMovementIds {
        moves: movement.moves.iter().map(unit_move_from_openapi).collect(),
    }
}

pub fn unit_movement_to_openapi(movement: &UnitMovementIds) -> openapi_gen::UnitMovement {
    openapi_gen::UnitMovement {
        moves: movement.moves.iter().map(unit_move_to_openapi).collect(),
    }
}

pub fn combat_move_from_openapi(action: &openapi_gen::PhaseActionCombatMove) -> UnitMovementIds {
    UnitMovementIds {
        moves: action.moves.iter().map(unit_move_from_openapi).collect(),
    }
}

pub fn noncombat_move_from_openapi(
    action: &openapi_gen::PhaseActionNoncombatMove,
) -> UnitMovementIds {
    UnitMovementIds {
        moves: action.moves.iter().map(unit_move_from_openapi).collect(),
    }
}

pub fn borrowed_unit_move_to_ids(ruleset: &Ruleset, unit_move: &UnitMove<'_>) -> UnitMoveIds {
    UnitMoveIds {
        path: unit_move
            .path
            .iter()
            .map(|territory| ruleset.territory_id(territory))
            .collect(),
        unit: ruleset.unit_id(unit_move.unit),
        count: unit_move.count,
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AttackOrderWire {
    Press,
    Retreat(TerritoryId),
}

pub fn attack_order_from_openapi(order: &openapi_gen::AttackOrder) -> AttackOrderWire {
    match order {
        openapi_gen::AttackOrder::AttackOrderPress(_) => AttackOrderWire::Press,
        openapi_gen::AttackOrder::AttackOrderRetreat(retreat) => {
            AttackOrderWire::Retreat(TerritoryId::new(retreat.territory))
        }
    }
}

pub fn placed_stacks_from_openapi(
    placements: &openapi_gen::MobilizationActionPlacements,
) -> Result<PlacedUnitStacksIds, ConvertError> {
    let mut out = PlacedUnitStacksIds::new();
    for (key, stacks) in &placements.additional_properties {
        let territory = key.parse::<u16>().map_err(|_| {
            ConvertError::new(format!(
                "invalid territory id key `{key}` in mobilization placements"
            ))
        })?;
        out.insert(
            TerritoryId::new(territory),
            unit_stacks_from_openapi(stacks),
        );
    }
    Ok(out)
}

pub fn placed_stacks_to_openapi(
    placements: &PlacedUnitStacksIds,
) -> openapi_gen::MobilizationActionPlacements {
    let mut additional_properties = BTreeMap::new();
    for (territory, stacks) in placements {
        additional_properties.insert(
            territory.get().to_string(),
            Box::new(unit_stacks_to_openapi(stacks)),
        );
    }
    openapi_gen::MobilizationActionPlacements {
        additional_properties,
    }
}

fn fit_u8(field: &'static str, value: u16) -> Result<u8, ValidateError> {
    u8::try_from(value).map_err(|_| ValidateError::ValueOutOfRange { field, value })
}

fn alliance_from_openapi(alliance: &openapi_gen::Alliance) -> Alliance {
    Alliance::new(&alliance.name)
}

fn alliance_to_openapi(alliance: &Alliance) -> openapi_gen::Alliance {
    openapi_gen::Alliance {
        name: alliance.name.clone(),
    }
}

fn power_from_openapi(power: &openapi_gen::Power) -> Power {
    Power::new(
        &power.name,
        AllianceId::new(power.alliance),
        power.starting_ipc,
    )
}

fn power_to_openapi(power: &Power) -> openapi_gen::Power {
    openapi_gen::Power {
        name: power.name.clone(),
        alliance: power.alliance.get(),
        starting_ipc: power.starting_ipc,
    }
}

fn unit_domain_from_openapi(domain: openapi_gen::UnitDomain) -> UnitDomain {
    match domain {
        openapi_gen::UnitDomain::Land => UnitDomain::Land,
        openapi_gen::UnitDomain::Air => UnitDomain::Air,
        openapi_gen::UnitDomain::Sea => UnitDomain::Sea,
    }
}

fn unit_domain_to_openapi(domain: UnitDomain) -> openapi_gen::UnitDomain {
    match domain {
        UnitDomain::Land => openapi_gen::UnitDomain::Land,
        UnitDomain::Air => openapi_gen::UnitDomain::Air,
        UnitDomain::Sea => openapi_gen::UnitDomain::Sea,
    }
}

fn unit_ability_from_openapi(
    ability: &openapi_gen::UnitAbility,
) -> Result<UnitAbility, ValidateError> {
    Ok(match ability {
        openapi_gen::UnitAbility::UnitAbilityName(name) => match name {
            openapi_gen::UnitAbilityName::Bombard => UnitAbility::Bombard,
            openapi_gen::UnitAbilityName::Submersible => UnitAbility::Submersible,
            openapi_gen::UnitAbilityName::FirstStrike => UnitAbility::FirstStrike,
            openapi_gen::UnitAbilityName::AntiSubmarine => UnitAbility::AntiSubmarine,
            openapi_gen::UnitAbilityName::AntiAircraft => UnitAbility::AntiAircraft,
            openapi_gen::UnitAbilityName::StrategicBomber => UnitAbility::StrategicBomber,
        },
        openapi_gen::UnitAbility::UnitAbilityTransport(transport) => UnitAbility::Transport {
            capacity: fit_u8("abilities.Transport.capacity", transport.transport.capacity)?,
        },
        openapi_gen::UnitAbility::UnitAbilityCarrier(carrier) => UnitAbility::Carrier {
            capacity: fit_u8("abilities.Carrier.capacity", carrier.carrier.capacity)?,
        },
    })
}

fn unit_ability_to_openapi(ability: &UnitAbility) -> openapi_gen::UnitAbility {
    match ability {
        UnitAbility::Bombard => {
            openapi_gen::UnitAbility::UnitAbilityName(openapi_gen::UnitAbilityName::Bombard)
        }
        UnitAbility::Submersible => {
            openapi_gen::UnitAbility::UnitAbilityName(openapi_gen::UnitAbilityName::Submersible)
        }
        UnitAbility::FirstStrike => {
            openapi_gen::UnitAbility::UnitAbilityName(openapi_gen::UnitAbilityName::FirstStrike)
        }
        UnitAbility::AntiSubmarine => {
            openapi_gen::UnitAbility::UnitAbilityName(openapi_gen::UnitAbilityName::AntiSubmarine)
        }
        UnitAbility::AntiAircraft => {
            openapi_gen::UnitAbility::UnitAbilityName(openapi_gen::UnitAbilityName::AntiAircraft)
        }
        UnitAbility::StrategicBomber => {
            openapi_gen::UnitAbility::UnitAbilityName(openapi_gen::UnitAbilityName::StrategicBomber)
        }
        UnitAbility::Transport { capacity } => {
            openapi_gen::UnitAbility::UnitAbilityTransport(openapi_gen::UnitAbilityTransport {
                transport: openapi_gen::UnitAbilityTransportTransport {
                    capacity: u16::from(*capacity),
                },
            })
        }
        UnitAbility::Carrier { capacity } => {
            openapi_gen::UnitAbility::UnitAbilityCarrier(openapi_gen::UnitAbilityCarrier {
                carrier: openapi_gen::UnitAbilityCarrierCarrier {
                    capacity: u16::from(*capacity),
                },
            })
        }
    }
}

fn unit_from_openapi(unit: &openapi_gen::Unit) -> Result<Unit, ValidateError> {
    let mut abilities = Vec::with_capacity(unit.abilities.len());
    for ability in &unit.abilities {
        abilities.push(unit_ability_from_openapi(ability)?);
    }
    Ok(Unit::new(
        &unit.name,
        unit_domain_from_openapi(unit.domain.clone()),
        CombatStats::new(
            fit_u8("stats.attack", unit.stats.attack)?,
            fit_u8("stats.defense", unit.stats.defense)?,
            fit_u8("stats.movement", unit.stats.movement)?,
            fit_u8("stats.cost", unit.stats.cost)?,
        ),
        hit_constraint_from_openapi(unit.hit_constraint.clone()),
        abilities,
    ))
}

fn unit_to_openapi(unit: &Unit) -> openapi_gen::Unit {
    openapi_gen::Unit {
        name: unit.name.clone(),
        domain: unit_domain_to_openapi(unit.domain),
        stats: openapi_gen::CombatStats {
            attack: u16::from(unit.stats.attack),
            defense: u16::from(unit.stats.defense),
            movement: u16::from(unit.stats.movement),
            cost: u16::from(unit.stats.cost),
        },
        hit_constraint: hit_constraint_to_openapi(unit.hit_constraint),
        abilities: unit.abilities.iter().map(unit_ability_to_openapi).collect(),
    }
}

fn territory_trait_from_openapi(trait_: openapi_gen::TerritoryTrait) -> TerritoryTrait {
    match trait_ {
        openapi_gen::TerritoryTrait::VictoryCity => TerritoryTrait::VictoryCity,
        openapi_gen::TerritoryTrait::Capital => TerritoryTrait::Capital,
        openapi_gen::TerritoryTrait::Neutral => TerritoryTrait::Neutral,
        openapi_gen::TerritoryTrait::Impassable => TerritoryTrait::Impassable,
    }
}

fn territory_trait_to_openapi(trait_: TerritoryTrait) -> openapi_gen::TerritoryTrait {
    match trait_ {
        TerritoryTrait::VictoryCity => openapi_gen::TerritoryTrait::VictoryCity,
        TerritoryTrait::Capital => openapi_gen::TerritoryTrait::Capital,
        TerritoryTrait::Neutral => openapi_gen::TerritoryTrait::Neutral,
        TerritoryTrait::Impassable => openapi_gen::TerritoryTrait::Impassable,
    }
}

fn territory_from_openapi(territory: &openapi_gen::Territory) -> Territory {
    match territory {
        openapi_gen::Territory::TerritoryLand(land) => Territory::Land {
            name: land.land.name.clone(),
            ipc_value: land.land.ipc_value,
            original_owner: land.land.original_owner.map(PowerId::new),
            traits: land
                .land
                .traits
                .iter()
                .cloned()
                .map(territory_trait_from_openapi)
                .collect(),
        },
        openapi_gen::Territory::TerritorySea(sea) => Territory::sea(&sea.sea.name),
    }
}

fn territory_to_openapi(territory: &Territory) -> openapi_gen::Territory {
    match territory {
        Territory::Land {
            name,
            ipc_value,
            original_owner,
            traits,
        } => openapi_gen::Territory::TerritoryLand(openapi_gen::TerritoryLand {
            land: openapi_gen::LandTerritory {
                name: name.clone(),
                ipc_value: *ipc_value,
                original_owner: original_owner.map(PowerId::get),
                traits: traits
                    .iter()
                    .copied()
                    .map(territory_trait_to_openapi)
                    .collect(),
            },
        }),
        Territory::Sea { name } => {
            openapi_gen::Territory::TerritorySea(openapi_gen::TerritorySea {
                sea: openapi_gen::SeaTerritory { name: name.clone() },
            })
        }
    }
}

fn pairs_from_openapi_edges(
    edges: &[Vec<openapi_gen::TerritoryId>],
    errors: &mut Vec<ValidateError>,
) -> Vec<(TerritoryId, TerritoryId)> {
    let mut out = Vec::new();
    for (index, pair) in edges.iter().enumerate() {
        if pair.len() != 2 {
            errors.push(ValidateError::EdgeLength {
                index,
                len: pair.len(),
            });
            continue;
        }
        out.push((TerritoryId::new(pair[0]), TerritoryId::new(pair[1])));
    }
    out
}

fn board_geometry_from_openapi(
    geometry: openapi_gen::BoardGeometry,
) -> Result<BoardGeometry, Vec<ValidateError>> {
    let mut errors = Vec::new();
    let mut labels = Vec::with_capacity(geometry.labels.len());
    for (index, pair) in geometry.labels.iter().enumerate() {
        match <[f64; 2]>::try_from(pair.as_slice()) {
            Ok(xy) => labels.push(xy),
            Err(_) => errors.push(ValidateError::GeometryLabelLength {
                index,
                len: pair.len(),
            }),
        }
    }
    if errors.is_empty() {
        Ok(BoardGeometry {
            svg: geometry.svg,
            view_box: geometry.view_box,
            labels,
        })
    } else {
        Err(errors)
    }
}

fn board_geometry_to_openapi(geometry: &BoardGeometry) -> openapi_gen::BoardGeometry {
    openapi_gen::BoardGeometry {
        svg: geometry.svg.clone(),
        view_box: geometry.view_box.clone(),
        labels: geometry.labels.iter().map(|[x, y]| vec![*x, *y]).collect(),
    }
}

pub fn ruleset_from_openapi(file: openapi_gen::RulesetFile) -> Result<Ruleset, Vec<ValidateError>> {
    let mut errors = Vec::new();
    let edges = pairs_from_openapi_edges(&file.edges, &mut errors);
    let mut units = Vec::with_capacity(file.units.len());
    for unit in &file.units {
        match unit_from_openapi(unit) {
            Ok(unit) => units.push(unit),
            Err(err) => errors.push(err),
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }

    let setup: Vec<(TerritoryId, UnitStackIds)> = file
        .setup
        .iter()
        .map(|placement| {
            (
                TerritoryId::new(placement.territory),
                unit_stack_from_openapi(&placement.stack),
            )
        })
        .collect();

    let mut ruleset = Ruleset::from_catalogs(
        file.name,
        file.alliances.iter().map(alliance_from_openapi).collect(),
        file.powers.iter().map(power_from_openapi).collect(),
        units,
        file.territories
            .iter()
            .map(territory_from_openapi)
            .collect(),
        edges,
        setup,
    )?;

    if let Some(geometry) = file.geometry {
        ruleset.geometry = Some(board_geometry_from_openapi(geometry)?);
        errors.extend(ruleset.geometry_errors());
        if !errors.is_empty() {
            return Err(errors);
        }
    }
    Ok(ruleset)
}

pub fn ruleset_to_openapi(ruleset: &Ruleset) -> openapi_gen::RulesetFile {
    let mut edges = Vec::new();
    let mut seen = BTreeSet::new();
    for (a, _) in ruleset.board.iter() {
        for &b in ruleset.board.neighbors(a) {
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            if seen.insert((lo, hi)) {
                edges.push(vec![lo.get(), hi.get()]);
            }
        }
    }
    let mut setup = Vec::new();
    for (territory, stacks) in &ruleset.setup {
        for stack in stacks.iter() {
            setup.push(openapi_gen::SetupPlacement {
                territory: territory.get(),
                stack: Box::new(unit_stack_to_openapi(stack)),
            });
        }
    }
    openapi_gen::RulesetFile {
        name: ruleset.name.clone(),
        alliances: ruleset.alliances.iter().map(alliance_to_openapi).collect(),
        powers: ruleset.powers.iter().map(power_to_openapi).collect(),
        units: ruleset.units.iter().map(unit_to_openapi).collect(),
        territories: ruleset
            .board
            .territories
            .iter()
            .map(territory_to_openapi)
            .collect(),
        edges,
        setup,
        geometry: ruleset.geometry.as_ref().map(board_geometry_to_openapi),
    }
}

pub fn phase_action_purchase(orders: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionPurchase(openapi_gen::PhaseActionPurchase {
        orders: Box::new(unit_stacks_to_openapi(&orders)),
    })
}

pub fn phase_action_combat_move(movement: UnitMovementIds) -> openapi_gen::PhaseAction {
    let openapi = unit_movement_to_openapi(&movement);
    openapi_gen::PhaseAction::PhaseActionCombatMove(openapi_gen::PhaseActionCombatMove {
        moves: openapi.moves,
    })
}

pub fn phase_action_noncombat_move(movement: UnitMovementIds) -> openapi_gen::PhaseAction {
    let openapi = unit_movement_to_openapi(&movement);
    openapi_gen::PhaseAction::PhaseActionNoncombatMove(openapi_gen::PhaseActionNoncombatMove {
        moves: openapi.moves,
    })
}

pub fn phase_action_resolve_combat(territory: TerritoryId) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionResolveCombat(openapi_gen::PhaseActionResolveCombat {
        resolve_combat: territory.get(),
    })
}

pub fn phase_action_select_aaa_casualties(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectAaaCasualties(
        openapi_gen::PhaseActionSelectAaaCasualties {
            select_aaa_casualties: Box::new(unit_stacks_to_openapi(&stacks)),
        },
    )
}

pub fn phase_action_select_attacker_submerge(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectAttackerSubmerge(
        openapi_gen::PhaseActionSelectAttackerSubmerge {
            select_attacker_submerge: Box::new(unit_stacks_to_openapi(&stacks)),
        },
    )
}

pub fn phase_action_select_defender_submerge(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectDefenderSubmerge(
        openapi_gen::PhaseActionSelectDefenderSubmerge {
            select_defender_submerge: Box::new(unit_stacks_to_openapi(&stacks)),
        },
    )
}

pub fn phase_action_select_defender_casualties(stacks: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionSelectDefenderCasualties(
        openapi_gen::PhaseActionSelectDefenderCasualties {
            select_defender_casualties: Box::new(unit_stacks_to_openapi(&stacks)),
        },
    )
}

pub fn phase_action_attacker_press(casualties: UnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(
        openapi_gen::PhaseActionAttackerCombatDecision {
            casualties: Box::new(unit_stacks_to_openapi(&casualties)),
            order: openapi_gen::AttackOrder::AttackOrderPress(openapi_gen::AttackOrderPress {}),
        },
    )
}

pub fn phase_action_attacker_retreat(
    casualties: UnitStacksIds,
    territory: TerritoryId,
) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionAttackerCombatDecision(
        openapi_gen::PhaseActionAttackerCombatDecision {
            casualties: Box::new(unit_stacks_to_openapi(&casualties)),
            order: openapi_gen::AttackOrder::AttackOrderRetreat(openapi_gen::AttackOrderRetreat {
                territory: territory.get(),
            }),
        },
    )
}

pub fn phase_action_mobilization(placements: PlacedUnitStacksIds) -> openapi_gen::PhaseAction {
    openapi_gen::PhaseAction::PhaseActionMobilization(openapi_gen::PhaseActionMobilization {
        placements: placed_stacks_to_openapi(&placements),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::stack::{UnitStackIds, UnitStacksIds};

    #[test]
    fn game_state_converts_control_and_stacks_explicitly() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset_with_seed(&ruleset, 42);
        state.control = vec![Some(&ruleset.powers[0]), None, Some(&ruleset.powers[1])];
        state.phase = TurnPhase::CombatMove;

        let openapi = game_state_to_openapi(&ruleset, &state).unwrap();
        assert_eq!(openapi.control, vec![Some(0), None, Some(1)]);
        assert_eq!(openapi.current_power, 0);
        assert_eq!(openapi.rng_seed, 42u64);
        assert_eq!(openapi.phase, openapi_gen::TurnPhase::CombatMove);
        assert!(openapi.active_battle.is_none());
        assert!(!openapi.stacks.additional_properties.is_empty());
    }

    #[test]
    fn pending_purchases_encode() {
        let ruleset = Ruleset::example_tiny();
        let mut state = GameState::from_ruleset_with_seed(&ruleset, 1);
        state.pending_purchases = ruleset
            .resolve_stacks(&UnitStacksIds::single(UnitStackIds::new(0u16, 0u16, 2)))
            .unwrap();
        let openapi = game_state_to_openapi(&ruleset, &state).unwrap();
        assert_eq!(openapi.pending_purchases.len(), 1);
    }
}
