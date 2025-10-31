use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command as ProcessCommand,
};

use clap::{Arg, Command, builder::PathBufValueParser};
use rayon::iter::{IntoParallelRefIterator, ParallelIterator};
use set_encoding_playground::{
    corpus::CorpusEntry,
    corpus_config::{corpus_possible_values, load_corpus},
    strategy::{DEFAULT_STRATEGY_IDS, NamedStrategy, STRATEGIES},
};

const CHART_TEMPLATE: &'static str = include_str!("./chart_template.html");

/// Extract SVG elements from the rendered HTML
fn extract_svgs_from_html(
    html: &str,
    output_dir: &Path,
    chart_names: &[String],
) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut svg_paths = Vec::new();

    // Simple extraction: look for <svg> ... </svg> tags
    let mut start_idx = 0;
    let mut chart_index = 0;

    while let Some(svg_start) = html[start_idx..].find("<svg") {
        let abs_start = start_idx + svg_start;
        if let Some(svg_end) = html[abs_start..].find("</svg>") {
            let abs_end = abs_start + svg_end + 6; // +6 for "</svg>"
            let svg_content = &html[abs_start..abs_end];

            // Write SVG to file with meaningful name
            let filename = if chart_index < chart_names.len() {
                format!("{}.svg", chart_names[chart_index])
            } else {
                format!("chart_{}.svg", chart_index)
            };
            let mut path = PathBuf::from(output_dir);
            path.push(&filename);
            fs::write(&path, svg_content)?;
            svg_paths.push(path);

            chart_index += 1;
            start_idx = abs_end;
        } else {
            break;
        }
    }

    Ok(svg_paths)
}

