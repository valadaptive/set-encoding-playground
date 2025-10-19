use std::{collections::BTreeSet, io::Write, sync::LazyLock};

use bitvec::{
    order::{Lsb0, Msb0},
    slice::BitSlice,
    vec::BitVec,
};

use crate::{
    Ranges,
    elias_coding::{delta_decode, delta_encode, gamma_decode, gamma_encode},
    elias_fano::EliasFano,
    read_varint, write_varint,
};

pub trait Strategy {
    fn name(&self) -> &'static str;
    fn encode(&self, items: &[u32]) -> Vec<u8>;
    fn decode(&self, input: &[u8]) -> Vec<u32>;
}

pub struct ArrayOfIntegersStrategy;
impl Strategy for ArrayOfIntegersStrategy {
    fn name(&self) -> &'static str {
        "plain array of integers"
    }

    fn encode(&self, items: &[u32]) -> Vec<u8> {
        let mut dest = vec![0u8; items.len() * 4];
        for (chunk, item) in dest.chunks_exact_mut(4).zip(items.iter()) {
            chunk.copy_from_slice(&item.to_le_bytes());
        }
        dest
    }

    fn decode(&self, input: &[u8]) -> Vec<u32> {
        input
            .chunks_exact(4)
            .map(|chunk| u32::from_le_bytes(chunk.try_into().unwrap()))
            .collect()
    }
}

pub struct ArrayOfVarIntsStrategy;
impl Strategy for ArrayOfVarIntsStrategy {
    fn name(&self) -> &'static str {
        "array of LEB128 integers"
    }

    fn encode(&self, items: &[u32]) -> Vec<u8> {
        let mut dest = Vec::new();
        for item in items {
            write_varint(*item, &mut dest).unwrap();
        }
        dest
    }

    fn decode(&self, mut input: &[u8]) -> Vec<u32> {
        let mut dest = Vec::new();
        let input = &mut input;
        while !input.is_empty() {
            dest.push(read_varint(input).unwrap());
        }
        dest
    }
}

pub struct ArrayOfDeltaVarIntsStrategy;
impl Strategy for ArrayOfDeltaVarIntsStrategy {
    fn name(&self) -> &'static str {
        "delta-coded LEB128 ints"
    }

    fn encode(&self, items: &[u32]) -> Vec<u8> {
        let mut dest = Vec::new();
        let mut prev = 0;
        for item in items {
            write_varint(*item - prev, &mut dest).unwrap();
            prev = *item;
        }
        dest
    }

    fn decode(&self, mut input: &[u8]) -> Vec<u32> {
        let mut dest = Vec::new();
        let input = &mut input;
        let mut prev = 0;
        while !input.is_empty() {
            let value = read_varint(input).unwrap() + prev;
            dest.push(value);
            prev = value;
        }
        dest
    }
}

pub struct ArrayOfGammaCodedIntsStrategy;
impl Strategy for ArrayOfGammaCodedIntsStrategy {
    fn name(&self) -> &'static str {
        "gamma-coded deltas"
    }

    fn encode(&self, items: &[u32]) -> Vec<u8> {
        let mut dest = Vec::new();
        let [first, rest @ ..] = items else {
            return dest;
        };
        write_varint(*first, &mut dest).unwrap();
        write_varint(items.len() as u32, &mut dest).unwrap();
        let mut prev = *first;

        let mut bits = BitVec::<u8, Msb0>::from_vec(dest);
        for item in rest {
            gamma_encode(item - prev, &mut bits);
            prev = *item;
        }
        bits.into_vec()
    }

    fn decode(&self, mut input: &[u8]) -> Vec<u32> {
        if input.is_empty() {
            return Vec::new();
        }
        let input = &mut input;
        let mut prev = read_varint(input).unwrap();
        let len = read_varint(input).unwrap();
        let mut dest = vec![prev];
        let mut input = BitSlice::from_slice(input);
        for _ in 0..len - 1 {
            let value = gamma_decode(&mut input) + prev;
            dest.push(value);
            prev = value;
        }
        dest
    }
}

pub struct ArrayOfDeltaCodedIntsStrategy;
impl Strategy for ArrayOfDeltaCodedIntsStrategy {
    fn name(&self) -> &'static str {
        "delta-coded deltas"
    }

    fn encode(&self, items: &[u32]) -> Vec<u8> {
        let mut dest = Vec::new();
        let [first, rest @ ..] = items else {
            return dest;
        };
        write_varint(*first, &mut dest).unwrap();
        write_varint(items.len() as u32, &mut dest).unwrap();
        let mut prev = *first;

        let mut bits = BitVec::<u8, Msb0>::from_vec(dest);
        for item in rest {
            delta_encode(item - prev, &mut bits);
            prev = *item;
        }
        bits.into_vec()
    }

    fn decode(&self, mut input: &[u8]) -> Vec<u32> {
        if input.is_empty() {
            return Vec::new();
        }
        let input = &mut input;
        let mut prev = read_varint(input).unwrap();
        let len = read_varint(input).unwrap();
        let mut dest = vec![prev];
        let mut input = BitSlice::from_slice(input);
        for _ in 0..len - 1 {
            let value = delta_decode(&mut input) + prev;
            dest.push(value);
            prev = value;
        }
        dest
    }
}

