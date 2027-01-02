//! World-seed obfuscation hash (`BiomeManager.obfuscateSeed`): specialized SHA-256 over a single
//! little-endian `i64`, returning the first eight digest bytes as a little-endian `i64`.

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5, 0xd807aa98,
    0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786,
    0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8,
    0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13,
    0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819,
    0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a,
    0x5b9cca4f, 0x682e6ff3, 0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

/// Server `hashed_seed` corresponding to raw world `seed`.
pub fn obfuscate_seed(seed: i64) -> i64 {
    let bytes = seed.to_le_bytes();
    let mut words = [0_u32; 64];
    words[0] = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    words[1] = u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    words[2] = 0x8000_0000;
    words[15] = 64;
    for i in 16..64 {
        let a = words[i - 15];
        let b = words[i - 2];
        let small0 = a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3);
        let small1 = b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10);
        words[i] = words[i - 16].wrapping_add(small0).wrapping_add(words[i - 7]).wrapping_add(small1);
    }
    let initial =
        [0x6a09_e667_u32, 0xbb67_ae85, 0x3c6e_f372, 0xa54f_f53a, 0x510e_527f, 0x9b05_688c, 0x1f83_d9ab, 0x5be0_cd19];
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = initial;
    for i in 0..64 {
        let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let choice = (e & f) ^ (!e & g);
        let t1 = h.wrapping_add(sum1).wrapping_add(choice).wrapping_add(K[i]).wrapping_add(words[i]);
        let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let t2 = sum0.wrapping_add(majority);
        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(t1);
        d = c;
        c = b;
        b = a;
        a = t1.wrapping_add(t2);
    }
    let first = a.wrapping_add(initial[0]).to_be_bytes();
    let second = b.wrapping_add(initial[1]).to_be_bytes();
    i64::from_le_bytes([first[0], first[1], first[2], first[3], second[0], second[1], second[2], second[3]])
}

const IV: [u32; 8] =
    [0x6a09_e667, 0xbb67_ae85, 0x3c6e_f372, 0xa54f_f53a, 0x510e_527f, 0x9b05_688c, 0x1f83_d9ab, 0x5be0_cd19];

/// The world seed whose low 48 bits are `low` and whose [`obfuscate_seed`] is `hashed`, if any of the
/// 2^16 upper-bit choices is it. The hash is one SHA-256 block of which only the top 16 bits of the seed
/// change, so it is done many at a time: with the processor's SHA-2 instructions where there are any,
/// else several lanes at once.
pub fn find_high(low: u64, hashed: i64) -> Option<i64> {
    let low = low & 0xFFFF_FFFF_FFFF;
    let bytes = hashed.to_le_bytes();
    let target = (
        u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
    );
    let w0 = (low as u32).swap_bytes();
    let base1 = (((low >> 32) & 0xFF) as u32) << 24 | (((low >> 40) & 0xFF) as u32) << 16;
    #[cfg(target_arch = "aarch64")]
    if std::arch::is_aarch64_feature_detected!("sha2") {
        // SAFETY: the feature was just detected.
        return unsafe { hardware::find(w0, base1, target) }.map(|h| join(low, h));
    }
    find_lanes(w0, base1, target).map(|h| join(low, h))
}

fn join(low: u64, high: u32) -> i64 {
    ((u64::from(high) << 48) | low) as i64
}

const LANES: usize = 8;
type V = [u32; LANES];

#[inline(always)]
fn splat(x: u32) -> V {
    [x; LANES]
}

#[inline(always)]
fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i].wrapping_add(b[i]))
}

#[inline(always)]
fn xor(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] ^ b[i])
}

#[inline(always)]
fn rotr(a: V, n: u32) -> V {
    std::array::from_fn(|i| a[i].rotate_right(n))
}

#[inline(always)]
fn shr(a: V, n: u32) -> V {
    std::array::from_fn(|i| a[i] >> n)
}

