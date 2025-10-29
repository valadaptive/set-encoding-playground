use super::CorpusEntry;
use bitvec::{order::Lsb0, vec::BitVec};
use rand::prelude::*;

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

/// Generate synthetic corpus with clustered data using local correlation.
///
/// # Parameters
/// * `len` - The size of the universe (max value + 1)
/// * `local_correlation` - Controls clustering (0.0 = uniform random, higher = more clustered)
/// * `num_samples` - Number of samples to generate with varying densities (0% to 100%)
pub fn synthetic_corpus_clustered(
    len: usize,
    local_correlation: f64,
    num_samples: u32,
) -> Vec<CorpusEntry> {
    let mut corpus = Vec::new();

    for density_idx in 0..=num_samples {
        let density = density_idx as f64 / num_samples as f64;
        let data = generate_locally_correlated(
            len,
            density,
            local_correlation,
            (density_idx as u64) * 1000,
        );
        corpus.push(CorpusEntry {
            name: format!(
                "{:.0}% density, local_corr={:.2}",
                density * 100.0,
                local_correlation
            ),
            data,
        });
    }

    corpus
}

/// Generate synthetic corpus with varying local correlation at a fixed density.
///
/// # Parameters
/// * `len` - The size of the universe (max value + 1)
/// * `density` - Fixed target density (0.0 to 1.0)
/// * `num_samples` - Number of samples to generate with varying local correlation (0.0 to 0.99)
pub fn synthetic_corpus_varying_autocorr(
    len: usize,
    density: f64,
    num_samples: u32,
) -> Vec<CorpusEntry> {
    let mut corpus = Vec::new();

    for corr_idx in 0..=num_samples {
        // Scale local_correlation from 0.0 to 0.99 (avoid 1.0 which is degenerate)
        let local_correlation = (corr_idx as f64 / num_samples as f64) * 0.99;
        let data =
            generate_locally_correlated(len, density, local_correlation, (corr_idx as u64) * 1000);
        let avg_run = 1.0 / (1.0 - local_correlation).max(0.01);
        corpus.push(CorpusEntry {
            name: format!(
                "local_corr={:.3}, {:.0}% density (avg_run={:.1})",
                local_correlation,
                density * 100.0,
                avg_run
            ),
            data,
        });
    }

    corpus
}

/// Generate synthetic corpus with a 2D grid of density × cluster_strength combinations.
///
/// Uses a geometric renewal process.
///
/// # Parameters
/// * `len` - The size of the universe (max value + 1)
/// * `density_samples` - Number of density levels (0% to 100%)
/// * `cluster_samples` - Number of cluster strength levels
/// * `max_cluster_strength` - Maximum cluster strength to test
///
/// # Returns
/// A corpus with `(density_samples + 1) × (cluster_samples + 1)` entries,
/// ordered by density (outer loop) then cluster strength (inner loop).
pub fn synthetic_corpus_density_cluster_grid(
    len: usize,
    density_samples: u32,
    cluster_samples: u32,
    max_cluster_strength: f64,
) -> Vec<CorpusEntry> {
    let mut corpus = Vec::new();

    for density_idx in 0..=density_samples {
        let density = density_idx as f64 / density_samples as f64;
        for cluster_idx in 0..=cluster_samples {
            let cluster_strength =
                (cluster_idx as f64 / cluster_samples as f64) * max_cluster_strength;
            let seed = (density_idx as u64) * 10000 + (cluster_idx as u64);
            let data = generate_clustered_geometric(len, density, cluster_strength, seed);
            corpus.push(CorpusEntry {
                name: format!("density={:.2}, cluster={:.2}", density, cluster_strength),
                data,
            });
        }
    }

    corpus
}

/// Generate synthetic corpus with a 2D grid of density × local_correlation combinations.
///
/// # Parameters
/// * `len` - The size of the universe (max value + 1)
/// * `density_samples` - Number of density levels (0% to 100%)
/// * `autocorr_samples` - Number of local correlation levels (0.0 to 0.99)
///
/// # Returns
/// A corpus with `(density_samples + 1) × (autocorr_samples + 1)` entries,
/// ordered by density (outer loop) then local correlation (inner loop).
pub fn synthetic_corpus_density_autocorr_grid(
    len: usize,
    density_samples: u32,
    autocorr_samples: u32,
) -> Vec<CorpusEntry> {
    let mut corpus = Vec::new();

    for density_idx in 0..=density_samples {
        let density = density_idx as f64 / density_samples as f64;
        for autocorr_idx in 0..=autocorr_samples {
            let local_correlation = (autocorr_idx as f64 / autocorr_samples as f64) * 0.99;
            let seed = (density_idx as u64) * 10000 + (autocorr_idx as u64);
            let data = generate_locally_correlated(len, density, local_correlation, seed);
            corpus.push(CorpusEntry {
                name: format!(
                    "density={:.2}, local_corr={:.3}",
                    density, local_correlation
                ),
                data,
            });
        }
    }

    corpus
}

