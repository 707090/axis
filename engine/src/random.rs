/// Deterministic LCG; advances `seed` and returns the next u32.
pub fn next_u32(seed: &mut u64) -> u32 {
    *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    (*seed >> 32) as u32
}

pub fn roll_d6(seed: &mut u64) -> u8 {
    (next_u32(seed) % 6) as u8 + 1
}

/// Roll `dice` d6s and return how many results are `<= threshold`.
pub fn roll_hits(seed: &mut u64, dice: u16, threshold: u16) -> u16 {
    let threshold = u8::try_from(threshold).unwrap_or(u8::MAX);
    let mut hits = 0u16;
    for _ in 0..dice {
        if roll_d6(seed) <= threshold {
            hits += 1;
        }
    }
    hits
}
