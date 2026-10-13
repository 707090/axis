//! Game randomness: a secret master seed that mints one public sub-seed per roll batch.
//!
//! A *batch* is a group of rolls with no player decision inside it (shore bombardment, one AAA
//! volley, one combat round's simultaneous fire, one strategic-bombing damage roll, research
//! success dice). Each batch gets a fresh [`RollSeed`] derived from the secret master, and only
//! the sub-seed is published. Rolls that already happened are therefore reproducible by anyone,
//! while the next batch stays unpredictable — an attacker cannot preview the coming round before
//! choosing to press.

use hkdf::Hkdf;
use rand_chacha::ChaCha20Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use sha2::Sha256;

/// Domain separation for batch-seed derivation. Bump if the derivation changes meaning.
const BATCH_INFO: &[u8] = b"axis-roll-batch-v1";

/// Public per-batch sub-seed. Safe to publish once its rolls have resolved.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct RollSeed(pub [u8; 32]);

impl RollSeed {
    pub fn to_hex(&self) -> String {
        self.0.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        if hex.len() != 64 {
            return None;
        }
        let mut bytes = [0u8; 32];
        for (byte, pair) in bytes.iter_mut().zip(hex.as_bytes().chunks_exact(2)) {
            *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
        }
        Some(Self(bytes))
    }
}

/// Dice / uniform source for one game. Implementors differ only in where batch seeds come from.
pub trait GameRng {
    /// Start a new roll batch and return its public sub-seed.
    ///
    /// Every subsequent [`Self::roll_uniform`] / [`Self::roll_d6`] draws from this batch until the
    /// next `begin_batch`.
    fn begin_batch(&mut self) -> RollSeed;

    /// Uniform value in `0..limit` (`limit >= 1`).
    fn roll_uniform(&mut self, limit: u16) -> u16;

    /// Roll one d6 (faces `1..=6`). Default: [`Self::roll_uniform`]`(6) + 1`.
    fn roll_d6(&mut self) -> u8 {
        u8::try_from(self.roll_uniform(6)).expect("limit 6 fits u8") + 1
    }
}

/// Roll `dice` d6 in the current batch and count results `<= threshold`.
///
/// [`DiceMode::LowLuck`] resolves `floor(dice * threshold / 6)` automatic hits plus one remainder
/// die against `dice * threshold % 6` (classic Low Luck expected-hit math).
pub fn roll_hits(rng: &mut dyn GameRng, dice: u16, threshold: u16, mode: &crate::domain::api::openapi_gen::DiceMode) -> u16 {
    roll_hits_with_policy(rng, dice, threshold, mode, crate::domain::tech::RollPolicy::Single)
}

/// Like [`roll_hits`], but each unit may consume a [`RollPolicy`](crate::domain::tech::RollPolicy).
///
/// [`RollPolicy::BestOfTwo`](crate::domain::tech::RollPolicy::BestOfTwo) (Heavy Bombers combat):
/// per unit, roll two dice and keep the minimum face (most favorable for `<= threshold` hits).
/// Low Luck uses the best-of-two hit probability `1 - ((6-t)/6)^2` rather than doubling dice.
pub fn roll_hits_with_policy(
    rng: &mut dyn GameRng,
    dice: u16,
    threshold: u16,
    mode: &crate::domain::api::openapi_gen::DiceMode,
    policy: crate::domain::tech::RollPolicy,
) -> u16 {
    use crate::domain::api::openapi_gen::DiceMode;
    use crate::domain::tech::RollPolicy;

    if dice == 0 || threshold == 0 {
        return 0;
    }
    match (mode, policy) {
        (DiceMode::Normal, RollPolicy::Single) => {
            let threshold = u8::try_from(threshold).unwrap_or(u8::MAX);
            let mut hits = 0u16;
            for _ in 0..dice {
                if rng.roll_d6() <= threshold {
                    hits += 1;
                }
            }
            hits
        }
        (DiceMode::Normal, RollPolicy::BestOfTwo) => {
            let threshold = u8::try_from(threshold).unwrap_or(u8::MAX);
            let mut hits = 0u16;
            for _ in 0..dice {
                let a = rng.roll_d6();
                let b = rng.roll_d6();
                if a.min(b) <= threshold {
                    hits += 1;
                }
            }
            hits
        }
        (DiceMode::LowLuck, RollPolicy::Single) => {
            let face = u32::from(threshold.min(6));
            let product = u32::from(dice) * face;
            let automatic = (product / 6) as u16;
            let remainder = (product % 6) as u8;
            if remainder == 0 {
                automatic
            } else if rng.roll_d6() <= remainder {
                automatic.saturating_add(1)
            } else {
                automatic
            }
        }
        (DiceMode::LowLuck, RollPolicy::BestOfTwo) => {
            // P(min(d1,d2) <= t) = 1 - ((6-t)/6)^2 = (36 - (6-t)^2) / 36.
            let t = u32::from(threshold.min(6));
            let miss_faces = 6u32.saturating_sub(t);
            let fav = 36 - miss_faces * miss_faces;
            let product = u32::from(dice) * fav;
            let automatic = (product / 36) as u16;
            let remainder = (product % 36) as u16;
            if remainder == 0 {
                automatic
            } else if rng.roll_uniform(36) < remainder {
                automatic.saturating_add(1)
            } else {
                automatic
            }
        }
    }
}

