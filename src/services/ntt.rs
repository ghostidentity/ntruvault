//! Arithmetic modulo q and the number-theoretic transform (NTT).
//!
//! This follows `poly.c` of the NTRU+ reference code. Montgomery reduction divides by
//! R = 2^16, so constants are stored multiplied by R, which cancels the division.

use super::zetas::ZETAS;
use crate::models::params::N;

pub const Q: i16 = 3457;
const Q_INV: i16 = 12929; // q^-1 mod 2^16
const R_INV: i16 = -682; // R^-1 mod q
const R_SQUARED: i16 = 867; // R^2 mod q
const OMEGA: i16 = -886; // cube root of unity, times R
const Z_MINUS_Z5_INV: i16 = -1665; // (z - z^5)^-1 * R for the sixth root of unity z

/// The transform ends in small rings Z_q[X]/(X^4 - zeta).
const DEGREE: usize = 4;
const RADIX3_STEPS: [usize; 2] = [192, 64];
const RADIX2_STEPS: [usize; 4] = [32, 16, 8, 4];

/// Scaling factors for the lower and upper half after the inverse transform: 1/288 and
/// 2/288, times R.
const SCALE_LOW: i16 = -1693;
const SCALE_HIGH: i16 = 71;

/// Montgomery reduction: a / R mod q, in (-q, q) for |a| < q * 2^15.
fn montgomery(a: i32) -> i16 {
    let t = (a as i16).wrapping_mul(Q_INV);
    ((a - i32::from(t) * i32::from(Q)) >> 16) as i16
}

/// Barrett reduction: a mod q, centered around zero.
fn barrett(a: i16) -> i16 {
    const V: i32 = ((1 << 26) + Q as i32 / 2) / Q as i32;
    let t = (V * i32::from(a) + (1 << 25)) >> 26;
    (i32::from(a) - t * i32::from(Q)) as i16
}

fn mul(a: i16, b: i16) -> i16 {
    montgomery(i32::from(a) * i32::from(b))
}

/// a^(q - 2), which is the inverse of a. Zero maps to zero.
fn invert(a: i16) -> i16 {
    let square_times = |x, n| (0..n).fold(x, |x, _| mul(x, x));

    let a10 = mul(a, a);
    let a1000 = square_times(a10, 2);
    let a10000 = mul(a1000, a1000);
    let a1010 = mul(a10, a1000);
    let a11010 = mul(a1010, a10000);
    let a110101 = mul(mul(a11010, a11010), a);
    let a111111 = mul(a1010, a110101);
    // The multiplications left a factor of R^2.
    mul(mul(square_times(a110101, 6), a111111), R_INV)
}

/// Forward transform, in place.
pub fn forward(a: &mut [i16]) {
    let mut zetas = ZETAS[1..].iter().copied();
    let mut next_zeta = || {
        zetas
            .next()
            .expect("the table has one zeta per butterfly group")
    };

    let zeta = next_zeta();
    for i in 0..N / 2 {
        let t = mul(zeta, a[i + N / 2]);
        a[i + N / 2] = a[i] + a[i + N / 2] - t;
        a[i] += t;
    }

    for step in RADIX3_STEPS {
        for start in (0..N).step_by(3 * step) {
            let (zeta1, zeta2) = (next_zeta(), next_zeta());
            for i in start..start + step {
                let t1 = mul(zeta1, a[i + step]);
                let t2 = mul(zeta2, a[i + 2 * step]);
                let t3 = mul(OMEGA, t1 - t2);
                a[i + 2 * step] = a[i] - t1 - t3;
                a[i + step] = a[i] - t2 + t3;
                a[i] = a[i] + t1 + t2;
            }
        }
    }

    for step in RADIX2_STEPS {
        for start in (0..N).step_by(2 * step) {
            let zeta = next_zeta();
            for i in start..start + step {
                let t = mul(zeta, a[i + step]);
                a[i + step] = barrett(a[i] - t);
                a[i] = barrett(a[i] + t);
            }
        }
    }
}

