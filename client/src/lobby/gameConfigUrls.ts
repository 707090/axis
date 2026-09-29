/**
 * Static 1942 GameConfig URL.
 * The board editor prefers `GET /configs` (server profiles). This file is the
 * fallback when that list cannot be reached. Live games load
 * `GET /games/{id}/config` instead.
 */
export const AA_1942_CONFIG_URL = '/rulesets/aa_1942.json'

/** English catalog strings pack for 1942 (until a second pack exists). */
export const AA_1942_STRINGS_URL = '/strings/aa_1942.en.json'