/// One industrial-damage face for SBR. [`RollPolicy::BestOfTwo`] keeps the higher face.
pub fn roll_damage_die(rng: &mut dyn GameRng, policy: crate::domain::tech::RollPolicy) -> u16 {
    use crate::domain::tech::RollPolicy;
    match policy {
        RollPolicy::Single => u16::from(rng.roll_d6()),
        RollPolicy::BestOfTwo => {
            let a = rng.roll_d6();
            let b = rng.roll_d6();
            u16::from(a.max(b))
        }
    }
}

/// Expand a published batch seed into `count` d6 faces for UI / audit.
///
/// Does not mint a new batch — restarts a [`ReplayRng`] on `seed` and draws `count` dice.
pub fn dice_from_seed(seed: RollSeed, count: u16) -> Vec<u8> {
    let mut rng = ReplayRng::new(vec![seed]);
    let _ = rng.begin_batch();
    (0..count).map(|_| rng.roll_d6()).collect()
}

/// ChaCha20 stream for the batch currently in progress.
///
/// Rolling before any batch has started would draw dice that no published sub-seed can reproduce,
/// silently breaking every later replay, so it panics instead.
#[derive(Clone, Debug, Default)]
pub(crate) struct BatchStream(Option<ChaCha20Rng>);

impl BatchStream {
    pub(crate) fn restart(&mut self, seed: RollSeed) {
        self.0 = Some(ChaCha20Rng::from_seed(seed.0));
    }

    pub(crate) fn roll_uniform(&mut self, limit: u16) -> u16 {
        assert!(limit >= 1, "roll_uniform limit must be >= 1");
        let stream = self.0.as_mut().expect("roll_uniform outside a roll batch; call begin_batch first");
        if limit == 1 {
            return 0;
        }
        let limit_u32 = u32::from(limit);
        let max = (u32::MAX / limit_u32) * limit_u32;
        loop {
            let draw = stream.next_u32();
            if draw < max {
                return (draw % limit_u32) as u16;
            }
        }
    }
}

/// Production RNG: HKDF-SHA256 batch derivation from a secret 32-byte master, ChaCha20 per batch.
///
/// The master never leaves the server. Leaking a batch seed reveals that batch's dice and nothing
/// else — batch seeds cannot be walked forwards or backwards without the master.
#[derive(Clone, Debug)]
pub struct SecureMasterRng {
    master: [u8; 32],
    next_batch: u64,
    stream: BatchStream,
}

impl SecureMasterRng {
    pub fn from_master(master: [u8; 32]) -> Self {
        Self::from_master_at(master, 0)
    }

    /// Resume minting after `next_batch` batches have already been published (e.g. after reload).
    pub fn from_master_at(master: [u8; 32], next_batch: u64) -> Self {
        Self {
            master,
            next_batch,
            stream: BatchStream::default(),
        }
    }
}