fn render_all_charts_to_svgs(
    chrome_command: &Path,
    all_corpus_data: &[(String, Vec<Vec<usize>>, Vec<String>, bool)],
    strategies: &[&Box<dyn NamedStrategy + Send + Sync>],
    output_dir: &Path,
) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(output_dir)?;

    let mut charts_data = Vec::new();
    let mut chart_names = Vec::new();

    // Get strategy IDs for color mapping
    let strategy_ids: Vec<String> = strategies.iter().map(|s| s.id().to_string()).collect();

    // Generate chart data for each corpus (2 charts per corpus: bar + line)
    for (corpus_name, results, entry_names, has_entropy_data) in all_corpus_data.iter() {
        // Determine if this corpus has entropy data
        let num_strategies = strategies.len();

        // Bar chart data - use arrays instead of objects for efficiency
        let bar_values: Vec<usize> = results.iter().map(|res| res.iter().sum()).collect();

        // Build strategy names and IDs including entropy if present
        let mut bar_names: Vec<String> = strategies.iter().map(|s| s.name().to_string()).collect();
        let mut bar_ids: Vec<String> = strategy_ids.clone();
        if *has_entropy_data {
            bar_names.push("lower bound".to_string());
            bar_ids.push("entropy".to_string());
        }

        let bar_data = format!(
            r#"{{"type": "bar", "title": "{} - Total Size", "yLabel": "Total Size (bytes)", "labels": [{}], "strategyIds": [{}], "values": [{}]}}"#,
            corpus_name,
            bar_names
                .iter()
                .map(|s| format!(r#""{}""#, s))
                .collect::<Vec<_>>()
                .join(", "),
            bar_ids
                .iter()
                .map(|id| format!(r#""{}""#, id))
                .collect::<Vec<_>>()
                .join(", "),
            bar_values
                .iter()
                .map(|v| v.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        );
        charts_data.push(bar_data);
        chart_names.push(format!("{}_bar", corpus_name));

        // Line chart data - use arrays for per-entry sizes
        let mut line_series: Vec<String> = results
            .iter()
            .take(num_strategies)
            .enumerate()
            .map(|(idx, res)| {
                format!(
                    r#"{{"name": "{}", "id": "{}", "values": [{}]}}"#,
                    strategies[idx].name(),
                    strategy_ids[idx],
                    res.iter()
                        .map(|v| v.to_string())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            })
            .collect();

        // Add entropy series if present
        if *has_entropy_data {
            let entropy_res = &results[num_strategies];
            line_series.push(format!(
                r#"{{"name": "lower bound", "id": "entropy", "values": [{}]}}"#,
                entropy_res
                    .iter()
                    .map(|v| v.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }

        let line_data = format!(
            r#"{{"type": "line", "title": "{} - Per-Entry Size", "yLabel": "Size (bytes)", "xLabels": [{}], "series": [{}]}}"#,
            corpus_name,
            entry_names
                .iter()
                .map(|name| format!(r#""{}""#, name.replace('"', r#"\""#)))
                .collect::<Vec<_>>()
                .join(", "),
            line_series.join(", ")
        );
        charts_data.push(line_data);
        chart_names.push(format!("{}_line", corpus_name));
    }

    let charts_json = format!("[{}]", charts_data.join(",\n    "));

    // Generate the full HTML
    let html = CHART_TEMPLATE.replace("DATA_PLACEHOLDER", &charts_json);

    // Write temporary HTML file
    let temp_html = output_dir.join("all_charts.html");
    fs::write(&temp_html, html)?;
    println!("  Wrote chart HTML to: {}", temp_html.display());

    println!("  Rendering with headless Chrome...");

    // Run headless Chrome to render the HTML
    let output = ProcessCommand::new(chrome_command)
        .args(&["--headless", "--dump-dom", temp_html.to_str().unwrap()])
        .output()?;

    let rendered_html = String::from_utf8_lossy(&output.stdout);
    println!("  Rendered HTML length: {} bytes", rendered_html.len());

    // Extract SVGs from the rendered HTML
    let svg_paths = extract_svgs_from_html(&rendered_html, output_dir, &chart_names)?;

    println!("  Extracted {} SVG(s)", svg_paths.len());
    for path in &svg_paths {
        println!("    {}", path.display());
    }

    Ok(())
}

fn main() {
    let matches = Command::new("chart")
        .about("Generate charts comparing encoding strategies across multiple corpora")
        .arg(
            Arg::new("corpora")
                .short('c')
                .long("corpora")
                .value_name("TYPES")
                .help("Comma-separated list of corpus types to process")
                .value_delimiter(',')
                .value_parser(corpus_possible_values())
                .required(true),
        )
        .arg(
            Arg::new("strategies")
                .short('s')
                .long("strategies")
                .value_name("IDS")
                .help("Comma-separated list of strategy IDs to chart")
                .value_delimiter(',')
                .default_values(DEFAULT_STRATEGY_IDS)
                .value_parser(
                    STRATEGIES
                        .iter()
                        .map(|s| {
                            clap::builder::PossibleValue::new(s.id().into_owned())
                                .help(s.name().into_owned())
                        })
                        .collect::<Vec<_>>(),
                ),
        )
        .arg(
            Arg::new("output")
                .short('o')
                .long("output")
                .value_name("DIR")
                .help("Output directory for generated charts")
                .default_value("charts")
                .value_parser(PathBufValueParser::new()),
        )
        .arg(
            Arg::new("chrome")
                .long("chrome")
                .value_name("CHROME_COMMAND")
                .help(
                    "Command or path to the Google Chrome binary to run in order to generate SVGs",
                )
                .default_value("google-chrome-stable")
                .value_parser(PathBufValueParser::new()),
        )
        .get_matches();

    let corpus_types: Vec<&String> = matches.get_many::<String>("corpora").unwrap().collect();
    let strategy_ids: Option<Vec<&str>> = matches
        .get_many::<String>("strategies")
        .map(|ids| ids.map(|s| s.as_str()).collect());
    let output_dir = matches.get_one::<PathBuf>("output").unwrap();
    let chrome_command = matches.get_one::<PathBuf>("chrome").unwrap();

    println!("Generating charts for {} corpora", corpus_types.len());
    println!("Output directory: {:?}", output_dir);
    println!();

    // Parameters for synthetic corpora
    let synthetic_corpus_len = 200000;
    let num_samples = 50u32;

    // Filter strategies if specified
    let selected_strategies: Vec<&Box<dyn NamedStrategy + Send + Sync>> =
        if let Some(ids) = strategy_ids {
            STRATEGIES
                .iter()
                .filter(|s| ids.contains(&s.id().as_ref()))
                .collect()
        } else {
            STRATEGIES.iter().collect()
        };

    println!(
        "Selected strategies ({}): {}",
        selected_strategies.len(),
        selected_strategies
            .iter()
            .map(|s| s.id())
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!();

    // Collect all corpus data first.
    //
    // Doing the BWT+MTF transforms can be quite heavy, as can generating huge synthetic corpora, so we do it in
    // parallel with Rayon.
    let corpora: Vec<_> = corpus_types
        .par_iter()
        .map(|corpus_type| {
            println!("Processing corpus: {}", corpus_type);

            let (corpus_entries, entropies): (Vec<CorpusEntry>, Option<Vec<usize>>) =
                load_corpus(corpus_type, synthetic_corpus_len, num_samples);

            println!("  Loaded {} entries", corpus_entries.len());

            // Extract entry names
            let entry_names: Vec<String> = corpus_entries
                .iter()
                .map(|entry| entry.name.clone())
                .collect();

            // Run all strategies on all entries and collect sizes
            let mut strategy_results: Vec<Vec<usize>> = Vec::new();
            for strategy in &selected_strategies {
                let entry_results = corpus_entries
                    .iter()
                    .map(|entry| strategy.encode(&entry.data).len())
                    .collect::<Vec<_>>();
                strategy_results.push(entry_results);
            }

            // Add theoretical entropy as a pseudo-strategy if available
            let has_entropy_data = if let Some(entropy_values) = entropies {
                strategy_results.push(entropy_values);
                true
            } else {
                false
            };

            (
                (*corpus_type).clone(),
                strategy_results,
                entry_names,
                has_entropy_data,
            )
        })
        .collect();

    // Generate a single HTML file with all charts
    println!("\nRendering all charts in one HTML file...");
    render_all_charts_to_svgs(chrome_command, &corpora, &selected_strategies, &output_dir).unwrap();

    println!("Done!");
}
