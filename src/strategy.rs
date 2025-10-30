use std::{borrow::Cow, collections::BTreeSet, io::Write, ops::RangeInclusive, sync::LazyLock};

use bitvec::{
    order::{Lsb0, Msb0},
    slice::BitSlice,
    vec::BitVec,
};

use crate::{
    Ranges, binary_interp_sequential,
    binary_interpolative::{
        self, BitEncodingStrategy, CenteredMinimalEncoding, LeftmostMinimalEncoding,
        StandardEncoding,
    },
    elias_fano::EliasFano,
    prefix_code::{
        DeltaCode, ExpGolombCode, GammaCode, GolombRiceCode, LevenshteinCode, PrefixCode,
    },
    read_varint, write_varint,
};

pub trait Strategy {
    fn encode(&self, items: &[u32]) -> Vec<u8>;
    fn decode(&self, input: &[u8]) -> Vec<u32>;
}

pub trait NamedStrategy: Strategy {
    fn name(&self) -> Cow<'static, str>;
    fn id(&self) -> Cow<'static, str>;
}

pub struct ArrayOfIntegersStrategy;
impl Strategy for ArrayOfIntegersStrategy {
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
impl NamedStrategy for ArrayOfIntegersStrategy {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("plain array of integers")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("plain-array")
    }
}

pub struct ArrayOfVarIntsStrategy;
impl Strategy for ArrayOfVarIntsStrategy {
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
impl NamedStrategy for ArrayOfVarIntsStrategy {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("array of LEB128 integers")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("varint-array")
    }
}

pub struct ArrayOfDeltaVarIntsStrategy;
impl Strategy for ArrayOfDeltaVarIntsStrategy {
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
impl NamedStrategy for ArrayOfDeltaVarIntsStrategy {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("gap-coded LEB128 ints")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("gap-varint")
    }
}

pub struct ArrayOfPrefixCodedIntsStrategy<T: PrefixCode>(T);
impl<T: PrefixCode> Strategy for ArrayOfPrefixCodedIntsStrategy<T> {
    fn encode(&self, items: &[u32]) -> Vec<u8> {
        let mut bits = BitVec::<u8, Msb0>::new();
        let mut prev = u32::MAX;
        for item in items {
            self.0.encode(item.wrapping_sub(prev), &mut bits);
            prev = *item;
        }
        bits.into_vec()
    }
    fn decode(&self, mut input: &[u8]) -> Vec<u32> {
        if input.is_empty() {
            return Vec::new();
        }
        let input = &mut input;
        let mut prev = u32::MAX;
        let mut dest = Vec::new();
        let mut input = BitSlice::from_slice(input);
        while let Some(decoded_value) = self.0.decode(&mut input) {
            let value = decoded_value.wrapping_add(prev);
            dest.push(value);
            prev = value;
        }
        dest
    }
}

impl NamedStrategy for ArrayOfPrefixCodedIntsStrategy<GammaCode> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("gamma-coded gaps")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("gamma-gaps")
    }
}

impl NamedStrategy for ArrayOfPrefixCodedIntsStrategy<DeltaCode> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("delta-coded gaps")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("delta-gaps")
    }
}

impl NamedStrategy for ArrayOfPrefixCodedIntsStrategy<GolombRiceCode> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("Golomb-Rice-coded gaps")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("golomb-gaps")
    }
}

impl NamedStrategy for ArrayOfPrefixCodedIntsStrategy<LevenshteinCode> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("levenshtein-coded gaps")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("levenshtein-gaps")
    }
}

pub struct ArrayOfPrefixCodedRunsStrategy<T: PrefixCode>(T);
impl<T: PrefixCode> Strategy for ArrayOfPrefixCodedRunsStrategy<T> {
    fn encode(&self, items: &[u32]) -> Vec<u8> {
        let ranges = Ranges::new(items.iter().copied());

        let mut bits = BitVec::<u8, Msb0>::new();
        // this will count as -1
        let mut prev = u32::MAX - 1;
        for range in ranges {
            self.0
                .encode(range.start().wrapping_sub(prev) - 1, &mut bits); // the run of zeroes
            self.0.encode(range.end() - range.start() + 1, &mut bits); // the run of ones
            prev = *range.end();
        }
        bits.into_vec()
    }
    fn decode(&self, input: &[u8]) -> Vec<u32> {
        let mut dest = Vec::new();
        let mut input = BitSlice::<u8, Msb0>::from_slice(input);
        let mut prev = u32::MAX - 1;
        loop {
            let Some(run_of_zeroes) = self.0.decode(&mut input) else {
                break;
            };
            let run_of_ones = self
                .0
                .decode(&mut input)
                .expect("a run of ones must follow a run of zeroes");
            let start = run_of_zeroes.wrapping_add(prev).wrapping_add(1);
            let end = start + run_of_ones - 1;
            dest.extend(start..=end);
            prev = end;
        }
        dest
    }
}

