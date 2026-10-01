//! WGSL compute: try many candidate seeds in parallel; claim HIT/MISS masks.
//!
//! Each invocation builds a 32-byte seed from (batch_base + gid, nonce), runs one ChaCha20 block
//! (matching `rand_chacha::ChaCha20Rng` words 0..15), and if the first `pattern_len` draws are all
//! `< D6_LIMIT` and each face is HIT(1) or MISS(6), atomically claims that mask's seed slot.
//! Seeds that would need rejection sampling are discarded outright.
//!
//! `pattern_len` is a uniform (1..=16). Storage buffers are runtime-sized: `found[mask_count]`,
//! `seeds[mask_count * 8]`.

struct Params {
    batch_base: u32,
    batch_base_hi: u32,
    nonce0: u32,
    nonce1: u32,
    nonce2: u32,
    nonce3: u32,
    nonce4: u32,
    nonce5: u32,
    pattern_len: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read_write> found: array<atomic<u32>>;
@group(0) @binding(2) var<storage, read_write> seeds: array<u32>;

// u32::MAX - (u32::MAX % 6) == 0xFFFFFFFC
const D6_LIMIT: u32 = 0xfffffffcu;
const HIT: u32 = 1u;
const MISS: u32 = 6u;

fn rotl(x: u32, n: u32) -> u32 {
    return (x << n) | (x >> (32u - n));
}

fn quarter_round(state: ptr<function, array<u32, 16>>, a: u32, b: u32, c: u32, d: u32) {
    (*state)[a] = (*state)[a] + (*state)[b];
    (*state)[d] = rotl((*state)[d] ^ (*state)[a], 16u);
    (*state)[c] = (*state)[c] + (*state)[d];
    (*state)[b] = rotl((*state)[b] ^ (*state)[c], 12u);
    (*state)[a] = (*state)[a] + (*state)[b];
    (*state)[d] = rotl((*state)[d] ^ (*state)[a], 8u);
    (*state)[c] = (*state)[c] + (*state)[d];
    (*state)[b] = rotl((*state)[b] ^ (*state)[c], 7u);
}

fn chacha20_block(key: array<u32, 8>) -> array<u32, 16> {
    var state: array<u32, 16>;
    state[0] = 0x61707865u;
    state[1] = 0x3320646eu;
    state[2] = 0x79622d32u;
    state[3] = 0x6b206574u;
    state[4] = key[0];
    state[5] = key[1];
    state[6] = key[2];
    state[7] = key[3];
    state[8] = key[4];
    state[9] = key[5];
    state[10] = key[6];
    state[11] = key[7];
    state[12] = 0u;
    state[13] = 0u;
    state[14] = 0u;
    state[15] = 0u;

    var working = state;
    for (var i = 0u; i < 10u; i++) {
        quarter_round(&working, 0u, 4u, 8u, 12u);
        quarter_round(&working, 1u, 5u, 9u, 13u);
        quarter_round(&working, 2u, 6u, 10u, 14u);
        quarter_round(&working, 3u, 7u, 11u, 15u);
        quarter_round(&working, 0u, 5u, 10u, 15u);
        quarter_round(&working, 1u, 6u, 11u, 12u);
        quarter_round(&working, 2u, 7u, 8u, 13u);
        quarter_round(&working, 3u, 4u, 9u, 14u);
    }

    var out: array<u32, 16>;
    for (var i = 0u; i < 16u; i++) {
        out[i] = working[i] + state[i];
    }
    return out;
}

fn candidate_key(gid: u32) -> array<u32, 8> {
    let lo = params.batch_base + gid;
    var carry = 0u;
    if (lo < params.batch_base) {
        carry = 1u;
    }
    let hi = params.batch_base_hi + carry;
    var key: array<u32, 8>;
    key[0] = lo;
    key[1] = hi;
    key[2] = params.nonce0;
    key[3] = params.nonce1;
    key[4] = params.nonce2;
    key[5] = params.nonce3;
    key[6] = params.nonce4 ^ gid;
    key[7] = params.nonce5 ^ lo ^ (gid * 0x9e3779b9u);
    return key;
}

@compute @workgroup_size(256)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let gid = global_id.x;
    let key = candidate_key(gid);
    let words = chacha20_block(key);
    let pattern_len = params.pattern_len;

    var mask = 0u;
    for (var i = 0u; i < pattern_len; i++) {
        let draw = words[i];
        if (draw >= D6_LIMIT) {
            return;
        }
        let face = (draw % 6u) + 1u;
        if (face == HIT) {
            mask = mask | (1u << i);
        } else if (face != MISS) {
            return;
        }
    }

    let slot = atomicCompareExchangeWeak(&found[mask], 0u, 1u);
    if (slot.exchanged) {
        let base = mask * 8u;
        for (var i = 0u; i < 8u; i++) {
            seeds[base + i] = key[i];
        }
    }
}
