use std::fs;
use std::io::{self, BufRead};
use std::path::Path;

use bitvec::order::Lsb0;
use bitvec::vec::BitVec;
use rand::prelude::*;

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
        if let Some(hex_part) = trimmed.split_whitespace().next().and_then(|part| part.strip_prefix("0x")) {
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
pub fn parse_nam_files<P: AsRef<Path>>(corpus_dir: P, match_name: Option<&str>) -> io::Result<Vec<CorpusEntry>> {
    let mut results = Vec::new();

    for entry in fs::read_dir(corpus_dir)? {
        let entry = entry?;

        if match_name.is_some_and(|pattern| !entry.file_name().to_string_lossy().contains(pattern)) {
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
                Ok(codepoints) => results.push(CorpusEntry { name: filename, data: codepoints }),
                Err(e) => {
                    eprintln!("Warning: Failed to parse {}: {}", filename, e);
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
        corpus.push(CorpusEntry { name: format!("{i}/{num_samples} density"), data: values });
    }
    corpus
}