impl GameRng for SecureMasterRng {
    fn begin_batch(&mut self) -> RollSeed {
        let mut info = [0u8; BATCH_INFO.len() + 8];
        info[..BATCH_INFO.len()].copy_from_slice(BATCH_INFO);
        info[BATCH_INFO.len()..].copy_from_slice(&self.next_batch.to_be_bytes());

        let mut seed = [0u8; 32];
        Hkdf::<Sha256>::new(None, &self.master).expand(&info, &mut seed).expect("32 bytes is within HKDF-SHA256 output limits");

        self.next_batch += 1;
        let seed = RollSeed(seed);
        self.stream.restart(seed);
        seed
    }

    fn roll_uniform(&mut self, limit: u16) -> u16 {
        self.stream.roll_uniform(limit)
    }
}

/// Replays a game from its public roll log — no master seed required.
///
/// This is the audit / scrub path: identical dice to the live game, with no ability to roll anything
/// new. Running past the end of the log means the replay diverged from the recorded game, which
/// callers detect via [`Self::missing`].
#[derive(Clone, Debug)]
pub struct ReplayRng {
    batches: Vec<RollSeed>,
    next: usize,
    missing: usize,
    stream: BatchStream,
}

impl ReplayRng {
    pub fn new(batches: Vec<RollSeed>) -> Self {
        Self {
            batches,
            next: 0,
            missing: 0,
            stream: BatchStream::default(),
        }
    }

    /// Batch seeds consumed so far.
    pub fn consumed(&self) -> usize {
        self.next
    }

    /// Batches requested past the end of the log. Nonzero means desync.
    pub fn missing(&self) -> usize {
        self.missing
    }
}

impl GameRng for ReplayRng {
    fn begin_batch(&mut self) -> RollSeed {
        let seed = match self.batches.get(self.next) {
            Some(&seed) => {
                self.next += 1;
                seed
            }
            None => {
                self.missing += 1;
                RollSeed([0u8; 32])
            }
        };
        self.stream.restart(seed);
        seed
    }

    fn roll_uniform(&mut self, limit: u16) -> u16 {
        self.stream.roll_uniform(limit)
    }
}

/// Wraps another RNG to append every minted batch seed to a game's public roll log.
pub struct RecordingRng<'a> {
    pub inner: &'a mut dyn GameRng,
    pub log: &'a mut Vec<RollSeed>,
}

impl GameRng for RecordingRng<'_> {
    fn begin_batch(&mut self) -> RollSeed {
        let seed = self.inner.begin_batch();
        self.log.push(seed);
        seed
    }

    fn roll_uniform(&mut self, limit: u16) -> u16 {
        self.inner.roll_uniform(limit)
    }
}

/// Owned RNG for a [`Game`](crate::domain::Game), which stays `Clone`/`Debug`.
#[derive(Clone, Debug)]
pub enum GameRngBox {
    Secure(SecureMasterRng),
    #[cfg(any(test, feature = "test-support"))]
    Test(test::TestGameRng),
    Replay(ReplayRng),
}

impl GameRng for GameRngBox {
    fn begin_batch(&mut self) -> RollSeed {
        match self {
            Self::Secure(rng) => rng.begin_batch(),
            #[cfg(any(test, feature = "test-support"))]
            Self::Test(rng) => rng.begin_batch(),
            Self::Replay(rng) => rng.begin_batch(),
        }
    }

    fn roll_uniform(&mut self, limit: u16) -> u16 {
        match self {
            Self::Secure(rng) => rng.roll_uniform(limit),
            #[cfg(any(test, feature = "test-support"))]
            Self::Test(rng) => rng.roll_uniform(limit),
            Self::Replay(rng) => rng.roll_uniform(limit),
        }
    }
}

impl From<SecureMasterRng> for GameRngBox {
    fn from(rng: SecureMasterRng) -> Self {
        Self::Secure(rng)
    }
}

impl From<ReplayRng> for GameRngBox {
    fn from(rng: ReplayRng) -> Self {
        Self::Replay(rng)
    }
}

#[cfg(any(test, feature = "test-support"))]
pub mod test;

#[cfg(test)]
mod tests {
    use super::test::TestGameRng;
    use super::test::hit_miss_seeds::{HIT_MISS_MASK_COUNT, HIT_MISS_PATTERN_LEN, HIT_MISS_SEEDS};
    use super::*;
    use crate::domain::api::openapi_gen::DiceMode;
    use crate::domain::catalog::test::{HIT, MISS};