impl NamedStrategy for ArrayOfPrefixCodedRunsStrategy<GammaCode> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("gamma-coded run lengths")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("gamma-runs")
    }
}

impl NamedStrategy for ArrayOfPrefixCodedRunsStrategy<DeltaCode> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("delta-coded run lengths")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("delta-runs")
    }
}

impl NamedStrategy for ArrayOfPrefixCodedRunsStrategy<LevenshteinCode> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("levenshtein-coded run lengths")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("levenshtein-runs")
    }
}

pub struct VarIntRangeStrategy;
impl Strategy for VarIntRangeStrategy {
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
impl NamedStrategy for VarIntRangeStrategy {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("LEB128 + ranges")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("varint-ranges")
    }
}

pub struct BitSetStrategy;
impl Strategy for BitSetStrategy {
    fn encode(&self, items: &[u32]) -> Vec<u8> {
        let Some(last) = items.last().copied() else {
            return Vec::new();
        };
        let first = *items.first().unwrap();
        let mut dest = Vec::<u8>::new();
        write_varint(first, &mut dest).unwrap();
        let size = last as usize + 1 - first as usize;
        let start = dest.len();
        dest.resize(dest.len() + ((size + 7) >> 3), 0);
        //let mut dest = BitVec::<u8, Lsb0>::repeat(false, last as usize + 1 - first as usize);
        let bits = BitSlice::<u8, Lsb0>::from_slice_mut(&mut dest[start..]);
        for item in items {
            bits.set(*item as usize - first as usize, true);
        }
        dest
    }

    fn decode(&self, mut input: &[u8]) -> Vec<u32> {
        if input.len() == 0 {
            return Vec::new();
        }
        let start = read_varint(&mut input).unwrap();
        let bits = BitSlice::<u8, Lsb0>::from_slice(input);
        bits.iter_ones().map(|idx| idx as u32 + start).collect()
    }
}
impl NamedStrategy for BitSetStrategy {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("plain bitset")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("bitset")
    }
}

pub struct CompressedBitSetStrategy;
impl Strategy for CompressedBitSetStrategy {
    fn encode(&self, items: &[u32]) -> Vec<u8> {
        miniz_oxide::deflate::compress_to_vec(&BitSetStrategy.encode(items), 9)
    }

    fn decode(&self, input: &[u8]) -> Vec<u32> {
        BitSetStrategy.decode(&miniz_oxide::inflate::decompress_to_vec(input).unwrap())
    }
}
impl NamedStrategy for CompressedBitSetStrategy {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("zlib'd bitset")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("zlib-bitset")
    }
}

pub struct TriplePartitionedStrategy {
    elias_fano: bool,
}
impl Strategy for TriplePartitionedStrategy {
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
                prev = group_start + bitset.len() as u32;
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
                prev = group_start + bitset_len as u32;
            }
        }

        dest.into_iter().collect()
    }
}
impl NamedStrategy for TriplePartitionedStrategy {
    fn name(&self) -> Cow<'static, str> {
        if self.elias_fano {
            Cow::Borrowed("triple partitioned + E-F")
        } else {
            Cow::Borrowed("triple partitioned")
        }
    }
    fn id(&self) -> Cow<'static, str> {
        if self.elias_fano {
            Cow::Borrowed("triple-ef")
        } else {
            Cow::Borrowed("triple")
        }
    }
}

