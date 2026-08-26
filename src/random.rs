/// Deterministic LCG; advances `seed` and returns the next u32.
pub fn next_u32(seed: &mut u64) -> u32 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1);
    (*seed >> 32) as u32
}

pub fn roll_d6(seed: &mut u64) -> u8 {
    (next_u32(seed) % 6) as u8 + 1
}