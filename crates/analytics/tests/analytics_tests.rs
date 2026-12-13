use liquidation_analytics::{
    AnalyticsError, BookLevel, LiquidationFill, OrderBookSnapshot, PricePoint, PriceSource,
    SweepSide, compute_intensity_score, compute_liquidation_metrics, compute_liquidity_metrics,
    compute_price_impact, compute_sweep_slippage,
    intensity::{BaselineStat, IntensityBaselines, IntensityInputs, IntensityWeights},
};
use liquidation_domain::PositionSide;

#[test]
fn liquidation_metrics_deduplicates_and_separates_quote_currencies() {
    let fills = vec![
        LiquidationFill {
            event_id: "e1".into(),
            tx_hash: Some("0xabc".into()),
            trade_id: Some("1".into()),
            timestamp_ms: 60_000,
            market_id: "hyperliquid|perp|BTC".into(),
            venue: "hyperliquid".into(),
            quote_currency: "USDC".into(),
            position_side: PositionSide::Long,
            is_backstop: false,
            price: 50_000.0,
            quantity: 2.0,
            notional: 100_000.0,
            mark_price: Some(49_950.0),
            account: Some("0xacct1".into()),
        },
        // Duplicate (tx_hash, trade_id) must not be counted twice
        LiquidationFill {
            event_id: "e1-dup".into(),
            tx_hash: Some("0xabc".into()),
            trade_id: Some("1".into()),
            timestamp_ms: 60_000,
            market_id: "hyperliquid|perp|BTC".into(),
            venue: "hyperliquid".into(),
            quote_currency: "USDC".into(),
            position_side: PositionSide::Long,
            is_backstop: false,
            price: 50_000.0,
            quantity: 2.0,
            notional: 100_000.0,
            mark_price: None,
            account: Some("0xacct1".into()),
        },
        // Second fill in same tx_hash, different trade_id, backstop
        LiquidationFill {
            event_id: "e2".into(),
            tx_hash: Some("0xabc".into()),
            trade_id: Some("2".into()),
            timestamp_ms: 61_000,
            market_id: "hyperliquid|perp|ETH".into(),
            venue: "hyperliquid".into(),
            quote_currency: "USDC".into(),
            position_side: PositionSide::Short,
            is_backstop: true,
            price: 2_500.0,
            quantity: 20.0,
            notional: 50_000.0,
            mark_price: None,
            account: Some("0xacct2".into()),
        },
        // Different quote currency must be reported separately
        LiquidationFill {
            event_id: "e3".into(),
            tx_hash: None,
            trade_id: None,
            timestamp_ms: 62_000,
            market_id: "xyz|perp|MSFT".into(),
            venue: "xyz".into(),
            quote_currency: "USDH".into(),
            position_side: PositionSide::Unknown,
            is_backstop: false,
            price: 400.0,
            quantity: 10.0,
            notional: 4_000.0,
            mark_price: None,
            account: None,
        },
    ];

    let metrics = compute_liquidation_metrics(&fills, 120_000);
    assert_eq!(metrics.len(), 2);

    let usdc = metrics.iter().find(|m| m.quote_currency == "USDC").unwrap();
    assert_eq!(usdc.fill_count, 2);
    assert_eq!(usdc.total_notional, 150_000.0);
    assert_eq!(usdc.long_notional, 100_000.0);
    assert_eq!(usdc.short_notional, 50_000.0);
    assert_eq!(usdc.backstop_notional, 50_000.0);
    assert_eq!(usdc.market_notional, 100_000.0);
    assert_eq!(usdc.distinct_accounts, Some(2));
    assert_eq!(usdc.long_short_ratio, Some(2.0));
    assert_eq!(usdc.fills_per_minute, Some(1.0));

    let usdh = metrics.iter().find(|m| m.quote_currency == "USDH").unwrap();
    assert_eq!(usdh.fill_count, 1);
    assert_eq!(usdh.unclassified_notional, 4_000.0);
    assert_eq!(usdh.long_short_ratio, None);
    assert_eq!(usdh.distinct_accounts, None);
}

