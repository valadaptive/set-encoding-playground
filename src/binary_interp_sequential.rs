//! Sequential implementation of binary interpolative coding
//! Based on https://dl.acm.org/doi/pdf/10.1145/3673791.3698419

use bitvec::{slice::BitSlice, vec::BitVec};

use super::binary_interpolative::{BitEncodingStrategy, read_binary, write_binary};

fn combine(vl: u32, vr: u32) -> u32 {
    vl + vr - 1
}

fn mapping(vl: u32, vr: u32) -> u32 {
    if vl <= vr {
        vr - vl + 1
    } else {
        vl - vr
    }
}

fn range(vp: u32) -> u32 {
    vp
}

fn mapping_inv(v: u32, vp: u32) -> (u32, u32) {
    if (v + vp) % 2 == 0 {
        let vl = 1 + (vp - v) / 2;
        let vr = vp - vl + 1;
        (vl, vr)
    } else {
        let vl = (vp + v + 1) / 2;
        let vr = vp - vl + 1;
        (vl, vr)
    }
}

pub fn sequential_encode<T: BitEncodingStrategy>(s: &[u32]) -> Vec<u8> {
    let n = s.len();
    if n == 0 {
        return Vec::new();
    }

    let mut t = vec![0u32; 2 * n - 1];
    // Reverse prefix sum
    t[n - 1] = s[0] + 1;
    for i in 1..n {
        t[n - 1 + i] = s[i] - s[i - 1];
    }

    let mut bits = BitVec::new();
    write_binary(n as u32, &mut bits);

    for p in (0..n - 1).rev() {
        t[p] = combine(t[2 * p + 1], t[2 * p + 2]);
    }
    write_binary(t[0], &mut bits);

    for p in 0..n - 1 {
        let bound = range(t[p]);
        let v = mapping(t[2 * p + 1], t[2 * p + 2]);
        T::write(v - 1, bound - 1, &mut bits);
    }

    bits.into_vec()
}

pub fn sequential_decode<T: BitEncodingStrategy>(encoded: &[u8]) -> Vec<u32> {
    if encoded.is_empty() {
        return Vec::new();
    }

    let mut bits = BitSlice::from_slice(encoded);
    let n = read_binary(&mut bits) as usize;
    let mut t = vec![0u32; 2 * n - 1];
    t[0] = read_binary(&mut bits);

    for p in 0..n - 1 {
        let bound = range(t[p]);
        let v = T::read(bound - 1, &mut bits) + 1;
        let (vl, vr) = mapping_inv(v, t[p]);
        t[2 * p + 1] = vl;
        t[2 * p + 2] = vr;
    }

    // Convert gaps back to original sequence via prefix sum
    let mut result = vec![0u32; n];
    result[0] = t[n - 1] - 1;
    for i in 1..n {
        result[i] = result[i - 1] + t[n - 1 + i];
    }

    result
}