pub struct FlipCodingStrategy<T: PrefixCode>(pub T);
impl<T: PrefixCode> Strategy for FlipCodingStrategy<T> {
    fn encode(&self, items: &[u32]) -> Vec<u8> {
        let mut prev = u32::MAX;
        let mut run_iter = Ranges::new(items.iter().copied()).flat_map(|range| {
            let zeroes = range.start().wrapping_sub(prev) - 1;
            let ones = range.end() - range.start() + 1;
            prev = *range.end();
            [zeroes, ones]
        });

        // Initialize from first run
        let Some(mut remaining) = run_iter.next() else {
            return Vec::new();
        };
        let mut in_sync = true;

        // Handle potential zero-length first run (only possible at start)
        if remaining == 0 {
            in_sync = false;
            let next_rem = run_iter
                .next()
                .expect("There should be an even number of run lengths");
            remaining = next_rem;
        }

        let mut bits = BitVec::<u8, Msb0>::new();
        loop {
            if in_sync {
                self.0.encode(remaining + 1, &mut bits);

                let Some(next_rem) = run_iter.next() else {
                    break;
                };
                remaining = next_rem - 1;
            } else {
                self.0.encode(1, &mut bits);
                remaining -= 1;
            }

            if remaining == 0 {
                let Some(next_rem) = run_iter.next() else {
                    break;
                };
                remaining = next_rem;
            } else {
                in_sync = !in_sync;
            }
        }

        bits.into_vec()
    }

    fn decode(&self, input: &[u8]) -> Vec<u32> {
        if input.is_empty() {
            return Vec::new();
        }

        let mut input_bits = BitSlice::<u8, Msb0>::from_slice(input);
        let mut cur_symbol = CurSymbol::Zero;
        let mut pos = 0u32;
        let mut result = Vec::new();

        while let Some(dist) = self.0.decode(&mut input_bits) {
            // Process dist bits of current symbol, then flip one bit
            if cur_symbol == CurSymbol::Zero {
                // Skip dist zeros, then we have 1 one at position pos+dist
                result.push(pos + dist - 1);
                pos += dist;
            } else {
                // We have dist ones starting at pos, then 1 zero
                for i in 0..dist - 1 {
                    result.push(pos + i);
                }
                pos += dist;
            }

            if dist == 1 {
                cur_symbol = cur_symbol.flip();
            }
        }

        result
    }
}

impl<T: PrefixCode> FlipCodingStrategy<T> {
    pub fn decode_ranges(&self, input: &[u8]) -> Vec<RangeInclusive<u32>> {
        if input.is_empty() {
            return Vec::new();
        }

        let mut input_bits = BitSlice::<u8, Msb0>::from_slice(input);
        let mut cur_symbol = CurSymbol::Zero;
        let mut pos = 0u32;
        let mut result: Vec<RangeInclusive<u32>> = Vec::new();
        let mut current_run_start: Option<u32> = None;

        while let Some(dist) = self.0.decode(&mut input_bits) {
            // dist represents: dist-1 bits of cur_symbol, then 1 flipped bit

            // Process run of current symbol
            if dist > 1 {
                if cur_symbol == CurSymbol::One {
                    // We have a run of ones - track or extend it
                    if current_run_start.is_none() {
                        current_run_start = Some(pos);
                    }
                } else if let Some(start) = current_run_start {
                    // We have zeros but there was a pending run of ones - emit it
                    result.push(start..=pos - 1);
                    current_run_start = None;
                }
                pos += dist - 1;
            }

            // Process the flipped bit
            if cur_symbol == CurSymbol::Zero {
                // Flipping to One - start or continue tracking
                if current_run_start.is_none() {
                    current_run_start = Some(pos);
                }
            } else if let Some(start) = current_run_start {
                // Flipping to Zero - emit the pending run (ends before this zero)
                result.push(start..=pos - 1);
                current_run_start = None;
            }
            pos += 1;

            if dist == 1 {
                cur_symbol = cur_symbol.flip();
            }
        }

        // Emit any pending run
        if let Some(start) = current_run_start {
            result.push(start..=pos - 1);
        }

        result
    }

    pub fn decode_run_lengths(&self, input: &[u8]) -> Vec<u32> {
        if input.is_empty() {
            return Vec::new();
        }

        let mut input_bits = BitSlice::<u8, Msb0>::from_slice(input);
        let mut result: Vec<u32> = Vec::new();
        let mut accumulator = u32::MAX; // Will become 0 on first add
        let mut prev_flipped = true;

        loop {
            // Decode next distance
            let Some(dist) = self.0.decode(&mut input_bits) else {
                break;
            };
            let flipped = dist == 1;

            // Two non-flips in a row: gap case
            if !flipped && !prev_flipped {
                result.push(1);

                accumulator = dist - 1;
            } else {
                // Accumulate the current distance
                accumulator = accumulator.wrapping_add(dist);
            }

            // Emit if we just finished a run
            if prev_flipped || !flipped {
                result.push(accumulator);
                accumulator = 0;
            }

            prev_flipped = flipped;
        }

        // No more data - emit final accumulated run if we haven't just emitted
        if prev_flipped {
            result.push(accumulator.wrapping_add(1));
        }

        // Ensure even length
        if result.len() % 2 == 1 {
            result.push(1);
        }

        result
    }
}

