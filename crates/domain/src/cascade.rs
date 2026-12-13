use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Granularity at which the prior-only rolling baseline is computed.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(tag = "kind", content = "target", rename_all = "snake_case")]
pub enum BaselineScope {
    #[default]
    Network,
    Venue(String),
    Market(String),
}

impl BaselineScope {
    fn tag(&self) -> String {
        match self {
            Self::Network => "network".to_string(),
            Self::Venue(v) => format!("venue:{v}"),
            Self::Market(m) => format!("market:{m}"),
        }
    }
}

/// One minute of observed liquidation and optional market-microstructure activity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinuteActivity {
    pub timestamp_ms: i64,
    pub notional: f64,
    pub long_notional: f64,
    pub short_notional: f64,
    pub fill_count: u64,
    #[serde(default)]
    pub markets: Vec<String>,
    #[serde(default)]
    pub venues: Vec<String>,
    #[serde(default)]
    pub price: Option<f64>,
    #[serde(default)]
    pub observed_depth: Option<f64>,
    #[serde(default)]
    pub spread_bps: Option<f64>,
}

/// Configuration for the prior-only rolling median/MAD cascade detector.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CascadeConfig {
    pub baseline_minutes: usize,
    pub minimum_history: usize,
    pub mad_multiplier: f64,
    pub absolute_floor: f64,
    pub minimum_active_minutes: usize,
    pub merge_gap_minutes: usize,
    #[serde(default)]
    pub scope: BaselineScope,
}

impl Default for CascadeConfig {
    fn default() -> Self {
        Self {
            baseline_minutes: 60,
            minimum_history: 20,
            mad_multiplier: 6.0,
            absolute_floor: 100_000.0,
            minimum_active_minutes: 3,
            merge_gap_minutes: 2,
            scope: BaselineScope::Network,
        }
    }
}

/// Data-derived episode lifecycle phases.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpisodePhase {
    Baseline,
    EmergingStress,
    LiquidationAcceleration,
    PeakStress,
    Stabilization,
    LiquidityRecovery,
}

/// Contiguous time segment labeled with a data-derived phase.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhaseSegment {
    pub phase: EpisodePhase,
    pub start_ms: i64,
    pub end_ms: i64,
    pub notional: f64,
    pub peak_notional: f64,
}

/// Availability of supporting price and order-book observations during an episode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverageStatus {
    Complete,
    Partial,
    LiquidationsOnly,
}

/// Detected cluster of elevated liquidation activity with microstructure summary metrics.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CascadeEpisode {
    pub episode_id: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub peak_ms: i64,
    pub duration_ms: i64,
    pub active_minutes: usize,
    pub total_notional: f64,
    pub long_notional: f64,
    pub short_notional: f64,
    pub peak_notional: f64,
    pub threshold_at_peak: f64,
    pub detector: String,
    pub detector_version: String,
    pub baseline_scope: BaselineScope,
    pub affected_markets: Vec<String>,
    pub affected_venues: Vec<String>,
    pub price_drawdown: Option<f64>,
    pub minimum_observed_depth: Option<f64>,
    pub maximum_spread_bps: Option<f64>,
    pub recovery_duration_ms: Option<i64>,
    pub coverage_status: CoverageStatus,
    pub phases: Vec<PhaseSegment>,
}

/// Summary of detector behavior for a single parameter configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SensitivityResult {
    pub config: CascadeConfig,
    pub episode_count: usize,
    pub total_notional: f64,
    pub mean_duration_ms: f64,
    pub overlap_ratio_vs_reference: f64,
}

/// Prior-only rolling median/MAD thresholding avoids leaking future observations.
pub fn detect_cascades(rows: &[MinuteActivity], config: &CascadeConfig) -> Vec<CascadeEpisode> {
    let mut ordered = filter_and_sort(rows, &config.scope);
    if ordered.is_empty() {
        return Vec::new();
    }
    ordered.sort_by_key(|r| r.timestamp_ms);

    let mut active: Vec<(usize, f64)> = Vec::new();
    for (index, row) in ordered.iter().enumerate() {
        let begin = index.saturating_sub(config.baseline_minutes);
        let history = &ordered[begin..index];
        if history.len() < config.minimum_history {
            continue;
        }
        let mut values: Vec<f64> = history.iter().map(|r| r.notional).collect();
        values.sort_by(f64::total_cmp);
        let median = quantile(&values, 0.5);
        let mut deviations: Vec<f64> = values.iter().map(|v| (v - median).abs()).collect();
        deviations.sort_by(f64::total_cmp);
        let threshold = (median + config.mad_multiplier * 1.4826 * quantile(&deviations, 0.5))
            .max(config.absolute_floor);
        if row.notional > threshold {
            active.push((index, threshold));
        }
    }
    if active.is_empty() {
        return Vec::new();
    }

    let mut groups: Vec<Vec<(usize, f64)>> = Vec::new();
    for item in active {
        let merge = groups
            .last()
            .and_then(|g| g.last())
            .is_some_and(|(last_idx, _)| {
                ordered[item.0].timestamp_ms - ordered[*last_idx].timestamp_ms
                    <= (config.merge_gap_minutes as i64 + 1) * 60_000
            });
        if !merge {
            groups.push(Vec::new());
        }
        groups.last_mut().unwrap().push(item);
    }

    groups
        .into_iter()
        .filter(|g| g.len() >= config.minimum_active_minutes)
        .map(|g| build_episode(&ordered, &g, config))
        .collect()
}

