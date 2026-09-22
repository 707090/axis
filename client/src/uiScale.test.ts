/**
 * UI scale parsing. Run:
 *   npx --yes tsx src/uiScale.test.ts
 */
import { parseUiScale } from './uiScale'

function assert(cond: unknown, msg: string): asserts cond {
  if (!cond) throw new Error(msg)
}

assert(parseUiScale(null) === 1, 'missing value defaults to 1')
assert(parseUiScale('') === 1, 'empty value defaults to 1')
assert(parseUiScale('nope') === 1, 'non-numeric value defaults to 1')
assert(parseUiScale('1.5') === 1.5, 'stored scale is kept')
assert(parseUiScale('0.25') === 1, 'scale below 1 clamps to 1')
assert(parseUiScale('9') === 2, 'scale above 2 clamps to 2')

console.log('uiScale.test.ts ok')
