//! Burrows-Wheeler and move-to-front transforms, for preprocessing text into a format that is amenable to
//! sequence-of-integers compression.
//!
//! The Burrows-Wheeler implementation was based on
//! https://bugfix-66.com/7f0f425d3eee8def16e1102d054fd45394d027a8001cbb98cceecf2343cb6fa1 and
//! https://bugfix-66.com/72949624ebbb28b3d0ce5d700970a8857d354b2162f59f176c4b1066ef81b41a.

use std::path::Path;

pub fn burrows_wheeler(chunk: &[u8], dest: &mut [u8]) -> usize {
    assert_eq!(chunk.len(), dest.len());
    let n = chunk.len();
    let mut x = Vec::from_iter(0..n);
    x.sort_unstable_by(|&i1, &i2| {
        if i1 < i2 {
            let len1 = n - i2;
            let cmp1 = chunk[i1..i1 + len1].cmp(&chunk[i2..]);
            if !cmp1.is_eq() {
                return cmp1;
            }
            let len2 = i2 - i1;
            let cmp2 = chunk[i1 + len1..].cmp(&chunk[..len2]);
            if !cmp2.is_eq() {
                return cmp2;
            }
            let cmp3 = chunk[..i1].cmp(&chunk[len2..i2]);
            return cmp3;
        }

        let len1 = n - i1;
        let cmp1 = chunk[i1..].cmp(&chunk[i2..i2 + len1]);
        if !cmp1.is_eq() {
            return cmp1;
        }
        let len2 = i1 - i2;
        let cmp2 = chunk[..len2].cmp(&chunk[i2 + len1..]);
        if !cmp2.is_eq() {
            return cmp2;
        }
        let cmp3 = chunk[len2..i1].cmp(&chunk[..i2]);
        cmp3
    });

    let mut root = 0;
    for (i, x) in x.iter().enumerate() {
        let mut x = *x;
        if x == 0 {
            x = n;
            root = i;
        }
        dest[i] = chunk[x - 1];
    }
    root
}

pub fn burrows_wheeler_inv(last: &[u8], dest: &mut [u8], root: usize) {
    assert_eq!(last.len(), dest.len());
    let mut sums = [0usize; 256];
    for &b in last {
        sums[b as usize] += 1;
    }
    let mut pre = 0;
    for sums_i in sums.iter_mut() {
        let add = *sums_i;
        *sums_i = pre;
        pre += add;
    }
    let n = last.len();
    let mut next = vec![0usize; n];
    for (after, &b) in last.iter().enumerate() {
        let before = sums[b as usize];
        sums[b as usize] = before + 1;
        next[before] = after;
    }
    let mut at = next[root];
    for i in 0..n {
        dest[i] = last[at];
        at = next[at];
    }
}

pub fn move_to_front_transform(chunk: &[u8], dest: &mut [u8], alphabet: &mut [u8; 256]) {
    for (&src, dst) in chunk.iter().zip(dest.iter_mut()) {
        let idx = alphabet.iter().position(|&x| x == src).unwrap();
        if idx > 0 {
            alphabet[..=idx].rotate_right(1);
        }
        *dst = idx as u8;
    }
}

pub fn move_to_front_transform_inv(chunk: &[u8], dest: &mut [u8], alphabet: &mut [u8; 256]) {
    for (&src, dst) in chunk.iter().zip(dest.iter_mut()) {
        let rank = src as usize;
        *dst = alphabet[rank];
        if rank > 0 {
            alphabet[..=rank].rotate_right(1);
        }
    }
}

pub static MTF_ALPHABET: [u8; 256] = *b" abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~\x00\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f\x10\x11\x12\x13\x14\x15\x16\x17\x18\x19\x1a\x1b\x1c\x1d\x1e\x1f\x7f\x80\x81\x82\x83\x84\x85\x86\x87\x88\x89\x8a\x8b\x8c\x8d\x8e\x8f\x90\x91\x92\x93\x94\x95\x96\x97\x98\x99\x9a\x9b\x9c\x9d\x9e\x9f\xa0\xa1\xa2\xa3\xa4\xa5\xa6\xa7\xa8\xa9\xaa\xab\xac\xad\xae\xaf\xb0\xb1\xb2\xb3\xb4\xb5\xb6\xb7\xb8\xb9\xba\xbb\xbc\xbd\xbe\xbf\xc0\xc1\xc2\xc3\xc4\xc5\xc6\xc7\xc8\xc9\xca\xcb\xcc\xcd\xce\xcf\xd0\xd1\xd2\xd3\xd4\xd5\xd6\xd7\xd8\xd9\xda\xdb\xdc\xdd\xde\xdf\xe0\xe1\xe2\xe3\xe4\xe5\xe6\xe7\xe8\xe9\xea\xeb\xec\xed\xee\xef\xf0\xf1\xf2\xf3\xf4\xf5\xf6\xf7\xf8\xf9\xfa\xfb\xfc\xfd\xfe\xff";