/// The first two digest words (before the initial values are added back) of `LANES` messages that share
/// `w0` and differ in `w1`.
fn compress_lanes(w0: u32, w1: V) -> (V, V) {
    let mut w = [splat(0); 64];
    w[0] = splat(w0);
    w[1] = w1;
    w[2] = splat(0x8000_0000);
    w[15] = splat(64);
    for i in 16..64 {
        let (a, b) = (w[i - 15], w[i - 2]);
        let small0 = xor(xor(rotr(a, 7), rotr(a, 18)), shr(a, 3));
        let small1 = xor(xor(rotr(b, 17), rotr(b, 19)), shr(b, 10));
        w[i] = add(add(w[i - 16], small0), add(w[i - 7], small1));
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = IV.map(splat);
    for i in 0..64 {
        let sum1 = xor(xor(rotr(e, 6), rotr(e, 11)), rotr(e, 25));
        let choice: V = std::array::from_fn(|l| (e[l] & f[l]) ^ (!e[l] & g[l]));
        let t1 = add(add(add(h, sum1), add(choice, splat(K[i]))), w[i]);
        let sum0 = xor(xor(rotr(a, 2), rotr(a, 13)), rotr(a, 22));
        let majority: V = std::array::from_fn(|l| (a[l] & b[l]) ^ (a[l] & c[l]) ^ (b[l] & c[l]));
        let t2 = add(sum0, majority);
        h = g;
        g = f;
        f = e;
        e = add(d, t1);
        d = c;
        c = b;
        b = a;
        a = add(t1, t2);
    }
    (a, b)
}

fn find_lanes(w0: u32, base1: u32, target: (u32, u32)) -> Option<u32> {
    for block in 0..(0x1_0000 / LANES as u32) {
        let first = block * LANES as u32;
        let w1: V = std::array::from_fn(|l| base1 | u32::from(((first + l as u32) as u16).swap_bytes()));
        let (a, b) = compress_lanes(w0, w1);
        for l in 0..LANES {
            if a[l].wrapping_add(IV[0]) == target.0 && b[l].wrapping_add(IV[1]) == target.1 {
                return Some(first + l as u32);
            }
        }
    }
    None
}

#[cfg(target_arch = "aarch64")]
mod hardware {
    use super::{IV, K};
    use std::arch::aarch64::*;

    const WAYS: usize = 4;

    /// As `find_lanes`, on the SHA-2 instructions, four messages in step so their latencies overlap.
    #[target_feature(enable = "sha2")]
    pub(super) unsafe fn find(w0: u32, base1: u32, target: (u32, u32)) -> Option<u32> {
        // SAFETY: plain loads of local arrays and register arithmetic; the caller detected `sha2`.
        unsafe {
            let (iv0, iv1) = (vld1q_u32(IV.as_ptr()), vld1q_u32(IV.as_ptr().add(4)));
            let zero = vdupq_n_u32(0);
            let tail = vld1q_u32([0, 0, 0, 64u32].as_ptr());
            for block in 0..(0x1_0000 / WAYS as u32) {
                let first = block * WAYS as u32;
                let mut abcd = [iv0; WAYS];
                let mut efgh = [iv1; WAYS];
                let mut w = [[zero; 4]; WAYS];
                for (l, m) in w.iter_mut().enumerate() {
                    let w1 = base1 | u32::from(((first + l as u32) as u16).swap_bytes());
                    m[0] = vld1q_u32([w0, w1, 0x8000_0000, 0].as_ptr());
                    m[3] = tail;
                }
                for g in 0..16 {
                    let k = vld1q_u32(K.as_ptr().add(4 * g));
                    for l in 0..WAYS {
                        if g >= 4 {
                            let m = &mut w[l];
                            m[g & 3] = vsha256su1q_u32(
                                vsha256su0q_u32(m[g & 3], m[(g + 1) & 3]),
                                m[(g + 2) & 3],
                                m[(g + 3) & 3],
                            );
                        }
                        let t = vaddq_u32(w[l][g & 3], k);
                        let before = abcd[l];
                        abcd[l] = vsha256hq_u32(abcd[l], efgh[l], t);
                        efgh[l] = vsha256h2q_u32(efgh[l], before, t);
                    }
                }
                for (l, state) in abcd.iter().enumerate() {
                    let sum = vaddq_u32(*state, iv0);
                    if vgetq_lane_u32::<0>(sum) == target.0 && vgetq_lane_u32::<1>(sum) == target.1 {
                        return Some(first + l as u32);
                    }
                }
            }
            None
        }
    }

    #[cfg(test)]
    pub(super) fn find_for_test(w0: u32, base1: u32, target: (u32, u32)) -> Option<u32> {
        // SAFETY: only called after the feature check.
        unsafe { find(w0, base1, target) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obfuscate_seed_matches_sha256_le() {
        // SHA-256([0,0,0,0, 0,0,0,0]) = af5570f5a1810b7a... -> i64 LE = 0x7a0b81a1f57055af
        assert_eq!(obfuscate_seed(0), 0x7a0b_81a1_f570_55af_u64 as i64);
        assert_ne!(obfuscate_seed(1), obfuscate_seed(0));
        assert_eq!(obfuscate_seed(-42), obfuscate_seed(-42));
    }

    fn parts(seed: i64) -> (u64, u32, u32, (u32, u32)) {
        let low = seed as u64 & 0xFFFF_FFFF_FFFF;
        let bytes = obfuscate_seed(seed).to_le_bytes();
        let target = (
            u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            u32::from_be_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]),
        );
        let base1 = (((low >> 32) & 0xFF) as u32) << 24 | (((low >> 40) & 0xFF) as u32) << 16;
        (low, (low as u32).swap_bytes(), base1, target)
    }

    #[test]
    fn finds_the_upper_bits_every_way() {
        for seed in
            [0i64, 1, -1, 0x7A3C_5E91_0B2D_4F68, -0x3D1F_6A20_58C4_9B07, i64::MIN, 0x0123_4567_89AB_CDEF, 65535 << 48]
        {
            let (low, w0, base1, target) = parts(seed);
            let high = (seed as u64 >> 48) as u32;
            assert_eq!(find_high(low, obfuscate_seed(seed)), Some(seed), "{seed}");
            assert_eq!(find_lanes(w0, base1, target), Some(high), "lanes {seed}");
            #[cfg(target_arch = "aarch64")]
            if std::arch::is_aarch64_feature_detected!("sha2") {
                assert_eq!(hardware::find_for_test(w0, base1, target), Some(high), "hardware {seed}");
            }
        }
        // A hash no seed of this low part has.
        assert_eq!(find_high(12345, 42), None);
    }
}