    #[test]
    fn roll_seed_hex_round_trips() {
        let seed = RollSeed([7u8; 32]);
        let hex = seed.to_hex();
        assert_eq!(hex.len(), 64);
        assert_eq!(RollSeed::from_hex(&hex), Some(seed));
        assert_eq!(RollSeed::from_hex("beef"), None);
        assert_eq!(RollSeed::from_hex(&"z".repeat(64)), None);
    }

    #[test]
    fn dice_from_seed_matches_live_batch_draws() {
        let mut live = SecureMasterRng::from_master([9u8; 32]);
        let seed = live.begin_batch();
        let expected: Vec<u8> = (0..12).map(|_| live.roll_d6()).collect();
        assert_eq!(dice_from_seed(seed, 12), expected);
        assert!((1..=6).contains(&dice_from_seed(seed, 1)[0]));
    }

    #[test]
    fn batches_are_distinct_and_reproducible_from_their_seed() {
        let mut live = SecureMasterRng::from_master([1u8; 32]);
        let first = live.begin_batch();
        let first_dice: Vec<u8> = (0..8).map(|_| live.roll_d6()).collect();
        let second = live.begin_batch();
        let second_dice: Vec<u8> = (0..8).map(|_| live.roll_d6()).collect();
        assert_ne!(first, second, "each batch must get a fresh sub-seed");

        // A client holding only the published sub-seeds reproduces the same dice.
        let mut replay = ReplayRng::new(vec![first, second]);
        replay.begin_batch();
        assert_eq!((0..8).map(|_| replay.roll_d6()).collect::<Vec<_>>(), first_dice);
        replay.begin_batch();
        assert_eq!((0..8).map(|_| replay.roll_d6()).collect::<Vec<_>>(), second_dice);
        assert_eq!(replay.missing(), 0);
        assert_eq!(replay.consumed(), 2);
    }

    #[test]
    fn from_master_at_continues_the_batch_sequence() {
        let master = [9u8; 32];
        let mut control = SecureMasterRng::from_master(master);
        let _ = control.begin_batch();
        let _ = control.begin_batch();
        let expected = control.begin_batch();

        let mut resumed = SecureMasterRng::from_master_at(master, 2);
        assert_eq!(resumed.begin_batch(), expected);
    }

    #[test]
    fn published_batch_does_not_reveal_the_next_one() {
        let mut master = SecureMasterRng::from_master([2u8; 32]);
        let published = master.begin_batch();
        let next = master.begin_batch();

        // Everything a client can see about the resolved batch, run forward as far as it likes.
        let mut peek = ReplayRng::new(vec![published]);
        peek.begin_batch();
        let peeked: Vec<u8> = (0..64).map(|_| peek.roll_d6()).collect();

        let mut actual = ReplayRng::new(vec![next]);
        actual.begin_batch();
        let actual_dice: Vec<u8> = (0..64).map(|_| actual.roll_d6()).collect();
        assert_ne!(peeked, actual_dice);
    }

    #[test]
    fn replay_past_the_end_of_the_log_is_reported() {
        let mut replay = ReplayRng::new(vec![RollSeed([3u8; 32])]);
        replay.begin_batch();
        replay.begin_batch();
        assert_eq!(replay.missing(), 1);
    }

    #[test]
    fn recording_captures_every_batch_seed() {
        let mut inner = SecureMasterRng::from_master([4u8; 32]);
        let mut log = Vec::new();
        let mut recording = RecordingRng {
            inner: &mut inner,
            log: &mut log,
        };
        let first = recording.begin_batch();
        recording.roll_d6();
        let second = recording.begin_batch();
        assert_eq!(log, vec![first, second]);
    }

    #[test]
    fn force_hit_miss_rejects_patterns_longer_than_table() {
        let mut rng = TestGameRng::new();
        let too_long = vec![true; HIT_MISS_PATTERN_LEN + 1];
        let err = rng.force_hit_miss(&too_long).expect_err("over-long pattern must fail");
        assert!(err.contains(&format!("exceeds maximum {HIT_MISS_PATTERN_LEN}")), "{err}");
    }

