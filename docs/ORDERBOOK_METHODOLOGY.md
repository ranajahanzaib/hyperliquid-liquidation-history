# Order-book methodology

## Source and measurements

The `orderbooks_perps` subset contains timestamped snapshots with nested bid and ask levels. For BTC in the sample, the first source level on each side is used as best bid/ask. Top-20 notional depth is `SUM(price × quantity)` across up to 20 observed levels for that side. Spread in basis points is `(best ask − best bid) / ((best ask + best bid) / 2) × 10,000`.

The generated overview retains timestamp, best bid, best ask, and bid/ask top-20 notional as decimal strings. It does not carry the nested levels to the browser. A snapshot row is an observation at that instant; no values are interpolated between snapshots, and the series is not a continuous reconstructed order book.

## Example local query

```sql
SELECT time,
       bids[1].px AS best_bid,
       asks[1].px AS best_ask,
       list_sum(list_transform(list_slice(bids, 1, 20), x -> x.px * x.sz)) AS bid_depth_top20,
       list_sum(list_transform(list_slice(asks, 1, 20), x -> x.px * x.sz)) AS ask_depth_top20
FROM read_parquet('data/raw/orderbooks_perps/orderbooks_perps_2026-10-08.parquet')
WHERE dex = 'hyperliquid' AND coin = 'BTC'
ORDER BY time
LIMIT 10;
```

The processor's SQL uses explicit nested-level expansion and decimal casts; this compact query illustrates the intended quantities and may need adjustment if the upstream nested schema changes. Inspect types with `make data-validate` and `docs/DATASET_ANALYSIS.md` before adapting it.

## Limits and troubleshooting

Depth does not account for queue position, cancellations, hidden liquidity, latency, or future execution. It is not an estimate of market impact. A missing minute means no matching snapshot was observed or included; it does not mean zero depth. Crossed or empty books are validation failures for the selected sample.

If book observations are absent, confirm that the daily `orderbooks_perps` file exists and includes the requested venue/coin, then rerun `make data-process`. If values change unexpectedly, check whether source levels are strings or numerics and review the validation report before comparing revisions. Sweep slippage and distance bands are not currently exposed.
