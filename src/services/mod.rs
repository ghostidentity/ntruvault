//! Business logic: operates on `models`. It does no file access, which is up to the callers.

pub mod envelope;
mod hash;
pub mod identity;
pub mod kem;
pub mod key_protection;
mod ntt;
pub mod password_generator;
mod poly;
pub mod random;
pub mod signature;
pub mod vault;
mod zetas;