pub fn parse_as_bwt_mtf<P: AsRef<Path>>(input_path: P) -> Vec<u32> {
    let use_chunks = false;

    let mut in_data = std::fs::read(&input_path).unwrap();
    let mut out_data = vec![0u8; in_data.len()];
    let mut alphabet = MTF_ALPHABET;

    if use_chunks {
        const CHUNK_SIZE: usize = 8192;
        let mut temp = [0u8; CHUNK_SIZE];
        for (src, dst) in in_data
            .chunks(CHUNK_SIZE)
            .zip(out_data.chunks_mut(CHUNK_SIZE))
        {
            burrows_wheeler(src, &mut temp[..src.len()]);
            move_to_front_transform(&temp, dst, &mut alphabet);
        }
    } else {
        burrows_wheeler(&in_data, &mut out_data);
        std::mem::swap(&mut in_data, &mut out_data);
        move_to_front_transform(&in_data, &mut out_data, &mut alphabet);
    }

    let mut int_sequence = Vec::with_capacity(in_data.len());
    let mut prev = 1u32;
    for &symbol in &out_data {
        int_sequence.push(symbol as u32 + prev);
        prev += symbol as u32 + 1;
    }
    int_sequence
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_burrows_wheeler_basic() {
        // Test with a simple string "banana"
        let input = b"banana";
        let mut output = vec![0u8; input.len()];

        let root = burrows_wheeler(input, &mut output);
        assert_eq!(root, 3);
        assert_eq!(&output, b"nnbaaa");
    }

    #[test]
    fn test_burrows_wheeler_longer() {
        let input = b"six mixed pixies sift sixty pixie dust boxes";
        let mut output = vec![0u8; input.len()];

        let root = burrows_wheeler(input, &mut output);
        assert_eq!(root, 29);
        assert_eq!(output, b"texydst e ixixixxssmpps b  e s eusfxdiioiiit");
    }

    #[test]
    fn test_burrows_wheeler_inv() {
        let inputs: [&[u8]; _] = [b"banana", b"six mixed pixies sift sixty pixie dust boxes"];

        for input in inputs {
            let mut output = vec![0u8; input.len()];

            let root = burrows_wheeler(input, &mut output);

            let mut decoded = vec![0u8; input.len()];
            burrows_wheeler_inv(&output, &mut decoded, root);
            assert_eq!(&decoded, &input);
        }
    }

    #[test]
    fn test_move_to_front_basic() {
        let input = b"banana";
        let mut output = vec![0u8; input.len()];

        let mut alphabet = MTF_ALPHABET;
        move_to_front_transform(input, &mut output, &mut alphabet);

        assert_eq!(&output, &[2, 2, 14, 1, 1, 1]);
    }

    #[test]
    fn test_move_to_front_repeated() {
        // Repeated characters should all output 0 except the first
        let input = b"aaaa";
        let mut output = vec![0u8; input.len()];

        let mut alphabet = MTF_ALPHABET;
        move_to_front_transform(input, &mut output, &mut alphabet);

        assert_eq!(&output, &[1, 0, 0, 0]);
    }

    #[test]
    fn test_move_to_front_empty() {
        let input = b"";
        let mut output = vec![];

        let mut alphabet = MTF_ALPHABET;
        move_to_front_transform(input, &mut output, &mut alphabet);

        assert_eq!(output.len(), 0);
    }

    #[test]
    fn test_move_to_front_roundtrip() {
        let inputs: [&[u8]; _] = [
            b"banana",
            b"hello world",
            b"aaaa",
            b"abcdefghijklmnopqrstuvwxyz",
            b"six mixed pixies sift sixty pixie dust boxes",
        ];

        for input in inputs {
            let mut encoded = vec![0u8; input.len()];
            let mut alphabet = MTF_ALPHABET;
            move_to_front_transform(input, &mut encoded, &mut alphabet);

            let mut alphabet = MTF_ALPHABET;
            let mut decoded = vec![0u8; input.len()];
            move_to_front_transform_inv(&encoded, &mut decoded, &mut alphabet);

            assert_eq!(
                &decoded,
                &input,
                "Failed roundtrip for: {:?}",
                std::str::from_utf8(input)
            );
        }
    }

    #[test]
    fn test_move_to_front_bwt_combined() {
        // Test the typical use case: BWT followed by MTF
        let input = b"banana";

        // Apply BWT
        let mut bwt_output = vec![0u8; input.len()];
        let root = burrows_wheeler(input, &mut bwt_output);

        // Apply MTF on BWT output
        let mut mtf_output = vec![0u8; input.len()];
        let mut alphabet = MTF_ALPHABET;
        move_to_front_transform(&bwt_output, &mut mtf_output, &mut alphabet);

        // Reverse MTF
        let mut mtf_decoded = vec![0u8; input.len()];
        let mut alphabet = MTF_ALPHABET;
        move_to_front_transform_inv(&mtf_output, &mut mtf_decoded, &mut alphabet);

        // Reverse BWT
        let mut final_decoded = vec![0u8; input.len()];
        burrows_wheeler_inv(&mtf_decoded, &mut final_decoded, root);

        assert_eq!(&final_decoded, &input);
    }
}
