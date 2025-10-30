use bitvec::{order::Msb0, slice::BitSlice};
use set_encoding_playground::{
    Ranges,
    corpus::synthetic::synthetic_corpus,
    prefix_code::{GammaCode, PrefixCode as _},
    strategy::{FlipCodingReferenceImpl, FlipCodingStrategy, Strategy},
};

fn compare(nums: &[u32]) {
    let strategy = FlipCodingReferenceImpl(GammaCode);
    let flip_coded = strategy.encode(&nums);
    let flip_runs = {
        let mut dest = Vec::new();
        let mut flip_coded = BitSlice::<u8, Msb0>::from_slice(flip_coded.as_slice());
        while let Some(n) = GammaCode.decode(&mut flip_coded) {
            dest.push(n);
        }
        dest
    };

    let strategy_broken = FlipCodingStrategy(GammaCode);
    let flip_coded = strategy_broken.encode(&nums);
    let flip_runs_broken = {
        let mut dest = Vec::new();
        let mut flip_coded = BitSlice::<u8, Msb0>::from_slice(flip_coded.as_slice());
        while let Some(n) = GammaCode.decode(&mut flip_coded) {
            dest.push(n);
        }
        dest
    };

    let mut prev = u32::MAX;
    let run_lengths = Ranges::new(nums.iter().copied())
        .flat_map(|range| {
            let zeroes = range.start().wrapping_sub(prev) - 1;
            let ones = range.end() - range.start() + 1;
            prev = *range.end();
            [zeroes, ones]
        })
        .collect::<Vec<_>>();

    if flip_runs != flip_runs_broken {
        dbg!(&run_lengths);
    }

    assert_eq!(&flip_runs, &flip_runs_broken);

    let ranges = Ranges::new(nums.iter().copied()).collect::<Vec<_>>();
    let decoded_ranges = strategy_broken.decode_ranges(&flip_coded);
    assert_eq!(
        &ranges, &decoded_ranges,
        "expected {ranges:?}, got {decoded_ranges:?}"
    );

    let decoded_run_lengths = strategy_broken.decode_run_lengths(&flip_coded);
    assert_eq!(
        &run_lengths, &decoded_run_lengths,
        "expected {run_lengths:?}, got {decoded_run_lengths:?} (encoded as {flip_runs_broken:?})"
    );
}

fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    let nums = args[1..]
        .iter()
        .map(|n| n.parse::<u32>().unwrap())
        .collect::<Vec<_>>();

    let strategy = FlipCodingReferenceImpl(GammaCode);
    let flip_coded = strategy.encode(&nums);
    let flip_runs = {
        let mut dest = Vec::new();
        let mut flip_coded = BitSlice::<u8, Msb0>::from_slice(flip_coded.as_slice());
        while let Some(n) = GammaCode.decode(&mut flip_coded) {
            dest.push(n);
        }
        dest
    };

    let strategy_broken = FlipCodingStrategy(GammaCode);
    let flip_coded = strategy_broken.encode(&nums);
    let flip_runs_broken = {
        let mut dest = Vec::new();
        let mut flip_coded = BitSlice::<u8, Msb0>::from_slice(flip_coded.as_slice());
        while let Some(n) = GammaCode.decode(&mut flip_coded) {
            dest.push(n);
        }
        dest
    };

    let mut prev = u32::MAX;
    let run_lengths = Ranges::new(nums.iter().copied())
        .flat_map(|range| {
            let zeroes = range.start().wrapping_sub(prev) - 1;
            let ones = range.end() - range.start() + 1;
            prev = *range.end();
            [zeroes, ones]
        })
        .collect::<Vec<_>>();
    let decoded_run_lengths = strategy_broken.decode_run_lengths(&flip_coded);

    dbg!(&nums);
    dbg!(&run_lengths);
    dbg!(&decoded_run_lengths);
    dbg!(&flip_runs);
    dbg!(&flip_runs_broken);

    if nums.is_empty() {
        let (corpus, _entropies) = synthetic_corpus(20, 500);
        for corpus_entry in corpus {
            compare(&corpus_entry.data);
        }
    }
}
