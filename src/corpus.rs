use std::fs;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};

use base64::prelude::*;
use bitvec::order::Lsb0;
use bitvec::vec::BitVec;
use rand::prelude::*;
use serde::Deserialize;

/// Entry in a corpus, containing a sorted set of integers.
#[derive(Debug)]
pub struct CorpusEntry {
    pub name: String,
    pub data: Vec<u32>,
}

/// Parse a corpus file containing Unicode codepoints into a vector of u32 values.
///
/// The corpus files are expected to have lines in the format:
/// `0xHEXVALUE NAME`
///
/// Lines starting with '#' are treated as comments and ignored.
/// Empty lines are also ignored.
///
/// # Arguments
/// * `path` - Path to the corpus file
pub fn parse_nam_file<P: AsRef<Path>>(path: P) -> io::Result<Vec<u32>> {
    let file = fs::File::open(path)?;
    let reader = io::BufReader::new(file);
    let mut codepoints = Vec::new();

    for line in reader.lines() {
        let line = line?;
        let trimmed = line.trim();

        // Skip comments and empty lines
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        // Parse the hex value at the beginning of the line
        if let Some(hex_part) = trimmed
            .split_whitespace()
            .next()
            .and_then(|part| part.strip_prefix("0x"))
        {
            match u32::from_str_radix(hex_part, 16) {
                Ok(codepoint) => codepoints.push(codepoint),
                Err(e) => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("Failed to parse hex value '{}': {}", hex_part, e),
                    ));
                }
            }
        }
    }

    Ok(codepoints)
}

/// Parse all corpus files in a directory into a mapping of filename to codepoint vectors.
///
/// # Arguments
/// * `corpus_dir` - Path to the corpus directory
pub fn parse_nam_files<P: AsRef<Path>>(
    corpus_dir: P,
    match_name: Option<&str>,
) -> io::Result<Vec<CorpusEntry>> {
    let mut results = Vec::new();

    for entry in fs::read_dir(corpus_dir)? {
        let entry = entry?;

        if match_name.is_some_and(|pattern| !entry.file_name().to_string_lossy().contains(pattern))
        {
            continue;
        }

        let path = entry.path();

        // Only process .nam files
        if path.extension().and_then(|s| s.to_str()) == Some("nam") {
            let filename = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();

            match parse_nam_file(&path) {
                Ok(codepoints) => results.push(CorpusEntry {
                    name: filename,
                    data: codepoints,
                }),
                Err(e) => {
                    eprintln!("Warning: Failed to parse {}: {}", filename, e);
                }
            }
        }
    }

    Ok(results)
}

/// Parse a subset slices file (text proto format) into corpus entries.
///
/// The files contain text proto format with the following structure:
/// ```
/// subsets {
///   codepoints: <number> # comment
///   codepoints: <number> # comment
///   ...
/// }
/// subsets {
///   ...
/// }
/// ```
///
/// # Arguments
/// * `path` - Path to the subset slices file
pub fn parse_subset_slices<P: AsRef<Path>>(path: P) -> io::Result<Vec<CorpusEntry>> {
    let file = fs::File::open(&path)?;
    let reader = io::BufReader::new(file);

    let base_name = path
        .as_ref()
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("unknown")
        .to_string();

    let mut results = Vec::new();
    let mut current_subset: Option<Vec<u32>> = None;
    let mut subset_index = 0;

    for line in reader.lines() {
        let line = line?;
        let trimmed = line.trim();

        // Skip empty lines and comments
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        // Start of a new subset
        if trimmed == "subsets {" {
            current_subset = Some(Vec::new());
            continue;
        }

        // End of current subset
        if trimmed == "}" {
            if let Some(codepoints) = current_subset.take() {
                results.push(CorpusEntry {
                    name: format!("{} subset {}", base_name, subset_index),
                    data: codepoints,
                });
                subset_index += 1;
            }
            continue;
        }

        // Parse codepoint line
        if let Some(subset) = current_subset.as_mut()
            && let Some(codepoint_str) = trimmed.strip_prefix("codepoints:")
        {
            // Extract the number before the comment
            let num_str = codepoint_str.split('#').next().unwrap_or("").trim();

            match num_str.parse::<u32>() {
                Ok(codepoint) => subset.push(codepoint),
                Err(e) => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        format!("Failed to parse codepoint '{}': {}", num_str, e),
                    ));
                }
            }
        }
    }

    Ok(results)
}