impl NamedStrategy for FlipCodingStrategy<GammaCode> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("flip coding (gamma)")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("flip-gamma")
    }
}

impl NamedStrategy for FlipCodingStrategy<DeltaCode> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("flip coding (delta)")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("flip-delta")
    }
}

impl NamedStrategy for FlipCodingStrategy<LevenshteinCode> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("flip coding (levenshtein)")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("flip-levenshtein")
    }
}

impl NamedStrategy for FlipCodingStrategy<ExpGolombCode> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Owned(format!("flip coding (exp-golomb, k = {})", self.0.0))
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Owned(format!("flip-exp-golomb-{}", self.0.0))
    }
}

#[derive(PartialEq, Eq)]
enum CurSymbol {
    Zero,
    One,
}

impl CurSymbol {
    fn flip(self) -> Self {
        match self {
            Self::Zero => Self::One,
            Self::One => Self::Zero,
        }
    }
}

pub struct FlipCodingReferenceImpl<T: PrefixCode + Copy>(pub T);
impl<T: PrefixCode + Copy> Strategy for FlipCodingReferenceImpl<T> {
    fn encode(&self, items: &[u32]) -> Vec<u8> {
        if items.is_empty() {
            return Vec::new();
        }
        let mut bitset = BitVec::<u8, Lsb0>::repeat(false, *items.last().unwrap() as usize + 1);
        for item in items {
            bitset.set(*item as usize, true);
        }
        let mut bitset = bitset.as_bitslice();
        let mut out_bits = BitVec::<u8, Msb0>::new();
        let mut cur_symbol = CurSymbol::Zero;
        let mut first = false;
        while !bitset.is_empty() {
            let dist = if cur_symbol == CurSymbol::Zero {
                bitset.leading_zeros()
            } else {
                bitset.leading_ones()
            };
            if dist == 0 && !first {
                cur_symbol = cur_symbol.flip();
            }
            bitset = &bitset[(dist + 1).min(bitset.len())..];
            self.0.encode(dist as u32 + 1, &mut out_bits);
            first = false;
        }

        out_bits.into_vec()
    }

    fn decode(&self, input: &[u8]) -> Vec<u32> {
        if input.is_empty() {
            return Vec::new();
        }
        let mut bitset = BitVec::<u8, Lsb0>::new();
        let mut input = BitSlice::from_slice(input);
        let mut cur_symbol = CurSymbol::Zero;
        let mut first = false;
        loop {
            let Some(mut dist) = self.0.decode(&mut input) else {
                break;
            };
            dist = dist - 1;
            let start = bitset.len();
            if cur_symbol == CurSymbol::Zero {
                bitset.resize(start + dist as usize + 1, false);
                bitset.set(start + dist as usize, true);
            } else {
                bitset.resize(start + dist as usize + 1, true);
                bitset.set(start + dist as usize, false);
            }
            if dist == 0 && !first {
                cur_symbol = cur_symbol.flip();
            }
            first = false;
        }

        let mut dest = Vec::new();
        for item in bitset.iter_ones() {
            dest.push(item as u32);
        }

        dest
    }
}
impl NamedStrategy for FlipCodingReferenceImpl<GammaCode> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("flip coding (gamma)")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("flip-gamma-ref")
    }
}

pub struct EliasFanoStrategy;
impl Strategy for EliasFanoStrategy {
    fn encode(&self, items: &[u32]) -> Vec<u8> {
        let mut dest = Vec::new();
        if items.is_empty() {
            return dest;
        }
        let ef = EliasFano::build(items, true);
        ef.write(&mut dest).unwrap();
        dest
    }

    fn decode(&self, mut input: &[u8]) -> Vec<u32> {
        if input.is_empty() {
            return Vec::new();
        }
        let input = &mut input;
        let ef = EliasFano::read(input, true).unwrap();
        ef.to_values()
    }
}
impl NamedStrategy for EliasFanoStrategy {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("Elias-Fano")
    }
    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("elias-fano")
    }
}

pub struct InterpolativeCodingStrategy<T: BitEncodingStrategy>(T);
impl<T: BitEncodingStrategy> Strategy for InterpolativeCodingStrategy<T> {
    fn encode(&self, items: &[u32]) -> Vec<u8> {
        binary_interpolative::encode_sequence::<T, false>(&items)
    }

