use super::CorpusEntry;
use bitvec::{order::Lsb0, vec::BitVec};
use rand::prelude::*;

/// Calculate Shannon entropy for a Bernoulli(p) random variable.
/// H(p) = -p*log2(p) - (1-p)*log2(1-p)
/// Returns entropy in bits per symbol.
fn shannon_entropy_bernoulli(p: f64) -> f64 {
    if p <= 0.0 || p >= 1.0 {
        return 0.0;
    }
    -p * p.log2() - (1.0 - p) * (1.0 - p).log2()
}

/// Calculate Shannon entropy for uniform random distribution.
/// For i.i.d. Bernoulli(density) bits, entropy is simply H(density) bits per position.
fn entropy_uniform_random(len: usize, density: f64) -> f64 {
    len as f64 * shannon_entropy_bernoulli(density)
}

/// Calculate Shannon entropy for locally correlated distribution.
///
/// This is a first-order Markov chain where:
/// - With probability local_correlation: copy previous bit
/// - With probability (1 - local_correlation): sample from Bernoulli(density)
///
/// The stationary distribution is Bernoulli(density), and the entropy rate is:
/// H = -Σᵢ πᵢ Σⱼ P(j|i) log₂(P(j|i))
///
/// For this specific Markov chain:
/// - P(1|1) = local_correlation + (1 - local_correlation) × density
/// - P(0|1) = (1 - local_correlation) × (1 - density)
/// - P(1|0) = (1 - local_correlation) × density
/// - P(0|0) = local_correlation + (1 - local_correlation) × (1 - density)
fn entropy_locally_correlated(len: usize, density: f64, local_correlation: f64) -> f64 {
    if len == 0 {
        return 0.0;
    }

    // Transition probabilities for the Markov chain
    // P(1|1): probability of staying/transitioning to 1 given previous bit was 1
    let p_1_given_1 = local_correlation + (1.0 - local_correlation) * density;
    // P(1|0): probability of transitioning to 1 given previous bit was 0
    let p_1_given_0 = (1.0 - local_correlation) * density;

    // Conditional entropies H(X_t | X_{t-1} = i)
    // shannon_entropy_bernoulli(p) computes -p*log2(p) - (1-p)*log2(1-p)
    let h_given_1 = shannon_entropy_bernoulli(p_1_given_1);
    let h_given_0 = shannon_entropy_bernoulli(p_1_given_0);

    // Stationary distribution (π₀ = 1-density, π₁ = density)
    let entropy_rate = (1.0 - density) * h_given_0 + density * h_given_1;

    // First bit has full entropy H(density), remaining bits use entropy rate
    let first_bit_entropy = shannon_entropy_bernoulli(density);
    first_bit_entropy + (len - 1) as f64 * entropy_rate
}

