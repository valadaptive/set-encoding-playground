use clap::builder::PossibleValue;

use crate::corpus::{
    CorpusEntry,
    burrows_wheeler::parse_as_bwt_mtf,
    google_fonts_json::parse_google_fonts,
    nam_files::{parse_nam_files, parse_subset_slices_files},
    synthetic::{
        synthetic_corpus, synthetic_corpus_clustered, synthetic_corpus_clustered_geometric,
        synthetic_corpus_density_autocorr_grid, synthetic_corpus_density_cluster_grid,
        synthetic_corpus_mixed, synthetic_corpus_varying_autocorr,
    },
    ucd::parse_ucd_directory,
};

/// Get all possible corpus values for CLI argument parsing
pub fn corpus_possible_values() -> Vec<PossibleValue> {
    vec![
        PossibleValue::new("nam-files")
            .help("Sets of Unicode codepoints per language from .nam files. These contain a mix of extremely sparse (long gaps in coverage), extremely dense (long ranges of full coverage), and mixed-density data."),
        PossibleValue::new("subset-slices")
            .help("Sets of Unicode codepoints split by usage within each language from Google Fonts slicing strategies. Expected to be less dense than nam-files."),
        PossibleValue::new("ucd")
            .help("Unicode Character Database properties (binary and enumerated). Contains sets for properties like Script, Block, White_Space, etc."),
        PossibleValue::new("language-membership")
            .help("Bitsets where density increases within each set. Tests performance with non-uniform density distribution."),
        PossibleValue::new("atebits-bwt-mtf")
            .help("The Letterpress word list (https://github.com/lorenbrichter/Words) put through the Burrows-Wheeler and move-to-front transforms. Notably not \"range-y\"."),
        PossibleValue::new("dracula-bwt-mtf")
            .help("Bram Stoker's *Dracula* put through the Burrows-Wheeler and move-to-front transforms. Notably not \"range-y\"."),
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
    ]
}

/// Load corpus entries for a given corpus type
pub fn load_corpus(
    corpus_type: &str,
    synthetic_corpus_len: usize,
    num_samples: u32,
) -> Vec<CorpusEntry> {
    match corpus_type {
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
            synthetic_corpus_clustered_geometric(synthetic_corpus_len, 0.10, num_samples, 7.0)
        }
        "synthetic-varying-cluster-50" => {
            synthetic_corpus_clustered_geometric(synthetic_corpus_len, 0.50, num_samples, 7.0)
        }
        "synthetic-varying-cluster-90" => {
            synthetic_corpus_clustered_geometric(synthetic_corpus_len, 0.90, num_samples, 7.0)
        }
        "synthetic-grid" => {
            synthetic_corpus_density_autocorr_grid(synthetic_corpus_len, num_samples, num_samples)
        }
        "synthetic-grid-cluster" => synthetic_corpus_density_cluster_grid(
            synthetic_corpus_len,
            num_samples,
            num_samples,
            7.0,
        ),
        "synthetic-mixed" => {
            synthetic_corpus_mixed(synthetic_corpus_len, 10, (50, 500), num_samples)
        }
        "atebits-bwt-mtf" => {
            vec![CorpusEntry {
                name: "atebits-filtered".to_string(),
                data: parse_as_bwt_mtf("corpus/atebits-filtered.txt"),
            }]
        }
        "dracula-bwt-mtf" => {
            vec![CorpusEntry {
                name: "dracula".to_string(),
                data: parse_as_bwt_mtf("corpus/dracula.txt"),
            }]
        }
        _ => panic!("Unknown corpus type: {}", corpus_type),
    }
}
