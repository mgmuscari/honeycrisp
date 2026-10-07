//! Smooth randomness for analog faults (the CRT and the audio stage): they
//! wander, they never cycle.

/// A fixed pseudo-random value in -1..1 for lattice point `i` of stream `salt`.
pub fn hash(i: i64, salt: u32) -> f32 {
    let mut h = (i as u64 as u32) ^ salt.wrapping_mul(0x9E37_79B9) ^ ((i >> 32) as u32).wrapping_mul(0x85EB_CA6B);
    h = (h ^ h >> 16).wrapping_mul(0x7FEB_352D);
    h = (h ^ h >> 15).wrapping_mul(0x846C_A68B);
    h ^= h >> 16;
    h as f32 / u32::MAX as f32 * 2.0 - 1.0
}

/// Smooth noise in about -1..1: three octaves of eased value noise. Analog
/// faults wander with this; nothing repeats.
pub fn drift(t: f32, salt: u32) -> f32 {
    let octave = |t: f32, salt: u32| {
        let i = t.floor();
        let f = t - i;
        let e = f * f * (3.0 - 2.0 * f);
        let (a, b) = (hash(i as i64, salt), hash(i as i64 + 1, salt));
        a + (b - a) * e
    };
    (octave(t, salt) + 0.5 * octave(2.03 * t, salt + 101) + 0.25 * octave(4.11 * t, salt + 202)) / 1.75
}
