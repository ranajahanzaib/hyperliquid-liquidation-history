# Data model

## Identity and semantics

The stable market key is `(venue, asset_class, coin)`, serialized as `venue|asset_class|coin` in `market_id`. Tickers alone are not unique across venues or asset classes. Keep the source `dex` value as `venue`; do not merge `xyz|perp|XYZ` with a similarly named Hyperliquid market.

Liquidation rows represent executed fills. Multiple rows can share `tx_hash`, so fill counts and transaction counts are distinct measurements and neither is an episode count. `side` describes execution direction; `direction` describes the liquidated position. Long and short position labels are derived from documented `direction` suffixes, while unknown values remain unknown. `abs(price × size)` is executed quote notional (USDC in the sample), not realized PnL or trader loss.

## Source tables and current output

| Source subset | Source grain | Current use |
| --- | --- | --- |
| `liquidations` | One row per observed fill | Daily/market/venue totals and minute aggregates |
| `candles_1m` | One OHLCV row per market minute | BTC Hyperliquid perpetual reference series |
| `orderbooks_perps` | One nested bid/ask snapshot per market timestamp | BTC Hyperliquid top-of-book and top-20 depth summary |

The processor writes `data/aggregates/sample-overview.json`. Monetary and price fields are serialized as decimal strings to avoid silently rounding source precision in JavaScript. Counts are integers; timestamps are ISO-8601 UTC strings. Missing candle or book observations remain missing. The payload is an analytical summary and does not retain all source rows.

Important payload collections:

| Field | Row grain | Key fields |
| --- | --- | --- |
| `summary` | Sample day | fills, executed notional, markets, venues, side counts, first/last fill |
| `venue_totals` | Venue | venue, fills, notional |
| `top_markets` | Venue × asset class × coin | `market_id`, identity, fills, notional, distinct transactions |
| `liquidations_by_minute` | UTC minute with fills | long/short/unknown notional, fill count |
| `btc_candles_1m` | Observed BTC perpetual minute | OHLCV |
| `btc_orderbook_features_1m` | Observed BTC book snapshot minute | best bid/ask and bid/ask top-20 notional depth |

## Example queries

Market identity must include all three dimensions:

```sql
SELECT dex AS venue, asset_class, coin,
       count(*) AS fills,
       sum(abs(price * size)) AS executed_notional
FROM read_parquet('data/raw/liquidations/liquidations_2026-10.parquet')
WHERE CAST(timestamp AS DATE) = DATE '2026-10-08'
GROUP BY venue, asset_class, coin
ORDER BY executed_notional DESC;
```

For an observed fill count by transaction, deduplicate only at the transaction key you intend to study; this sample aggregation intentionally reports both measures:

```sql
SELECT dex, asset_class, coin,
       count(*) AS fills,
       count(DISTINCT tx_hash) AS transactions
FROM read_parquet('data/raw/liquidations/liquidations_2026-10.parquet')
WHERE CAST(timestamp AS DATE) = DATE '2026-10-08'
GROUP BY dex, asset_class, coin;
```

The database paths and current source semantics are described in [dataset analysis](DATASET_ANALYSIS.md). Planned normalized entities are not yet published; see [architecture](ARCHITECTURE.md).
