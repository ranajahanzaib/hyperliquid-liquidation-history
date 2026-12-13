//! Core quantitative analytics for historical liquidations, price impact,
//! order-book liquidity, hypothetical snapshot slippage, and market stress scoring.

pub mod intensity;
pub mod liquidations;
pub mod liquidity;
pub mod price_impact;

use thiserror::Error;

pub use intensity::{
    ComponentScore, IntensityBaselines, IntensityInputs, IntensityScoreReport, IntensityWeights,
    compute_intensity_score,
};
pub use liquidations::{CurrencyLiquidationMetrics, LiquidationFill, compute_liquidation_metrics};
pub use liquidity::{
    BookLevel, DepthBand, LiquidityMetrics, OrderBookSnapshot, SweepSide, SweepSlippage,
    compute_liquidity_metrics, compute_sweep_slippage,
};
pub use price_impact::{
    HorizonReturn, PriceImpactSummary, PricePoint, PriceSource, compute_price_impact,
};

/// Errors returned by analytical computations when inputs are invalid or missing.
#[derive(Debug, Error, PartialEq)]
pub enum AnalyticsError {
    #[error("invalid parameter: {0}")]
    InvalidInput(&'static str),
    #[error("insufficient observations: {0}")]
    InsufficientData(&'static str),
    #[error("mixed price sources are not allowed without explicit separation")]
    MixedPriceSources,
    #[error("order book side is empty")]
    EmptyBookSide,
    #[error("order book is crossed or has non-positive midprice")]
    InvalidBookQuotes,
}
