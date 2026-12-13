# Analytics

The current analytical product is a one-day sample overview. `scripts/data_process.py` queries local source Parquet with DuckDB in UTC, writes decimal values as strings, and preserves sparse observations. The Rust domain crate implements cascade candidate detection over minute activity. These outputs are descriptive and do not identify trader losses, causal contagion, or executable market impact.

## Measures and interpretation

| Measure | Definition | Caveat |
| --- | --- | --- |
| Executed fill notional | `SUM(ABS(price × size))` | Quote notional (USDC for this sample), not PnL or loss |
| Fill count | Number of liquidation rows | Several fills can belong to one transaction |
| Transaction count | Distinct `tx_hash` within a market group | Not the count of liquidation episodes |
| Position side | `direction` suffix (`Long`/`Short`) | Execution `side` has a different meaning; unknown remains unknown |
| BTC return series | One-minute Hyperliquid BTC perpetual OHLC; UI rebases close to first observed value | Missing candle minutes are not filled |
| BTC liquidation bars | Long/short notional grouped into UTC minute | BTC-only subset, unlike all-market overview totals |
| Book depth | Sum of observed `price × quantity` over up to 20 levels per side | Sparse snapshots; not a continuous book or executable depth guarantee |
| Spread | `(best ask − best bid) / midpoint × 10,000` basis points | Calculated from observed best quotes; no interpolation |

Only the cascade detector treats missing minute rows within the selected complete liquidation day as zero activity. That assumption comes from the daily source file's coverage and must not be generalized to absent candles or order-book snapshots.

## Reproduce the sample aggregates

```sh
make data-process
make data-validate
```

Example all-market hourly totals using DuckDB:

```sql
SELECT date_trunc('hour', timestamp) AS hour_utc,
       sum(abs(price * size)) AS executed_notional,
       count(*) AS fills
FROM read_parquet('data/raw/liquidations/liquidations_2026-10.parquet')
WHERE CAST(timestamp AS DATE) = DATE '2026-10-08'
GROUP BY hour_utc
ORDER BY hour_utc;
```

To compare position-side totals, group by the source `direction` semantics rather than execution `side`. Keep `(dex, asset_class, coin)` in group-by keys to avoid cross-venue ticker collisions.

## Not implemented

Full-history baselines, lead/lag analysis, event studies, synchronized cross-market statistics, fill-level cascade replay, historical sweep slippage, and statistical causal inference are not provided. See [cascade detection](CASCADE_DETECTION.md), [order-book methodology](ORDERBOOK_METHODOLOGY.md), and [limitations](LIMITATIONS.md).
