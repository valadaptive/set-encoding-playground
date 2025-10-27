use std::{
    fs,
    io::{self, BufRead as _},
    path::{Path, PathBuf},
};

use super::CorpusEntry;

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
        let start = u32::from_str_radix(start_str.trim(), 16).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Failed to parse start codepoint '{}': {}", start_str, e),
            )
        })?;
        let end = u32::from_str_radix(end_str.trim(), 16).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Failed to parse end codepoint '{}': {}", end_str, e),
            )
        })?;
        Ok((start..=end).collect())
    } else {
        // Single codepoint
        let codepoint = u32::from_str_radix(trimmed, 16).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("Failed to parse codepoint '{}': {}", trimmed, e),
            )
        })?;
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
fn parse_ucd_binary_properties<P: AsRef<Path>>(path: P) -> io::Result<Vec<CorpusEntry>> {
    let file = fs::File::open(&path)?;
    let reader = io::BufReader::new(file);

    // Map from property name to list of codepoints
    let mut properties: std::collections::HashMap<String, Vec<u32>> =
        std::collections::HashMap::new();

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

            properties
                .entry(property_name)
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
fn parse_ucd_enumerated_property<P: AsRef<Path>>(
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

            values
                .entry(property_value)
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
fn parse_ucd_multicolumn<P: AsRef<Path>>(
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
        (
            "auxiliary/GraphemeBreakProperty.txt",
            UcdFileKind::Enumerated("Grapheme_Cluster_Break"),
        ),
        (
            "auxiliary/SentenceBreakProperty.txt",
            UcdFileKind::Enumerated("Sentence_Break"),
        ),
        (
            "auxiliary/WordBreakProperty.txt",
            UcdFileKind::Enumerated("Word_Break"),
        ),
        (
            "EastAsianWidth.txt",
            UcdFileKind::Enumerated("East_Asian_Width"),
        ),
        (
            "HangulSyllableType.txt",
            UcdFileKind::Enumerated("Hangul_Syllable_Type"),
        ),
        (
            "IndicPositionalCategory.txt",
            UcdFileKind::Enumerated("Indic_Positional_Category"),
        ),
        (
            "IndicSyllabicCategory.txt",
            UcdFileKind::Enumerated("Indic_Syllabic_Category"),
        ),
        (
            "VerticalOrientation.txt",
            UcdFileKind::Enumerated("Vertical_Orientation"),
        ),
        (
            "ArabicShaping.txt",
            UcdFileKind::MultiColumn(&[PropertyColumn {
                column_index: 2,
                property_name: "Joining_Type",
            }]),
        ),
        (
            "UnicodeData.txt",
            UcdFileKind::MultiColumn(&[
                PropertyColumn {
                    column_index: 2,
                    property_name: "General_Category",
                },
                PropertyColumn {
                    column_index: 4,
                    property_name: "Bidi_Class",
                },
            ]),
        ),
    ];

    for (file_name, file_kind) in ucd_files {
        let mut path = PathBuf::new();
        path.push(&ucd_dir);
        path.push(file_name);

        match file_kind {
            UcdFileKind::Binary => results.append(&mut parse_ucd_binary_properties(&path)?),
            UcdFileKind::Enumerated(prop_name) => {
                results.append(&mut parse_ucd_enumerated_property(&path, prop_name)?)
            }
            UcdFileKind::MultiColumn(columns) => {
                results.append(&mut parse_ucd_multicolumn(&path, columns)?)
            }
        }
    }

    Ok(results)
}
