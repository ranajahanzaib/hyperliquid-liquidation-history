use crate::AnalyticsError;
use liquidation_domain::PositionSide;
use serde::{Deserialize, Serialize};

/// Distinguishes exchange candle trade prices from liquidation mark prices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriceSource {
    CandleTrade,
    LiquidationMark,
}

/// Single price observation in a time series.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PricePoint {
    pub timestamp_ms: i64,
    pub price: f64,
    pub source: PriceSource,
}

/// Pre-event and post-event log/fractional returns at a fixed horizon.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HorizonReturn {
    pub horizon_label: String,
    pub horizon_ms: i64,
    pub pre_return: Option<f64>,
    pub post_return: Option<f64>,
}

/// Price-impact summary around an event timestamp.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PriceImpactSummary {
    pub event_timestamp_ms: i64,
    pub price_source: PriceSource,
    pub reference_price: f64,
    pub horizons: Vec<HorizonReturn>,
    pub max_adverse_excursion: Option<f64>,
    pub max_favorable_excursion: Option<f64>,
    pub max_drawdown: Option<f64>,
    pub recovery_magnitude: Option<f64>,
    pub recovery_duration_ms: Option<i64>,
    pub realized_volatility: Option<f64>,
}

const HORIZONS: &[(&str, i64)] = &[
    ("1m", 60_000),
    ("5m", 5 * 60_000),
    ("15m", 15 * 60_000),
    ("30m", 30 * 60_000),
    ("1h", 60 * 60_000),
    ("4h", 4 * 60 * 60_000),
    ("24h", 24 * 60 * 60_000),
];

/// Compute pre/post returns, excursions, drawdown, recovery, and realized volatility
/// around `event_ts_ms` using bounded timestamp tolerances.
pub fn compute_price_impact(
    event_ts_ms: i64,
    direction: PositionSide,
    series: &[PricePoint],
    tolerance_ms: i64,
) -> Result<PriceImpactSummary, AnalyticsError> {
    if tolerance_ms < 0 {
        return Err(AnalyticsError::InvalidInput(
            "tolerance_ms must be non-negative",
        ));
    }
    if series.is_empty() {
        return Err(AnalyticsError::InsufficientData("empty price series"));
    }

    let source = series[0].source;
    if series.iter().any(|p| p.source != source) {
        return Err(AnalyticsError::MixedPriceSources);
    }

    let mut ordered: Vec<&PricePoint> = series.iter().filter(|p| p.price > 0.0).collect();
    ordered.sort_by_key(|p| p.timestamp_ms);
    if ordered.is_empty() {
        return Err(AnalyticsError::InsufficientData(
            "no positive prices in series",
        ));
    }

    let ref_point = backward_as_of(&ordered, event_ts_ms, tolerance_ms).ok_or(
        AnalyticsError::InsufficientData("no reference price within tolerance"),
    )?;
    let ref_price = ref_point.price;

    let horizons = HORIZONS
        .iter()
        .map(|&(label, delta)| {
            let pre_return = backward_as_of(&ordered, event_ts_ms - delta, tolerance_ms)
                .map(|p| (ref_price - p.price) / p.price);
            let post_return = nearest_within(&ordered, event_ts_ms + delta, tolerance_ms)
                .filter(|p| p.timestamp_ms >= event_ts_ms)
                .map(|p| (p.price - ref_price) / ref_price);
            HorizonReturn {
                horizon_label: label.to_string(),
                horizon_ms: delta,
                pre_return,
                post_return,
            }
        })
        .collect();

    let post_window: Vec<&PricePoint> = ordered
        .iter()
        .copied()
        .filter(|p| {
            p.timestamp_ms > event_ts_ms && p.timestamp_ms <= event_ts_ms + 24 * 60 * 60_000
        })
        .collect();

    let (max_adverse_excursion, max_favorable_excursion) =
        excursions(ref_price, direction, &post_window);
    let max_drawdown = compute_max_drawdown(&post_window);
    let (recovery_magnitude, recovery_duration_ms) =
        compute_recovery(event_ts_ms, ref_price, direction, &post_window);
    let realized_volatility = compute_realized_vol(&post_window);

    Ok(PriceImpactSummary {
        event_timestamp_ms: event_ts_ms,
        price_source: source,
        reference_price: ref_price,
        horizons,
        max_adverse_excursion,
        max_favorable_excursion,
        max_drawdown,
        recovery_magnitude,
        recovery_duration_ms,
        realized_volatility,
    })
}

