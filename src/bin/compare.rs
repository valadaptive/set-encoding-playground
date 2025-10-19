use std::io::{BufWriter, Write};

use clap::{Arg, Command, builder::PossibleValue};
use comfy_table::{Cell, Table, presets::UTF8_FULL};
use set_encoding_playground::{
    corpus::{
        CorpusEntry, parse_google_fonts, parse_nam_files, parse_subset_slices_files,
        synthetic_corpus,
    },
    strategy::{STRATEGIES, Strategy},
};

struct StrategyResult {
    encoded: Vec<u8>,
    compressed: Vec<u8>,
}

fn run_strategy<T: Strategy + ?Sized>(strategy: &T, input: &[u32]) -> StrategyResult {
    let encoded = strategy.encode(input);
    let decoded = strategy.decode(&encoded);
    assert_eq!(input, &decoded, "{}", strategy.name());
    let compressed = miniz_oxide::deflate::compress_to_vec(&encoded, 9);
    StrategyResult {
        encoded,
        compressed,
    }
}

fn run_strategies(input: &[u32]) -> Vec<StrategyResult> {
    STRATEGIES
        .iter()
        .map(|s| run_strategy(s.as_ref(), input))
        .collect()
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
                    PossibleValue::new("subset-slices")
                        .help("Sets of Unicode codepoints split by usage within each language from Google Fonts slicing strategies. Expected to be less dense than nam-files."),
                    PossibleValue::new("language-membership")
                        .help("Bitsets where density increases within each set. Tests performance with non-uniform density distribution."),
                ])
                .default_value("nam-files")
        )
        .arg(
            Arg::new("compressed")
                .long("compressed")
                .action(clap::ArgAction::SetTrue)
                .help("Outputs the compressed sizes of the structures.")
        )
        .get_matches();
    let display_compressed = matches.get_flag("compressed");

    let corpus_type = matches.get_one::<String>("corpus").unwrap();

    let corpus_files = match corpus_type.as_str() {
        "nam-files" => {
            let mut files = parse_nam_files("corpus/nam_files", None).unwrap();
            files.sort_by_key(|entry| entry.data.len());
            files
        }
        "synthetic" => synthetic_corpus(6000),
        "subset-slices" => parse_subset_slices_files("corpus/subset_slices", None).unwrap(),
        "language-membership" => {
            let mut files = parse_google_fonts("corpus/google-fonts.json").unwrap();
            files.sort_by_key(|entry| entry.data.len());
            files
        }
        _ => unreachable!("Invalid corpus type"),
    };
    let mut table = Table::new();
    table.load_preset(UTF8_FULL);
    let mut sum = vec![0usize; STRATEGIES.len()];
    let mut sum_compressed = vec![0usize; STRATEGIES.len()];
    table.set_header(std::iter::once("").chain(STRATEGIES.iter().map(|s| s.name())));
    let mut corpus_results = Vec::new();
    for CorpusEntry { name, data } in &corpus_files {
        let results = run_strategies(data);
        for ((sum_dst, sum_compressed_dst), result) in sum
            .iter_mut()
            .zip(sum_compressed.iter_mut())
            .zip(results.iter())
        {
            *sum_dst += result.encoded.len();
            *sum_compressed_dst += result.compressed.len();
        }
        table.add_row(std::iter::once(name.clone()).chain(results.iter().map(|r| {
            if display_compressed {
                r.compressed.len().to_string()
            } else {
                r.encoded.len().to_string()
            }
        })));
        corpus_results.push(results);
    }
    table.add_row(
        std::iter::once(String::from("sum of all results"))
            .chain(sum.iter().map(|s| s.to_string())),
    );
    table.add_row(
        std::iter::once(String::from("sum (compressed)"))
            .chain(sum_compressed.iter().map(|s| s.to_string())),
    );
    println!("{table}");

    let csv = std::iter::once(table.header().unwrap())
        .chain(table.row_iter())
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

    let out_file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open("/tmp/out.txt")
        .unwrap();
    let mut out_writer = BufWriter::new(out_file);
    for (entry, results) in corpus_files.iter().zip(corpus_results.iter()) {
        writeln!(out_writer, "{}", entry.name).unwrap();
        for (result, strategy) in results.iter().zip(STRATEGIES.iter()) {
            writeln!(
                out_writer,
                "{}: {}",
                strategy.name(),
                hex::encode(&result.encoded)
            )
            .unwrap();
        }
        writeln!(out_writer).unwrap();
    }
}