/// Parse all subset slices files in a directory.
///
/// # Arguments
/// * `slices_dir` - Path to the subset_slices directory
/// * `match_name` - Optional pattern to filter filenames
pub fn parse_subset_slices_files<P: AsRef<Path>>(
    slices_dir: P,
    match_name: Option<&str>,
) -> io::Result<Vec<CorpusEntry>> {
    let mut results = Vec::new();

    for entry in fs::read_dir(slices_dir)? {
        let entry = entry?;
        let path = entry.path();

        // Skip if path doesn't match filter
        if match_name.is_some_and(|pattern| !entry.file_name().to_string_lossy().contains(pattern))
        {
            continue;
        }

        // Only process .txt files
        if path.extension().and_then(|s| s.to_str()) == Some("txt") {
            match parse_subset_slices(&path) {
                Ok(mut entries) => results.append(&mut entries),
                Err(e) => {
                    eprintln!("Warning: Failed to parse {}: {}", path.display(), e);
                }
            }
        }
    }

    Ok(results)
}

/// Generate a single synthetic dataset with uniform random distribution.
///
/// # Parameters
/// * `len` - The size of the universe (max value + 1)
/// * `density` - Probability that each bit is set (0.0 to 1.0)
/// * `seed` - Random seed for reproducibility
pub fn generate_uniform_random(len: usize, density: f64, seed: u64) -> Vec<u32> {
    let mut rng = rand::rngs::SmallRng::seed_from_u64(seed);
    let mut bits = BitVec::<usize, Lsb0>::repeat(false, len);
    for j in 0..len {
        if rng.random_bool(density) {
            bits.set(j, true);
        }
    }
    bits.iter_ones().map(|x| x as u32).collect()
}

/// Generate synthetic corpus with uniform random distribution.
///
/// # Parameters
/// * `len` - The size of the universe (max value + 1)
/// * `num_samples` - Number of samples to generate with varying densities (0% to 100%)
pub fn synthetic_corpus(len: usize, num_samples: u32) -> Vec<CorpusEntry> {
    let mut corpus = Vec::with_capacity((num_samples + 1) as usize);
    for i in 0..=num_samples {
        let density = i as f64 / num_samples as f64;
        let data = generate_uniform_random(len, density, i as u64);
        corpus.push(CorpusEntry {
            name: format!("{:.0}% density (uniform)", density * 100.0),
            data,
        });
    }
    corpus
}

/// Generate a single synthetic dataset using a first-order Markov chain model.
///
/// This uses a first-order Markov chain where the probability of a bit being set
/// depends on whether the previous bit was set. This creates "runs" of set/unset bits,
/// mimicking the clustered behavior of real-world data.
///
/// # Parameters
/// * `len` - The size of the universe (max value + 1)
/// * `density` - Target overall density (0.0 to 1.0)
/// * `autocorrelation` - Controls clusteriness (0.0 = uniform random, 1.0 = extremely clustered)
///   - 0.0: Each bit is independent (uniform random)
///   - 0.5: Moderate clustering
///   - 0.9: Strong clustering with long runs
///   - 0.99: Extreme clustering
/// * `seed` - Random seed for reproducibility
///
/// # Statistical Model
/// This implements a first-order Markov chain:
/// - P(bit[i]=1 | bit[i-1]=1) = density + autocorr * (1 - density)
/// - P(bit[i]=1 | bit[i-1]=0) = density - autocorr * density
pub fn generate_markov_chain(
    len: usize,
    density: f64,
    autocorrelation: f64,
    seed: u64,
) -> Vec<u32> {
    let mut rng = rand::rngs::SmallRng::seed_from_u64(seed);
    let mut bits = BitVec::<usize, Lsb0>::repeat(false, len);

    if len == 0 {
        return Vec::new();
    }

    // First bit uses base probability
    if rng.random_bool(density) {
        bits.set(0, true);
    }

    // Subsequent bits depend on previous bit (Markov property)
    for j in 1..len {
        let prev_was_set = bits[j - 1];
        let prob = if prev_was_set {
            // If previous was set, increase probability (clustering)
            density + autocorrelation * (1.0 - density)
        } else {
            // If previous was unset, decrease probability
            density * (1.0 - autocorrelation)
        };

        if rng.random_bool(prob.clamp(0.0, 1.0)) {
            bits.set(j, true);
        }
    }

    bits.iter_ones().map(|x| x as u32).collect()
}

