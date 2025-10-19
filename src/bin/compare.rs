use std::io::{BufWriter, Write};

use bitvec::{order::Lsb0, vec::BitVec};
use clap::{Arg, Command, builder::PossibleValue};
use comfy_table::{presets::UTF8_FULL, Cell, Table};
use rand::{Rng, SeedableRng};
use set_encoding_playground::{corpus::{parse_all_corpus_files}, strategy::{Strategy, STRATEGIES}};

struct StrategyResult {
    encoded: Vec<u8>,
    compressed: Vec<u8>,
}

fn run_strategy<T: Strategy + ?Sized>(strategy: &T, input: &[u32]) -> StrategyResult {
    let encoded = strategy.encode(input);
    let decoded = strategy.decode(&encoded);
    assert_eq!(input, &decoded, "{}", strategy.name());
    let compressed = miniz_oxide::deflate::compress_to_vec(&encoded, 9);
    StrategyResult { encoded, compressed }
}

fn run_strategies(input: &[u32]) -> Vec<StrategyResult> {
    STRATEGIES.iter().map(|s| run_strategy(s.as_ref(), input)).collect()
}

fn synthetic_corpus(len: usize) -> Vec<(String, Vec<u32>)> {
    let num_samples = 50u32;

    let mut corpus = Vec::with_capacity(num_samples as usize);
    for i in 0u32..=num_samples {
        let mut rng = rand::rngs::SmallRng::seed_from_u64(i as u64);
        let mut bits = BitVec::<usize, Lsb0>::repeat(false, len);
        for j in 0..len {
            if rng.random_ratio(i, num_samples) {
                bits.set(j, true);
            }
        }
        let values = bits.iter_ones().map(|x| x as u32).collect::<Vec<_>>();
        corpus.push((format!("{i}/{num_samples} density"), values));
    }
    corpus
}

fn main() {
    let matches = Command::new("compare")
        .about("Compare different encoding strategies on various corpora")
        .arg(
            Arg::new("corpus")
                .short('c')
                .long("corpus")
                .value_name("TYPE")
                .help("Select the corpus to use")
                .value_parser([
                    PossibleValue::new("nam-files")
                        .help("Sets of Unicode codepoints per language from .nam files. These contain a mix of extremely sparse (long gaps in coverage), extremely dense (long ranges of full coverage), and mixed-density data."),
                    PossibleValue::new("synthetic")
                        .help("Sets of random bits with increasing densities (0-100%)."),
                    // PossibleValue::new("language-slice")
                    //     .help("Sets of Unicode codepoints split by usage within each language. Expected to be less dense than nam-files."),
                    // PossibleValue::new("language-membership")
                    //     .help("Bitsets where density increases within each set. Tests performance with non-uniform density distribution."),
                ])
                .default_value("nam-files")
        )
        .get_matches();

    let corpus_type = matches.get_one::<String>("corpus").unwrap();

    let corpus_files = match corpus_type.as_str() {
        "nam-files" => {
            let mut files = parse_all_corpus_files("corpus", None).unwrap();
            files.sort_by_key(|(_, input)| input.len());
            files
        }
        "synthetic" => synthetic_corpus(6000),
        // "language-slice" => todo!("Load language slice corpus"),
        // "language-membership" => todo!("Load language membership corpus"),
        _ => unreachable!("Invalid corpus type"),
    };
    let mut table = Table::new();
    table.load_preset(UTF8_FULL);
    let mut sum = vec![0usize; STRATEGIES.len()];
    let mut sum_compressed = vec![0usize; STRATEGIES.len()];
    table.set_header(std::iter::once("").chain(STRATEGIES.iter().map(|s| s.name())));
    let mut corpus_results = Vec::new();
    for (name, input) in &corpus_files {
        let results = run_strategies(input);
        for ((sum_dst, sum_compressed_dst), result) in sum.iter_mut().zip(sum_compressed.iter_mut()).zip(results.iter()) {
            *sum_dst += result.encoded.len();
            *sum_compressed_dst += result.compressed.len();
        }
        table.add_row(std::iter::once(name.clone()).chain(results.iter().map(|r| r.encoded.len().to_string())));
        corpus_results.push(results);
    }
    table.add_row(std::iter::once(String::from("sum of all results")).chain(sum.iter().map(|s| s.to_string())));
    table.add_row(std::iter::once(String::from("sum (compressed)")).chain(sum_compressed.iter().map(|s| s.to_string())));
    println!("{table}");

    let csv = std::iter::once(table.header().unwrap()).chain(table
        .row_iter())
        .map(|row| {
            row.cell_iter()
                .map(Cell::content)
                .map(|cell| cell.escape_default().to_string())
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write("/tmp/out.csv", csv).unwrap();

    let out_file = std::fs::OpenOptions::new().create(true).truncate(true).write(true).open("/tmp/out.txt").unwrap();
    let mut out_writer = BufWriter::new(out_file);
    for ((name, _input), results) in corpus_files.iter().zip(corpus_results.iter()) {
        writeln!(out_writer, "{name}").unwrap();
        for (result, strategy) in results.iter().zip(STRATEGIES.iter()) {
            writeln!(out_writer, "{}: {}", strategy.name(), hex::encode(&result.encoded)).unwrap();
        }
        writeln!(out_writer).unwrap();
    }
}
