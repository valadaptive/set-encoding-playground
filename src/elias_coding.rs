use bitvec::{field::BitField, order::Msb0, slice::BitSlice, vec::BitVec};

pub fn gamma_encode(x: u32, output: &mut BitVec<u8, Msb0>) {
    let num_zeroes = x.ilog2();
    let start = output.len();
    output.resize(start + ((num_zeroes * 2) + 1) as usize, false);
    let code_start = start + num_zeroes as usize;
    output[code_start..code_start + num_zeroes as usize + 1].store_be(x);
}

pub fn gamma_decode(input: &mut &BitSlice<u8, Msb0>) -> u32 {
    let num_zeroes = input.leading_zeros();
    let n = input[num_zeroes..(num_zeroes * 2) + 1].load_be();
    *input = &input[(num_zeroes * 2) + 1..];
    n
}

pub fn delta_encode(x: u32, output: &mut BitVec<u8, Msb0>) {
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

pub fn delta_decode(input: &mut &BitSlice<u8, Msb0>) -> u32 {
    let log_log = input.leading_zeros();
    let log = input[log_log..(log_log * 2) + 1].load_be::<u32>() - 1;

    let n = if log == 0 {
        1
    } else {
        let remaining = input[(log_log * 2) + 1..(log_log * 2) + 1 + log as usize].load_be::<u32>();
        remaining | (1 << log)
    };

    *input = &input[(log_log * 2) + 1 + log as usize..];
    n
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
        println!("Decoded first: {}", val1);
        println!(
            "Remaining bits: {}",
            slice
                .iter()
                .map(|b| if *b { '1' } else { '0' })
                .collect::<String>()
        );

        let val2 = gamma_decode(&mut slice);
        println!("Decoded second: {}", val2);

        assert_eq!(val1, 5);
        assert_eq!(val2, 28);
    }

    #[test]
    fn test_gamma_single_value() {
        let mut bits = BitVec::<u8, Msb0>::new();
        gamma_encode(5, &mut bits);

        let mut slice = bits.as_bitslice();
        let decoded = gamma_decode(&mut slice);

        assert_eq!(decoded, 5);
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

        for _ in 0..values.len() {
            decoded.push(gamma_decode(&mut slice));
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

        for _ in 0..values.len() {
            decoded.push(gamma_decode(&mut slice));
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
        println!("Decoded first: {}", val1);
        println!(
            "Remaining bits: {}",
            slice
                .iter()
                .map(|b| if *b { '1' } else { '0' })
                .collect::<String>()
        );

        let val2 = delta_decode(&mut slice);
        println!("Decoded second: {}", val2);

        assert_eq!(val1, 5);
        assert_eq!(val2, 28);
    }

    #[test]
    fn test_delta_single_value() {
        let mut bits = BitVec::<u8, Msb0>::new();
        delta_encode(5, &mut bits);

        let mut slice = bits.as_bitslice();
        let decoded = delta_decode(&mut slice);

        assert_eq!(decoded, 5);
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

        for _ in 0..values.len() {
            decoded.push(delta_decode(&mut slice));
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

        for _ in 0..values.len() {
            decoded.push(delta_decode(&mut slice));
        }

        assert_eq!(decoded, values);
        assert!(slice.is_empty());
    }
}
