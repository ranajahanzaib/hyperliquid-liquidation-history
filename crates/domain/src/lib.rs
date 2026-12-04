use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PositionSide {
    Long,
    Short,
    Unknown,
}

/// Reservoir `direction` describes the position being closed, not the aggressor side.
pub fn classify_position_side(direction: &str) -> PositionSide {
    if direction.ends_with("Long") {
        PositionSide::Long
    } else if direction.ends_with("Short") {
        PositionSide::Short
    } else {
        PositionSide::Unknown
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MarketId {
    pub venue: String,
    pub asset_class: String,
    pub source_symbol: String,
}

impl MarketId {
    pub fn canonical(&self) -> String {
        format!("{}|{}|{}", self.venue, self.asset_class, self.source_symbol)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MinuteActivity {
    pub timestamp_ms: i64,
    pub notional: f64,
    pub long_notional: f64,
    pub short_notional: f64,
    pub fill_count: u64,
    #[serde(default)]
    pub markets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CascadeConfig {
    pub baseline_minutes: usize,
    pub minimum_history: usize,
    pub mad_multiplier: f64,
    pub absolute_floor: f64,
    pub minimum_active_minutes: usize,
    pub merge_gap_minutes: usize,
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
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CascadeEpisode {
    pub start_ms: i64,
    pub end_ms: i64,
    pub peak_ms: i64,
    pub active_minutes: usize,
    pub total_notional: f64,
    pub long_notional: f64,
    pub short_notional: f64,
    pub peak_notional: f64,
    pub threshold_at_peak: f64,
    pub detector: String,
}

/// Prior-only rolling median/MAD thresholding avoids leaking future observations.
pub fn detect_cascades(rows: &[MinuteActivity], config: &CascadeConfig) -> Vec<CascadeEpisode> {
    let mut ordered = rows.to_vec();
    ordered.sort_by_key(|r| r.timestamp_ms);
    let mut active: Vec<(&MinuteActivity, f64)> = Vec::new();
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
            active.push((row, threshold));
        }
    }
    if active.is_empty() {
        return Vec::new();
    }
    let mut groups: Vec<Vec<(&MinuteActivity, f64)>> = Vec::new();
    for item in active {
        let merge = groups
            .last()
            .and_then(|g| g.last())
            .is_some_and(|(last, _)| {
                item.0.timestamp_ms - last.timestamp_ms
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
        .map(|g| {
            let peak = g
                .iter()
                .max_by(|a, b| a.0.notional.total_cmp(&b.0.notional))
                .unwrap();
            CascadeEpisode {
                start_ms: g[0].0.timestamp_ms,
                end_ms: g.last().unwrap().0.timestamp_ms + 60_000,
                peak_ms: peak.0.timestamp_ms,
                active_minutes: g.len(),
                total_notional: g.iter().map(|(r, _)| r.notional).sum(),
                long_notional: g.iter().map(|(r, _)| r.long_notional).sum(),
                short_notional: g.iter().map(|(r, _)| r.short_notional).sum(),
                peak_notional: peak.0.notional,
                threshold_at_peak: peak.1,
                detector: "prior_rolling_median_mad_v1".into(),
            }
        })
        .collect()
}

fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        0.0
    } else {
        sorted[((sorted.len() - 1) as f64 * q).round() as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn semantics_and_market_identity_are_explicit() {
        assert_eq!(classify_position_side("Close Long"), PositionSide::Long);
        assert_eq!(
            classify_position_side("Liquidated Isolated Short"),
            PositionSide::Short
        );
        assert_eq!(
            classify_position_side("Auto Deleverage"),
            PositionSide::Unknown
        );
        assert_ne!(
            MarketId {
                venue: "hl".into(),
                asset_class: "perp".into(),
                source_symbol: "BTC".into()
            },
            MarketId {
                venue: "xyz".into(),
                asset_class: "perp".into(),
                source_symbol: "BTC".into()
            }
        );
    }
    #[test]
    fn cascade_threshold_uses_only_preceding_activity() {
        let mut x: Vec<MinuteActivity> = (0..30)
            .map(|i| MinuteActivity {
                timestamp_ms: i * 60_000,
                notional: 10.0,
                long_notional: 8.0,
                short_notional: 2.0,
                fill_count: 1,
                markets: vec![],
            })
            .collect();
        x.extend((30..35).map(|i| MinuteActivity {
            timestamp_ms: i * 60_000,
            notional: 1000.0,
            long_notional: 700.0,
            short_notional: 300.0,
            fill_count: 2,
            markets: vec![],
        }));
        let c = CascadeConfig {
            baseline_minutes: 20,
            minimum_history: 20,
            mad_multiplier: 6.0,
            absolute_floor: 100.0,
            minimum_active_minutes: 3,
            merge_gap_minutes: 1,
        };
        let e = detect_cascades(&x, &c);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].active_minutes, 5);
        assert_eq!(e[0].total_notional, 5000.0);
    }
}
