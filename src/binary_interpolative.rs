//! Binary interpolative encoding
//! Based on https://github.com/jermp/interpolative_coding

use bitvec::{field::BitField as _, order::Lsb0, slice::BitSlice, vec::BitVec};

pub(super) fn write_binary(n: u32, output: &mut BitVec<u8, Lsb0>) {
    let b = if n == 0 { 0 } else { n.ilog2() };
    let encoded_len = (5 + b + 1) as usize;
    let start = output.len();
    output.resize(start + encoded_len, false);
    output[start..start + 5].store_le(b);
    output[start + 5..start + encoded_len].store_le(n);
}

pub(super) fn read_binary(input: &mut &BitSlice<u8, Lsb0>) -> u32 {
    let b: usize = input[..5].load_le();
    let n = input[5..b + 6].load_le();
    *input = &input[b + 6..];
    n
}

pub trait BitEncodingStrategy {
    fn write(x: u32, r: u32, output: &mut BitVec<u8, Lsb0>);
    fn read(r: u32, input: &mut &BitSlice<u8, Lsb0>) -> u32;
}

pub struct StandardEncoding;
impl BitEncodingStrategy for StandardEncoding {
    fn write(x: u32, r: u32, output: &mut BitVec<u8, Lsb0>) {
        if r == 0 {
            return;
        }
        assert!(x <= r);

        let b = r.ilog2() + 1;

        let start = output.len();
        output.resize(start + b as usize, false);
        output[start..start + b as usize].store_le(x);
    }

    fn read(r: u32, input: &mut &BitSlice<u8, Lsb0>) -> u32 {
        if r == 0 {
            return 0;
        }

        let b = r.ilog2() + 1;

        let x = input[..b as usize].load_le();
        *input = &input[b as usize..];
        assert!(x <= r);
        x
    }
}

pub struct LeftmostMinimalEncoding;
impl BitEncodingStrategy for LeftmostMinimalEncoding {
    fn write(mut x: u32, r: u32, output: &mut BitVec<u8, Lsb0>) {
        if r == 0 {
            return;
        }
        assert!(x <= r);

        let b = r.ilog2();
        let hi = ((1u64 << (b + 1)) - r as u64 - 1) as u32;
        let start = output.len();
        if x < hi {
            // Write b bits
            output.resize(start + b as usize, false);
            if b > 0 {
                output[start..start + b as usize].store_le(x);
            }
        } else {
            // Write b+1 bits
            x += hi;
            output.resize(start + b as usize + 1, false);
            if b > 0 {
                output[start..start + b as usize].store_le(x >> 1);
            }
            output[start + b as usize..start + b as usize + 1].store_le(x & 1);
        }
    }

    fn read(r: u32, input: &mut &BitSlice<u8, Lsb0>) -> u32 {
        if r == 0 {
            return 0;
        }

        let b = r.ilog2();
        let hi = ((1u64 << (b + 1)) - r as u64 - 1) as u32;
        let mut x: u32 = if b > 0 {
            input[..b as usize].load_le()
        } else {
            0
        };

        if x >= hi {
            // Read b+1 bits total
            let extra_bit: u32 = input[b as usize..b as usize + 1].load_le();
            x = (x << 1) + extra_bit - hi;
            *input = &input[b as usize + 1..];
        } else {
            // Read b bits total
            *input = &input[b as usize..];
        }
        assert!(x <= r);
        x
    }
}

pub struct CenteredMinimalEncoding;
impl BitEncodingStrategy for CenteredMinimalEncoding {
    fn write(x: u32, r: u32, output: &mut BitVec<u8, Lsb0>) {
        if r == 0 {
            return;
        }
        assert!(x <= r);

        let b = r.ilog2();
        let c = ((1u64 << (b + 1)) - r as u64 - 1) as u32;
        let half_c = c / 2;
        let half_r = r / 2;
        let mut lo = half_r - half_c;
        let hi = half_r + half_c + 1;
        if r % 2 == 0 {
            lo -= 1;
        }
        let start = output.len();
        if x > lo && x < hi {
            // Write b bits
            output.resize(start + b as usize, false);
            if b > 0 {
                output[start..start + b as usize].store_le(x);
            }
        } else {
            // Write b+1 bits
            output.resize(start + b as usize + 1, false);
            output[start..start + b as usize + 1].store_le(x);
        }
    }

