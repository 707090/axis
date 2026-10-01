use super::{CombatRng, RollSeed, SecureMasterRng};

/// Test RNG that can be swapped between reproducible dice and forced rolls mid-game.
///
/// ```ignore
/// let mut rng = TestCombatRng::new();
/// rng.constant(1);
/// state.play_wire(&catalogs, ruleset, &GameConfigOptionalRules::default(), &resolve_combat(sea), &mut rng)?;  // AAA hits with every die
/// rng.constant(6);
/// state.play_wire(&catalogs, ruleset, &GameConfigOptionalRules::default(), &select_aaa_casualty(..), &mut rng)?; // max bombing damage
/// ```
#[derive(Clone, Debug)]
pub struct TestCombatRng {
    inner: SecureMasterRng,
    forced: Vec<u8>,
    next_forced: usize,
}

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

impl Default for TestCombatRng {
    fn default() -> Self {
        Self::new()
    }
}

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

impl From<TestCombatRng> for super::CombatRngBox {
    fn from(rng: TestCombatRng) -> Self {
        Self::Test(rng)
    }
}