pub struct VarIntRangeStrategy;
impl Strategy for VarIntRangeStrategy {
    fn name(&self) -> &'static str {
        "LEB128 + ranges"
    }

    fn encode(&self, items: &[u32]) -> Vec<u8> {
        let mut dest = Vec::new();
        let mut prev = 0;
        for range in Ranges::new(items.iter().copied()) {
            if range.start() == range.end() {
                let n = (range.start() - prev) << 1;
                write_varint(n, &mut dest).unwrap();
            } else {
                let start = range.start() - prev;
                let len = range.end() - range.start();
                write_varint((start << 1) | 1, &mut dest).unwrap();
                write_varint(len, &mut dest).unwrap();
            }
            prev = *range.end();
        }

        dest
    }

    fn decode(&self, mut input: &[u8]) -> Vec<u32> {
        let mut dest = Vec::new();
        let mut prev = 0;
        let input = &mut input;
        while !input.is_empty() {
            let first_enc = read_varint(input).unwrap();
            let is_range = (first_enc & 1) != 0;
            let first = (first_enc >> 1) + prev;
            if is_range {
                let second = read_varint(input).unwrap() + first;
                for i in first..=second {
                    dest.push(i);
                }
                prev = second;
            } else {
                dest.push(first);
                prev = first;
            };
        }
        dest
    }
}

struct BitSetStrategy;
impl Strategy for BitSetStrategy {
    fn name(&self) -> &'static str {
        "plain bitset"
    }

    fn encode(&self, items: &[u32]) -> Vec<u8> {
        let Some(last) = items.last().copied() else {
            return Vec::new();
        };
        let mut dest = BitVec::<u8, Lsb0>::repeat(false, last as usize + 1);
        for item in items {
            dest.set(*item as usize, true);
        }
        dest.into_vec()
    }

    fn decode(&self, input: &[u8]) -> Vec<u32> {
        let bits = BitSlice::<u8, Lsb0>::from_slice(input);
        bits.iter_ones().map(|idx| idx as u32).collect()
    }
}

struct CompressedBitSetStrategy;
impl Strategy for CompressedBitSetStrategy {
    fn name(&self) -> &'static str {
        "zlib'd bitset"
    }

    fn encode(&self, items: &[u32]) -> Vec<u8> {
        miniz_oxide::deflate::compress_to_vec(&BitSetStrategy.encode(items), 9)
    }

    fn decode(&self, input: &[u8]) -> Vec<u32> {
        BitSetStrategy.decode(&miniz_oxide::inflate::decompress_to_vec(input).unwrap())
    }
}

