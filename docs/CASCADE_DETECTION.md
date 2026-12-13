# Cascade detection

The Rust domain crate implements the `prior_rolling_median_mad_v1` candidate detector. It sorts minute activity by timestamp, calculates a rolling baseline from preceding observations only, and compares the current minute with:

`max(median(prior notional) + mad_multiplier × 1.4826 × MAD(prior notional), absolute_floor)`

Defaults are a 60-minute baseline, 20 observations required, multiplier 6, floor 100,000 USDC, 3 elevated minutes, and a 2-minute merge gap. Qualifying minutes separated by at most the configured quiet gap form an episode; the minimum active count is based on elevated minutes. The episode notional sums active minutes, not intervening quiet minutes. The API response includes the detector configuration, episode boundaries, peak threshold, affected identity fields, optional price/liquidity summaries, coverage status, and phase segments.

## API controls

`GET /api/v1/cascades` accepts `baseline_minutes` (20–1440), `mad_multiplier` (0–100), `absolute_floor_usdc` (0–10^15), `minimum_active_minutes` (2–100), and `merge_gap_minutes` (0–30). Values outside these bounds are clamped by the API. The daily sample is densified to all 1,440 UTC minutes; a missing liquidation minute inside that selected complete day is treated as zero activity. This completeness assumption does not apply to other dates or to candles and books.

Only two cascade calculations run concurrently; additional calls receive HTTP 429 with `analytics_capacity_reached` and a one-second retry hint. Episode lookup and replay use the default detector configuration and identify an episode by its start epoch in milliseconds.

## Example

```sh
curl 'http://127.0.0.1:8080/api/v1/cascades?baseline_minutes=90&mad_multiplier=5&minimum_active_minutes=3'
```

The detector marks elevated observed activity; temporal ordering does not show causal propagation. One day cannot establish a stable historical baseline. Candidate thresholds are not calibrated for production risk alerts. Read [analytics](ANALYTICS.md) for metric definitions and [API](API.md) for response fields.
