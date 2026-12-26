//! Random passwords.

use zeroize::Zeroizing;

use super::random::RandomSource;

const LOWERCASE: &[u8] = b"abcdefghijklmnopqrstuvwxyz";
const UPPERCASE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const DIGITS: &[u8] = b"0123456789";
const SYMBOLS: &[u8] = b"!#$%&*+-=?@^_~.:";

/// Creates a password that contains at least one character of every kind. It must be
/// longer than the number of kinds.
pub fn generate(length: usize, symbols: bool, rng: &mut impl RandomSource) -> Zeroizing<String> {
    let mut kinds = vec![LOWERCASE, UPPERCASE, DIGITS];
    if symbols {
        kinds.push(SYMBOLS);
    }
    assert!(length > kinds.len());

    // Trying again keeps all passwords that qualify equally likely.
    let alphabet = kinds.concat();
    loop {
        let mut password = Zeroizing::new(String::with_capacity(length));
        for _ in 0..length {
            password.push(char::from(alphabet[random_below(alphabet.len(), rng)]));
        }
        if kinds
            .iter()
            .all(|kind| password.bytes().any(|c| kind.contains(&c)))
        {
            return password;
        }
    }
}

/// A uniformly random number below `limit`, which can be at most 256.
fn random_below(limit: usize, rng: &mut impl RandomSource) -> usize {
    // Without skipping the last incomplete block, small numbers would be more likely.
    let usable = 256 - 256 % limit;
    loop {
        let mut byte = [0];
        rng.fill(&mut byte);
        let value = usize::from(byte[0]);
        if value < usable {
            return value % limit;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::random::OsRandom;

    #[test]
    fn contains_every_kind_of_character() {
        for length in [8, 20, 64] {
            for symbols in [false, true] {
                let password = generate(length, symbols, &mut OsRandom);
                assert_eq!(password.len(), length);
                let has = |kind: &[u8]| password.bytes().any(|c| kind.contains(&c));
                assert!(has(LOWERCASE) && has(UPPERCASE) && has(DIGITS));
                assert_eq!(has(SYMBOLS), symbols);
            }
        }
    }

    #[test]
    fn numbers_are_evenly_distributed() {
        let mut counts = [0; 78];
        for _ in 0..78_000 {
            counts[random_below(78, &mut OsRandom)] += 1;
        }
        // The expected count is 1000, with a standard deviation of 31.
        assert!(counts.iter().all(|&count| (750..1250).contains(&count)));
    }
}
