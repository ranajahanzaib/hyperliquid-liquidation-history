# Cascade detection

The Rust domain crate implements `prior_rolling_median_mad_v1`. For each UTC minute, it uses the prior 60 minute observations, requires 20 prior observations, and sets an activity threshold to `max(median + 6 × 1.4826 × MAD, 100,000 USDC)`. Consecutive qualifying minutes separated by no more than two quiet minutes are grouped; a candidate requires at least three elevated minutes.

The Axum sample endpoint densifies the complete selected UTC day. An absent liquidation aggregate within this known day is treated as confirmed zero activity; this treatment is limited to the selected complete daily file. Episode notional sums only elevated minutes, not quiet gaps. The peak threshold and detector version are returned with each result.

This sample detector is not calibrated for production use. One day cannot establish a stable long-run baseline or a network contagion event. Episodes are clusters of observed activity; timing alone does not imply causal propagation. Market participation analysis and liquidity phase segmentation are not included.