#[test]
fn price_impact_respects_tolerances_and_rejects_mixed_sources() {
    let t0 = 1_000_000_000_i64;
    let mixed = vec![
        PricePoint {
            timestamp_ms: t0,
            price: 100.0,
            source: PriceSource::CandleTrade,
        },
        PricePoint {
            timestamp_ms: t0 + 60_000,
            price: 99.0,
            source: PriceSource::LiquidationMark,
        },
    ];
    assert_eq!(
        compute_price_impact(t0, PositionSide::Long, &mixed, 5_000).unwrap_err(),
        AnalyticsError::MixedPriceSources
    );

    let series = vec![
        PricePoint {
            timestamp_ms: t0 - 60_000,
            price: 100.0,
            source: PriceSource::CandleTrade,
        },
        PricePoint {
            timestamp_ms: t0,
            price: 98.0,
            source: PriceSource::CandleTrade,
        },
        PricePoint {
            timestamp_ms: t0 + 60_000,
            price: 95.0,
            source: PriceSource::CandleTrade,
        },
        PricePoint {
            timestamp_ms: t0 + 5 * 60_000,
            price: 99.0,
            source: PriceSource::CandleTrade,
        },
    ];
    let summary = compute_price_impact(t0, PositionSide::Long, &series, 5_000).unwrap();
    assert_eq!(summary.reference_price, 98.0);
    let h1m = summary
        .horizons
        .iter()
        .find(|h| h.horizon_label == "1m")
        .unwrap();
    assert!((h1m.pre_return.unwrap() - (-0.02)).abs() < 1e-9);
    assert!((h1m.post_return.unwrap() - (95.0 - 98.0) / 98.0).abs() < 1e-9);
    // 24h point is absent, must not silently join across unlimited gaps
    let h24h = summary
        .horizons
        .iter()
        .find(|h| h.horizon_label == "24h")
        .unwrap();
    assert_eq!(h24h.post_return, None);
    assert!((summary.max_adverse_excursion.unwrap() - (98.0 - 95.0) / 98.0).abs() < 1e-9);
    assert_eq!(summary.recovery_duration_ms, Some(5 * 60_000));
}

#[test]
fn liquidity_bands_flag_truncation_and_sweep_handles_partial_fills() {
    let snap = OrderBookSnapshot {
        timestamp_ms: 1_000,
        market_id: "hyperliquid|perp|BTC".into(),
        bids: vec![
            BookLevel {
                price: 99.95,
                quantity: 10.0,
                order_count: 2,
            },
            BookLevel {
                price: 99.80,
                quantity: 20.0,
                order_count: 3,
            },
        ],
        asks: vec![
            BookLevel {
                price: 100.05,
                quantity: 10.0,
                order_count: 2,
            },
            BookLevel {
                price: 100.20,
                quantity: 20.0,
                order_count: 4,
            },
        ],
    };

    let liq = compute_liquidity_metrics(&snap).unwrap();
    assert!((liq.midprice - 100.0).abs() < 1e-9);
    assert!((liq.spread_bps - 10.0).abs() < 1e-9);
    // Furthest level is 20 bps from midprice, so 25/50/100 bps bands are truncated
    let b10 = liq.bands.iter().find(|b| b.bps == 10).unwrap();
    let b50 = liq.bands.iter().find(|b| b.bps == 50).unwrap();
    assert!(!b10.is_truncated);
    assert!(b50.is_truncated);

    // Partial fill when target notional exceeds sampled ask depth (~3004.5)
    let sweep = compute_sweep_slippage(&snap, SweepSide::Buy, 10_000.0).unwrap();
    assert!(sweep.insufficient_liquidity);
    assert!(sweep.is_partial_fill);
    assert!(sweep.executable_notional < 3_100.0);
    assert!(sweep.slippage_bps.unwrap() > 0.0);

    // Empty book side returns explicit error
    let empty_snap = OrderBookSnapshot {
        bids: vec![],
        ..snap
    };
    assert_eq!(
        compute_liquidity_metrics(&empty_snap).unwrap_err(),
        AnalyticsError::EmptyBookSide
    );
}

#[test]
fn intensity_score_surfaces_missing_components() {
    let baselines = IntensityBaselines {
        liquidation_notional: BaselineStat {
            median: 10_000.0,
            mad: 2_000.0,
        },
        abs_return: BaselineStat {
            median: 0.002,
            mad: 0.001,
        },
        realized_volatility: BaselineStat {
            median: 0.003,
            mad: 0.001,
        },
        spread_bps: BaselineStat {
            median: 2.0,
            mad: 0.5,
        },
        depth_depletion: BaselineStat {
            median: 0.05,
            mad: 0.02,
        },
        cross_market_sync: BaselineStat {
            median: 0.2,
            mad: 0.1,
        },
    };
    let inputs = IntensityInputs {
        liquidation_notional: Some(100_000.0),
        abs_return: Some(0.03),
        realized_volatility: None,
        spread_bps: None,
        depth_depletion: None,
        cross_market_sync: None,
    };
    let report = compute_intensity_score(&inputs, &baselines, &IntensityWeights::default());
    let score = report.score_0_to_100.unwrap();
    assert!(score > 70.0 && score <= 100.0);
    assert!((report.available_weight_ratio - 0.45).abs() < 1e-9);
    assert_eq!(report.missing_components.len(), 4);
}