/// Generate synthetic corpus with clustered data patterns using Markov chain model.
///
/// # Parameters
/// * `len` - The size of the universe (max value + 1)
/// * `autocorrelation` - Controls clusteriness (0.0 = uniform random, 1.0 = extremely clustered)
/// * `num_samples` - Number of samples to generate with varying densities (0% to 100%)
pub fn synthetic_corpus_clustered(
    len: usize,
    autocorrelation: f64,
    num_samples: u32,
) -> Vec<CorpusEntry> {
    let mut corpus = Vec::new();

    for density_idx in 0..=num_samples {
        let density = density_idx as f64 / num_samples as f64;
        let data =
            generate_markov_chain(len, density, autocorrelation, (density_idx as u64) * 1000);
        corpus.push(CorpusEntry {
            name: format!(
                "{:.0}% density, autocorr={:.2} (markov)",
                density * 100.0,
                autocorrelation
            ),
            data,
        });
    }

    corpus
}

/// Generate synthetic corpus with varying autocorrelation at a fixed density.
///
/// This variant is useful for analyzing how clustering affects compression
/// at a specific density level, isolating the effect of autocorrelation.
///
/// # Parameters
/// * `len` - The size of the universe (max value + 1)
/// * `density` - Fixed target density (0.0 to 1.0)
/// * `num_samples` - Number of samples to generate with varying autocorrelation (0.0 to 0.99)
pub fn synthetic_corpus_varying_autocorr(
    len: usize,
    density: f64,
    num_samples: u32,
) -> Vec<CorpusEntry> {
    let mut corpus = Vec::new();

    for autocorr_idx in 0..=num_samples {
        // Scale autocorrelation from 0.0 to 0.99 (avoid 1.0 which is degenerate)
        let autocorrelation = (autocorr_idx as f64 / num_samples as f64) * 0.99;
        let data =
            generate_markov_chain(len, density, autocorrelation, (autocorr_idx as u64) * 1000);
        corpus.push(CorpusEntry {
            name: format!(
                "autocorr={:.3}, {:.0}% density (markov)",
                autocorrelation,
                density * 100.0
            ),
            data,
        });
    }

    corpus
}

/// Generate synthetic corpus with a 2D grid of density × autocorrelation combinations.
///
/// This creates a full grid of samples for visualization as a heatmap or 3D surface plot.
/// Each sample varies both density and autocorrelation systematically.
///
/// # Parameters
/// * `len` - The size of the universe (max value + 1)
/// * `density_samples` - Number of density levels (0% to 100%)
/// * `autocorr_samples` - Number of autocorrelation levels (0.0 to 0.99)
///
/// # Returns
/// A corpus with `(density_samples + 1) × (autocorr_samples + 1)` entries,
/// ordered by density (outer loop) then autocorrelation (inner loop).
pub fn synthetic_corpus_density_autocorr_grid(
    len: usize,
    density_samples: u32,
    autocorr_samples: u32,
) -> Vec<CorpusEntry> {
    let mut corpus = Vec::new();

    for density_idx in 0..=density_samples {
        let density = density_idx as f64 / density_samples as f64;
        for autocorr_idx in 0..=autocorr_samples {
            let autocorrelation = (autocorr_idx as f64 / autocorr_samples as f64) * 0.99;
            let seed = (density_idx as u64) * 10000 + (autocorr_idx as u64);
            let data = generate_markov_chain(len, density, autocorrelation, seed);
            corpus.push(CorpusEntry {
                name: format!("density={:.2}, autocorr={:.3}", density, autocorrelation),
                data,
            });
        }
    }

    corpus
}