struct TripleDensityStrategy {
    elias_fano: bool,
}
impl Strategy for TripleDensityStrategy {
    fn name(&self) -> &'static str {
        if self.elias_fano {
            "triple density + E-F"
        } else {
            "triple density"
        }
    }

    fn encode(&self, items: &[u32]) -> Vec<u8> {
        let ranges = Ranges::new(items.iter().copied()).collect::<Vec<_>>();
        let threshold = if self.elias_fano { 64 } else { 16 };
        let groups = ranges
            .chunk_by(|a, b| {
                if b.start() - a.end() > threshold {
                    return false;
                }
                if b.end() - b.start() > threshold || a.end() - a.start() > threshold {
                    return false;
                }
                true
            })
            .collect::<Vec<_>>();

        let mut single_values = Vec::new();
        let mut range_values = Vec::new();
        let mut bitsets = Vec::new();
        let mut ef_bitsets = Vec::new();
        for group in groups {
            assert!(!group.is_empty());

            // The group is sparse enough that it makes more sense to just encode the individual values
            if group.len() <= 3 {
                for item in group {
                    if item.end() == item.start() {
                        single_values.push(*item.start());
                    } else {
                        range_values.push(item.clone());
                    }
                }
                continue;
            }

            if self.elias_fano {
                let mut items = Vec::new();
                for range in group {
                    for i in range.clone() {
                        items.push(i);
                    }
                }
                let ef = EliasFano::build(&items, true);
                ef_bitsets.push(ef);
            } else {
                let group_start = *group[0].start();
                let group_end = *group.last().unwrap().end();
                //group_start = (group_start >> 3) << 3; // Align to byte values for better compression?
                let group_len = group_end - group_start + 1;
                let mut bitset = BitVec::<u8, Lsb0>::repeat(false, group_len as usize);
                for range in group {
                    for item in range.clone() {
                        bitset.set((item - group_start) as usize, true);
                    }
                }
                let bitset = bitset.into_vec();
                bitsets.push((group_start, bitset));
            }
        }

        let mut dest = Vec::new();
        write_varint(single_values.len() as u32, &mut dest).unwrap();
        write_varint(range_values.len() as u32, &mut dest).unwrap();
        if self.elias_fano {
            write_varint(ef_bitsets.len() as u32, &mut dest).unwrap();
        } else {
            write_varint(bitsets.len() as u32, &mut dest).unwrap();
        }

        let mut prev = 0;
        for value in single_values {
            write_varint(value - prev, &mut dest).unwrap();
            prev = value;
        }

        let mut prev = 0;
        for value in range_values {
            write_varint(value.start() - prev, &mut dest).unwrap();
            write_varint(value.end() - value.start(), &mut dest).unwrap();
            prev = *value.end();
        }

        if self.elias_fano {
            for bitset in ef_bitsets {
                bitset.write(&mut dest).unwrap();
            }
        } else {
            let mut prev = 0;
            for (group_start, bitset) in bitsets {
                write_varint(group_start - prev, &mut dest).unwrap();
                write_varint(bitset.len() as u32, &mut dest).unwrap();
                dest.write_all(&bitset).unwrap();
                prev = group_start;
            }
        }

        dest
    }

    fn decode(&self, mut input: &[u8]) -> Vec<u32> {
        let mut dest = BTreeSet::new();
        let input = &mut input;
        let num_single_values = read_varint(input).unwrap();
        let num_range_values = read_varint(input).unwrap();
        let num_bitsets = read_varint(input).unwrap();

        let mut prev = 0;
        for _ in 0..num_single_values {
            let value = read_varint(input).unwrap() + prev;
            dest.insert(value);
            prev = value;
        }

        let mut prev = 0;
        for _ in 0..num_range_values {
            let start = read_varint(input).unwrap() + prev;
            let end = read_varint(input).unwrap() + start;
            for i in start..=end {
                dest.insert(i);
            }
            prev = end;
        }

        if self.elias_fano {
            for _ in 0..num_bitsets {
                let ef = EliasFano::read(input, true).unwrap();
                for value in ef.values() {
                    dest.insert(value);
                }
            }
        } else {
            let mut prev = 0;
            for _ in 0..num_bitsets {
                let group_start = read_varint(input).unwrap() + prev;
                let bitset_len = read_varint(input).unwrap() as usize;
                let (bitset, next) = input.split_at(bitset_len);
                *input = next;
                let bitset = BitSlice::<u8, Lsb0>::from_slice(bitset);
                for one_idx in bitset.iter_ones() {
                    dest.insert(one_idx as u32 + group_start);
                }
                prev = group_start;
            }
        }

        dest.into_iter().collect()
    }
}

pub struct EliasFanoStrategy;
impl Strategy for EliasFanoStrategy {
    fn name(&self) -> &'static str {
        "Elias-Fano"
    }

    fn encode(&self, items: &[u32]) -> Vec<u8> {
        let mut dest = Vec::new();
        if items.is_empty() {
            return dest;
        }
        let ef = EliasFano::build(items, false);
        ef.write(&mut dest).unwrap();
        dest
    }

    fn decode(&self, mut input: &[u8]) -> Vec<u32> {
        if input.is_empty() {
            return Vec::new();
        }
        let input = &mut input;
        let ef = EliasFano::read(input, false).unwrap();
        ef.to_values()
    }
}

pub static STRATEGIES: LazyLock<Vec<Box<dyn Strategy + Send + Sync>>> = LazyLock::new(|| {
    vec![
        //Box::new(ArrayOfIntegersStrategy),
        //Box::new(ArrayOfVarIntsStrategy),
        //Box::new(ArrayOfDeltaVarIntsStrategy),
        Box::new(ArrayOfGammaCodedIntsStrategy),
        Box::new(ArrayOfDeltaCodedIntsStrategy),
        Box::new(VarIntRangeStrategy),
        Box::new(BitSetStrategy),
        Box::new(CompressedBitSetStrategy),
        Box::new(TripleDensityStrategy { elias_fano: false }),
        //Box::new(TripleDensityStrategy {elias_fano: true}),
        Box::new(EliasFanoStrategy),
    ]
});
