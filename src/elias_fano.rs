use std::io;

use bitvec::{field::BitField, order::Lsb0, vec::BitVec};

use crate::{read_varint, write_varint};

pub struct EliasFano {
    pub element_count: usize,
    pub upper_bits: BitVec<u8, Lsb0>,
    pub lower_bits: BitVec<u8, Lsb0>,
    pub num_lower_bits: usize,
    start_offset: Option<u32>,
}

impl EliasFano {
    pub fn build(items: &[u32], with_start_offset: bool) -> Self {
        assert!(items.is_sorted());
        let start_offset = if with_start_offset {
            *items.first().expect("Cannot provide an empty list")
        } else {
            0
        };
        let universe = *items.last().expect("Cannot provide an empty list") - start_offset;
        let num_lower_bits = ((universe as f64) / (items.len() as f64))
            .log2()
            .floor()
            .max(0.0) as usize;

        let mut upper_bits = BitVec::<u8, Lsb0>::new();
        let mut lower_bits = BitVec::<u8, Lsb0>::new();
        lower_bits.resize(num_lower_bits * items.len(), false);
        let mask = (1 << num_lower_bits) - 1;

        for (index, mut item) in items.iter().copied().enumerate() {
            item -= start_offset;
            let item_lower = item & mask;
            let item_upper = item >> num_lower_bits;

            if num_lower_bits > 0 {
                let start = index * num_lower_bits;
                lower_bits[start..start + num_lower_bits].store_le(item_lower);
            }

            let bit_idx = item_upper as usize + index;
            upper_bits.resize(bit_idx + 1, false);
            upper_bits.set(bit_idx, true);
        }

        Self {
            element_count: items.len(),
            upper_bits,
            lower_bits,
            num_lower_bits,
            start_offset: Some(start_offset).filter(|_| with_start_offset),
        }
    }

    pub fn to_values(&self) -> Vec<u32> {
        self.values().collect()
    }

    pub fn values(&self) -> impl ExactSizeIterator<Item = u32> {
        let mut upper_slice = self.upper_bits.as_bitslice();
        let mut cumulative_upper = 0u32;
        let start_offset = self.start_offset.unwrap_or_default();

        (0..self.element_count).map(move |i| {
            // Count leading zeros (number of 0s before the next 1)
            let num_zeros = upper_slice.leading_zeros();
            // Skip past the zeros and the 1 bit
            upper_slice = &upper_slice[(num_zeros + 1)..];

            // Read lower bits if num_lower_bits > 0
            let lower_bits = if self.num_lower_bits > 0 {
                let lower_slice =
                    &self.lower_bits[i * self.num_lower_bits..(i + 1) * self.num_lower_bits];
                lower_slice.load_le::<u32>()
            } else {
                0
            };

            // Accumulate the gaps to get the upper value
            cumulative_upper += num_zeros as u32;
            ((cumulative_upper << self.num_lower_bits) | lower_bits) + start_offset
        })
    }

    pub fn write<T: io::Write>(&self, dest: &mut T) -> io::Result<()> {
        write_varint(self.element_count as u32, dest)?;
        let raw_upper = self.upper_bits.as_raw_slice();
        let raw_lower = self.lower_bits.as_raw_slice();
        write_varint(raw_upper.len() as u32, dest)?;
        write_varint(raw_lower.len() as u32, dest)?;
        write_varint(self.num_lower_bits as u32, dest)?;
        if let Some(start_offset) = self.start_offset {
            write_varint(start_offset, dest)?;
        }
        dest.write_all(raw_upper)?;
        dest.write_all(raw_lower)?;
        Ok(())
    }

    pub fn read<T: io::Read>(src: &mut T, with_start_offset: bool) -> io::Result<Self> {
        let element_count = read_varint(src)? as usize;
        let raw_upper_len = read_varint(src)? as usize;
        let raw_lower_len = read_varint(src)? as usize;
        let num_lower_bits = read_varint(src)? as usize;
        let start_offset = if with_start_offset {
            Some(read_varint(src)?)
        } else {
            None
        };
        let mut upper = vec![0u8; raw_upper_len];
        src.read_exact(&mut upper)?;
        let mut lower = vec![0u8; raw_lower_len];
        src.read_exact(&mut lower)?;
        let upper_bits = BitVec::<u8, Lsb0>::from_vec(upper);
        let lower_bits = BitVec::<u8, Lsb0>::from_vec(lower);
        Ok(Self {
            element_count,
            upper_bits,
            lower_bits,
            num_lower_bits,
            start_offset,
        })
    }
}
