//! aarch64 group-loop slot.
//!
//! The verified perturbed core (Zhuoran rebasing + tracked per-pixel error
//! bound + exact re-derivation fallback) currently ships its SIMD group loop
//! on AVX2 only. The old NEON loop lacked the error-verification net and
//! could not be made sound incrementally, so aarch64 uses the same
//! full-precision-verified scalar path (`crate::shade::shade_perturbed`)
//! until a NEON port of the new loop is validated under qemu. Returning
//! `false` here routes `groups_available()` to the scalar path.
#![cfg(target_arch = "aarch64")]

/// Whether the NEON group loop can run on this CPU. The verified NEON loop
/// is not ported yet; the scalar path is used on aarch64.
#[inline]
pub(crate) fn neon_available() -> bool {
    false
}
