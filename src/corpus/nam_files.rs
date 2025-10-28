use std::{
    fs,
    io::{self, BufRead as _},
    path::Path,
};

use super::CorpusEntry;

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
fn parse_nam_file<P: AsRef<Path>>(path: P) -> io::Result<Vec<u32>> {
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
/// ```text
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
fn parse_subset_slices<P: AsRef<Path>>(path: P) -> io::Result<Vec<CorpusEntry>> {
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