    fn read(r: u32, input: &mut &BitSlice<u8, Lsb0>) -> u32 {
        if r == 0 {
            return 0;
        }

        let b = r.ilog2();
        let c = ((1u64 << (b + 1)) - r as u64 - 1) as u32;
        let half_c = c / 2;
        let half_r = r / 2;
        let mut lo = half_r - half_c;
        if r % 2 == 0 {
            lo -= 1;
        }

        let mut x: u32 = if b > 0 {
            input[..b as usize].load_le()
        } else {
            0
        };
        if x <= lo {
            let extra_bit: u32 = input[b as usize..b as usize + 1].load_le();
            x += extra_bit << b;
            *input = &input[b as usize + 1..];
        } else {
            *input = &input[b as usize..];
        }
        assert!(x <= r);
        x
    }
}

fn encode<Encoding: BitEncodingStrategy, const RUN_AWARE: bool>(
    s: &[u32],
    lo: u32,
    hi: u32,
    output: &mut BitVec<u8, Lsb0>,
) {
    let n = s.len() as u32;
    if n == 0 {
        return;
    }
    if RUN_AWARE && hi - lo + 1 == n {
        return;
    }
    let m = n / 2;
    let x = s[m as usize];

    // The value x must be in the valid range for this recursion
    assert!(
        x >= lo && x <= hi,
        "encode: x={} not in range [lo={}, hi={}], s={:?}",
        x,
        lo,
        hi,
        s
    );

    // Calculate the offset and range
    // Need to be careful with subtraction order to avoid overflow
    let offset = (x - lo) - m;
    let range = (hi - lo + 1) - n;
    Encoding::write(offset, range, output);

    let (left, right) = s.split_at(m as usize);
    let right = &right[1..];

    // Only recurse if there are elements
    if !left.is_empty() {
        assert!(
            x > lo,
            "encode: cannot have left partition when x={} == lo={}",
            x,
            lo
        );
        encode::<Encoding, RUN_AWARE>(left, lo, x - 1, output);
    }
    encode::<Encoding, RUN_AWARE>(right, x + 1, hi, output);
}

fn decode<Encoding: BitEncodingStrategy, const RUN_AWARE: bool>(
    s: &mut [u32],
    n: u32,
    lo: u32,
    hi: u32,
    input: &mut &BitSlice<u8, Lsb0>,
) {
    if n == 0 {
        return;
    }
    if RUN_AWARE && hi - lo + 1 == n {
        for i in 0..n {
            s[i as usize] = lo + i;
        }
        return;
    }
    assert!(lo <= hi, "decode: invalid range lo={} > hi={}", lo, hi);
    let m = n / 2;

    // Calculate range with careful subtraction order
    let range = (hi - lo + 1) - n;
    let offset = Encoding::read(range, input);
    let x = offset + lo + m;
    s[m as usize] = x;

    if n == 1 {
        return;
    }
    let (left, right) = s.split_at_mut(m as usize);
    let right = &mut right[1..];

    if m > 0 {
        assert!(x > 0, "decode: x={} must be > 0 to have left partition", x);
        decode::<Encoding, RUN_AWARE>(left, m, lo, x - 1, input);
    }
    decode::<Encoding, RUN_AWARE>(right, n - m - 1, x + 1, hi, input);
}

pub fn encode_sequence<Encoding: BitEncodingStrategy, const RUN_AWARE: bool>(
    sequence: &[u32],
) -> Vec<u8> {
    let mut bits = BitVec::new();
    let n = sequence.len() as u32;
    let Some((&universe, sequence)) = sequence.split_last() else {
        return Vec::new();
    };
    write_binary(universe, &mut bits);
    write_binary(n, &mut bits);

    encode::<Encoding, RUN_AWARE>(sequence, 0, universe, &mut bits);

    bits.into_vec()
}

pub fn decode_sequence<Encoding: BitEncodingStrategy, const RUN_AWARE: bool>(
    encoded: &[u8],
) -> Vec<u32> {
    if encoded.is_empty() {
        return Vec::new();
    }
    let mut bits = BitSlice::from_slice(encoded);
    let universe = read_binary(&mut bits);
    let n = read_binary(&mut bits);
    let mut out = vec![0; n as usize];
    out[n as usize - 1] = universe;
    decode::<Encoding, RUN_AWARE>(&mut out, n - 1, 0, universe, &mut bits);
    out
}
