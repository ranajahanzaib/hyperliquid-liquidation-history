use serde::{Deserialize, Serialize};

/// Raw microstructure observations for a single interval.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct IntensityInputs {
    pub liquidation_notional: Option<f64>,
    pub abs_return: Option<f64>,
    pub realized_volatility: Option<f64>,
    pub spread_bps: Option<f64>,
    pub depth_depletion: Option<f64>,
    pub cross_market_sync: Option<f64>,
}

/// Robust reference baseline `(median, mad)` for each stress component.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BaselineStat {
    pub median: f64,
    pub mad: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntensityBaselines {
    pub liquidation_notional: BaselineStat,
    pub abs_return: BaselineStat,
    pub realized_volatility: BaselineStat,
    pub spread_bps: BaselineStat,
    pub depth_depletion: BaselineStat,
    pub cross_market_sync: BaselineStat,
}

/// Configurable non-negative weights for each component.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntensityWeights {
    pub liquidation_notional: f64,
    pub abs_return: f64,
    pub realized_volatility: f64,
    pub spread_bps: f64,
    pub depth_depletion: f64,
    pub cross_market_sync: f64,
}

impl Default for IntensityWeights {
    fn default() -> Self {
        Self {
            liquidation_notional: 0.30,
            abs_return: 0.15,
            realized_volatility: 0.15,
            spread_bps: 0.15,
            depth_depletion: 0.15,
            cross_market_sync: 0.10,
        }
    }
}

/// Per-component contribution to the descriptive 0-100 stress indicator.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentScore {
    pub name: &'static str,
    pub raw_value: Option<f64>,
    pub normalized_score: Option<f64>,
    pub weight: f64,
    pub available: bool,
}

/// Explainable historical market stress score (0-100) with explicit data-availability status.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntensityScoreReport {
    pub score_0_to_100: Option<f64>,
    pub components: Vec<ComponentScore>,
    pub available_weight_ratio: f64,
    pub missing_components: Vec<&'static str>,
    pub methodology_note: &'static str,
}

/// Compute a descriptive 0-100 Liquidation Intensity Score using robust MAD normalization.
/// Missing components are explicitly surfaced so scores with incompatible coverage are not
/// silently compared.
pub fn compute_intensity_score(
    inputs: &IntensityInputs,
    baselines: &IntensityBaselines,
    weights: &IntensityWeights,
) -> IntensityScoreReport {
    let pairs = [
        (
            "liquidation_notional",
            inputs.liquidation_notional,
            &baselines.liquidation_notional,
            weights.liquidation_notional,
        ),
        (
            "abs_return",
            inputs.abs_return,
            &baselines.abs_return,
            weights.abs_return,
        ),
        (
            "realized_volatility",
            inputs.realized_volatility,
            &baselines.realized_volatility,
            weights.realized_volatility,
        ),
        (
            "spread_bps",
            inputs.spread_bps,
            &baselines.spread_bps,
            weights.spread_bps,
        ),
        (
            "depth_depletion",
            inputs.depth_depletion,
            &baselines.depth_depletion,
            weights.depth_depletion,
        ),
        (
            "cross_market_sync",
            inputs.cross_market_sync,
            &baselines.cross_market_sync,
            weights.cross_market_sync,
        ),
    ];

    let total_weight: f64 = pairs.iter().map(|(_, _, _, w)| w.max(0.0)).sum();
    let mut available_weight = 0.0;
    let mut weighted_sum = 0.0;
    let mut missing_components = Vec::new();
    let mut components = Vec::with_capacity(pairs.len());

    for (name, raw, base, weight) in pairs {
        let w = weight.max(0.0);
        match raw {
            Some(val) if val.is_finite() => {
                let norm = robust_score(val, base);
                available_weight += w;
                weighted_sum += norm * w;
                components.push(ComponentScore {
                    name,
                    raw_value: Some(val),
                    normalized_score: Some(norm),
                    weight: w,
                    available: true,
                });
            }
            _ => {
                missing_components.push(name);
                components.push(ComponentScore {
                    name,
                    raw_value: None,
                    normalized_score: None,
                    weight: w,
                    available: false,
                });
            }
        }
    }

    let available_weight_ratio = if total_weight > 0.0 {
        available_weight / total_weight
    } else {
        0.0
    };
    let score_0_to_100 = if available_weight > 0.0 {
        Some((weighted_sum / available_weight).clamp(0.0, 100.0))
    } else {
        None
    };

    IntensityScoreReport {
        score_0_to_100,
        components,
        available_weight_ratio,
        missing_components,
        methodology_note: "Descriptive historical stress indicator normalized via prior median/MAD (0-100); not a crash probability.",
    }
}

fn robust_score(value: f64, base: &BaselineStat) -> f64 {
    let scale = (1.4826 * base.mad).max(1e-9);
    let z = ((value - base.median) / scale).max(0.0);
    // Smoothly map non-negative robust z-scores onto [0, 100] (z=6 -> ~85.7, z=10 -> ~90.9).
    100.0 * (z / (z + 1.0))
}
