# Canonical Parquet processing

`reservoir normalize` converts one source partition at a time with lazy Polars scans and a streaming Parquet writer. Source fields remain in the normalized records, so upstream decimal values, unsigned identifiers, nested source fields, and lineage remain available alongside canonical columns. Every output includes the source path and pinned dataset revision.

```sh
cargo run -p reservoir -- normalize data/raw/liquidations/liquidations_2026-10.parquet \
  --dataset liquidations --revision "$(jq -r .revision data/manifests/source-inventory.json)" \
  --output data/processed
cargo run -p reservoir -- normalize data/raw/candles_1m/candles_1m_2026-10-08.parquet \
  --dataset candles_1m --revision "$(jq -r .revision data/manifests/source-inventory.json)" \
  --output data/processed
cargo run -p reservoir -- normalize data/raw/orderbooks_perps/orderbooks_perps_2026-10-08.parquet \
  --dataset orderbooks_perps --revision "$(jq -r .revision data/manifests/source-inventory.json)" \
  --output data/processed
```

Use the matching dataset for every file in a directory. Candle input produces `candles_1m`, `candles_5m`, `candles_15m`, `candles_1h`, `candles_4h`, and `candles_1d`. Rollups use first open, maximum high, minimum low, last close, and summed volume. Only `asset_class=perp` rows are included. Empty intervals are not synthesized, preserving the difference between an absent observation and an observed zero-volume candle.

Liquidation outputs retain source transaction, order, and trade identifiers and add a stable-within-source-partition event identifier, canonical venue/asset/market key, execution and position sides, event classification, quote notional, and provenance. Unknown position direction remains `unknown`; automatic deleveraging remains separately classified. Quote notional is computed from execution price and quantity and is not a loss estimate.

Order-book snapshot outputs include normalized metadata and top-of-book and depth features; separate outputs contain flattened observed levels, depth within 5/10/25/50/100 basis points, and market-order slippage estimates. Slippage probes simulate buy and sell takers at 1,000, 10,000, and 100,000 quote units. VWAP and slippage are estimates over the observed levels only; each result has a `fully_filled_within_observed_depth` flag. Snapshot timestamps are labeled as assumed UTC because the source timestamps are timezone-naive. These snapshots do not describe a continuously reconstructed book.

Before normalization, each complete source file is checked for required columns, null core fields, invalid candle OHLC bounds, and empty book sides. A failed file is copied intact under `<output>/quarantine/<dataset>/` with a JSON sidecar containing the source path, SHA-256, reason, and confirmation that no canonical outputs were written. No rows are filtered silently. Output Parquet files are written through temporary files and atomically renamed after successful completion.
