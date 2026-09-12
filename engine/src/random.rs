//! Combat randomness: a secret master seed that mints one public sub-seed per roll batch.
//!
//! A *batch* is a group of dice with no player decision inside it (shore bombardment, one AAA
//! volley, one combat round's fire, one strategic-bombing damage roll). Each batch gets a fresh
//! [`RollSeed`] derived from the secret master; only the sub-seed is published, so clients can
//! reproduce dice that already happened without being able to predict the next batch.

/// Public per-batch sub-seed. Safe to send to clients once its rolls have resolved.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct RollSeed(pub [u8; 32]);

impl RollSeed {
    pub fn to_hex(&self) -> String {
        todo!("lowercase hex, 64 chars")
    }

    pub fn from_hex(hex: &str) -> Option<Self> {
        todo!()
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
pub fn roll_hits(rng: &mut dyn CombatRng, dice: u16, threshold: u16) -> u16 {
    todo!()
}

/// Production RNG: HKDF-SHA256 batch derivation from a secret 32-byte master, ChaCha20 per batch.
///
/// The master never leaves the server; leaking a batch seed reveals that batch's dice only.
#[derive(Clone, Debug)]
pub struct SecureMasterRng {
    master: [u8; 32],
    next_batch: u64,
    // stream: ChaCha20Rng seeded from the current batch seed
}

impl SecureMasterRng {
    pub fn from_master(master: [u8; 32]) -> Self {
        todo!()
    }
}

impl CombatRng for SecureMasterRng {
    fn begin_batch(&mut self) -> RollSeed {
        todo!("HKDF-SHA256(master, info=axis-roll-batch-v1, counter) -> seed; reseed ChaCha20")
    }

    fn roll_d6(&mut self) -> u8 {
        todo!("unbiased 1..=6 by rejection sampling on batch stream bytes")
    }
}

/// Replays a game from its public roll log — no master seed required.
///
/// Used to rebuild historical state (client scrub, server verification). Exhausting the log means
/// the replay diverged from the recorded game; callers check [`Self::missing`].
#[derive(Clone, Debug)]
pub struct ReplayRng {
    batches: Vec<RollSeed>,
    next: usize,
    missing: usize,
}

impl ReplayRng {
    pub fn new(batches: Vec<RollSeed>) -> Self {
        todo!()
    }

    /// Batch seeds consumed so far.
    pub fn consumed(&self) -> usize {
        self.next
    }

    /// `begin_batch` calls that ran past the end of the log (nonzero means desync).
    pub fn missing(&self) -> usize {
        self.missing
    }
}

impl CombatRng for ReplayRng {
    fn begin_batch(&mut self) -> RollSeed {
        todo!("take next logged seed, or count a miss and return a zero seed")
    }

    fn roll_d6(&mut self) -> u8 {
        todo!()
    }
}

/// Test RNG that can be swapped between real (reproducible) dice and forced faces mid-game.
///
/// ```ignore
/// let mut rng = TestCombatRng::new();
/// rng.all_ones();
/// session.play_wire(resolve_combat(territory))?; // AAA hits with every die
/// rng.all_sixes();
/// session.play_wire(select_aaa_casualties(...))?; // bombing damage is maximal
/// ```
#[derive(Clone, Debug)]
pub struct TestCombatRng {
    inner: SecureMasterRng,
    forced: Option<u8>,
}

impl TestCombatRng {
    /// Reproducible dice from a fixed master seed.
    pub fn new() -> Self {
        todo!()
    }

    /// Every die comes up 1 until changed (all hits at any threshold).
    pub fn all_ones(&mut self) {
        todo!()
    }

    /// Every die comes up 6 until changed (misses at any threshold below 6; max bombing damage).
    pub fn all_sixes(&mut self) {
        todo!()
    }

    pub fn constant(&mut self, face: u8) {
        todo!()
    }

    /// Back to reproducible pseudo-random dice.
    pub fn real_dice(&mut self) {
        todo!()
    }
}

impl CombatRng for TestCombatRng {
    fn begin_batch(&mut self) -> RollSeed {
        todo!("always delegate so the roll log has the same shape as production")
    }

    fn roll_d6(&mut self) -> u8 {
        todo!()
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

/// Owned RNG for a [`Session`](crate::domain::Session); `Session` stays `Clone`/`Debug`.
#[derive(Clone, Debug)]
pub enum CombatRngBox {
    Secure(SecureMasterRng),
    Test(TestCombatRng),
    Replay(ReplayRng),
}

impl CombatRng for CombatRngBox {
    fn begin_batch(&mut self) -> RollSeed {
        todo!("delegate per variant")
    }

    fn roll_d6(&mut self) -> u8 {
        todo!("delegate per variant")
    }
}