/// Generate synthetic corpus with a 2D grid of density × run-length combinations.
///
/// This creates a full grid showing how compression performs with varying data density
/// and different cluster sizes (controlled by average run length).
///
/// # Parameters
/// * `len` - The size of the universe (max value + 1)
/// * `density_samples` - Number of density levels (0% to 100%)
/// * `run_length_samples` - Number of run length levels
/// * `max_run_length` - Maximum average run length to test
///
/// # Returns
/// A corpus with `(density_samples + 1) × (run_length_samples + 1)` entries,
/// ordered by density (outer loop) then run length (inner loop).
pub fn synthetic_corpus_density_runlength_grid(
    len: usize,
    density_samples: u32,
    run_length_samples: u32,
    max_run_length: f64,
) -> Vec<CorpusEntry> {
    let mut corpus = Vec::new();

    for density_idx in 0..=density_samples {
        let density = density_idx as f64 / density_samples as f64;
        for runlen_idx in 0..=run_length_samples {
            // Scale run length logarithmically from 1.0 to max_run_length
            // Using log scale: 10^(t * log10(max)) where t goes from 0 to 1
            let run_length = if runlen_idx == 0 {
                1.0
            } else {
                let t = runlen_idx as f64 / run_length_samples as f64;
                10_f64.powf(t * max_run_length.log10())
            };
            let seed = (density_idx as u64) * 10000 + (runlen_idx as u64);
            let data = generate_run_length(len, density, run_length, seed);
            corpus.push(CorpusEntry {
                name: format!("density={:.2}, runlen={:.1}", density, run_length),
                data,
            });
        }
    }

    corpus
}

/// Generate a single synthetic dataset using explicit run-length distributions.
///
/// Instead of modeling bit-by-bit correlation, this directly generates runs
/// of set and unset bits using exponential distributions. This gives more
/// explicit control over cluster sizes.
///
/// # Parameters
/// * `len` - The size of the universe
/// * `density` - Target overall density (0.0 to 1.0)
/// * `avg_run_length` - Average length of runs (both set and unset)
///   - 1.0: Essentially uniform random
///   - 10.0: Small clusters
///   - 100.0: Medium clusters
///   - 1000.0: Large clusters
/// * `seed` - Random seed for reproducibility
pub fn generate_run_length(len: usize, density: f64, avg_run_length: f64, seed: u64) -> Vec<u32> {
    let mut rng = rand::rngs::SmallRng::seed_from_u64(seed);
    let mut bits = BitVec::<usize, Lsb0>::repeat(false, len);
    let mut pos = 0;
    let mut current_state = rng.random_bool(density);

    while pos < len {
        // Generate run length from exponential distribution
        let run_length = if avg_run_length > 1.0 {
            let exp_val: f64 = rng.random();
            (-avg_run_length * exp_val.ln()).max(1.0) as usize
        } else {
            1
        };

        // Fill the run
        for _ in 0..run_length.min(len - pos) {
            if current_state {
                bits.set(pos, true);
            }
            pos += 1;
            if pos >= len {
                break;
            }
        }

        // Flip state with probability to maintain target density
        // Use weighted coin flip to achieve target density
        current_state = rng.random_bool(density);
    }

    bits.iter_ones().map(|x| x as u32).collect()
}

/// Generate synthetic corpus using a run-length distribution model.
///
/// # Parameters
/// * `len` - The size of the universe
/// * `avg_run_length` - Average length of runs (both set and unset)
/// * `num_samples` - Number of samples to generate with varying densities (0% to 100%)
pub fn synthetic_corpus_runs(
    len: usize,
    avg_run_length: f64,
    num_samples: u32,
) -> Vec<CorpusEntry> {
    let mut corpus = Vec::new();

    for density_idx in 0..=num_samples {
        let density = density_idx as f64 / num_samples as f64;
        let data = generate_run_length(len, density, avg_run_length, (density_idx as u64) * 2000);
        corpus.push(CorpusEntry {
            name: format!(
                "{:.0}% density, avg_len={:.1} (runs)",
                density * 100.0,
                avg_run_length
            ),
            data,
        });
    }

    corpus
}

