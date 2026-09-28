//! Combat randomness: a secret master seed that mints one public sub-seed per roll batch.
//!
//! A *batch* is a group of dice with no player decision inside it (shore bombardment, one AAA
//! volley, one combat round's simultaneous fire, one strategic-bombing damage roll). Each batch
//! gets a fresh [`RollSeed`] derived from the secret master, and only the sub-seed is published.
//! Rolls that already happened are therefore reproducible by anyone, while the next batch stays
//! unpredictable — an attacker cannot preview the coming round before choosing to press.

use hkdf::Hkdf;
use rand_chacha::ChaCha20Rng;
use rand_chacha::rand_core::{Rng, SeedableRng};
use sha2::Sha256;

/// Domain separation for batch-seed derivation. Bump if the derivation changes meaning.
const BATCH_INFO: &[u8] = b"axis-roll-batch-v1";

/// Largest multiple of 6 that fits in a `u32`; draws at or above it are rejected so that the
/// accepted range divides evenly into six faces (plain `% 6` favours low faces).
const D6_LIMIT: u32 = u32::MAX - (u32::MAX % 6);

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

/// Dice source for one game. Implementors differ only in where batch seeds come from.
pub trait CombatRng {
    /// Start a new roll batch and return its public sub-seed.
    ///
    /// Every subsequent [`Self::roll_d6`] draws from this batch until the next `begin_batch`.
    fn begin_batch(&mut self) -> RollSeed;

    fn roll_d6(&mut self) -> u8;
}