    #[test]
    fn force_hit_miss_pads_with_miss_and_encodes_lsb_first() {
        // mask 0 = all MISS; mask 1 = HIT then MISS…; mask 2 = MISS HIT then MISS….
        let all_miss = vec![MISS; HIT_MISS_PATTERN_LEN];
        assert_eq!(dice_from_seed(RollSeed(HIT_MISS_SEEDS[0]), HIT_MISS_PATTERN_LEN as u16), all_miss);

        let mut mask1 = vec![MISS; HIT_MISS_PATTERN_LEN];
        mask1[0] = HIT;
        assert_eq!(dice_from_seed(RollSeed(HIT_MISS_SEEDS[1]), HIT_MISS_PATTERN_LEN as u16), mask1);

        let mut mask2 = vec![MISS; HIT_MISS_PATTERN_LEN];
        mask2[1] = HIT;
        assert_eq!(dice_from_seed(RollSeed(HIT_MISS_SEEDS[2]), HIT_MISS_PATTERN_LEN as u16), mask2);

        let mut rng = TestGameRng::new();
        rng.force_hit_miss(&[true]).unwrap(); // pad → mask 1
        let seed = rng.begin_batch();
        assert_eq!(seed, RollSeed(HIT_MISS_SEEDS[1]));
        assert_eq!((0..HIT_MISS_PATTERN_LEN).map(|_| rng.roll_d6()).collect::<Vec<_>>(), mask1);
    }

    #[test]
    fn force_hit_miss_recording_replays_identical_faces() {
        let mut rng = TestGameRng::from_master([0x44; 32]);
        // HIT MISS HIT (+ MISS padding) → mask 0b101 = 5
        rng.force_hit_miss(&[true, false, true]).unwrap();

        let mut log = Vec::new();
        let faces = {
            let mut recording = RecordingRng {
                inner: &mut rng,
                log: &mut log,
            };
            let seed = recording.begin_batch();
            assert_eq!(seed, RollSeed(HIT_MISS_SEEDS[0b101]));
            let faces: Vec<u8> = (0..HIT_MISS_PATTERN_LEN).map(|_| recording.roll_d6()).collect();
            let mut expected = vec![MISS; HIT_MISS_PATTERN_LEN];
            expected[0] = HIT;
            expected[2] = HIT;
            assert_eq!(faces, expected);
            assert_eq!(dice_from_seed(seed, HIT_MISS_PATTERN_LEN as u16), faces);
            faces
        };
        assert_eq!(log.len(), 1);
        assert_eq!(log[0], RollSeed(HIT_MISS_SEEDS[0b101]));

        let mut replay = ReplayRng::new(log);
        replay.begin_batch();
        assert_eq!((0..HIT_MISS_PATTERN_LEN).map(|_| replay.roll_d6()).collect::<Vec<_>>(), faces);
        assert_eq!(replay.missing(), 0);
    }

    #[test]
    fn force_hit_miss_keeps_master_batch_index_in_lockstep_for_resume() {
        let master = [0x7e; 32];
        let mut rng = TestGameRng::from_master(master);
        rng.force_hit_miss(&[false, true]).unwrap(); // mask 2

        let mut log = Vec::new();
        {
            let mut recording = RecordingRng {
                inner: &mut rng,
                log: &mut log,
            };
            let forced_seed = recording.begin_batch();
            assert_eq!(forced_seed, RollSeed(HIT_MISS_SEEDS[2]));
            assert_ne!(
                forced_seed,
                SecureMasterRng::from_master(master).begin_batch(),
                "forced batch must publish the precached seed, not the discarded master mint"
            );
            let _ = recording.roll_d6();
        }

        // After the forced batch, real dice must continue as from_master_at(master, log.len()).
        rng.real_dice();
        let continued = rng.begin_batch();
        let mut resumed = SecureMasterRng::from_master_at(master, log.len() as u64);
        assert_eq!(resumed.begin_batch(), continued);
    }

    #[test]
    fn hit_miss_seeds_table_matches_every_mask() {
        for mask in 0..HIT_MISS_MASK_COUNT {
            let expected: Vec<u8> = (0..HIT_MISS_PATTERN_LEN).map(|i| if mask & (1 << i) != 0 { HIT } else { MISS }).collect();
            assert_eq!(
                dice_from_seed(RollSeed(HIT_MISS_SEEDS[mask]), HIT_MISS_PATTERN_LEN as u16),
                expected,
                "HIT_MISS_SEEDS[{mask}] must expand to {expected:?}"
            );
        }
    }

