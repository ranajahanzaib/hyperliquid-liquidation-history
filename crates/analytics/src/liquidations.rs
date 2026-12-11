use liquidation_domain::PositionSide;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Canonical fill-level liquidation record for aggregation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiquidationFill {
    pub event_id: String,
    pub tx_hash: Option<String>,
    pub trade_id: Option<String>,
    pub timestamp_ms: i64,
    pub market_id: String,
    pub venue: String,
    pub quote_currency: String,
    pub position_side: PositionSide,
    pub is_backstop: bool,
    pub price: f64,
    pub quantity: f64,
    pub notional: f64,
    pub mark_price: Option<f64>,
    pub account: Option<String>,
}

/// Aggregated liquidation metrics for a single quote currency.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurrencyLiquidationMetrics {
    pub quote_currency: String,
    pub total_notional: f64,
    pub long_notional: f64,
    pub short_notional: f64,
    pub unclassified_notional: f64,
    pub market_notional: f64,
    pub backstop_notional: f64,
    pub fill_count: usize,
    pub distinct_accounts: Option<usize>,
    pub mean_fill_size: f64,
    pub median_fill_size: f64,
    pub p95_fill_size: f64,
    pub largest_fill_notional: f64,
    pub fills_per_minute: Option<f64>,
    pub notional_per_minute: Option<f64>,
    pub long_short_ratio: Option<f64>,
    pub market_concentration_hhi: f64,
    pub venue_concentration_hhi: f64,
}

/// Compute liquidation summary metrics grouped by `quote_currency`, deduplicating fills.
pub fn compute_liquidation_metrics(
    fills: &[LiquidationFill],
    window_ms: i64,
) -> Vec<CurrencyLiquidationMetrics> {
    let mut seen = BTreeSet::new();
    let mut by_currency: BTreeMap<String, Vec<&LiquidationFill>> = BTreeMap::new();

    for fill in fills {
        let dedup_key = match (&fill.tx_hash, &fill.trade_id) {
            (Some(tx), Some(tid)) => format!("tx:{tx}:{tid}"),
            _ => format!("ev:{}", fill.event_id),
        };
        if seen.insert(dedup_key) {
            by_currency
                .entry(fill.quote_currency.clone())
                .or_default()
                .push(fill);
        }
    }

    by_currency
        .into_iter()
        .map(|(quote_currency, group)| summarize_currency(quote_currency, &group, window_ms))
        .collect()
}

fn summarize_currency(
    quote_currency: String,
    fills: &[&LiquidationFill],
    window_ms: i64,
) -> CurrencyLiquidationMetrics {
    let mut total_notional = 0.0;
    let mut long_notional = 0.0;
    let mut short_notional = 0.0;
    let mut unclassified_notional = 0.0;
    let mut market_notional = 0.0;
    let mut backstop_notional = 0.0;
    let mut accounts = BTreeSet::new();
    let mut sizes = Vec::with_capacity(fills.len());
    let mut market_totals: HashMap<&str, f64> = HashMap::new();
    let mut venue_totals: HashMap<&str, f64> = HashMap::new();

    for f in fills {
        let n = f.notional.abs();
        total_notional += n;
        match f.position_side {
            PositionSide::Long => long_notional += n,
            PositionSide::Short => short_notional += n,
            PositionSide::Unknown => unclassified_notional += n,
        }
        if f.is_backstop {
            backstop_notional += n;
        } else {
            market_notional += n;
        }
        if let Some(acct) = f.account.as_deref().filter(|s| !s.is_empty()) {
            accounts.insert(acct);
        }
        sizes.push(n);
        *market_totals.entry(f.market_id.as_str()).or_insert(0.0) += n;
        *venue_totals.entry(f.venue.as_str()).or_insert(0.0) += n;
    }

    sizes.sort_by(f64::total_cmp);
    let fill_count = sizes.len();
    let mean_fill_size = if fill_count == 0 {
        0.0
    } else {
        total_notional / fill_count as f64
    };
    let median_fill_size = percentile(&sizes, 0.5);
    let p95_fill_size = percentile(&sizes, 0.95);
    let largest_fill_notional = sizes.last().copied().unwrap_or(0.0);

    let (fills_per_minute, notional_per_minute) = if window_ms > 0 {
        let minutes = window_ms as f64 / 60_000.0;
        (
            Some(fill_count as f64 / minutes),
            Some(total_notional / minutes),
        )
    } else {
        (None, None)
    };

    let long_short_ratio = if short_notional > 0.0 {
        Some(long_notional / short_notional)
    } else {
        None
    };

    CurrencyLiquidationMetrics {
        quote_currency,
        total_notional,
        long_notional,
        short_notional,
        unclassified_notional,
        market_notional,
        backstop_notional,
        fill_count,
        distinct_accounts: if accounts.is_empty() {
            None
        } else {
            Some(accounts.len())
        },
        mean_fill_size,
        median_fill_size,
        p95_fill_size,
        largest_fill_notional,
        fills_per_minute,
        notional_per_minute,
        long_short_ratio,
        market_concentration_hhi: hhi(&market_totals, total_notional),
        venue_concentration_hhi: hhi(&venue_totals, total_notional),
    }
}

fn hhi(totals: &HashMap<&str, f64>, grand_total: f64) -> f64 {
    if grand_total <= 0.0 {
        return 0.0;
    }
    totals
        .values()
        .map(|v| {
            let share = v / grand_total;
            share * share
        })
        .sum()
}

fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        0.0
    } else {
        sorted[((sorted.len() - 1) as f64 * q).round() as usize]
    }
}
