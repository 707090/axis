/** Ambient types for wasm-pack output (`npm run build:wasm`). */

declare module '*axis_engine.js' {
  export default function init(
    module_or_path?: RequestInfo | URL | Response | BufferSource | WebAssembly.Module,
  ): Promise<unknown>

  export class WasmQueries {
    constructor(game_config_json: string)
    pending_battles(state_json: string): string
    resolvable_battles(state_json: string): string
    mobilization_sites(state_json: string): string
    is_territory_hostile(state_json: string, territory: number, power: number): boolean
    is_territory_friendly(state_json: string, territory: number, power: number): boolean
    is_territory_attackable(state_json: string, territory: number, power: number): boolean
    casualty_selection(state_json: string): string
    legal_retreat_destinations(state_json: string): string
    submerge_selection(state_json: string): string
    bombard_selection(state_json: string): string
    acting_power(state_json: string): number
    format_next_phase_error(error_json: string, locale: string): string
    action_signing_message(
      game_id: string,
      history_len: bigint,
      action_json: string,
    ): Uint8Array
    graded_travel_destinations(
      state_json: string,
      draft_combat_moves_json: string,
      selected_index: number,
      phase_json: string,
    ): string
    shortest_travel_path(
      state_json: string,
      origin: number,
      destination: number,
      stack_json: string,
      phase_json: string,
      other_moves_json: string,
    ): string
    graded_unload_destinations(
      state_json: string,
      draft_combat_moves_json: string,
      selected_index: number,
      phase_json: string,
    ): string
    graded_load_destinations(
      state_json: string,
      draft_combat_moves_json: string,
      selected_index: number,
      phase_json: string,
    ): string
    grade_unit_move(
      state_json: string,
      draft_combat_moves_json: string,
      selected_index: number,
      phase_json: string,
    ): string
    legal_load_cargo(
      state_json: string,
      at: number,
      land: number,
      stack_json: string,
      phase_json: string,
    ): string
    carrier_can_accept_cargoes(carrier_json: string, additions_json: string): boolean
    combat_dice(seed_hex: string, count: number): Uint8Array
    combat_roll_preview(state_json: string): string
    ability_is_active(state_json: string, stack_json: string, ability_json: string): boolean
    enemy_has_ability(
      state_json: string,
      holder_side_json: string,
      ability_json: string,
    ): boolean
  }
}
