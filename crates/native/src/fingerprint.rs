//! Scalar, seed-zero XXH3-64 for deterministic asset URL fingerprints.
//! Constants and algorithm from the xxHash specification (BSD-2-Clause).
const KEY: [u8; 192] = [
    0xb8, 0xfe, 0x6c, 0x39, 0x23, 0xa4, 0x4b, 0xbe, 0x7c, 0x01, 0x81, 0x2c, 0xf7, 0x21, 0xad, 0x1c,
    0xde, 0xd4, 0x6d, 0xe9, 0x83, 0x90, 0x97, 0xdb, 0x72, 0x40, 0xa4, 0xa4, 0xb7, 0xb3, 0x67, 0x1f,
    0xcb, 0x79, 0xe6, 0x4e, 0xcc, 0xc0, 0xe5, 0x78, 0x82, 0x5a, 0xd0, 0x7d, 0xcc, 0xff, 0x72, 0x21,
    0xb8, 0x08, 0x46, 0x74, 0xf7, 0x43, 0x24, 0x8e, 0xe0, 0x35, 0x90, 0xe6, 0x81, 0x3a, 0x26, 0x4c,
    0x3c, 0x28, 0x52, 0xbb, 0x91, 0xc3, 0x00, 0xcb, 0x88, 0xd0, 0x65, 0x8b, 0x1b, 0x53, 0x2e, 0xa3,
    0x71, 0x64, 0x48, 0x97, 0xa2, 0x0d, 0xf9, 0x4e, 0x38, 0x19, 0xef, 0x46, 0xa9, 0xde, 0xac, 0xd8,
    0xa8, 0xfa, 0x76, 0x3f, 0xe3, 0x9c, 0x34, 0x3f, 0xf9, 0xdc, 0xbb, 0xc7, 0xc7, 0x0b, 0x4f, 0x1d,
    0x8a, 0x51, 0xe0, 0x4b, 0xcd, 0xb4, 0x59, 0x31, 0xc8, 0x9f, 0x7e, 0xc9, 0xd9, 0x78, 0x73, 0x64,
    0xea, 0xc5, 0xac, 0x83, 0x34, 0xd3, 0xeb, 0xc3, 0xc5, 0x81, 0xa0, 0xff, 0xfa, 0x13, 0x63, 0xeb,
    0x17, 0x0d, 0xdd, 0x51, 0xb7, 0xf0, 0xda, 0x49, 0xd3, 0x16, 0x55, 0x26, 0x29, 0xd4, 0x68, 0x9e,
    0x2b, 0x16, 0xbe, 0x58, 0x7d, 0x47, 0xa1, 0xfc, 0x8f, 0xf8, 0xb8, 0xd1, 0x7a, 0xd0, 0x31, 0xce,
    0x45, 0xcb, 0x3a, 0x8f, 0x95, 0x16, 0x04, 0x28, 0xaf, 0xd7, 0xfb, 0xca, 0xbb, 0x4b, 0x40, 0x7e,
];
const P1: u64 = 0x9e3779b185ebca87;
const P2: u64 = 0xc2b2ae3d27d4eb4f;
const P3: u64 = 0x165667b19e3779f9;
const P4: u64 = 0x85ebca77c2b2ae63;
const P5: u64 = 0x27d4eb2f165667c5;
fn word(s: &[u8], i: usize) -> u64 {
    let mut b = [0; 8];
    b.copy_from_slice(&s[i..i + 8]);
    u64::from_le_bytes(b)
}
fn half(s: &[u8], i: usize) -> u64 {
    let mut b = [0; 4];
    b.copy_from_slice(&s[i..i + 4]);
    u32::from_le_bytes(b).into()
}
fn fold(a: u64, b: u64) -> u64 {
    let p = u128::from(a) * u128::from(b);
    p as u64 ^ (p >> 64) as u64
}
fn mix(s: &[u8], i: usize, k: usize) -> u64 {
    fold(
        word(s, i) ^ word(&KEY, k),
        word(s, i + 8) ^ word(&KEY, k + 8),
    )
}
fn avalanche(x: u64) -> u64 {
    let v = (x ^ (x >> 37)).wrapping_mul(0x165667919e3779f9);
    v ^ (v >> 32)
}
fn avalanche64(x: u64) -> u64 {
    let v = (x ^ (x >> 33)).wrapping_mul(P2);
    let v = (v ^ (v >> 29)).wrapping_mul(P3);
    v ^ (v >> 32)
}
pub(crate) fn hash(s: &[u8]) -> u64 {
    let n = s.len();
    let len = n as u64;
    let mut acc = len.wrapping_mul(P1);
    match n {
        0 => avalanche64(word(&KEY, 56) ^ word(&KEY, 64)),
        1..=3 => {
            let v = u32::from_be_bytes([s[n / 2], s[0], n as u8, s[n - 1]]);
            avalanche64(u64::from(v) ^ half(&KEY, 0) ^ half(&KEY, 4))
        }
        4..=8 => {
            let mut v = ((half(s, 0) << 32) | half(s, n - 4)) ^ word(&KEY, 8) ^ word(&KEY, 16);
            v ^= v.rotate_left(49) ^ v.rotate_left(24);
            v = v.wrapping_mul(0x9fb21c651e98df25);
            v ^= (v >> 35).wrapping_add(len);
            v = v.wrapping_mul(0x9fb21c651e98df25);
            v ^ (v >> 28)
        }
        9..=16 => {
            let a = word(s, 0) ^ word(&KEY, 24) ^ word(&KEY, 32);
            let b = word(s, n - 8) ^ word(&KEY, 40) ^ word(&KEY, 48);
            avalanche(
                len.wrapping_add(a.swap_bytes())
                    .wrapping_add(b)
                    .wrapping_add(fold(a, b)),
            )
        }
        17..=128 => {
            for i in 0..=(n - 1) / 32 {
                acc = acc.wrapping_add(mix(s, 16 * i, 32 * i)).wrapping_add(mix(
                    s,
                    n - 16 * (i + 1),
                    32 * i + 16,
                ))
            }
            avalanche(acc)
        }
        129..=240 => {
            for i in 0..8 {
                acc = acc.wrapping_add(mix(s, i * 16, i * 16))
            }
            acc = avalanche(acc);
            for i in 8..n / 16 {
                acc = acc.wrapping_add(mix(s, i * 16, 3 + (i - 8) * 16))
            }
            avalanche(acc.wrapping_add(mix(s, n - 16, 119)))
        }
        _ => {
            let mut lanes = [0xc2b2ae3d, P1, P2, P3, P4, 0x85ebca77, P5, 0x9e3779b1];
            let stripes = (n - 1) / 64;
            for i in 0..stripes {
                stripe(&mut lanes, s, i * 64, (i % 16) * 8);
                if i % 16 == 15 {
                    for (j, lane) in lanes.iter_mut().enumerate() {
                        *lane = (*lane ^ (*lane >> 47) ^ word(&KEY, 128 + j * 8))
                            .wrapping_mul(0x9e3779b1)
                    }
                }
            }
            stripe(&mut lanes, s, n - 64, 121);
            for i in 0..4 {
                acc = acc.wrapping_add(fold(
                    lanes[i * 2] ^ word(&KEY, 11 + 16 * i),
                    lanes[i * 2 + 1] ^ word(&KEY, 19 + 16 * i),
                ))
            }
            avalanche(acc)
        }
    }
}
fn stripe(lanes: &mut [u64; 8], s: &[u8], off: usize, key: usize) {
    for i in 0..8 {
        let v = word(s, off + i * 8);
        let k = v ^ word(&KEY, key + i * 8);
        lanes[i ^ 1] = lanes[i ^ 1].wrapping_add(v);
        lanes[i] = lanes[i].wrapping_add((k >> 32) * (k & 0xffff_ffff))
    }
}

#[cfg(test)]
#[path = "tests/fingerprint.rs"]
mod tests;