/// Parse a codepoint or codepoint range from a UCD file line.
///
/// Returns a vector of codepoints. Single codepoints return a vec with one element,
/// ranges return a vec with all codepoints in the range (inclusive).
///
/// # Arguments
/// * `codepoint_str` - String like "0041" or "0041..005A"
fn parse_ucd_codepoint_range(codepoint_str: &str) -> io::Result<Vec<u32>> {
    let trimmed = codepoint_str.trim();

    if let Some((start_str, end_str)) = trimmed.split_once("..") {
        // It's a range
        let start = u32::from_str_radix(start_str.trim(), 16)
            .map_err(|e| io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Failed to parse start codepoint '{}': {}", start_str, e),
            ))?;
        let end = u32::from_str_radix(end_str.trim(), 16)
            .map_err(|e| io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Failed to parse end codepoint '{}': {}", end_str, e),
            ))?;
        Ok((start..=end).collect())
    } else {
        // Single codepoint
        let codepoint = u32::from_str_radix(trimmed, 16)
            .map_err(|e| io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Failed to parse codepoint '{}': {}", trimmed, e),
            ))?;
        Ok(vec![codepoint])
    }
}

/// Parse a UCD file that defines binary properties (like PropList.txt).
///
/// These files have lines in the format:
/// `<codepoint_range> ; <property_name> # <comment>`
///
/// For binary properties, we create one corpus entry per property, where each entry
/// contains all code points that have that property set to true.
///
/// # Arguments
/// * `path` - Path to the UCD binary property file
pub fn parse_ucd_binary_properties<P: AsRef<Path>>(path: P) -> io::Result<Vec<CorpusEntry>> {
    let file = fs::File::open(&path)?;
    let reader = io::BufReader::new(file);

    // Map from property name to list of codepoints
    let mut properties: std::collections::HashMap<String, Vec<u32>> = std::collections::HashMap::new();

    for line in reader.lines() {
        let line = line?;
        let trimmed = line.trim();

        // Skip comments and empty lines
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        // Parse the line: <codepoint_range> ; <property_name> [# comment]
        let main_part = trimmed.split('#').next().unwrap_or(trimmed);
        let parts: Vec<&str> = main_part.split(';').collect();

        if parts.len() >= 2 {
            let codepoint_str = parts[0].trim();
            let property_name = parts[1].trim().to_string();

            let codepoints = parse_ucd_codepoint_range(codepoint_str)?;

            properties.entry(property_name)
                .or_insert_with(Vec::new)
                .extend(codepoints);
        }
    }

    // Convert to corpus entries
    let mut results: Vec<CorpusEntry> = properties
        .into_iter()
        .map(|(prop_name, mut codepoints)| {
            codepoints.sort_unstable();
            codepoints.dedup();
            CorpusEntry {
                name: prop_name,
                data: codepoints,
            }
        })
        .collect();

    // Sort by name for consistency
    results.sort_by(|a, b| a.name.cmp(&b.name));

    Ok(results)
}

/// Parse a UCD file that defines enumerated or catalog properties (like Scripts.txt or Blocks.txt).
///
/// These files have lines in the format:
/// `<codepoint_range> ; <property_value> # <comment>`
///
/// For enumerated properties, we create one corpus entry per property value, where each
/// entry contains all code points that have that property value.
///
/// # Arguments
/// * `path` - Path to the UCD enumerated property file
/// * `property_name` - Name of the property (e.g., "Script", "Block")
pub fn parse_ucd_enumerated_property<P: AsRef<Path>>(
    path: P,
    property_name: &str,
) -> io::Result<Vec<CorpusEntry>> {
    let file = fs::File::open(&path)?;
    let reader = io::BufReader::new(file);

    // Map from property value to list of codepoints
    let mut values: std::collections::HashMap<String, Vec<u32>> = std::collections::HashMap::new();

    for line in reader.lines() {
        let line = line?;
        let trimmed = line.trim();

        // Skip comments and empty lines
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        // Parse the line: <codepoint_range> ; <property_value> [# comment]
        let main_part = trimmed.split('#').next().unwrap_or(trimmed);
        let parts: Vec<&str> = main_part.split(';').collect();

        if parts.len() >= 2 {
            let codepoint_str = parts[0].trim();
            let property_value = parts[1].trim().to_string();

            let codepoints = parse_ucd_codepoint_range(codepoint_str)?;

            values.entry(property_value)
                .or_insert_with(Vec::new)
                .extend(codepoints);
        }
    }

    // Convert to corpus entries
    let mut results: Vec<CorpusEntry> = values
        .into_iter()
        .map(|(value_name, mut codepoints)| {
            codepoints.sort_unstable();
            codepoints.dedup();
            CorpusEntry {
                name: format!("{} = {}", property_name, value_name),
                data: codepoints,
            }
        })
        .collect();

    // Sort by name for consistency
    results.sort_by(|a, b| a.name.cmp(&b.name));

    Ok(results)
}

