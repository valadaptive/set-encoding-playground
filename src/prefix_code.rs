use bitvec::{field::BitField, order::Msb0, slice::BitSlice, vec::BitVec};

pub fn gamma_encode(x: u32, output: &mut BitVec<u8, Msb0>) {
    assert!(x > 0);
    let num_zeroes = x.ilog2();
    let start = output.len();
    output.resize(start + ((num_zeroes * 2) + 1) as usize, false);
    let code_start = start + num_zeroes as usize;
    output[code_start..code_start + num_zeroes as usize + 1].store_be(x);
}

pub fn gamma_decode(input: &mut &BitSlice<u8, Msb0>) -> Option<u32> {
    let num_zeroes = input.leading_zeros();
    if num_zeroes == input.len() {
        return None;
    }
    let n = input[num_zeroes..(num_zeroes * 2) + 1].load_be();
    *input = &input[(num_zeroes * 2) + 1..];
    Some(n)
}

pub fn exp_golomb_encode(x: u32, output: &mut BitVec<u8, Msb0>, k: u32) {
    let codeword = x + (1 << k);
    let bit_len = codeword.ilog2() + 1;
    let num_leading_zeroes = bit_len - 1 - k;
    let start = output.len();
    output.resize(
        start + bit_len as usize + num_leading_zeroes as usize,
        false,
    );
    let code_start = start + num_leading_zeroes as usize;
    output[code_start..code_start + bit_len as usize].store_be(codeword);
}

pub fn exp_golomb_decode(input: &mut &BitSlice<u8, Msb0>, k: u32) -> Option<u32> {
    let num_zeroes = input.leading_zeros();
    if num_zeroes == input.len() {
        return None;
    }
    let bit_len = num_zeroes + k as usize + 1;
    let n = input[num_zeroes..num_zeroes + bit_len].load_be::<u32>() - (1 << k);
    *input = &input[num_zeroes + bit_len..];
    Some(n)
}

pub fn delta_encode(x: u32, output: &mut BitVec<u8, Msb0>) {
    assert!(x > 0);
    let log = x.ilog2();
    let log_log = (log + 1).ilog2();
    let encoded_len = (log_log * 2 + 1) + log;

    let start = output.len();
    output.resize(start + encoded_len as usize, false);
    output[start + log_log as usize..start + (log_log as usize * 2) + 1].store_be(log + 1);
    if log > 0 {
        // Store the remaining bits (x with the leading 1 bit removed)
        let remaining = x & ((1 << log) - 1);
        output
            [start + (log_log as usize * 2) + 1..start + (log_log as usize * 2) + 1 + log as usize]
            .store_be(remaining);
    }
}

pub fn delta_decode(input: &mut &BitSlice<u8, Msb0>) -> Option<u32> {
    let log_log = input.leading_zeros();
    if log_log == input.len() {
        return None;
    }
    let log = input[log_log..(log_log * 2) + 1].load_be::<u32>() - 1;

    let n = if log == 0 {
        1
    } else {
        let remaining = input[(log_log * 2) + 1..(log_log * 2) + 1 + log as usize].load_be::<u32>();
        remaining | (1 << log)
    };

    *input = &input[(log_log * 2) + 1 + log as usize..];
    Some(n)
}

pub fn golomb_rice_encode(x: u32, output: &mut BitVec<u8, Msb0>, m: u32) {
    let quotient = x / m;
    let remainder = x % m;
    let quotient_code_len = quotient + 1;

    let b = m.ilog2();
    let threshold = (1 << (b + 1)) - m;
    let (remainder_code_len, remainder_code) = if remainder < threshold {
        (b, remainder)
    } else {
        (b + 1, remainder + threshold)
    };

    let start = output.len();
    output.resize(
        start + quotient_code_len as usize + remainder_code_len as usize,
        false,
    );

    output.set(start + quotient_code_len as usize - 1, true);
    let remainder_start = start + quotient_code_len as usize;
    if remainder_code_len > 0 {
        output[remainder_start..remainder_start + remainder_code_len as usize]
            .store_be(remainder_code);
    }
}

