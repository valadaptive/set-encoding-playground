use std::fs;
use std::io::{self, BufRead};
use std::path::Path;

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

pub fn synthetic_corpus(len: usize) -> Vec<CorpusEntry> {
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
        corpus.push(CorpusEntry {
            name: format!("{i}/{num_samples} density"),
            data: values,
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
