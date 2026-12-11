use serde::{Deserialize, Serialize};

pub mod cascade;
pub use cascade::{
    BaselineScope, CascadeConfig, CascadeEpisode, CoverageStatus, EpisodePhase, MinuteActivity,
    PhaseSegment, SensitivityResult, detect_cascades, run_sensitivity_analysis,
};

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

#[cfg(test)]
mod tests {
    use super::*;

    fn row(
        minute: i64,
        notional: f64,
        markets: &[&str],
        venues: &[&str],
        price: Option<f64>,
        depth: Option<f64>,
        spread_bps: Option<f64>,
    ) -> MinuteActivity {
        MinuteActivity {
            timestamp_ms: minute * 60_000,
            notional,
            long_notional: notional * 0.7,
            short_notional: notional * 0.3,
            fill_count: 2,
            markets: markets.iter().map(|s| (*s).to_string()).collect(),
            venues: venues.iter().map(|s| (*s).to_string()).collect(),
            price,
            observed_depth: depth,
            spread_bps,
        }
    }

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
            .map(|i| row(i, 10.0, &["BTC"], &["hyperliquid"], None, None, None))
            .collect();
        x.extend((30..35).map(|i| row(i, 1000.0, &["BTC"], &["hyperliquid"], None, None, None)));
        let c = CascadeConfig {
            baseline_minutes: 20,
            minimum_history: 20,
            mad_multiplier: 6.0,
            absolute_floor: 100.0,
            minimum_active_minutes: 3,
            merge_gap_minutes: 1,
            scope: BaselineScope::Network,
        };
        let e = detect_cascades(&x, &c);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].active_minutes, 5);
        assert_eq!(e[0].total_notional, 5000.0);
        assert_eq!(e[0].coverage_status, CoverageStatus::LiquidationsOnly);
    }

    #[test]
    fn cascade_extracts_microstructure_metrics_phases_and_recovery() {
        let mut rows: Vec<MinuteActivity> = (0..25)
            .map(|i| {
                row(
                    i,
                    50.0,
                    &["hyperliquid|perp|BTC"],
                    &["hyperliquid"],
                    Some(100.0),
                    Some(1_000_000.0),
                    Some(1.5),
                )
            })
            .collect();
        // Rising stress -> peak -> stabilization -> depth recovery
        let burst = [
            (25, 2_000.0, 99.0, 700_000.0, 3.0),
            (26, 4_000.0, 97.0, 500_000.0, 6.0),
            (27, 9_000.0, 92.0, 250_000.0, 14.0),
            (28, 3_500.0, 94.0, 450_000.0, 8.0),
            (29, 2_100.0, 96.0, 850_000.0, 3.5),
        ];
        for (m, n, px, d, sp) in burst {
            rows.push(row(
                m,
                n,
                &["hyperliquid|perp|BTC", "hyperliquid|perp|ETH"],
                &["hyperliquid"],
                Some(px),
                Some(d),
                Some(sp),
            ));
        }

        let cfg = CascadeConfig {
            baseline_minutes: 20,
            minimum_history: 20,
            mad_multiplier: 4.0,
            absolute_floor: 500.0,
            minimum_active_minutes: 3,
            merge_gap_minutes: 1,
            scope: BaselineScope::Market("hyperliquid|perp|BTC".into()),
        };
        let episodes = detect_cascades(&rows, &cfg);
        assert_eq!(episodes.len(), 1);
        let ep = &episodes[0];
        assert_eq!(ep.coverage_status, CoverageStatus::Complete);
        assert_eq!(ep.affected_markets.len(), 2);
        assert_eq!(ep.affected_venues, vec!["hyperliquid"]);
        assert!((ep.price_drawdown.unwrap() - (99.0 - 92.0) / 99.0).abs() < 1e-9);
        assert_eq!(ep.minimum_observed_depth, Some(250_000.0));
        assert_eq!(ep.maximum_spread_bps, Some(14.0));
        // Depth recovers to >= 800,000 at minute 29 (2 minutes after peak at 27)
        assert_eq!(ep.recovery_duration_ms, Some(120_000));
        assert!(
            ep.phases
                .iter()
                .any(|p| p.phase == EpisodePhase::PeakStress)
        );
        assert!(
            ep.phases
                .iter()
                .any(|p| p.phase == EpisodePhase::EmergingStress)
        );
        assert!(
            ep.phases
                .iter()
                .any(|p| p.phase == EpisodePhase::Stabilization)
        );
    }

    #[test]
    fn scope_filters_venue_and_sensitivity_computes_overlap() {
        let mut rows: Vec<MinuteActivity> = (0..25)
            .map(|i| row(i, 10.0, &["BTC"], &["hyperliquid"], None, None, None))
            .collect();
        rows.extend(
            (25..30).map(|i| row(i, 5_000.0, &["BTC"], &["hyperliquid"], None, None, None)),
        );
        // Unrelated venue should yield 0 episodes
        let xyz_cfg = CascadeConfig {
            baseline_minutes: 20,
            minimum_history: 20,
            mad_multiplier: 3.0,
            absolute_floor: 100.0,
            minimum_active_minutes: 3,
            merge_gap_minutes: 1,
            scope: BaselineScope::Venue("xyz".into()),
        };
        assert!(detect_cascades(&rows, &xyz_cfg).is_empty());

        let base = CascadeConfig {
            baseline_minutes: 20,
            minimum_history: 20,
            mad_multiplier: 4.0,
            absolute_floor: 100.0,
            minimum_active_minutes: 3,
            merge_gap_minutes: 1,
            scope: BaselineScope::Network,
        };
        let stricter = CascadeConfig {
            minimum_active_minutes: 6,
            ..base.clone()
        };
        let results = run_sensitivity_analysis(&rows, &[base, stricter]);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].episode_count, 1);
        assert_eq!(results[0].overlap_ratio_vs_reference, 1.0);
        assert_eq!(results[1].episode_count, 0);
        assert_eq!(results[1].overlap_ratio_vs_reference, 0.0);
    }
}
