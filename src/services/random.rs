pub trait RandomSource {
    fn fill(&mut self, out: &mut [u8]);
}

/// The operating system's secure random number generator.
pub struct OsRandom;

impl RandomSource for OsRandom {
    fn fill(&mut self, out: &mut [u8]) {
        // Continuing without randomness would produce predictable keys.
        getrandom::fill(out).expect("the system random number generator failed");
    }
}

/// Predictable output, for reproducible tests only.
#[cfg(test)]
pub struct FixedRandom(pub u8);

#[cfg(test)]
impl RandomSource for FixedRandom {
    fn fill(&mut self, out: &mut [u8]) {
        self.0 += 1;
        out.copy_from_slice(&super::hash::shake256(&[&[self.0]], out.len()));
    }
}