pub fn golomb_rice_decode(input: &mut &BitSlice<u8, Msb0>, m: u32) -> Option<u32> {
    let quotient = input.leading_zeros();
    if quotient == input.len() {
        return None;
    }
    let b = m.ilog2();
    let threshold = (1 << (b + 1)) - m;
    let r_prime = if b == 0 {
        0
    } else {
        input[quotient + 1..quotient + 1 + b as usize].load_be::<u32>()
    };
    let remainder = if r_prime < threshold {
        *input = &input[quotient + 1 + b as usize..];
        r_prime
    } else {
        let r_prime = input[quotient + 1..quotient + 2 + b as usize].load_be::<u32>();
        *input = &input[quotient + 2 + b as usize..];
        r_prime - threshold
    };

    Some((quotient as u32 * m) + remainder)
}

pub fn levenshtein_encode(x: u32, output: &mut BitVec<u8, Msb0>) {
    if x == 0 {
        output.push(true);
        return;
    }
    let mut step_count = 0;
    let mut bits = BitVec::<u8, Msb0>::new();
    let mut num = x;
    loop {
        if num == 0 {
            break;
        }
        let m = num.ilog2();
        for i in 0..m {
            bits.push(((num >> i) & 1) != 0);
        }
        num = m;
        step_count += 1;
    }
    let start = output.len();
    output.resize(start + step_count + 1 + bits.len(), false);
    output.set(start + step_count, true);
    bits.reverse();
    output[start + step_count + 1..].copy_from_bitslice(&bits);
}

pub fn levenshtein_decode(input: &mut &BitSlice<u8, Msb0>) -> Option<u32> {
    let step_count = input.leading_zeros();
    if step_count == input.len() {
        return None;
    }
    *input = &input[step_count + 1..];
    if step_count == 0 {
        return Some(0);
    }

    let mut num = 1;
    for _ in 0..step_count - 1 {
        let mut val = 1;
        for _ in 0..num {
            val = (val << 1) | input[0] as u32;
            *input = &input[1..];
        }
        num = val;
    }
    Some(num)
}

pub trait PrefixCode {
    fn encode(&self, x: u32, output: &mut BitVec<u8, Msb0>);
    fn decode(&self, input: &mut &BitSlice<u8, Msb0>) -> Option<u32>;
}

#[derive(Clone, Copy)]
pub struct GammaCode;
impl PrefixCode for GammaCode {
    fn encode(&self, x: u32, output: &mut BitVec<u8, Msb0>) {
        gamma_encode(x, output);
    }

    fn decode(&self, input: &mut &BitSlice<u8, Msb0>) -> Option<u32> {
        gamma_decode(input)
    }
}
#[derive(Clone, Copy)]
pub struct DeltaCode;
impl PrefixCode for DeltaCode {
    fn encode(&self, x: u32, output: &mut BitVec<u8, Msb0>) {
        delta_encode(x, output);
    }

    fn decode(&self, input: &mut &BitSlice<u8, Msb0>) -> Option<u32> {
        delta_decode(input)
    }
}
pub struct GolombRiceCode(pub u32);
impl PrefixCode for GolombRiceCode {
    fn encode(&self, x: u32, output: &mut BitVec<u8, Msb0>) {
        golomb_rice_encode(x - 1, output, self.0);
    }

    fn decode(&self, input: &mut &BitSlice<u8, Msb0>) -> Option<u32> {
        Some(golomb_rice_decode(input, self.0)? + 1)
    }
}
pub struct LevenshteinCode;
impl PrefixCode for LevenshteinCode {
    fn encode(&self, x: u32, output: &mut BitVec<u8, Msb0>) {
        levenshtein_encode(x - 1, output);
    }