    #[test]
    fn forced_rolls_apply_until_changed() {
        let mut rng = TestGameRng::new();
        rng.constant(HIT);
        rng.begin_batch();
        assert!((0..20).all(|_| rng.roll_d6() == HIT));
        assert_eq!(roll_hits(&mut rng, 5, 1, &DiceMode::Normal), 5);

        rng.constant(MISS);
        assert!((0..20).all(|_| rng.roll_d6() == MISS));
        assert_eq!(roll_hits(&mut rng, 5, 5, &DiceMode::Normal), 0);

        rng.force_rolls_cycling([HIT, MISS]);
        assert_eq!((0..4).map(|_| rng.roll_d6()).collect::<Vec<_>>(), vec![HIT, MISS, HIT, MISS]);
        assert_eq!(roll_hits(&mut rng, 4, 1, &DiceMode::Normal), 2, "half the dice hit at threshold 1");

        rng.real_dice();
        assert!((0..60).map(|_| rng.roll_d6()).any(|face| face != 6));
    }

    #[test]
    fn low_luck_uses_expected_hits_plus_remainder_die() {
        let mut rng = TestGameRng::new();
        rng.begin_batch();
        // 10 dice at 1: floor(10/6)=1 automatic, remainder 4 → one die <= 4.
        rng.constant(HIT);
        assert_eq!(roll_hits(&mut rng, 10, 1, &DiceMode::LowLuck), 2);
        rng.constant(MISS);
        assert_eq!(roll_hits(&mut rng, 10, 1, &DiceMode::LowLuck), 1);
        // Exact multiple of 6: no remainder die.
        assert_eq!(roll_hits(&mut rng, 6, 1, &DiceMode::LowLuck), 1);
        assert_eq!(roll_hits(&mut rng, 0, 1, &DiceMode::LowLuck), 0);
    }

    #[test]
    fn best_of_two_keeps_min_face_for_hits_and_max_for_damage() {
        use crate::domain::tech::RollPolicy;

        let mut rng = TestGameRng::new();
        rng.begin_batch();
        // Faces 6 then 1 → min 1 hits at threshold 1; single die of 6 would miss.
        rng.force_rolls_cycling([MISS, HIT]);
        assert_eq!(roll_hits_with_policy(&mut rng, 1, 1, &DiceMode::Normal, RollPolicy::BestOfTwo), 1);
        // Damage keeps the higher face.
        rng.force_rolls_cycling([HIT, MISS]);
        assert_eq!(roll_damage_die(&mut rng, RollPolicy::BestOfTwo), u16::from(MISS));
        // Low Luck best-of-two at threshold 1: fav=11/36 per die; 36 dice → exactly 11 automatic.
        assert_eq!(roll_hits_with_policy(&mut rng, 36, 1, &DiceMode::LowLuck, RollPolicy::BestOfTwo), 11);
    }

    #[test]
    fn dice_cover_every_face_within_range() {
        let mut rng = SecureMasterRng::from_master([5u8; 32]);
        rng.begin_batch();
        let mut seen = [false; 6];
        for _ in 0..600 {
            let face = rng.roll_d6();
            assert!((1..=6).contains(&face));
            seen[face as usize - 1] = true;
        }
        assert!(seen.iter().all(|&hit| hit));
    }

    /// Rejection sampling only removes `% limit`'s bias if the accepted range is a multiple of `limit`.
    #[test]
    fn the_accepted_draw_range_divides_evenly_into_uniform_limits() {
        for limit in [2u32, 6, 7, 10, 100] {
            let max = (u32::MAX / limit) * limit;
            assert_eq!(max % limit, 0);
            assert!(u32::MAX - max < limit, "rejecting more than one short block wastes entropy");
        }
    }

    #[test]
    fn roll_uniform_covers_every_index() {
        let mut rng = SecureMasterRng::from_master([9u8; 32]);
        rng.begin_batch();
        let limit = 7u16;
        let mut seen = [false; 7];
        for _ in 0..700 {
            let idx = rng.roll_uniform(limit);
            assert!((idx as usize) < limit as usize);
            seen[idx as usize] = true;
        }
        assert!(seen.iter().all(|&hit| hit));
    }
}