/// Evaluate detector stability across alternative parameter configurations.
/// The first configuration is treated as the reference for interval overlap.
pub fn run_sensitivity_analysis(
    rows: &[MinuteActivity],
    configs: &[CascadeConfig],
) -> Vec<SensitivityResult> {
    if configs.is_empty() {
        return Vec::new();
    }
    let reference = detect_cascades(rows, &configs[0]);
    configs
        .iter()
        .enumerate()
        .map(|(idx, cfg)| {
            let episodes = if idx == 0 {
                reference.clone()
            } else {
                detect_cascades(rows, cfg)
            };
            let count = episodes.len();
            let total_notional: f64 = episodes.iter().map(|e| e.total_notional).sum();
            let mean_duration_ms = if count == 0 {
                0.0
            } else {
                episodes.iter().map(|e| e.duration_ms as f64).sum::<f64>() / count as f64
            };
            let overlap = if idx == 0 {
                if reference.is_empty() { 0.0 } else { 1.0 }
            } else {
                interval_jaccard(&reference, &episodes)
            };
            SensitivityResult {
                config: cfg.clone(),
                episode_count: count,
                total_notional,
                mean_duration_ms,
                overlap_ratio_vs_reference: overlap,
            }
        })
        .collect()
}

fn filter_and_sort(rows: &[MinuteActivity], scope: &BaselineScope) -> Vec<MinuteActivity> {
    match scope {
        BaselineScope::Network => rows.to_vec(),
        BaselineScope::Venue(target) => rows
            .iter()
            .filter(|r| r.venues.iter().any(|v| v == target))
            .cloned()
            .collect(),
        BaselineScope::Market(target) => rows
            .iter()
            .filter(|r| r.markets.iter().any(|m| m == target))
            .cloned()
            .collect(),
    }
}

fn build_episode(
    ordered: &[MinuteActivity],
    group: &[(usize, f64)],
    config: &CascadeConfig,
) -> CascadeEpisode {
    let first_idx = group[0].0;
    let last_idx = group.last().unwrap().0;
    let start_ms = ordered[first_idx].timestamp_ms;
    let end_ms = ordered[last_idx].timestamp_ms + 60_000;
    let &(peak_idx, threshold_at_peak) = group
        .iter()
        .max_by(|a, b| ordered[a.0].notional.total_cmp(&ordered[b.0].notional))
        .unwrap();
    let peak_ms = ordered[peak_idx].timestamp_ms;

    let mut markets = BTreeSet::new();
    let mut venues = BTreeSet::new();
    let mut total_notional = 0.0;
    let mut long_notional = 0.0;
    let mut short_notional = 0.0;

    for &(idx, _) in group {
        let row = &ordered[idx];
        total_notional += row.notional;
        long_notional += row.long_notional;
        short_notional += row.short_notional;
        markets.extend(row.markets.iter().cloned());
        venues.extend(row.venues.iter().cloned());
    }

    let window = &ordered[first_idx..=last_idx];
    let price_drawdown = compute_price_drawdown(window);
    let minimum_observed_depth = window
        .iter()
        .filter_map(|r| r.observed_depth)
        .reduce(f64::min);
    let maximum_spread_bps = window.iter().filter_map(|r| r.spread_bps).reduce(f64::max);
    let coverage_status = classify_coverage(window);
    let recovery_duration_ms = compute_recovery_duration(ordered, first_idx, peak_idx);
    let phases = derive_phases(ordered, first_idx, peak_idx, last_idx, group);

    CascadeEpisode {
        episode_id: format!("ep_{}_{}", config.scope.tag(), start_ms),
        start_ms,
        end_ms,
        peak_ms,
        duration_ms: end_ms - start_ms,
        active_minutes: group.len(),
        total_notional,
        long_notional,
        short_notional,
        peak_notional: ordered[peak_idx].notional,
        threshold_at_peak,
        detector: "prior_rolling_median_mad_v1".into(),
        detector_version: "prior_rolling_median_mad_v2".into(),
        baseline_scope: config.scope.clone(),
        affected_markets: markets.into_iter().collect(),
        affected_venues: venues.into_iter().collect(),
        price_drawdown,
        minimum_observed_depth,
        maximum_spread_bps,
        recovery_duration_ms,
        coverage_status,
        phases,
    }
}

