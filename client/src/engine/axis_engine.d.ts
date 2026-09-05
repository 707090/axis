/** Ambient types for wasm-pack output (`npm run build:wasm`). */

declare module '*axis_engine.js' {
  export default function init(
    module_or_path?: RequestInfo | URL | Response | BufferSource | WebAssembly.Module,
  ): Promise<unknown>

  export class WasmQueries {
    constructor(ruleset_json: string)
    pending_battles(state_json: string): string
    resolvable_battles(state_json: string): string
    mobilization_sites(state_json: string): string
    is_territory_hostile(state_json: string, territory: number, power: number): boolean
    is_territory_friendly(state_json: string, territory: number, power: number): boolean
    is_territory_attackable(state_json: string, territory: number, power: number): boolean
    casualty_selection(state_json: string): string
  }
}