/// Calculate Shannon entropy for geometric renewal process.
///
/// For a geometric renewal process where runs have geometric distribution:
/// - Each position transitions to a new run with probability p = 1/mean_run_length
/// - When starting a new run, the state is chosen with probability density
///
/// This is essentially a Markov chain where:
/// - P(same state | current state) = 1 - p
/// - P(different state | current state) = p × (for 1->0 or 0->1 based on density)
///
/// More precisely:
/// - P(1|1) = (1-p) + p × density = 1 - p(1-density)
/// - P(0|1) = p × (1-density)
/// - P(1|0) = p × density
/// - P(0|0) = (1-p) + p × (1-density) = 1 - p×density
///
/// The stationary distribution should be π₁ = density, π₀ = 1-density.
/// The entropy rate is: H = -Σᵢ πᵢ Σⱼ P(j|i) log₂(P(j|i))
fn entropy_clustered_geometric(len: usize, density: f64, cluster_strength: f64) -> f64 {
    if len == 0 {
        return 0.0;
    }

    if cluster_strength <= 0.0 {
        // No clustering: uniform random
        return entropy_uniform_random(len, density);
    }

    let mean_run_length = cluster_strength.exp2();
    let p = 1.0 / mean_run_length; // Probability of starting a new run

    // Transition probabilities
    // P(1|1): probability of staying/transitioning to 1 given previous bit was 1
    let p_1_given_1 = 1.0 - p * (1.0 - density);
    // P(1|0): probability of transitioning to 1 given previous bit was 0
    let p_1_given_0 = p * density;

    // Conditional entropies H(X_t | X_{t-1} = i)
    let h_given_1 = shannon_entropy_bernoulli(p_1_given_1);
    let h_given_0 = shannon_entropy_bernoulli(p_1_given_0);

    // Stationary distribution (π₀ = 1-density, π₁ = density)
    let entropy_rate = (1.0 - density) * h_given_0 + density * h_given_1;

    // First bit has full entropy H(density), remaining bits use entropy rate
    let first_bit_entropy = shannon_entropy_bernoulli(density);
    first_bit_entropy + (len - 1) as f64 * entropy_rate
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
///
/// # Returns
/// A tuple of (corpus entries, theoretical entropy in bytes for each entry)
pub fn synthetic_corpus(len: usize, num_samples: u32) -> (Vec<CorpusEntry>, Vec<usize>) {
    let mut corpus = Vec::with_capacity((num_samples + 1) as usize);
    let mut entropies = Vec::with_capacity((num_samples + 1) as usize);

    for i in 0..=num_samples {
        let density = i as f64 / num_samples as f64;
        let data = generate_uniform_random(len, density, i as u64);

        // Calculate theoretical entropy in bits, convert to bytes (rounded up)
        let entropy_bits = entropy_uniform_random(len, density);
        let entropy_bytes = (entropy_bits / 8.0).ceil() as usize;

        corpus.push(CorpusEntry {
            name: format!("{:.0}% density (uniform)", density * 100.0),
            data,
        });
        entropies.push(entropy_bytes);
    }

    (corpus, entropies)
}

/// Generate synthetic corpus with clustered data using local correlation.
///
/// # Parameters
/// * `len` - The size of the universe (max value + 1)
/// * `local_correlation` - Controls clustering (0.0 = uniform random, higher = more clustered)
/// * `num_samples` - Number of samples to generate with varying densities (0% to 100%)
///
/// # Returns
/// A tuple of (corpus entries, theoretical entropy in bytes for each entry)
pub fn synthetic_corpus_clustered(
    len: usize,
    local_correlation: f64,
    num_samples: u32,
) -> (Vec<CorpusEntry>, Vec<usize>) {
    let mut corpus = Vec::new();
    let mut entropies = Vec::new();

    for density_idx in 0..=num_samples {
        let density = density_idx as f64 / num_samples as f64;
        let data = generate_locally_correlated(
            len,
            density,
            local_correlation,
            (density_idx as u64) * 1000,
        );

        // Calculate theoretical entropy in bits, convert to bytes (rounded up)
        let entropy_bits = entropy_locally_correlated(len, density, local_correlation);
        let entropy_bytes = (entropy_bits / 8.0).ceil() as usize;

        corpus.push(CorpusEntry {
            name: format!(
                "{:.0}% density, local_corr={:.2}",
                density * 100.0,
                local_correlation
            ),
            data,
        });
        entropies.push(entropy_bytes);
    }

    (corpus, entropies)
}

/// Generate synthetic corpus with varying local correlation at a fixed density.
///
/// # Parameters
/// * `len` - The size of the universe (max value + 1)
/// * `density` - Fixed target density (0.0 to 1.0)
/// * `num_samples` - Number of samples to generate with varying local correlation (0.0 to 0.99)
///
/// # Returns
/// A tuple of (corpus entries, theoretical entropy in bytes for each entry)
pub fn synthetic_corpus_varying_autocorr(
    len: usize,
    density: f64,
    num_samples: u32,
) -> (Vec<CorpusEntry>, Vec<usize>) {
    let mut corpus = Vec::new();
    let mut entropies = Vec::new();

    for corr_idx in 0..=num_samples {
        // Scale local_correlation from 0.0 to 0.99 (avoid 1.0 which is degenerate)
        let local_correlation = (corr_idx as f64 / num_samples as f64) * 0.99;
        let data =
            generate_locally_correlated(len, density, local_correlation, (corr_idx as u64) * 1000);

        // Calculate theoretical entropy in bits, convert to bytes (rounded up)
        let entropy_bits = entropy_locally_correlated(len, density, local_correlation);
        let entropy_bytes = (entropy_bits / 8.0).ceil() as usize;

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
        entropies.push(entropy_bytes);
    }

    (corpus, entropies)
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
/// A tuple of (corpus entries, theoretical entropy in bytes for each entry)
pub fn synthetic_corpus_clustered_geometric(
    len: usize,
    density: f64,
    num_samples: u32,
    max_cluster_strength: f64,
) -> (Vec<CorpusEntry>, Vec<usize>) {
    let mut corpus = Vec::new();
    let mut entropies = Vec::new();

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

        // Calculate theoretical entropy in bits, convert to bytes (rounded up)
        let entropy_bits = entropy_clustered_geometric(len, density, cluster_strength);
        let entropy_bytes = (entropy_bits / 8.0).ceil() as usize;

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
        entropies.push(entropy_bytes);
    }

    (corpus, entropies)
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