/// Configuration for extracting a property from a multi-column UCD file.
#[derive(Debug, Clone)]
pub struct PropertyColumn {
    /// Column index (0-based) containing the property value
    pub column_index: usize,
    /// Property name (e.g., "Joining_Type", "General_Category")
    pub property_name: &'static str,
}

/// Parse a UCD file with multiple properties per line (semicolon-delimited).
///
/// This is a generalized parser for files like ArabicShaping.txt and UnicodeData.txt
/// where each line has multiple semicolon-separated fields, and we want to extract
/// specific columns as enumerated properties.
///
/// The first field (column 0) is always assumed to be the codepoint or codepoint range.
///
/// # Arguments
/// * `path` - Path to the UCD file
/// * `columns` - List of columns to extract as properties
///
/// # Example
/// ```ignore
/// // Extract Joining_Type from column 2 of ArabicShaping.txt
/// let columns = vec![
///     PropertyColumn { column_index: 2, property_name: "Joining_Type".to_string() }
/// ];
/// parse_ucd_multicolumn("corpus/ucd/ArabicShaping.txt", &columns)?;
/// ```
pub fn parse_ucd_multicolumn<P: AsRef<Path>>(
    path: P,
    columns: &[PropertyColumn],
) -> io::Result<Vec<CorpusEntry>> {
    let file = fs::File::open(&path)?;
    let reader = io::BufReader::new(file);

    // Create a map for each property we're extracting
    let mut property_maps: Vec<std::collections::HashMap<String, Vec<u32>>> =
        vec![std::collections::HashMap::new(); columns.len()];

    for line in reader.lines() {
        let line = line?;
        let trimmed = line.trim();

        // Skip comments and empty lines
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        // Split by semicolon and strip comments
        let main_part = trimmed.split('#').next().unwrap_or(trimmed);
        let parts: Vec<&str> = main_part.split(';').map(|s| s.trim()).collect();

        if parts.is_empty() {
            continue;
        }

        // Parse the codepoint(s) from field 0
        let codepoint_str = parts[0];
        let codepoints = parse_ucd_codepoint_range(codepoint_str)?;

        // Extract each requested property
        for (i, col_config) in columns.iter().enumerate() {
            if col_config.column_index < parts.len() {
                let property_value = parts[col_config.column_index].to_string();

                // Skip empty values
                if !property_value.is_empty() {
                    property_maps[i]
                        .entry(property_value)
                        .or_insert_with(Vec::new)
                        .extend(codepoints.iter().copied());
                }
            }
        }
    }

    // Convert all property maps to corpus entries
    let mut results = Vec::new();

    for (col_config, property_map) in columns.iter().zip(property_maps.iter_mut()) {
        for (value, codepoints) in property_map.iter_mut() {
            codepoints.sort_unstable();
            codepoints.dedup();
            results.push(CorpusEntry {
                name: format!("{} = {}", col_config.property_name, value),
                data: codepoints.clone(),
            });
        }
    }

    // Sort by name for consistency
    results.sort_by(|a, b| a.name.cmp(&b.name));

    Ok(results)
}

