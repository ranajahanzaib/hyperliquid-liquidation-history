use crate::AnalyticsError;
use serde::{Deserialize, Serialize};

/// Single price level in a sampled order-book snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookLevel {
    pub price: f64,
    pub quantity: f64,
    pub order_count: u32,
}

/// Top-N order-book snapshot at a discrete timestamp.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderBookSnapshot {
    pub timestamp_ms: i64,
    pub market_id: String,
    pub bids: Vec<BookLevel>,
    pub asks: Vec<BookLevel>,
}

/// Observed depth within a basis-point distance from the midprice.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DepthBand {
    pub bps: u32,
    pub bid_depth: f64,
    pub ask_depth: f64,
    pub total_depth: f64,
    /// True if sampled levels do not reach the full band boundary (lower-bound estimate).
    pub is_truncated: bool,
}

/// Summary liquidity features for a single order-book snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiquidityMetrics {
    pub timestamp_ms: i64,
    pub best_bid: f64,
    pub best_ask: f64,
    pub midprice: f64,
    pub spread: f64,
    pub spread_bps: f64,
    pub total_bid_depth: f64,
    pub total_ask_depth: f64,
    pub depth_imbalance: Option<f64>,
    pub bands: Vec<DepthBand>,
}

/// Direction of a hypothetical order-book sweep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SweepSide {
    Buy,
    Sell,
}

/// Snapshot-based hypothetical sweep estimate (not a guaranteed execution outcome).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SweepSlippage {
    pub target_notional: f64,
    pub executable_notional: f64,
    pub executed_quantity: f64,
    pub vwap: Option<f64>,
    pub slippage_bps: Option<f64>,
    pub is_partial_fill: bool,
    pub insufficient_liquidity: bool,
    pub note: String,
}

const BANDS_BPS: &[u32] = &[5, 10, 25, 50, 100];

/// Calculate midprice, spread, depth imbalance, and 5–100 bps depth bands.
pub fn compute_liquidity_metrics(
    snapshot: &OrderBookSnapshot,
) -> Result<LiquidityMetrics, AnalyticsError> {
    if snapshot.bids.is_empty() || snapshot.asks.is_empty() {
        return Err(AnalyticsError::EmptyBookSide);
    }

    let mut bids = snapshot.bids.clone();
    let mut asks = snapshot.asks.clone();
    bids.sort_by(|a, b| b.price.total_cmp(&a.price));
    asks.sort_by(|a, b| a.price.total_cmp(&b.price));

    let best_bid = bids[0].price;
    let best_ask = asks[0].price;
    if best_bid <= 0.0 || best_ask <= 0.0 || best_ask < best_bid {
        return Err(AnalyticsError::InvalidBookQuotes);
    }

    let midprice = (best_bid + best_ask) / 2.0;
    let spread = best_ask - best_bid;
    let spread_bps = (spread / midprice) * 10_000.0;

    let total_bid_depth: f64 = bids.iter().map(|l| l.price * l.quantity).sum();
    let total_ask_depth: f64 = asks.iter().map(|l| l.price * l.quantity).sum();
    let denom = total_bid_depth + total_ask_depth;
    let depth_imbalance = if denom > 0.0 {
        Some((total_bid_depth - total_ask_depth) / denom)
    } else {
        None
    };

    let furthest_bid_bps = ((midprice - bids.last().unwrap().price) / midprice) * 10_000.0;
    let furthest_ask_bps = ((asks.last().unwrap().price - midprice) / midprice) * 10_000.0;

    let bands = BANDS_BPS
        .iter()
        .map(|&bps| {
            let threshold = bps as f64 / 10_000.0;
            let min_bid_px = midprice * (1.0 - threshold);
            let max_ask_px = midprice * (1.0 + threshold);
            let bid_depth: f64 = bids
                .iter()
                .filter(|l| l.price >= min_bid_px)
                .map(|l| l.price * l.quantity)
                .sum();
            let ask_depth: f64 = asks
                .iter()
                .filter(|l| l.price <= max_ask_px)
                .map(|l| l.price * l.quantity)
                .sum();
            let is_truncated = furthest_bid_bps < bps as f64 || furthest_ask_bps < bps as f64;
            DepthBand {
                bps,
                bid_depth,
                ask_depth,
                total_depth: bid_depth + ask_depth,
                is_truncated,
            }
        })
        .collect();

    Ok(LiquidityMetrics {
        timestamp_ms: snapshot.timestamp_ms,
        best_bid,
        best_ask,
        midprice,
        spread,
        spread_bps,
        total_bid_depth,
        total_ask_depth,
        depth_imbalance,
        bands,
    })
}

/// Estimate execution slippage for a hypothetical order notional against sampled levels.
pub fn compute_sweep_slippage(
    snapshot: &OrderBookSnapshot,
    side: SweepSide,
    target_notional: f64,
) -> Result<SweepSlippage, AnalyticsError> {
    if target_notional <= 0.0 {
        return Err(AnalyticsError::InvalidInput(
            "target_notional must be positive",
        ));
    }
    if snapshot.bids.is_empty() || snapshot.asks.is_empty() {
        return Err(AnalyticsError::EmptyBookSide);
    }

    let mut bids = snapshot.bids.clone();
    let mut asks = snapshot.asks.clone();
    bids.sort_by(|a, b| b.price.total_cmp(&a.price));
    asks.sort_by(|a, b| a.price.total_cmp(&b.price));

    let best_bid = bids[0].price;
    let best_ask = asks[0].price;
    if best_bid <= 0.0 || best_ask <= 0.0 || best_ask < best_bid {
        return Err(AnalyticsError::InvalidBookQuotes);
    }
    let midprice = (best_bid + best_ask) / 2.0;

    let levels = match side {
        SweepSide::Buy => &asks,
        SweepSide::Sell => &bids,
    };

    let mut remaining = target_notional;
    let mut executable_notional = 0.0;
    let mut executed_quantity = 0.0;

    for level in levels {
        if remaining <= 0.0 {
            break;
        }
        if level.price <= 0.0 || level.quantity <= 0.0 {
            continue;
        }
        let level_notional = level.price * level.quantity;
        let take_notional = level_notional.min(remaining);
        let take_qty = take_notional / level.price;
        executable_notional += take_notional;
        executed_quantity += take_qty;
        remaining -= take_notional;
    }

    let insufficient_liquidity = remaining > 1e-9;
    let is_partial_fill = insufficient_liquidity && executable_notional > 0.0;
    let vwap = if executed_quantity > 0.0 {
        Some(executable_notional / executed_quantity)
    } else {
        None
    };
    let slippage_bps = vwap.map(|px| match side {
        SweepSide::Buy => ((px - midprice) / midprice) * 10_000.0,
        SweepSide::Sell => ((midprice - px) / midprice) * 10_000.0,
    });

    Ok(SweepSlippage {
        target_notional,
        executable_notional,
        executed_quantity,
        vwap,
        slippage_bps,
        is_partial_fill,
        insufficient_liquidity,
        note: "Historical snapshot-based estimate over sampled top levels; not a guaranteed execution outcome.".to_string(),
    })
}
