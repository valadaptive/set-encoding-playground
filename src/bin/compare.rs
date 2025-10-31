use std::io::{BufWriter, Write};

use clap::{Arg, Command, builder::PossibleValue};
use comfy_table::{Cell, Table, presets::UTF8_FULL};
use rayon::prelude::*;
use set_encoding_playground::{
    Ranges,
    corpus::CorpusEntry,
    corpus_config::{corpus_possible_values, load_corpus},
    strategy::{DEFAULT_STRATEGY_IDS, NamedStrategy, STRATEGIES},
};

struct StrategyResult {
    encoded: Vec<u8>,
    compressed: Vec<u8>,
}

fn run_strategy<T: NamedStrategy + ?Sized>(strategy: &T, input: &[u32]) -> StrategyResult {
    let encoded = strategy.encode(input);
    let decoded = strategy.decode(&encoded);
    //assert_eq!(input, &decoded, "{}", strategy.name());
    if input != &decoded {
        let input_ranges = Ranges::new(input.iter().copied()).collect::<Vec<_>>();
        let decoded_ranges = Ranges::new(decoded.iter().copied()).collect::<Vec<_>>();
        assert_eq!(input_ranges, decoded_ranges, "{}", strategy.name())
    }
    let compressed = miniz_oxide::deflate::compress_to_vec(&encoded, 9);
    StrategyResult {
        encoded,
        compressed,
    }
}

fn run_strategies<'a>(
    input: &[u32],
    strategies: impl Iterator<Item = &'a Box<dyn NamedStrategy + Send + Sync>>,
) -> Vec<StrategyResult> {
    strategies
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
                .value_parser(corpus_possible_values())
                .default_value("nam-files"),
        )
        .arg(
            Arg::new("strategies")
                .short('s')
                .long("strategies")
                .value_name("IDS")
                .help("Comma-separated list of strategy IDs to run")
                .value_delimiter(',')
                .default_values(DEFAULT_STRATEGY_IDS)
                .value_parser(
                    STRATEGIES
                        .iter()
                        .map(|s| {
                            PossibleValue::new(s.id().into_owned()).help(s.name().into_owned())
                        })
                        .collect::<Vec<_>>(),
                ),
        )
        .arg(
            Arg::new("list-strategies")
                .long("list-strategies")
                .action(clap::ArgAction::SetTrue)
                .help("List all available strategy IDs and exit"),
        )
        .arg(
            Arg::new("compressed")
                .long("compressed")
                .action(clap::ArgAction::SetTrue)
                .help("Outputs the compressed sizes of the structures."),
        )
        .arg(
            Arg::new("cumulative")
                .long("cumulative")
                .action(clap::ArgAction::SetTrue)
                .help("Outputs the accumulated sizes of the structures."),
        )
        .get_matches();

    // Handle --list-strategies flag
    if matches.get_flag("list-strategies") {
        println!("Available strategy IDs:");
        for strategy in STRATEGIES.iter() {
            println!("  {:20} - {}", strategy.id(), strategy.name());
        }
        return;
    }

    let display_compressed = matches.get_flag("compressed");
    let display_cumulative = matches.get_flag("cumulative");

    // Filter strategies based on --strategies flag (or defaults if not provided)
    // Note: clap already validates that all IDs are valid via value_parser and provides defaults
    let strategy_ids = matches.get_many::<String>("strategies").unwrap();
    let ids: Vec<&str> = strategy_ids.map(|s| s.as_str()).collect();
    let selected_strategies: Vec<&Box<dyn NamedStrategy + Send + Sync>> = STRATEGIES
        .iter()
        .filter(|s| ids.contains(&s.id().as_ref()))
        .collect();

    let corpus_type = matches.get_one::<String>("corpus").unwrap();
    let synthetic_corpus_len = 20000;
    let num_samples = 50u32;

    let (corpus_files, entropies) =
        load_corpus(corpus_type, synthetic_corpus_len as usize, num_samples);

    let mut table = Table::new();
    table.load_preset(UTF8_FULL);
    let num_strategies = selected_strategies.len();
    let has_entropy = entropies.is_some();
    let total_columns = if has_entropy {
        num_strategies + 1
    } else {
        num_strategies
    };

    let mut sum = vec![0usize; total_columns];
    let mut sum_compressed = vec![0usize; total_columns];
    let mut accumulated = vec![0usize; total_columns];

    // Build header with strategy names and optional entropy
    let mut header: Vec<String> = selected_strategies
        .iter()
        .map(|s| s.name().to_string())
        .collect();
    if has_entropy {
        header.push("Theoretical Entropy".to_string());
    }
    table.set_header(std::iter::once("").chain(header.iter().map(|s| s.as_str())));

    let corpus_results = corpus_files
        .par_iter()
        .map(|CorpusEntry { data, .. }| run_strategies(data, selected_strategies.iter().copied()))
        .collect::<Vec<_>>();

    for (entry_idx, (results, CorpusEntry { name, .. })) in
        corpus_results.iter().zip(corpus_files.iter()).enumerate()
    {
        // Update sums for strategies
        for (i, result) in results.iter().enumerate() {
            sum[i] += result.encoded.len();
            sum_compressed[i] += result.compressed.len();
        }

        // Update sum for entropy if present
        if let Some(ref entropy_values) = entropies {
            sum[num_strategies] += entropy_values[entry_idx];
            sum_compressed[num_strategies] += entropy_values[entry_idx];
        }

        // Build row with strategy results and optional entropy
        let mut row_values: Vec<String> = results
            .iter()
            .zip(accumulated.iter_mut())
            .map(|(r, acc)| {
                let mut len = if display_compressed {
                    r.compressed.len()
                } else {
                    r.encoded.len()
                };
                if display_cumulative {
                    *acc += len;
                    len = *acc;
                }
                len.to_string()
            })
            .collect();

        if let Some(ref entropy_values) = entropies {
            let mut len = entropy_values[entry_idx];
            if display_cumulative {
                accumulated[num_strategies] += len;
                len = accumulated[num_strategies];
            }
            row_values.push(len.to_string());
        }

        table.add_row(std::iter::once(name.clone()).chain(row_values));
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

    let temp_dir = std::env::temp_dir();

    let csv = std::iter::once(table.header().unwrap())
        .chain(table.row_iter())
        .map(|row| {
            row.cell_iter()
                .map(Cell::content)
                .map(|cell| format!("\"{}\"", cell.escape_default().to_string()))
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(temp_dir.join("out.csv"), csv).unwrap();

    let out_file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(temp_dir.join("out.txt"))
        .unwrap();
    let mut out_writer = BufWriter::new(out_file);
    for (entry, results) in corpus_files.iter().zip(corpus_results.iter()) {
        writeln!(out_writer, "{}", entry.name).unwrap();
        for (result, strategy) in results.iter().zip(selected_strategies.iter()) {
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