/// Inverse transform, in place.
pub fn inverse(a: &mut [i16]) {
    let mut zetas = ZETAS[1..].iter().rev().copied();
    let mut next_zeta = || {
        zetas
            .next()
            .expect("the table has one zeta per butterfly group")
    };

    for step in RADIX2_STEPS.into_iter().rev() {
        for start in (0..N).step_by(2 * step) {
            let zeta = next_zeta();
            for i in start..start + step {
                let t = a[i + step];
                a[i + step] = mul(zeta, t - a[i]);
                a[i] = barrett(a[i] + t);
            }
        }
    }

    for step in RADIX3_STEPS.into_iter().rev() {
        for start in (0..N).step_by(3 * step) {
            let (zeta2, zeta1) = (next_zeta(), next_zeta());
            for i in start..start + step {
                let (a0, a1, a2) = (a[i], a[i + step], a[i + 2 * step]);
                let t = mul(OMEGA, a1 - a0);
                a[i] = barrett(a0 + a1 + a2);
                a[i + step] = mul(zeta1, a2 - a0 + t);
                a[i + 2 * step] = mul(zeta2, a2 - a1 - t);
            }
        }
    }

    // The last layer uses its own constant instead of a zeta from the table.
    for i in 0..N / 2 {
        let t1 = a[i] + a[i + N / 2];
        let t2 = mul(Z_MINUS_Z5_INV, a[i] - a[i + N / 2]);
        a[i] = mul(SCALE_LOW, t1 - t2);
        a[i + N / 2] = mul(SCALE_HIGH, t2);
    }
}

/// The index range and zeta of every small ring Z_q[X]/(X^4 - zeta).
fn rings() -> impl Iterator<Item = (std::ops::Range<usize>, i32)> {
    ZETAS[ZETAS.len() / 2..]
        .iter()
        .flat_map(|&zeta| [i32::from(zeta), -i32::from(zeta)])
        .enumerate()
        .map(|(i, zeta)| (DEGREE * i..DEGREE * (i + 1), zeta))
}

/// a * b in the transform domain.
pub fn multiply(a: &[i16], b: &[i16]) -> Vec<i16> {
    let mut out = Vec::with_capacity(N);
    for (ring, zeta) in rings() {
        let (a, b) = (&a[ring.clone()], &b[ring]);
        let product = |i: usize, j: usize| i32::from(a[i]) * i32::from(b[j]);
        for k in 0..DEGREE {
            let low: i32 = (0..=k).map(|i| product(i, k - i)).sum();
            let high: i32 = (k + 1..DEGREE).map(|i| product(i, DEGREE + k - i)).sum();
            let reduced = montgomery(low + i32::from(montgomery(high)) * zeta);
            out.push(mul(reduced, R_SQUARED));
        }
    }
    out
}

/// a + b, reduced modulo q.
pub fn add(a: &[i16], b: &[i16]) -> Vec<i16> {
    a.iter().zip(b).map(|(a, b)| barrett(a + b)).collect()
}

/// Inverse in the transform domain, or `None` if `a` is not invertible.
pub fn invert_all(a: &[i16]) -> Option<Vec<i16>> {
    let mut out = Vec::with_capacity(N);
    for (ring, zeta) in rings() {
        out.extend(invert_in_ring(&a[ring], zeta)?);
    }
    Some(out)
}

fn invert_in_ring(a: &[i16], zeta: i32) -> Option<[i16; DEGREE]> {
    let [a0, a1, a2, a3] = [0, 1, 2, 3].map(|i| i32::from(a[i]));

    let t0 = i32::from(montgomery(a2 * a2 - 2 * a1 * a3));
    let t1 = i32::from(montgomery(a3 * a3));
    let t0 = i32::from(montgomery(a0 * a0 + t0 * zeta));
    let t1 = i32::from(montgomery(a1 * a1 + t1 * zeta - 2 * a0 * a2));
    let t2 = i32::from(montgomery(t1 * zeta));

    let det = montgomery(t0 * t0 - t1 * t2);
    if det == 0 {
        return None;
    }

    let det_inv = invert(det);
    Some([
        mul(montgomery(a0 * t0 + a2 * t2), det_inv),
        -mul(montgomery(a3 * t2 + a1 * t0), det_inv),
        mul(montgomery(a2 * t0 + a0 * t1), det_inv),
        -mul(montgomery(a1 * t1 + a3 * t0), det_inv),
    ])
}
