use std::{io, iter::Peekable, ops::RangeInclusive};

pub mod binary_interp_sequential;
pub mod binary_interpolative;
pub mod corpus;
pub mod corpus_config;
pub mod elias_fano;
pub mod prefix_code;
pub mod strategy;

pub fn write_varint<T: std::io::Write>(mut n: u32, dest: &mut T) -> io::Result<()> {
    let mut buffer = [0u8; 5];
    let mut offset = 0;
    loop {
        if (n & !0x7F) == 0 {
            buffer[offset] = n as u8;
            offset += 1;
            break;
        } else {
            buffer[offset] = (n as u8 & 0x7F) | 0x80;
            offset += 1;
            n >>= 7;
        }
    }
    dest.write_all(&buffer[..offset])
}

pub fn read_varint<T: std::io::Read>(src: &mut T) -> io::Result<u32> {
    let mut result = 0;
    let mut shift = 0;
    let mut dest = [0u8];
    loop {
        src.read_exact(&mut dest)?;
        result |= ((dest[0] & 0x7f) as u32) << shift;
        shift += 7;
        if dest[0] & 0x80 == 0 {
            break;
        }
        if shift > 28 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Malformed LEB128",
            ));
        }
    }
    Ok(result)
}

/// Adapter over an iterator of ascending numbers, coalescing them into ranges (e.g. [1, 3, 4, 5, 7, 9, 10] becomes
/// [1..=1, 3..=5, 7..=9, 9..=10]).
pub struct Ranges<I: Iterator<Item = u32>> {
    iter: Peekable<I>,
}

impl<I: Iterator<Item = u32>> Ranges<I> {
    pub fn new(iter: impl IntoIterator<Item = u32, IntoIter = I>) -> Self {
        Self {
            iter: iter.into_iter().peekable(),
        }
    }
}

impl<I: Iterator<Item = u32>> Iterator for Ranges<I> {
    type Item = RangeInclusive<u32>;

    fn next(&mut self) -> Option<Self::Item> {
        let start = self.iter.next()?;
        let mut prev = start;
        loop {
            let Some(next) = self.iter.peek().copied() else {
                return Some(start..=prev);
            };
            assert!(
                next > prev,
                "Values should be strictly increasing, but {next} followed {prev}"
            );
            if next != prev + 1 {
                return Some(start..=prev);
            }
            prev = next;
            self.iter.next();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ranges_empty() {
        let ranges: Vec<_> = Ranges::new(vec![]).collect();
        assert_eq!(ranges, vec![]);
    }

    #[test]
    fn test_ranges_single_number() {
        let ranges: Vec<_> = Ranges::new(vec![5]).collect();
        assert_eq!(ranges, vec![5..=5]);
    }

    #[test]
    fn test_ranges_consecutive_numbers() {
        let ranges: Vec<_> = Ranges::new(vec![1, 2, 3, 4, 5]).collect();
        assert_eq!(ranges, vec![1..=5]);
    }

    #[test]
    fn test_ranges_all_separate() {
        let ranges: Vec<_> = Ranges::new(vec![1, 3, 5, 7, 9]).collect();
        assert_eq!(ranges, vec![1..=1, 3..=3, 5..=5, 7..=7, 9..=9]);
    }

    #[test]
    fn test_ranges_mixed() {
        let ranges: Vec<_> = Ranges::new(vec![1, 3, 4, 5, 7, 9, 10]).collect();
        assert_eq!(ranges, vec![1..=1, 3..=5, 7..=7, 9..=10]);
    }

    #[test]
    fn test_ranges_multiple_groups() {
        let ranges: Vec<_> = Ranges::new(vec![1, 2, 3, 10, 11, 20, 21, 22, 23]).collect();
        assert_eq!(ranges, vec![1..=3, 10..=11, 20..=23]);
    }

    #[test]
    fn test_ranges_starting_with_zero() {
        let ranges: Vec<_> = Ranges::new(vec![0, 1, 2, 5, 6]).collect();
        assert_eq!(ranges, vec![0..=2, 5..=6]);
    }

    #[test]
    fn test_ranges_large_gap() {
        let ranges: Vec<_> = Ranges::new(vec![1, 1000, 1001, 1002]).collect();
        assert_eq!(ranges, vec![1..=1, 1000..=1002]);
    }
}