/// Generate synthetic data with local correlation (short-range clustering).
///
/// Each bit either copies the previous bit with probability `local_correlation`,
/// or samples independently from the density distribution.
///
/// # Parameters
/// * `len` - The size of the universe
/// * `density` - Target overall density (0.0 to 1.0)
/// * `local_correlation` - Probability of copying neighbor (0.0 to 1.0):
///   - 0.0: Pure random (i.i.d. bits)
///   - 0.5: Moderate local clustering, avg run = 2
///   - 0.9: Strong local clustering, avg run = 10
/// * `seed` - Random seed for reproducibility
pub fn generate_locally_correlated(
    len: usize,
    density: f64,
    local_correlation: f64,
    seed: u64,
) -> Vec<u32> {
    let mut rng = rand::rngs::SmallRng::seed_from_u64(seed);
    let mut bits = BitVec::<usize, Lsb0>::repeat(false, len);

    if len == 0 {
        return Vec::new();
    }

    // First bit uses base density
    if rng.random_bool(density) {
        bits.set(0, true);
    }

    // Subsequent bits: with prob local_correlation, copy previous bit,
    // otherwise sample from density distribution
    for i in 1..len {
        let value = if rng.random_bool(local_correlation) {
            // Copy previous bit (creates short runs)
            bits[i - 1]
        } else {
            // Independent sample (creates noise)
            rng.random_bool(density)
        };

        if value {
            bits.set(i, true);
        }
    }

    bits.iter_ones().map(|x| x as u32).collect()
}

/// Generate a single synthetic dataset using a renewal process.
///
/// Run lengths follow a geometric distribution with exponentially scaled mean.
///
/// # Parameters
/// * `len` - The size of the universe
/// * `density` - Target overall density (0.0 to 1.0)
/// * `cluster_strength` - Controls run lengths using exponential scaling (base 2):
///   - 0.0: Uniform random (avg run length = 1)
///   - 1.0: Weak clustering (avg run length = 2)
///   - 2.0: Moderate clustering (avg run length = 4)
///   - 3.0: Strong clustering (avg run length = 8)
///   - 4.0: Very strong clustering (avg run length = 16)
///
///   Rationale: Run-length coding saves ~log₂(L) bits per run of length L.
///   Using L = 2^cluster_strength makes compression size decrease approximately
///   linearly with cluster_strength (one bit saved per unit increase).
/// * `seed` - Random seed for reproducibility
pub fn generate_clustered_geometric(
    len: usize,
    density: f64,
    cluster_strength: f64,
    seed: u64,
) -> Vec<u32> {
    let mut rng = rand::rngs::SmallRng::seed_from_u64(seed);
    let mut bits = BitVec::<usize, Lsb0>::repeat(false, len);

    if len == 0 {
        return Vec::new();
    }

    let mut pos = 0;
    let mut current_state = rng.random_bool(density);

    while pos < len {
        // Generate run length from geometric distribution
        // Use base-2 exponential scaling: mean_run_length = 2^cluster_strength
        // This makes compression size decrease ~linearly with cluster_strength
        // because run-length coding saves ~log₂(L) bits per run of length L
        let run_length = if cluster_strength > 0.0 {
            let mean_run_length = cluster_strength.exp2(); // 2^cluster_strength
            let p = 1.0 / mean_run_length;

            // Sample from geometric distribution: Geo(p)
            // Using inverse transform: X = ceil(log(U) / log(1-p))
            let u: f64 = rng.random();
            ((u.ln() / (1.0 - p).ln()).ceil() as usize).max(1)
        } else {
            1 // Uniform random case: every run has length 1
        };

        // Fill the run
        let end_pos = (pos + run_length).min(len);
        for i in pos..end_pos {
            if current_state {
                bits.set(i, true);
            }
        }

        pos = end_pos;

        // Switch state for next run (maintains density on average)
        current_state = rng.random_bool(density);
    }

    bits.iter_ones().map(|x| x as u32).collect()
}

/// Generate synthetic corpus using a geometric renewal process.
///
/// # Parameters
/// * `len` - The size of the universe
/// * `density` - Fixed target density (0.0 to 1.0)
/// * `num_samples` - Number of samples with varying cluster strengths
/// * `max_cluster_strength` - Maximum cluster strength value
///
/// # Returns
/// A corpus with samples ranging from cluster_strength=0 (uniform random)
/// to cluster_strength=max_cluster_strength (highly clustered).
pub fn synthetic_corpus_clustered_geometric(
    len: usize,
    density: f64,
    num_samples: u32,
    max_cluster_strength: f64,
) -> Vec<CorpusEntry> {
    let mut corpus = Vec::new();

    for sample_idx in 0..=num_samples {
        let cluster_strength = if num_samples > 0 {
            (sample_idx as f64 / num_samples as f64) * max_cluster_strength
        } else {
            0.0
        };

        let data = generate_clustered_geometric(
            len,
            density,
            cluster_strength,
            (sample_idx as u64) * 5000,
        );

        let avg_run_length = cluster_strength.exp2(); // 2^cluster_strength
        corpus.push(CorpusEntry {
            name: format!(
                "{:.0}% density, cluster={:.2} (avg_run={:.1})",
                density * 100.0,
                cluster_strength,
                avg_run_length
            ),
            data,
        });
    }

    corpus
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