    fn decode(&self, input: &[u8]) -> Vec<u32> {
        binary_interpolative::decode_sequence::<T, false>(&input)
    }
}
impl NamedStrategy for InterpolativeCodingStrategy<StandardEncoding> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("binary interp. (standard)")
    }

    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("binary-interp-standard")
    }
}
impl NamedStrategy for InterpolativeCodingStrategy<LeftmostMinimalEncoding> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("binary interp. (leftmost)")
    }

    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("binary-interp-leftmost")
    }
}
impl NamedStrategy for InterpolativeCodingStrategy<CenteredMinimalEncoding> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("binary interp. (centered)")
    }

    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("binary-interp-centered")
    }
}

pub struct SeqInterpolativeCodingStrategy<T: BitEncodingStrategy>(T);
impl<T: BitEncodingStrategy> Strategy for SeqInterpolativeCodingStrategy<T> {
    fn encode(&self, items: &[u32]) -> Vec<u8> {
        binary_interp_sequential::sequential_encode::<T>(&items)
    }

    fn decode(&self, input: &[u8]) -> Vec<u32> {
        binary_interp_sequential::sequential_decode::<T>(&input)
    }
}
impl NamedStrategy for SeqInterpolativeCodingStrategy<StandardEncoding> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("seq. binary interp. (standard)")
    }

    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("seq-binary-interp-standard")
    }
}
impl NamedStrategy for SeqInterpolativeCodingStrategy<LeftmostMinimalEncoding> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("seq. binary interp. (leftmost)")
    }

    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("seq-binary-interp-leftmost")
    }
}
impl NamedStrategy for SeqInterpolativeCodingStrategy<CenteredMinimalEncoding> {
    fn name(&self) -> Cow<'static, str> {
        Cow::Borrowed("seq. binary interp. (centered)")
    }

    fn id(&self) -> Cow<'static, str> {
        Cow::Borrowed("seq-binary-interp-centered")
    }
}

pub static STRATEGIES: LazyLock<Vec<Box<dyn NamedStrategy + Send + Sync>>> = LazyLock::new(|| {
    vec![
        Box::new(ArrayOfIntegersStrategy),
        Box::new(ArrayOfVarIntsStrategy),
        Box::new(ArrayOfDeltaVarIntsStrategy),
        Box::new(ArrayOfPrefixCodedIntsStrategy(GammaCode)),
        Box::new(ArrayOfPrefixCodedIntsStrategy(DeltaCode)),
        Box::new(ArrayOfPrefixCodedIntsStrategy(LevenshteinCode)),
        Box::new(ArrayOfPrefixCodedRunsStrategy(GammaCode)),
        Box::new(ArrayOfPrefixCodedRunsStrategy(DeltaCode)),
        Box::new(ArrayOfPrefixCodedRunsStrategy(LevenshteinCode)),
        Box::new(FlipCodingStrategy(GammaCode)),
        //Box::new(FlipCodingReferenceImpl(GammaCode)),
        Box::new(FlipCodingStrategy(DeltaCode)),
        Box::new(FlipCodingStrategy(LevenshteinCode)),
        Box::new(FlipCodingStrategy(ExpGolombCode(1))),
        Box::new(FlipCodingStrategy(ExpGolombCode(2))),
        Box::new(FlipCodingStrategy(ExpGolombCode(3))),
        Box::new(VarIntRangeStrategy),
        Box::new(BitSetStrategy),
        Box::new(CompressedBitSetStrategy),
        Box::new(TriplePartitionedStrategy { elias_fano: false }),
        //Box::new(TriplePartitionedStrategy {elias_fano: true}),
        Box::new(EliasFanoStrategy),
        Box::new(InterpolativeCodingStrategy(StandardEncoding)),
        Box::new(InterpolativeCodingStrategy(LeftmostMinimalEncoding)),
        Box::new(InterpolativeCodingStrategy(CenteredMinimalEncoding)),
        Box::new(SeqInterpolativeCodingStrategy(StandardEncoding)),
        Box::new(SeqInterpolativeCodingStrategy(LeftmostMinimalEncoding)),
        Box::new(SeqInterpolativeCodingStrategy(CenteredMinimalEncoding)),
    ]
});

/// Default strategies to run when no --strategies flag is provided.
/// These are a curated subset focused on the most useful/representative algorithms.
pub static DEFAULT_STRATEGY_IDS: &[&str] = &[
    "gamma-gaps",
    "gamma-runs",
    "flip-gamma",
    "zlib-bitset",
    "triple",
    "seq-binary-interp-leftmost",
];
