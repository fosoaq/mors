//! SHA-256 (FIPS 180-4), only to read the marks older launchers left beside the profiles from Mors.

pub fn hex(data: &[u8]) -> String {
    let (mut k, mut h) = ([0u32; 64], [0u32; 8]);
    // The constants: the first 32 bits of the fractions of the first primes' cube and square roots.
    let primes = (2u64..).filter(|n| (2..*n).take_while(|d| d * d <= *n).all(|d| n % d != 0));
    for (i, p) in primes.take(64).enumerate() {
        k[i] = root(p, 3);
        if i < 8 {
            h[i] = root(p, 2);
        }
    }
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for block in message.chunks(64) {
        let mut w = [0u32; 64];
        for (i, b) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
        }
        for i in 16..64 {
            let a = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let b = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(a).wrapping_add(w[i - 7]).wrapping_add(b);
        }
        let mut s = h;
        for i in 0..64 {
            let e = s[4].rotate_right(6) ^ s[4].rotate_right(11) ^ s[4].rotate_right(25);
            let choose = (s[4] & s[5]) ^ (!s[4] & s[6]);
            let t = s[7].wrapping_add(e).wrapping_add(choose).wrapping_add(k[i]).wrapping_add(w[i]);
            let a = s[0].rotate_right(2) ^ s[0].rotate_right(13) ^ s[0].rotate_right(22);
            let most = (s[0] & s[1]) ^ (s[0] & s[2]) ^ (s[1] & s[2]);
            s = [t.wrapping_add(a).wrapping_add(most), s[0], s[1], s[2], s[3].wrapping_add(t), s[4], s[5], s[6]];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(s[i]);
        }
    }
    h.iter().map(|n| format!("{n:08x}")).collect()
}

/// The first 32 bits after the point of `p`'s square or cube root, found bit by bit.
fn root(p: u64, degree: u32) -> u32 {
    // The largest r with r^degree <= p * 2^(32*degree).
    let goal = u128::from(p) << (32 * degree);
    let mut r = 0u128;
    for bit in (0..38).rev() {
        let next = r | 1 << bit;
        if next.pow(degree) <= goal {
            r = next;
        }
    }
    r as u32
}

#[cfg(test)]
mod tests {
    use super::hex;

    #[test]
    fn the_standards_examples() {
        assert_eq!(hex(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hex(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }
}
