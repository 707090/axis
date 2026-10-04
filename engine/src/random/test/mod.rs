pub mod hit_miss_seeds;
use hit_miss_seeds::{HIT_MISS_MASK_COUNT, HIT_MISS_PATTERN_LEN, HIT_MISS_SEEDS};

use super::{BatchStream, GameRng, RollSeed, SecureMasterRng};

/// Test RNG that can be swapped between reproducible dice and forced rolls mid-game.
///
/// ```ignore
/// let mut rng = TestGameRng::new();
/// rng.constant(1);
/// state.play_wire(&catalogs, ruleset, &GameConfigOptionalRules::default(), &resolve_combat(sea), &mut rng)?;  // AAA hits with every die
/// rng.constant(6);
/// state.play_wire(&catalogs, ruleset, &GameConfigOptionalRules::default(), &select_aaa_casualty(..), &mut rng)?; // max bombing damage
/// ```
#[derive(Clone, Debug)]
pub struct TestGameRng {
    inner: SecureMasterRng,
    /// Not resume-safe: constant face overrides that bypass the ChaCha stream.
    /// Prefer [`Self::force_hit_miss`] when the roll log must round-trip through
    /// [`super::ReplayRng`] / [`crate::domain::Game::resume_secure`].
    ///
    /// Values are d6 faces (`1..=6`). [`GameRng::roll_uniform`]`(6)` returns `face - 1`; other
    /// limits use `(face - 1) % limit`.
    forced: Vec<u8>,
    next_forced: usize,
    /// Resume-safe HIT/MISS mask into [`HIT_MISS_SEEDS`]. Armed until cleared.
    hit_miss_mask: Option<u32>,
    /// Dice stream restarted from the precached seed whenever a hit/miss pattern is armed.
    hit_miss_stream: BatchStream,
}

impl TestGameRng {
    /// Reproducible pseudo-random dice from a fixed master seed.
    pub fn new() -> Self {
        Self::from_master([0xa5; 32])
    }

    pub fn from_master(master: [u8; 32]) -> Self {
        Self {
            inner: SecureMasterRng::from_master(master),
            forced: Vec::new(),
            next_forced: 0,
            hit_miss_mask: None,
            hit_miss_stream: BatchStream::default(),
        }
    }

    /// Every subsequent die shows `face` until the forcing is changed.
    ///
    /// Not resume-safe: bypasses the ChaCha stream, so published batch seeds will not reproduce
    /// these faces under [`super::ReplayRng`]. Use [`Self::force_hit_miss`] for persisted tests.
    pub fn constant(&mut self, face: u8) {
        self.force_rolls_cycling([face]);
    }

    /// Hand out these roll results in order, cycling once exhausted — for cases a single forced
    /// roll cannot express (e.g. exactly one of two AAA dice hits).
    ///
    /// Not resume-safe: bypasses the ChaCha stream, so published batch seeds will not reproduce
    /// these faces under [`super::ReplayRng`]. Use [`Self::force_hit_miss`] for persisted tests.
    pub fn force_rolls_cycling(&mut self, rolls: impl IntoIterator<Item = u8>) {
        self.hit_miss_mask = None;
        self.forced = rolls.into_iter().collect();
        self.next_forced = 0;
    }

    /// Arm a resume-safe HIT/MISS pattern for subsequent batches.
    ///
    /// `true` = HIT (face 1), `false` = MISS (face 6). Patterns shorter than
    /// [`HIT_MISS_PATTERN_LEN`] are padded with MISS. Patterns longer than that return an error.
    ///
    /// While armed, [`GameRng::begin_batch`] still advances the inner [`SecureMasterRng`] (so
    /// [`crate::domain::Game::resume_secure`] stays in lockstep with the roll log), but returns a
    /// precached ChaCha-compatible seed from [`HIT_MISS_SEEDS`] and draws dice from that stream.
    pub fn force_hit_miss(&mut self, pattern: &[bool]) -> Result<(), String> {
        if pattern.len() > HIT_MISS_PATTERN_LEN {
            return Err(format!(
                "force_hit_miss: pattern length {} exceeds maximum {HIT_MISS_PATTERN_LEN}",
                pattern.len()
            ));
        }
        let mut mask = 0u32;
        for (i, &is_hit) in pattern.iter().enumerate() {
            if is_hit {
                mask |= 1 << i;
            }
        }
        // Bits beyond `pattern.len()` stay clear ⇒ MISS padding to HIT_MISS_PATTERN_LEN.
        debug_assert!((mask as usize) < HIT_MISS_MASK_COUNT);
        self.forced.clear();
        self.next_forced = 0;
        self.hit_miss_mask = Some(mask);
        Ok(())
    }

    /// Back to reproducible pseudo-random dice.
    pub fn real_dice(&mut self) {
        self.hit_miss_mask = None;
        self.force_rolls_cycling([]);
    }
}

impl Default for TestGameRng {
    fn default() -> Self {
        Self::new()
    }
}

impl GameRng for TestGameRng {
    fn begin_batch(&mut self) -> RollSeed {
        // Always mint on the inner master so `next_batch` / roll_log length stay aligned for
        // `Game::resume_secure` even when we discard the master-derived sub-seed.
        let minted = self.inner.begin_batch();
        if let Some(mask) = self.hit_miss_mask {
            let seed = RollSeed(HIT_MISS_SEEDS[mask as usize]);
            self.hit_miss_stream.restart(seed);
            return seed;
        }
        minted
    }

    fn roll_uniform(&mut self, limit: u16) -> u16 {
        assert!(limit >= 1, "roll_uniform limit must be >= 1");
        if self.hit_miss_mask.is_some() {
            // HIT/MISS seeds are authored as d6 faces; map through the d6 wrapper path.
            if limit == 6 {
                return u16::from(self.hit_miss_stream.roll_uniform(6));
            }
            return self.hit_miss_stream.roll_uniform(limit);
        }
        if self.forced.is_empty() {
            return self.inner.roll_uniform(limit);
        }
        let face = self.forced[self.next_forced % self.forced.len()];
        self.next_forced += 1;
        let zero_based = u16::from(face).saturating_sub(1);
        if limit == 6 {
            return zero_based.min(5);
        }
        zero_based % limit
    }
}

impl From<TestGameRng> for super::GameRngBox {
    fn from(rng: TestGameRng) -> Self {
        Self::Test(rng)
    }
}