fn compute_price_drawdown(window: &[MinuteActivity]) -> Option<f64> {
    let mut prices = window.iter().filter_map(|r| r.price).filter(|p| *p > 0.0);
    let first = prices.next()?;
    let mut running_peak = first;
    let mut max_dd = 0.0_f64;
    let mut count = 1usize;
    for p in prices {
        count += 1;
        if p > running_peak {
            running_peak = p;
        }
        let dd = (running_peak - p) / running_peak;
        if dd > max_dd {
            max_dd = dd;
        }
    }
    if count < 2 { None } else { Some(max_dd) }
}

fn classify_coverage(window: &[MinuteActivity]) -> CoverageStatus {
    let n = window.len();
    let price_count = window.iter().filter(|r| r.price.is_some()).count();
    let depth_count = window.iter().filter(|r| r.observed_depth.is_some()).count();
    if price_count == n && depth_count == n {
        CoverageStatus::Complete
    } else if price_count == 0 && depth_count == 0 {
        CoverageStatus::LiquidationsOnly
    } else {
        CoverageStatus::Partial
    }
}

fn compute_recovery_duration(
    ordered: &[MinuteActivity],
    first_idx: usize,
    peak_idx: usize,
) -> Option<i64> {
    let pre_start = first_idx.saturating_sub(15);
    let pre_depths: Vec<f64> = ordered[pre_start..first_idx]
        .iter()
        .filter_map(|r| r.observed_depth)
        .collect();
    if !pre_depths.is_empty() {
        let mut sorted = pre_depths;
        sorted.sort_by(f64::total_cmp);
        let baseline_depth = quantile(&sorted, 0.5) * 0.8;
        let peak_ts = ordered[peak_idx].timestamp_ms;
        return ordered[peak_idx + 1..]
            .iter()
            .find(|r| r.observed_depth.is_some_and(|d| d >= baseline_depth))
            .map(|r| r.timestamp_ms - peak_ts);
    }
    None
}

fn derive_phases(
    ordered: &[MinuteActivity],
    first_idx: usize,
    peak_idx: usize,
    last_idx: usize,
    group: &[(usize, f64)],
) -> Vec<PhaseSegment> {
    // Do not force narrative phase labels onto short or degenerate bursts.
    if group.len() < 3 || last_idx <= first_idx {
        return Vec::new();
    }

    let mut segments = Vec::new();
    if first_idx > 0 {
        let pre_start = first_idx.saturating_sub(5);
        let pre_slice = &ordered[pre_start..first_idx];
        if !pre_slice.is_empty() {
            segments.push(make_segment(EpisodePhase::Baseline, pre_slice));
        }
    }

    if peak_idx > first_idx {
        let pre_peak_len = peak_idx - first_idx;
        if pre_peak_len >= 2 {
            let mid = first_idx + pre_peak_len / 2;
            segments.push(make_segment(
                EpisodePhase::EmergingStress,
                &ordered[first_idx..mid],
            ));
            segments.push(make_segment(
                EpisodePhase::LiquidationAcceleration,
                &ordered[mid..peak_idx],
            ));
        } else {
            segments.push(make_segment(
                EpisodePhase::EmergingStress,
                &ordered[first_idx..peak_idx],
            ));
        }
    }

    segments.push(make_segment(
        EpisodePhase::PeakStress,
        &ordered[peak_idx..=peak_idx],
    ));

    if last_idx > peak_idx {
        let post_len = last_idx - peak_idx;
        if post_len >= 2 {
            let mid = peak_idx + 1 + post_len / 2;
            segments.push(make_segment(
                EpisodePhase::Stabilization,
                &ordered[peak_idx + 1..mid],
            ));
            segments.push(make_segment(
                EpisodePhase::LiquidityRecovery,
                &ordered[mid..=last_idx],
            ));
        } else {
            segments.push(make_segment(
                EpisodePhase::Stabilization,
                &ordered[peak_idx + 1..=last_idx],
            ));
        }
    }

    segments
}

fn make_segment(phase: EpisodePhase, slice: &[MinuteActivity]) -> PhaseSegment {
    PhaseSegment {
        phase,
        start_ms: slice.first().unwrap().timestamp_ms,
        end_ms: slice.last().unwrap().timestamp_ms + 60_000,
        notional: slice.iter().map(|r| r.notional).sum(),
        peak_notional: slice
            .iter()
            .map(|r| r.notional)
            .reduce(f64::max)
            .unwrap_or(0.0),
    }
}

fn interval_jaccard(a: &[CascadeEpisode], b: &[CascadeEpisode]) -> f64 {
    let set_a = minute_set(a);
    let set_b = minute_set(b);
    let union = set_a.union(&set_b).count();
    if union == 0 {
        return 1.0;
    }
    let inter = set_a.intersection(&set_b).count();
    inter as f64 / union as f64
}

fn minute_set(episodes: &[CascadeEpisode]) -> BTreeSet<i64> {
    let mut set = BTreeSet::new();
    for ep in episodes {
        let mut t = ep.start_ms;
        while t < ep.end_ms {
            set.insert(t);
            t += 60_000;
        }
    }
    set
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        0.0
    } else {
        sorted[((sorted.len() - 1) as f64 * q).round() as usize]
    }
}