/// Roll `dice` d6 in the current batch and count results `<= threshold`.
///
/// [`DiceMode::LowLuck`] resolves `floor(dice * threshold / 6)` automatic hits plus one remainder
/// die against `dice * threshold % 6` (classic Low Luck expected-hit math).
pub fn roll_hits(rng: &mut dyn CombatRng, dice: u16, threshold: u16, mode: &crate::domain::api::openapi_gen::DiceMode) -> u16 {
    use crate::domain::api::openapi_gen::DiceMode;

    if dice == 0 || threshold == 0 {
        return 0;
    }
    match mode {
        DiceMode::Normal => {
            let threshold = u8::try_from(threshold).unwrap_or(u8::MAX);
            let mut hits = 0u16;
            for _ in 0..dice {
                if rng.roll_d6() <= threshold {
                    hits += 1;
                }
            }
            hits
        }
        DiceMode::LowLuck => {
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
struct BatchStream(Option<ChaCha20Rng>);

impl BatchStream {
    fn restart(&mut self, seed: RollSeed) {
        self.0 = Some(ChaCha20Rng::from_seed(seed.0));
    }

    fn roll_d6(&mut self) -> u8 {
        let stream = self.0.as_mut().expect("roll_d6 outside a roll batch; call begin_batch first");
        loop {
            let draw = stream.next_u32();
            if draw < D6_LIMIT {
                return (draw % 6) as u8 + 1;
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

impl CombatRng for SecureMasterRng {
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

    fn roll_d6(&mut self) -> u8 {
        self.stream.roll_d6()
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

impl CombatRng for ReplayRng {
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

    fn roll_d6(&mut self) -> u8 {
        self.stream.roll_d6()
    }
}

#[cfg(any(test, feature = "test-support"))]
/// Test RNG that can be swapped between reproducible dice and forced rolls mid-game.
///
/// ```ignore
/// let mut rng = TestCombatRng::new();
/// rng.constant(1);
/// state.play_wire(catalogs, ruleset, &resolve_combat(sea), &mut rng)?;  // AAA hits with every die
/// rng.constant(6);
/// state.play_wire(catalogs, ruleset, &select_aaa_casualty(..), &mut rng)?; // max bombing damage
/// ```
#[derive(Clone, Debug)]
pub struct TestCombatRng {
    inner: SecureMasterRng,
    forced: Vec<u8>,
    next_forced: usize,
}

#[cfg(any(test, feature = "test-support"))]
impl TestCombatRng {
    /// Reproducible pseudo-random dice from a fixed master seed.
    pub fn new() -> Self {
        Self::from_master([0xa5; 32])
    }

    pub fn from_master(master: [u8; 32]) -> Self {
        Self {
            inner: SecureMasterRng::from_master(master),
            forced: Vec::new(),
            next_forced: 0,
        }
    }

    /// Every subsequent die shows `face` until the forcing is changed.
    pub fn constant(&mut self, face: u8) {
        self.force_rolls_cycling([face]);
    }

    /// Hand out these roll results in order, cycling once exhausted — for cases a single forced
    /// roll cannot express (e.g. exactly one of two AAA dice hits).
    pub fn force_rolls_cycling(&mut self, rolls: impl IntoIterator<Item = u8>) {
        self.forced = rolls.into_iter().collect();
        self.next_forced = 0;
    }

    /// Back to reproducible pseudo-random dice.
    pub fn real_dice(&mut self) {
        self.force_rolls_cycling([]);
    }
}

#[cfg(any(test, feature = "test-support"))]
impl Default for TestCombatRng {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(any(test, feature = "test-support"))]
impl CombatRng for TestCombatRng {
    fn begin_batch(&mut self) -> RollSeed {
        // Always delegate, so the roll log has production shape even when rolls are forced.
        self.inner.begin_batch()
    }

    fn roll_d6(&mut self) -> u8 {
        if self.forced.is_empty() {
            return self.inner.roll_d6();
        }
        let face = self.forced[self.next_forced % self.forced.len()];
        self.next_forced += 1;
        face
    }
}

/// Wraps another RNG to append every minted batch seed to a game's public roll log.
pub struct RecordingRng<'a> {
    pub inner: &'a mut dyn CombatRng,
    pub log: &'a mut Vec<RollSeed>,
}

impl CombatRng for RecordingRng<'_> {
    fn begin_batch(&mut self) -> RollSeed {
        let seed = self.inner.begin_batch();
        self.log.push(seed);
        seed
    }

    fn roll_d6(&mut self) -> u8 {
        self.inner.roll_d6()
    }
}

/// Owned RNG for a [`Session`](crate::domain::Session), which stays `Clone`/`Debug`.
#[derive(Clone, Debug)]
pub enum CombatRngBox {
    Secure(SecureMasterRng),
    #[cfg(any(test, feature = "test-support"))]
    Test(TestCombatRng),
    Replay(ReplayRng),
}

impl CombatRng for CombatRngBox {
    fn begin_batch(&mut self) -> RollSeed {
        match self {
            Self::Secure(rng) => rng.begin_batch(),
            #[cfg(any(test, feature = "test-support"))]
            Self::Test(rng) => rng.begin_batch(),
            Self::Replay(rng) => rng.begin_batch(),
        }
    }

    fn roll_d6(&mut self) -> u8 {
        match self {
            Self::Secure(rng) => rng.roll_d6(),
            #[cfg(any(test, feature = "test-support"))]
            Self::Test(rng) => rng.roll_d6(),
            Self::Replay(rng) => rng.roll_d6(),
        }
    }
}

impl From<SecureMasterRng> for CombatRngBox {
    fn from(rng: SecureMasterRng) -> Self {
        Self::Secure(rng)
    }
}

#[cfg(any(test, feature = "test-support"))]
impl From<TestCombatRng> for CombatRngBox {
    fn from(rng: TestCombatRng) -> Self {
        Self::Test(rng)
    }
}

impl From<ReplayRng> for CombatRngBox {
    fn from(rng: ReplayRng) -> Self {
        Self::Replay(rng)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::api::openapi_gen::DiceMode;
    use crate::domain::catalog::catalogs::test::{HIT, MISS};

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
    fn forced_rolls_apply_until_changed() {
        let mut rng = TestCombatRng::new();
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
        let mut rng = TestCombatRng::new();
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

    /// Rejection sampling only removes `% 6`'s bias if the accepted range is itself a multiple of 6.
    #[test]
    fn the_accepted_draw_range_divides_evenly_into_six_faces() {
        assert_eq!(D6_LIMIT % 6, 0);
        assert!(u32::MAX - D6_LIMIT < 6, "rejecting more than one short block wastes entropy");
    }
}
