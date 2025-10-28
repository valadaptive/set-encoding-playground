use std::io::{BufWriter, Write};

use clap::{Arg, Command, builder::PossibleValue};
use comfy_table::{Cell, Table, presets::UTF8_FULL};
use set_encoding_playground::{
    Ranges,
    corpus::{
        CorpusEntry,
        google_fonts_json::parse_google_fonts,
        nam_files::{parse_nam_files, parse_subset_slices_files},
        synthetic::{
            synthetic_corpus, synthetic_corpus_clustered, synthetic_corpus_clustered_geometric,
            synthetic_corpus_density_autocorr_grid, synthetic_corpus_density_cluster_grid,
            synthetic_corpus_mixed, synthetic_corpus_varying_autocorr,
        },
        ucd::parse_ucd_directory,
    },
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
                .value_parser([
                    PossibleValue::new("nam-files")
                        .help("Sets of Unicode codepoints per language from .nam files. These contain a mix of extremely sparse (long gaps in coverage), extremely dense (long ranges of full coverage), and mixed-density data."),
                    PossibleValue::new("subset-slices")
                        .help("Sets of Unicode codepoints split by usage within each language from Google Fonts slicing strategies. Expected to be less dense than nam-files."),
                    PossibleValue::new("ucd")
                        .help("Unicode Character Database properties (binary and enumerated). Contains sets for properties like Script, Block, White_Space, etc."),
                    PossibleValue::new("language-membership")
                        .help("Bitsets where density increases within each set. Tests performance with non-uniform density distribution."),
                    PossibleValue::new("synthetic")
                        .help("Sets of random bits with increasing densities (0-100%). Uniform random distribution."),
                    PossibleValue::new("synthetic-clustered-weak")
                        .help("Synthetic data with weak clustering (local correlation=0.5). Moderate runs of set/unset values."),
                    PossibleValue::new("synthetic-clustered-strong")
                        .help("Synthetic data with strong clustering (local correlation=0.9). Long runs of set/unset values."),
                    PossibleValue::new("synthetic-clustered-extreme")
                        .help("Synthetic data with extreme clustering (local correlation=0.99). Very long runs mimicking real-world patterns."),
                    PossibleValue::new("synthetic-varying-autocorr-10")
                        .help("Synthetic data at fixed 10% density with varying local correlation (0.0 to 0.99)."),
                    PossibleValue::new("synthetic-varying-autocorr-50")
                        .help("Synthetic data at fixed 50% density with varying local correlation (0.0 to 0.99)."),
                    PossibleValue::new("synthetic-varying-autocorr-90")
                        .help("Synthetic data at fixed 90% density with varying local correlation (0.0 to 0.99)."),
                    PossibleValue::new("synthetic-varying-cluster-10")
                        .help("Synthetic data at fixed 10% density with varying cluster strength (0.0 to 20.0). Uses geometric model."),
                    PossibleValue::new("synthetic-varying-cluster-50")
                        .help("Synthetic data at fixed 50% density with varying cluster strength (0.0 to 20.0). Uses geometric model."),
                    PossibleValue::new("synthetic-varying-cluster-90")
                        .help("Synthetic data at fixed 90% density with varying cluster strength (0.0 to 20.0). Uses geometric model."),
                    PossibleValue::new("synthetic-grid")
                        .help("2D grid of density × local correlation for heatmap/3D visualization."),
                    PossibleValue::new("synthetic-grid-cluster")
                        .help("2D grid of density × cluster strength (geometric model) for heatmap/3D visualization."),
                    PossibleValue::new("synthetic-mixed")
                        .help("Synthetic data with mixed dense/sparse/medium regions mimicking real-world patterns."),
                ])
                .default_value("nam-files")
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
                    STRATEGIES.iter()
                        .map(|s| PossibleValue::new(s.id()).help(s.name()))
                        .collect::<Vec<_>>()
                )
        )
        .arg(
            Arg::new("list-strategies")
                .long("list-strategies")
                .action(clap::ArgAction::SetTrue)
                .help("List all available strategy IDs and exit")
        )
        .arg(
            Arg::new("compressed")
                .long("compressed")
                .action(clap::ArgAction::SetTrue)
                .help("Outputs the compressed sizes of the structures.")
        )
        .arg(
            Arg::new("cumulative")
                .long("cumulative")
                .action(clap::ArgAction::SetTrue)
                .help("Outputs the accumulated sizes of the structures.")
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
        .filter(|s| ids.contains(&s.id()))
        .collect();

    let corpus_type = matches.get_one::<String>("corpus").unwrap();
    let synthetic_corpus_len = 20000;
    let num_samples = 50u32;

    let corpus_files = match corpus_type.as_str() {
        "nam-files" => {
            let mut files = parse_nam_files("corpus/nam_files", None).unwrap();
            files.sort_by_key(|entry| entry.data.len());
            files
        }
        "subset-slices" => parse_subset_slices_files("corpus/subset_slices", None).unwrap(),
        "ucd" => parse_ucd_directory("corpus/ucd").unwrap(),
        "language-membership" => {
            let mut files = parse_google_fonts("corpus/google-fonts.json").unwrap();
            files.sort_by_key(|entry| entry.data.len());
            files
        }
        "synthetic" => synthetic_corpus(synthetic_corpus_len, num_samples),
        "synthetic-clustered-weak" => {
            synthetic_corpus_clustered(synthetic_corpus_len, 0.5, num_samples)
        }
        "synthetic-clustered-strong" => {
            synthetic_corpus_clustered(synthetic_corpus_len, 0.9, num_samples)
        }
        "synthetic-clustered-extreme" => {
            synthetic_corpus_clustered(synthetic_corpus_len, 0.99, num_samples)
        }
        "synthetic-varying-autocorr-10" => {
            synthetic_corpus_varying_autocorr(synthetic_corpus_len, 0.10, num_samples)
        }
        "synthetic-varying-autocorr-50" => {
            synthetic_corpus_varying_autocorr(synthetic_corpus_len, 0.50, num_samples)
        }
        "synthetic-varying-autocorr-90" => {
            synthetic_corpus_varying_autocorr(synthetic_corpus_len, 0.90, num_samples)
        }
        "synthetic-varying-cluster-10" => {
            synthetic_corpus_clustered_geometric(synthetic_corpus_len, 0.10, num_samples, 20.0)
        }
        "synthetic-varying-cluster-50" => {
            synthetic_corpus_clustered_geometric(synthetic_corpus_len, 0.50, num_samples, 20.0)
        }
        "synthetic-varying-cluster-90" => {
            synthetic_corpus_clustered_geometric(synthetic_corpus_len, 0.90, num_samples, 20.0)
        }
        "synthetic-grid" => synthetic_corpus_density_autocorr_grid(synthetic_corpus_len, 10, 10),
        "synthetic-grid-cluster" => {
            synthetic_corpus_density_cluster_grid(synthetic_corpus_len, 10, 10, 20.0)
        }
        "synthetic-mixed" => {
            synthetic_corpus_mixed(synthetic_corpus_len, 10, (50, 500), num_samples)
        }
        _ => unreachable!("Invalid corpus type"),
    };
    let mut table = Table::new();
    table.load_preset(UTF8_FULL);
    let mut sum = vec![0usize; selected_strategies.len()];
    let mut sum_compressed = vec![0usize; selected_strategies.len()];
    let mut accumulated = vec![0usize; selected_strategies.len()];
    table.set_header(std::iter::once("").chain(selected_strategies.iter().map(|s| s.name())));
    let mut corpus_results = Vec::new();
    for CorpusEntry { name, data } in &corpus_files {
        let results = run_strategies(data, selected_strategies.iter().copied());
        for ((sum_dst, sum_compressed_dst), result) in sum
            .iter_mut()
            .zip(sum_compressed.iter_mut())
            .zip(results.iter())
        {
            *sum_dst += result.encoded.len();
            *sum_compressed_dst += result.compressed.len();
        }
        table.add_row(std::iter::once(name.clone()).chain(
            results.iter().zip(accumulated.iter_mut()).map(|(r, acc)| {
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
            }),
        ));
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
                .map(|cell| format!("\"{}\"", cell.escape_default().to_string()))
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
