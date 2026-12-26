//! Polynomials with their byte encoding and sampling, following `poly.c` of the
//! NTRU+ reference code.

use subtle::{Choice, ConstantTimeLess};
use zeroize::Zeroizing;

use super::ntt::{self, Q};
use crate::models::params::{N, POLY_BYTES};

/// Size of the message block that a polynomial can hide, at one bit per coefficient.
pub const BLOCK_BYTES: usize = N / 8;
/// Number of random bytes that a polynomial is sampled from, at two bits per coefficient.
pub const SAMPLE_BYTES: usize = N / 4;

#[derive(Clone)]
pub struct Poly(Zeroizing<Vec<i16>>);

impl Poly {
    fn new(coeffs: Vec<i16>) -> Self {
        debug_assert_eq!(coeffs.len(), N);
        Self(Zeroizing::new(coeffs))
    }

    /// Unpacks a polynomial. Returns `None` if a coefficient is not below q, because
    /// otherwise the same polynomial would have several valid encodings.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let mut coeffs = Vec::with_capacity(N);
        for group in bytes.chunks_exact(3) {
            let [b0, b1, b2] = [0, 1, 2].map(|i| i16::from(group[i]));
            coeffs.extend([b0 | (b1 & 0xf) << 8, b1 >> 4 | b2 << 4]);
        }

        let canonical = coeffs
            .iter()
            .fold(Choice::from(1), |ok, &c| ok & (c as u16).ct_lt(&(Q as u16)));
        let poly = Self::new(coeffs);
        bool::from(canonical).then_some(poly)
    }

    /// Packs the coefficients, which must be in (-q, q), at 12 bits each.
    pub fn to_bytes(&self) -> Zeroizing<Vec<u8>> {
        let mut bytes = Zeroizing::new(Vec::with_capacity(POLY_BYTES));
        for pair in self.0.chunks_exact(2) {
            let [c0, c1] = [0, 1].map(|i| to_positive(pair[i]));
            bytes.extend([c0 as u8, (c0 >> 8 | c1 << 4) as u8, (c1 >> 4) as u8]);
        }
        bytes
    }

    /// Samples coefficients in {-1, 0, 1} as the difference of two random bits.
    pub fn sample(random: &[u8]) -> Self {
        Self::new(
            (0..N)
                .map(|i| bit(random, i) - bit(random, N + i))
                .collect(),
        )
    }

    /// SOTP: hides `block` in a polynomial, using `mask`.
    pub fn encode(block: &[u8], mask: &[u8]) -> Self {
        let mut masked = Zeroizing::new(mask.to_vec());
        for (masked, block) in masked.iter_mut().zip(block) {
            *masked ^= block;
        }
        Self::sample(&masked)
    }

    /// Inverse of [`Self::encode`]. The `Choice` is false if this is not a valid encoding.
    pub fn decode(&self, mask: &[u8]) -> (Zeroizing<Vec<u8>>, Choice) {
        let mut block = Zeroizing::new(vec![0; BLOCK_BYTES]);
        let mut seen = 0;
        for (i, coeff) in self.0.iter().enumerate() {
            let value = coeff + bit(mask, N + i);
            seen |= value;
            block[i / 8] |= (((value ^ bit(mask, i)) & 1) as u8) << (i % 8);
        }
        (block, (seen as u16).ct_lt(&2))
    }

    pub fn ntt(mut self) -> Self {
        ntt::forward(&mut self.0);
        self
    }

    pub fn inverse_ntt(mut self) -> Self {
        ntt::inverse(&mut self.0);
        self
    }

    /// Inverse in the NTT domain, if there is one.
    pub fn invert(&self) -> Option<Self> {
        ntt::invert_all(&self.0).map(Self::new)
    }

    /// Product in the NTT domain.
    pub fn mul(&self, b: &Self) -> Self {
        Self::new(ntt::multiply(&self.0, &b.0))
    }

    pub fn add(&self, b: &Self) -> Self {
        Self::new(ntt::add(&self.0, &b.0))
    }

    pub fn sub(&self, b: &Self) -> Self {
        Self::new(self.0.iter().zip(b.0.iter()).map(|(a, b)| a - b).collect())
    }

    pub fn triple(mut self) -> Self {
        self.0.iter_mut().for_each(|c| *c *= 3);
        self
    }

    pub fn add_one(mut self) -> Self {
        self.0[0] += 1;
        self
    }

    /// Reduces coefficients in (-q, q) to the centered range modulo q, then modulo 3.
    pub fn centered_mod3(mut self) -> Self {
        for c in self.0.iter_mut() {
            let centered = to_positive(to_positive(*c) - (Q + 1) / 2) - (Q - 1) / 2;
            let third = (i32::from(centered) * 10923 + (1 << 14)) >> 15; // round(centered / 3)
            *c = centered - 3 * third as i16;
        }
        self
    }
}

/// Maps (-q, q) to [0, q) without branching.
fn to_positive(c: i16) -> i16 {
    c + ((c >> 15) & Q)
}

fn bit(bytes: &[u8], i: usize) -> i16 {
    i16::from(bytes[i / 8] >> (i % 8) & 1)
}
