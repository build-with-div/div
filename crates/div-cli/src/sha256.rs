//! SHA-256 (FIPS 180-4), for the one file `div` downloads. The constants are
//! computed as the standard defines them: from the roots of the first primes.

use std::io::Read;

/// The digest of everything `source` gives, in lower-case hexadecimal.
pub fn hex(mut source: impl Read) -> std::io::Result<String> {
    let constants = constants();
    let mut state = initial();
    let mut length: u64 = 0;
    let mut pending = Vec::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        let read = match source.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        length += read as u64;
        pending.extend_from_slice(&buffer[..read]);
        let whole = pending.len() / 64 * 64;
        for block in pending[..whole].chunks_exact(64) {
            compress(&mut state, block, &constants);
        }
        pending.drain(..whole);
    }
    pending.push(0x80);
    while pending.len() % 64 != 56 {
        pending.push(0);
    }
    pending.extend_from_slice(&(length * 8).to_be_bytes());
    for block in pending.chunks_exact(64) {
        compress(&mut state, block, &constants);
    }
    Ok(state.iter().map(|word| format!("{word:08x}")).collect())
}

/// One 64-byte block (section 6.2.2).
fn compress(state: &mut [u32; 8], block: &[u8], constants: &[u32; 64]) {
    let mut schedule = [0u32; 64];
    for (word, bytes) in schedule.iter_mut().zip(block.chunks_exact(4)) {
        *word = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
    }
    for t in 16..64 {
        let (early, late) = (schedule[t - 15], schedule[t - 2]);
        let small0 = early.rotate_right(7) ^ early.rotate_right(18) ^ (early >> 3);
        let small1 = late.rotate_right(17) ^ late.rotate_right(19) ^ (late >> 10);
        schedule[t] = small1
            .wrapping_add(schedule[t - 7])
            .wrapping_add(small0)
            .wrapping_add(schedule[t - 16]);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for t in 0..64 {
        let big1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let choice = (e & f) ^ (!e & g);
        let first = h
            .wrapping_add(big1)
            .wrapping_add(choice)
            .wrapping_add(constants[t])
            .wrapping_add(schedule[t]);
        let big0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let second = big0.wrapping_add(majority);
        (h, g, f, e) = (g, f, e, d.wrapping_add(first));
        (d, c, b, a) = (c, b, a, first.wrapping_add(second));
    }
    for (word, change) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *word = word.wrapping_add(change);
    }
}

/// The first 32 bits of the fractional parts of the cube roots of the first
/// 64 primes (section 4.2.2).
fn constants() -> [u32; 64] {
    let mut primes = primes();
    std::array::from_fn(|_| fraction(primes.next().expect("there are more primes"), 3))
}

/// The same of the square roots of the first eight (section 5.3.3).
fn initial() -> [u32; 8] {
    let mut primes = primes();
    std::array::from_fn(|_| fraction(primes.next().expect("there are more primes"), 2))
}

fn primes() -> impl Iterator<Item = u128> {
    (2u128..).filter(|n| (2..*n).take_while(|d| d * d <= *n).all(|d| n % d != 0))
}

/// The first 32 bits after the point of the `degree`th root of `n`: the lower
/// half of the largest whole number whose power is at most `n * 2^(32 * degree)`.
fn fraction(n: u128, degree: u32) -> u32 {
    let wanted = n << (32 * degree);
    let (mut low, mut high) = (0u128, 1u128 << 40);
    while high - low > 1 {
        let middle = (low + high) / 2;
        if middle.pow(degree) <= wanted {
            low = middle;
        } else {
            high = middle;
        }
    }
    low as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The examples NIST publishes for FIPS 180-4, and the lengths around a
    /// block's end.
    #[test]
    fn the_standards_examples_have_their_digests() {
        let digest = |bytes: &[u8]| hex(bytes).unwrap();
        assert_eq!(
            digest(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            digest(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            digest(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            digest(&[b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    /// The reader's portions do not matter.
    #[test]
    fn a_file_in_small_pieces_has_the_same_digest() {
        struct Drip<'a>(&'a [u8]);
        impl Read for Drip<'_> {
            fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
                let some = self.0.len().min(7);
                buffer[..some].copy_from_slice(&self.0[..some]);
                self.0 = &self.0[some..];
                Ok(some)
            }
        }
        let bytes: Vec<u8> = (0..1000u32).map(|n| (n * 31) as u8).collect();
        for length in [55, 56, 57, 63, 64, 65, 119, 120, 1000] {
            let bytes = &bytes[..length];
            assert_eq!(hex(bytes).unwrap(), hex(Drip(bytes)).unwrap(), "{length}");
        }
    }
}