enum UcdFileKind {
    /// Binary property: either a character possesses it or it doesn't.
    Binary,
    /// Enumerated property. This contains the property's name.
    Enumerated(&'static str),
    /// This file contains multiple properties in multiple columns.
    MultiColumn(&'static [PropertyColumn]),
}

/// Parse all UCD files in a directory.
///
/// This is a convenience function that automatically determines the file type and
/// parses accordingly. It handles:
/// - Binary property files (PropList.txt, DerivedCoreProperties.txt, etc.)
/// - Enumerated property files (Scripts.txt, Blocks.txt, etc.)
///
/// # Arguments
/// * `ucd_dir` - Path to the UCD directory
pub fn parse_ucd_directory<P: AsRef<Path>>(ucd_dir: P) -> io::Result<Vec<CorpusEntry>> {
    let mut results = Vec::new();

    let ucd_files = [
        ("PropList.txt", UcdFileKind::Binary),
        ("DerivedCoreProperties.txt", UcdFileKind::Binary),
        ("extracted/DerivedBinaryProperties.txt", UcdFileKind::Binary),
        ("Scripts.txt", UcdFileKind::Enumerated("Script")),
        ("LineBreak.txt", UcdFileKind::Enumerated("Line_Break")),
        ("emoji/emoji-data.txt", UcdFileKind::Binary),
        ("auxiliary/GraphemeBreakProperty.txt", UcdFileKind::Enumerated("Grapheme_Cluster_Break")),
        ("auxiliary/SentenceBreakProperty.txt", UcdFileKind::Enumerated("Sentence_Break")),
        ("auxiliary/WordBreakProperty.txt", UcdFileKind::Enumerated("Word_Break")),
        ("EastAsianWidth.txt", UcdFileKind::Enumerated("East_Asian_Width")),
        ("HangulSyllableType.txt", UcdFileKind::Enumerated("Hangul_Syllable_Type")),
        ("IndicPositionalCategory.txt", UcdFileKind::Enumerated("Indic_Positional_Category")),
        ("IndicSyllabicCategory.txt", UcdFileKind::Enumerated("Indic_Syllabic_Category")),
        ("VerticalOrientation.txt", UcdFileKind::Enumerated("Vertical_Orientation")),
        ("ArabicShaping.txt", UcdFileKind::MultiColumn(&[
            PropertyColumn {
                column_index: 2,
                property_name: "Joining_Type",
            },
        ])),
        ("UnicodeData.txt", UcdFileKind::MultiColumn(&[
            PropertyColumn {
                column_index: 2,
                property_name: "General_Category",
            },
            PropertyColumn {
                column_index: 4,
                property_name: "Bidi_Class",
            },
        ])),
    ];

    for (file_name, file_kind) in ucd_files {
        let mut path = PathBuf::new();
        path.push(&ucd_dir);
        path.push(file_name);

        match file_kind {
            UcdFileKind::Binary => results.append(&mut parse_ucd_binary_properties(&path)?),
            UcdFileKind::Enumerated(prop_name) => results.append(&mut parse_ucd_enumerated_property(&path, prop_name)?),
            UcdFileKind::MultiColumn(columns) => results.append(&mut parse_ucd_multicolumn(&path, columns)?),
        }
    }

    Ok(results)
}

/// Generate a single synthetic dataset using an explicit cluster model with mixed regions.
///
/// This creates datasets with distinct regions of different densities:
/// - Dense regions (90-100% density)
/// - Sparse regions (0-10% density)
/// - Medium regions (40-60% density)
///
/// # Parameters
/// * `len` - The size of the universe
/// * `num_clusters` - Number of cluster regions to create
/// * `cluster_size_range` - (min, max) size of each cluster region
/// * `dense_cluster_prob` - Probability that a cluster is dense (0.0 to 1.0)
/// * `background_density` - Density of the background (gaps between clusters)
/// * `seed` - Random seed for reproducibility
pub fn generate_mixed_regions(
    len: usize,
    num_clusters: usize,
    cluster_size_range: (usize, usize),
    dense_cluster_prob: f64,
    background_density: f64,
    seed: u64,
) -> Vec<u32> {
    let mut rng = rand::rngs::SmallRng::seed_from_u64(seed);
    let mut bits = BitVec::<usize, Lsb0>::repeat(false, len);

    // Generate random cluster positions
    let mut positions = Vec::new();
    for _ in 0..num_clusters {
        let start = rng.random_range(0..len);
        let size = rng.random_range(cluster_size_range.0..=cluster_size_range.1);
        let end = (start + size).min(len);
        positions.push((start, end));
    }
    positions.sort_by_key(|p| p.0);

    let mut pos = 0;
    for (cluster_start, cluster_end) in positions {
        // Fill gap before cluster with background data
        for j in pos..cluster_start {
            if rng.random_bool(background_density) {
                bits.set(j, true);
            }
        }

        // Fill cluster with dense, medium, or sparse data
        let cluster_type: f64 = rng.random();
        let cluster_density = if cluster_type < dense_cluster_prob {
            rng.random_range(0.9..1.0) // Dense
        } else if cluster_type < dense_cluster_prob + 0.3 {
            rng.random_range(0.4..0.6) // Medium
        } else {
            rng.random_range(0.0..0.1) // Sparse
        };

        for j in cluster_start..cluster_end {
            if rng.random_bool(cluster_density) {
                bits.set(j, true);
            }
        }

        pos = cluster_end;
    }

    // Fill remaining with background data
    for j in pos..len {
        if rng.random_bool(background_density) {
            bits.set(j, true);
        }
    }

    bits.iter_ones().map(|x| x as u32).collect()
}

/// Generate synthetic corpus using an explicit cluster model with mixed regions.
///
/// # Parameters
/// * `len` - The size of the universe
/// * `num_clusters` - Number of cluster regions to create
/// * `cluster_size_range` - (min, max) size of each cluster region
/// * `num_samples` - Number of samples to generate with varying dense cluster probabilities
pub fn synthetic_corpus_mixed(
    len: usize,
    num_clusters: usize,
    cluster_size_range: (usize, usize),
    num_samples: u32,
) -> Vec<CorpusEntry> {
    let mut corpus = Vec::new();

    // Generate samples with different proportions of dense/sparse/medium regions
    for mix_idx in 0..=num_samples {
        let dense_cluster_prob = mix_idx as f64 / num_samples as f64;
        let background_density = 0.05;
        let data = generate_mixed_regions(
            len,
            num_clusters,
            cluster_size_range,
            dense_cluster_prob,
            background_density,
            (mix_idx as u64) * 3000,
        );
        let actual_density = data.len() as f64 / len as f64;
        corpus.push(CorpusEntry {
            name: format!(
                "{:.0}% dense clusters, {:.1}% overall (mixed)",
                dense_cluster_prob * 100.0,
                actual_density * 100.0
            ),
            data,
        });
    }

    corpus
}

/// A Google Fonts entry containing font metadata
#[derive(Debug, Deserialize)]
struct GoogleFont {
    name: String,
    #[serde(default)]
    languages: Option<String>,
}

/// Parse the Google Fonts JSON file and extract language bitsets.
///
/// Each font has a `languages` field which is a base64-encoded bitset of integers.
/// This function decodes these bitsets and converts them to sorted vectors of u32 values.
///
/// # Arguments
/// * `path` - Path to the google-fonts.json file
pub fn parse_google_fonts<P: AsRef<Path>>(path: P) -> io::Result<Vec<CorpusEntry>> {
    let file = fs::File::open(path)?;
    let reader = io::BufReader::new(file);

    let fonts: Vec<GoogleFont> = serde_json::from_reader(reader)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;

    let mut results = Vec::new();

    for font in fonts {
        if let Some(languages_base64) = font.languages {
            // Skip empty language strings
            if languages_base64.is_empty() {
                continue;
            }

            // Decode base64 to bytes
            let bytes = BASE64_STANDARD.decode(&languages_base64).map_err(|e| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("Failed to decode base64 for {}: {}", font.name, e),
                )
            })?;

            // Convert bytes to BitVec
            let bits = BitVec::<u8, Lsb0>::from_vec(bytes);

            // Extract the indices of set bits as u32 values
            let data: Vec<u32> = bits.iter_ones().map(|x| x as u32).collect();

            // Only include fonts that have at least one language set
            if !data.is_empty() {
                results.push(CorpusEntry {
                    name: font.name,
                    data,
                });
            }
        }
    }

    Ok(results)
}
