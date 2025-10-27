use base64::prelude::*;
use bitvec::{order::Lsb0, vec::BitVec};
use serde::Deserialize;
use std::{fs, io, path::Path};

use super::CorpusEntry;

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
