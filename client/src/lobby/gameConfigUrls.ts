/**
 * Static 1942 GameConfig URL.
 * The board editor prefers `GET /configs` (server profiles). This file is the
 * fallback when that list cannot be reached. Live games load
 * `GET /games/{id}/config` instead. Display strings are embedded under
 * `strings.en` on the composed document.
 */
export const AA_1942_CONFIG_URL = '/rulesets/aa_1942.json'