    fn decode(&self, input: &mut &BitSlice<u8, Msb0>) -> Option<u32> {
        Some(levenshtein_decode(input)? + 1)
    }
}
pub struct ExpGolombCode(pub u32);
impl PrefixCode for ExpGolombCode {
    fn encode(&self, x: u32, output: &mut BitVec<u8, Msb0>) {
        exp_golomb_encode(x - 1, output, self.0);
    }

    fn decode(&self, input: &mut &BitSlice<u8, Msb0>) -> Option<u32> {
        Some(exp_golomb_decode(input, self.0)? + 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_gamma_debug() {
        let mut bits = BitVec::<u8, Msb0>::new();

        // Encode 5 (binary 101, needs 2 leading zeros)
        gamma_encode(5, &mut bits);
        println!("After encoding 5: {:?}", bits);
        println!(
            "Bits as string: {}",
            bits.iter()
                .map(|b| if *b { '1' } else { '0' })
                .collect::<String>()
        );

        // Encode 28 (binary 11100, needs 4 leading zeros)
        gamma_encode(28, &mut bits);
        println!("After encoding 28: {:?}", bits);
        println!(
            "Bits as string: {}",
            bits.iter()
                .map(|b| if *b { '1' } else { '0' })
                .collect::<String>()
        );

        // Now decode
        let mut slice = bits.as_bitslice();
        let val1 = gamma_decode(&mut slice);
        println!("Decoded first: {:?}", val1);
        println!(
            "Remaining bits: {}",
            slice
                .iter()
                .map(|b| if *b { '1' } else { '0' })
                .collect::<String>()
        );

        let val2 = gamma_decode(&mut slice);
        println!("Decoded second: {:?}", val2);

        assert_eq!(val1, Some(5));
        assert_eq!(val2, Some(28));
    }

    #[test]
    fn test_gamma_single_value() {
        let mut bits = BitVec::<u8, Msb0>::new();
        gamma_encode(5, &mut bits);

        let mut slice = bits.as_bitslice();
        let decoded = gamma_decode(&mut slice);

        assert_eq!(decoded, Some(5));
        assert!(slice.is_empty());
    }

    #[test]
    fn test_gamma_multiple_values() {
        let mut bits = BitVec::<u8, Msb0>::new();
        let values = vec![5, 28, 9, 7];

        for &val in &values {
            gamma_encode(val, &mut bits);
        }

        let mut slice = bits.as_bitslice();
        let mut decoded = Vec::new();

        while let Some(decoded_value) = gamma_decode(&mut slice) {
            decoded.push(decoded_value);
        }

        assert_eq!(decoded, values);
        assert!(slice.is_empty());
    }

    #[test]
    fn test_gamma_various_sizes() {
        let mut bits = BitVec::<u8, Msb0>::new();
        let values = vec![1, 2, 3, 4, 5, 10, 15, 100, 255, 256, 1000];

        for &val in &values {
            gamma_encode(val, &mut bits);
        }

        let mut slice = bits.as_bitslice();
        let mut decoded = Vec::new();

        while let Some(decoded_value) = gamma_decode(&mut slice) {
            decoded.push(decoded_value);
        }

        assert_eq!(decoded, values);
        assert!(slice.is_empty());
    }

    #[test]
    fn test_delta_debug() {
        let mut bits = BitVec::<u8, Msb0>::new();

        // Encode 5 (binary 101, needs 2 leading zeros)
        delta_encode(5, &mut bits);
        println!("After encoding 5: {:?}", bits);
        println!(
            "Bits as string: {}",
            bits.iter()
                .map(|b| if *b { '1' } else { '0' })
                .collect::<String>()
        );

        // Encode 28 (binary 11100, needs 4 leading zeros)
        delta_encode(28, &mut bits);
        println!("After encoding 28: {:?}", bits);
        println!(
            "Bits as string: {}",
            bits.iter()
                .map(|b| if *b { '1' } else { '0' })
                .collect::<String>()
        );

        // Now decode
        let mut slice = bits.as_bitslice();
        let val1 = delta_decode(&mut slice);
        println!("Decoded first: {:?}", val1);
        println!(
            "Remaining bits: {}",
            slice
                .iter()
                .map(|b| if *b { '1' } else { '0' })
                .collect::<String>()
        );

        let val2 = delta_decode(&mut slice);
        println!("Decoded second: {:?}", val2);

        assert_eq!(val1, Some(5));
        assert_eq!(val2, Some(28));
    }

    #[test]
    fn test_delta_single_value() {
        let mut bits = BitVec::<u8, Msb0>::new();
        delta_encode(5, &mut bits);

        let mut slice = bits.as_bitslice();
        let decoded = delta_decode(&mut slice);

        assert_eq!(decoded, Some(5));
        assert!(slice.is_empty());
    }

    #[test]
    fn test_delta_multiple_values() {
        let mut bits = BitVec::<u8, Msb0>::new();
        let values = vec![5, 28, 9, 7];

        for &val in &values {
            delta_encode(val, &mut bits);
        }

        let mut slice = bits.as_bitslice();
        let mut decoded = Vec::new();

        while let Some(decoded_value) = delta_decode(&mut slice) {
            decoded.push(decoded_value);
        }

        assert_eq!(decoded, values);
        assert!(slice.is_empty());
    }

    #[test]
    fn test_delta_various_sizes() {
        let mut bits = BitVec::<u8, Msb0>::new();
        let values = vec![1, 2, 3, 4, 5, 10, 15, 100, 255, 256, 1000];

        for &val in &values {
            delta_encode(val, &mut bits);
        }

        let mut slice = bits.as_bitslice();
        let mut decoded = Vec::new();

        while let Some(decoded_value) = delta_decode(&mut slice) {
            decoded.push(decoded_value);
        }

        assert_eq!(decoded, values);
        assert!(slice.is_empty());
    }

    #[test]
    fn test_delta_size() {
        let value_sizes = vec![(1, 1), (2, 4), (3, 4), (4, 5), (7, 5), (8, 8)];

        for &(value, size) in &value_sizes {
            let mut bits = BitVec::<u8, Msb0>::new();
            delta_encode(value, &mut bits);
            assert_eq!(bits.len(), size, "{} = {} bits", value, size);
        }
    }

    #[test]
    fn test_levenshtein_debug() {
        let mut bits = BitVec::<u8, Msb0>::new();

        // Encode 5 (binary 101, needs 2 leading zeros)
        levenshtein_encode(5, &mut bits);
        println!("After encoding 5: {:?}", bits);
        println!(
            "Bits as string: {}",
            bits.iter()
                .map(|b| if *b { '1' } else { '0' })
                .collect::<String>()
        );

        // Encode 28 (binary 11100, needs 4 leading zeros)
        levenshtein_encode(28, &mut bits);
        println!("After encoding 28: {:?}", bits);
        println!(
            "Bits as string: {}",
            bits.iter()
                .map(|b| if *b { '1' } else { '0' })
                .collect::<String>()
        );

        // Now decode
        let mut slice = bits.as_bitslice();
        let val1 = levenshtein_decode(&mut slice);
        println!("Decoded first: {:?}", val1);
        println!(
            "Remaining bits: {}",
            slice
                .iter()
                .map(|b| if *b { '1' } else { '0' })
                .collect::<String>()
        );

        let val2 = levenshtein_decode(&mut slice);
        println!("Decoded second: {:?}", val2);

        assert_eq!(val1, Some(5));
        assert_eq!(val2, Some(28));
    }

    #[test]
    fn test_levenshtein_single_value() {
        let mut bits = BitVec::<u8, Msb0>::new();
        levenshtein_encode(5, &mut bits);

        let mut slice = bits.as_bitslice();
        let decoded = levenshtein_decode(&mut slice);

        assert_eq!(decoded, Some(5));
        assert!(slice.is_empty());
    }

    #[test]
    fn test_levenshtein_zero() {
        let mut bits = BitVec::<u8, Msb0>::new();
        levenshtein_encode(0, &mut bits);

        let mut slice = bits.as_bitslice();
        let decoded = levenshtein_decode(&mut slice);

        assert_eq!(decoded, Some(0));
        assert!(slice.is_empty());
    }

    #[test]
    fn test_levenshtein_multiple_values() {
        let mut bits = BitVec::<u8, Msb0>::new();
        let values = vec![5, 28, 9, 7];

        for &val in &values {
            levenshtein_encode(val, &mut bits);
        }

        let mut slice = bits.as_bitslice();
        let mut decoded = Vec::new();

        while let Some(decoded_value) = levenshtein_decode(&mut slice) {
            decoded.push(decoded_value);
        }

        assert_eq!(decoded, values);
        assert!(slice.is_empty());
    }

    #[test]
    fn test_levenshtein_size() {
        let value_sizes = vec![(0, 1), (1, 2), (2, 4), (3, 4), (12, 8), (16, 12)];

        for &(value, size) in &value_sizes {
            let mut bits = BitVec::<u8, Msb0>::new();
            levenshtein_encode(value, &mut bits);
            assert_eq!(bits.len(), size, "{}", value);
        }
    }

    #[test]
    fn test_levenshtein_various_sizes() {
        let mut bits = BitVec::<u8, Msb0>::new();
        let values = vec![1, 2, 3, 4, 5, 10, 15, 100, 255, 256, 1000];

        for &val in &values {
            levenshtein_encode(val, &mut bits);
        }

        let mut slice = bits.as_bitslice();
        let mut decoded = Vec::new();

        while let Some(decoded_value) = levenshtein_decode(&mut slice) {
            decoded.push(decoded_value);
        }

        assert_eq!(decoded, values);
        assert!(slice.is_empty());
    }

    #[test]
    fn test_exp_golomb_k0() {
        let mut bits = BitVec::<u8, Msb0>::new();
        let values = vec![5, 28, 9, 7];

        for &val in &values {
            exp_golomb_encode(val, &mut bits, 0);
        }

        let mut slice = bits.as_bitslice();
        let mut decoded = Vec::new();

        while let Some(decoded_value) = exp_golomb_decode(&mut slice, 0) {
            decoded.push(decoded_value);
        }

        assert_eq!(decoded, values);
        assert!(slice.is_empty());
    }

    #[test]
    fn test_exp_golomb_k2() {
        let mut bits = BitVec::<u8, Msb0>::new();
        let values = vec![5, 28, 9, 7];

        for &val in &values {
            exp_golomb_encode(val, &mut bits, 2);
        }

        let mut slice = bits.as_bitslice();
        let mut decoded = Vec::new();

        while let Some(decoded_value) = exp_golomb_decode(&mut slice, 2) {
            decoded.push(decoded_value);
        }

        assert_eq!(decoded, values);
        assert!(slice.is_empty());
    }

    #[test]
    fn test_exp_golomb_size() {
        let value_sizes = vec![
            (0, 1, 2, 3, 4),
            (1, 3, 2, 3, 4),
            (2, 3, 4, 3, 4),
            (4, 5, 4, 5, 4),
            (12, 7, 6, 7, 6),
            (16, 9, 8, 7, 6),
        ];

        for &(value, k0, k1, k2, k3) in &value_sizes {
            let mut bits = BitVec::<u8, Msb0>::new();
            exp_golomb_encode(value, &mut bits, 0);
            assert_eq!(bits.len(), k0, "{}", value);

            let mut bits = BitVec::<u8, Msb0>::new();
            exp_golomb_encode(value, &mut bits, 1);
            assert_eq!(bits.len(), k1, "{}", value);

            let mut bits = BitVec::<u8, Msb0>::new();
            exp_golomb_encode(value, &mut bits, 2);
            assert_eq!(bits.len(), k2, "{}", value);

            let mut bits = BitVec::<u8, Msb0>::new();
            exp_golomb_encode(value, &mut bits, 3);
            assert_eq!(bits.len(), k3, "{}", value);
        }
    }
}
