//! Shared ChaCha20 block + HIT/MISS trial logic (CPU reference matching the WGSL kernel).

use rand_chacha::ChaCha20Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};

/// Same rejection bound as `axis_engine::random`.
pub const D6_LIMIT: u32 = u32::MAX - (u32::MAX % 6);
pub const HIT: u8 = 1;
pub const MISS: u8 = 6;

/// One ChaCha20 block yields 16 `u32` words ⇒ longest stream we can force without a second block.
pub const MAX_PATTERN_LEN: usize = 16;

const CHA_CONST: [u32; 4] = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574];

#[inline(always)]
fn rotl(x: u32, n: u32) -> u32 {
    x.rotate_left(n)
}

#[inline(always)]
fn quarter_round(state: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    state[a] = state[a].wrapping_add(state[b]);
    state[d] = rotl(state[d] ^ state[a], 16);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] = rotl(state[b] ^ state[c], 12);
    state[a] = state[a].wrapping_add(state[b]);
    state[d] = rotl(state[d] ^ state[a], 8);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] = rotl(state[b] ^ state[c], 7);
}

/// First ChaCha20 block keystream (20 rounds) — must match `ChaCha20Rng::next_u32` words 0..15.
pub fn chacha20_block(key_words: &[u32; 8]) -> [u32; 16] {
    let mut state = [0u32; 16];
    state[0..4].copy_from_slice(&CHA_CONST);
    state[4..12].copy_from_slice(key_words);
    let mut working = state;
    for _ in 0..10 {
        quarter_round(&mut working, 0, 4, 8, 12);
        quarter_round(&mut working, 1, 5, 9, 13);
        quarter_round(&mut working, 2, 6, 10, 14);
        quarter_round(&mut working, 3, 7, 11, 15);
        quarter_round(&mut working, 0, 5, 10, 15);
        quarter_round(&mut working, 1, 6, 11, 12);
        quarter_round(&mut working, 2, 7, 8, 13);
        quarter_round(&mut working, 3, 4, 9, 14);
    }
    let mut out = [0u32; 16];
    for i in 0..16 {
        out[i] = working[i].wrapping_add(state[i]);
    }
    out
}

pub fn seed_bytes_from_key_words(key: &[u32; 8]) -> [u8; 32] {
    let mut seed = [0u8; 32];
    for (i, word) in key.iter().enumerate() {
        seed[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    seed
}

pub fn key_words_from_seed_bytes(seed: &[u8; 32]) -> [u32; 8] {
    let mut key = [0u32; 8];
    for i in 0..8 {
        key[i] = u32::from_le_bytes(seed[i * 4..i * 4 + 4].try_into().unwrap());
    }
    key
}

/// Same candidate layout as the WGSL kernel.
pub fn candidate_key(batch_base: u64, nonce: &[u32; 6], gid: u32) -> [u32; 8] {
    let idx = batch_base.wrapping_add(u64::from(gid));
    let lo = idx as u32;
    let hi = (idx >> 32) as u32;
    [
        lo,
        hi,
        nonce[0],
        nonce[1],
        nonce[2],
        nonce[3],
        nonce[4] ^ gid,
        nonce[5] ^ lo ^ gid.wrapping_mul(0x9e37_79b9),
    ]
}

/// GPU-path trial: reject any out-of-range draw; require each face ∈ {HIT, MISS}.
pub fn try_hit_miss_mask(key: &[u32; 8], pattern_len: usize) -> Option<u32> {
    debug_assert!(pattern_len >= 1 && pattern_len <= MAX_PATTERN_LEN);
    let words = chacha20_block(key);
    let mut mask = 0u32;
    for i in 0..pattern_len {
        let draw = words[i];
        if draw >= D6_LIMIT {
            return None;
        }
        let face = (draw % 6) as u8 + 1;
        if face == HIT {
            mask |= 1 << i;
        } else if face != MISS {
            return None;
        }
    }
    Some(mask)
}

pub fn faces_for_mask(mask: u32, pattern_len: usize) -> Vec<u8> {
    (0..pattern_len).map(|i| if mask & (1 << i) != 0 { HIT } else { MISS }).collect()
}

pub fn format_faces(faces: &[u8]) -> String {
    faces.iter().map(|&f| if f == HIT { "HIT" } else { "MISS" }).collect::<Vec<_>>().join(" ")
}

/// Full engine-compatible expansion (with rejection sampling).
pub fn dice_from_seed(seed: [u8; 32], count: usize) -> Vec<u8> {
    let mut rng = ChaCha20Rng::from_seed(seed);
    (0..count)
        .map(|_| {
            loop {
                let draw = rng.next_u32();
                if draw < D6_LIMIT {
                    return (draw % 6) as u8 + 1;
                }
            }
        })
        .collect()
}

/// Panic if our block words disagree with `rand_chacha` for a few seeds.
pub fn assert_chacha_matches_rand_chacha() {
    for seed in [[0u8; 32], [0xa5; 32], {
        let mut s = [0u8; 32];
        for (i, b) in s.iter_mut().enumerate() {
            *b = i as u8;
        }
        s
    }] {
        let key = key_words_from_seed_bytes(&seed);
        let ours = chacha20_block(&key);
        let mut rng = ChaCha20Rng::from_seed(seed);
        for (i, &word) in ours.iter().enumerate() {
            let theirs = rng.next_u32();
            assert_eq!(word, theirs, "ChaCha word {i} mismatch for seed {seed:02x?}");
        }
    }
}

pub fn mask_count(pattern_len: usize) -> usize {
    1usize << pattern_len
}