fn backward_as_of<'a>(
    ordered: &[&'a PricePoint],
    target_ms: i64,
    tolerance_ms: i64,
) -> Option<&'a PricePoint> {
    let idx = ordered.partition_point(|p| p.timestamp_ms <= target_ms);
    if idx == 0 {
        return None;
    }
    let candidate = ordered[idx - 1];
    if target_ms - candidate.timestamp_ms <= tolerance_ms {
        Some(candidate)
    } else {
        None
    }
}

fn nearest_within<'a>(
    ordered: &[&'a PricePoint],
    target_ms: i64,
    tolerance_ms: i64,
) -> Option<&'a PricePoint> {
    let idx = ordered.partition_point(|p| p.timestamp_ms < target_ms);
    let mut best: Option<&PricePoint> = None;
    let mut best_dist = i64::MAX;
    for candidate_idx in [idx.saturating_sub(1), idx] {
        if let Some(&cand) = ordered.get(candidate_idx) {
            let dist = (cand.timestamp_ms - target_ms).abs();
            if dist <= tolerance_ms && dist < best_dist {
                best = Some(cand);
                best_dist = dist;
            }
        }
    }
    best
}

fn excursions(
    ref_price: f64,
    direction: PositionSide,
    post: &[&PricePoint],
) -> (Option<f64>, Option<f64>) {
    if post.is_empty() {
        return (None, None);
    }
    let mut min_ret = f64::INFINITY;
    let mut max_ret = f64::NEG_INFINITY;
    for p in post {
        let r = (p.price - ref_price) / ref_price;
        min_ret = min_ret.min(r);
        max_ret = max_ret.max(r);
    }
    match direction {
        PositionSide::Long | PositionSide::Unknown => {
            (Some((-min_ret).max(0.0)), Some(max_ret.max(0.0)))
        }
        PositionSide::Short => (Some(max_ret.max(0.0)), Some((-min_ret).max(0.0))),
    }
}

fn compute_max_drawdown(post: &[&PricePoint]) -> Option<f64> {
    if post.len() < 2 {
        return None;
    }
    let mut peak = post[0].price;
    let mut max_dd = 0.0_f64;
    for p in &post[1..] {
        if p.price > peak {
            peak = p.price;
        }
        max_dd = max_dd.max((peak - p.price) / peak);
    }
    Some(max_dd)
}

fn compute_recovery(
    event_ts_ms: i64,
    ref_price: f64,
    direction: PositionSide,
    post: &[&PricePoint],
) -> (Option<f64>, Option<i64>) {
    if post.is_empty() {
        return (None, None);
    }
    let (extreme_idx, extreme_price) = match direction {
        PositionSide::Short => post
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.price.total_cmp(&b.1.price))
            .map(|(i, p)| (i, p.price))
            .unwrap(),
        PositionSide::Long | PositionSide::Unknown => post
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.price.total_cmp(&b.1.price))
            .map(|(i, p)| (i, p.price))
            .unwrap(),
    };

    let after_extreme = &post[extreme_idx + 1..];
    let recovery_mag = after_extreme
        .last()
        .map(|last| (last.price - extreme_price).abs() / extreme_price);
    let recovery_dur = after_extreme
        .iter()
        .find(|p| match direction {
            PositionSide::Short => p.price <= ref_price,
            PositionSide::Long | PositionSide::Unknown => p.price >= ref_price,
        })
        .map(|p| p.timestamp_ms - event_ts_ms);

    (recovery_mag, recovery_dur)
}

fn compute_realized_vol(post: &[&PricePoint]) -> Option<f64> {
    if post.len() < 2 {
        return None;
    }
    let returns: Vec<f64> = post
        .windows(2)
        .map(|w| (w[1].price / w[0].price).ln())
        .collect();
    let mean = returns.iter().sum::<f64>() / returns.len() as f64;
    let var = returns
        .iter()
        .map(|r| {
            let d = r - mean;
            d * d
        })
        .sum::<f64>()
        / (returns.len() as f64 - 1.0).max(1.0);
    Some(var.sqrt())
}
