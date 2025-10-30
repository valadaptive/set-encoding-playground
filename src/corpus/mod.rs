pub mod burrows_wheeler;
pub mod google_fonts_json;
pub mod nam_files;
pub mod synthetic;
pub mod ucd;

/// Entry in a corpus, containing a sorted set of integers.
#[derive(Debug)]
pub struct CorpusEntry {
    pub name: String,
    pub data: Vec<u32>,
}
